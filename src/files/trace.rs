//! Convert a raster into filled SVG paths. Monochrome sources can
//! distinguish a light or dark foreground or use coverage alone.
use super::*;
mod layers;

#[derive(Clone, Copy, Default, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum MonoSource {
    #[default]
    Dark,
    Light,
    Alpha,
    Coverage,
}
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub enum TraceMode {
    Color,
    Mono,
    Exact,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Contour {
    #[default]
    Smooth,
    Compact,
    Polygon,
    Pixel,
}
// Batch recipes originally stored the contour as a boolean named pixel.
fn contour<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Contour, D::Error> {
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Setting {
        Mode(Contour),
        Pixel(bool),
    }
    use serde::Deserialize;
    Ok(match Setting::deserialize(d)? {
        Setting::Mode(m) => m,
        Setting::Pixel(true) => Contour::Pixel,
        Setting::Pixel(false) => Contour::Smooth,
    })
}
fn cutoff() -> u8 {
    128
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trace {
    pub mode: TraceMode,
    #[serde(default)]
    pub source: MonoSource,
    #[serde(default)]
    pub ink: [u8; 3],
    pub threshold: u8,
    pub speckle: u8,
    pub colors: usize,
    #[serde(alias = "pixel", deserialize_with = "contour")]
    pub contour: Contour,
    #[serde(default = "cutoff")]
    pub alpha: u8,
    #[serde(default)]
    pub layered: bool,
}
impl Default for Trace {
    fn default() -> Self {
        Self {
            mode: TraceMode::Color,
            source: MonoSource::Dark,
            ink: [0; 3],
            threshold: 128,
            speckle: 3,
            colors: 24,
            contour: Contour::Smooth,
            alpha: cutoff(),
            layered: false,
        }
    }
}

/// One editor's live SVG preview. The backend retains the segmented
/// regions, so only keep a session for modest image sizes.
#[derive(Default)]
pub struct TraceCache {
    session: Option<vtracer::Session>,
    layers: Option<layers::Cache>,
}

impl Trace {
    pub fn run(self, img: &RgbaImage) -> Result<Vec<u8>> {
        self.run_cached(img, &mut TraceCache::default())
    }

    pub fn run_cached(self, img: &RgbaImage, cache: &mut TraceCache) -> Result<Vec<u8>> {
        if self.mode == TraceMode::Exact {
            *cache = Default::default();
            return crate::pixel_svg::encode(img);
        }

        let (original_w, original_h) = img.dimensions();
        check_size(img.dimensions())?;
        let small;
        let img = if original_w * original_h > 4_194_304 {
            let scale = (4_194_304. / (original_w * original_h) as f64).sqrt();
            let dims = (
                (original_w as f64 * scale) as u32,
                (original_h as f64 * scale) as u32,
            );
            small = crate::edit::resize(img, dims, self.contour == Contour::Pixel)?;
            &small
        } else {
            img
        };
        let mut svg = self.render(img, (original_w, original_h), &mut cache.session)?;
        ensure!(
            svg.contains("<path"),
            tr!("未找到轮廓，请降低去噪或调整阈值")
        );
        if (self.layered && self.mode == TraceMode::Color)
            || (self.mode == TraceMode::Mono && self.source == MonoSource::Coverage)
        {
            svg = layers::wrap(svg, img, self, &mut cache.layers)?;
        } else {
            cache.layers = None
        }
        Ok(svg.into_bytes())
    }

    fn render(
        self,
        img: &RgbaImage,
        (original_w, original_h): (u32, u32),
        cache: &mut Option<vtracer::Session>,
    ) -> Result<String> {
        use vtracer::{ColorImage, Config, FitMode, Preset};
        let bw = self.mode == TraceMode::Mono;
        let (w, h) = img.dimensions();
        let mut config = Config::from_preset(if bw { Preset::Bw } else { Preset::Poster });
        config.filter_speckle = self.speckle as usize;
        config.binary_threshold = 128;
        config.max_colors = (!bw).then_some(self.colors);
        match self.contour {
            Contour::Smooth => {}
            Contour::Compact => {
                config.simplify = Some(0.9);
                config.path_precision = Some(1);
            }
            Contour::Polygon => config.mode = FitMode::Polygon,
            Contour::Pixel => config.mode = FitMode::Pixel,
        }
        let mut pixels = img.as_raw().clone();
        for p in pixels.as_chunks_mut::<4>().0 {
            if bw {
                let [r, g, b, a] = *p;
                let brightness = ((r as u16 + g as u16 + b as u16) / 3) as u8;
                let include = match self.source {
                    MonoSource::Dark => a >= 128 && brightness < self.threshold,
                    MonoSource::Light => a >= 128 && brightness >= self.threshold,
                    MonoSource::Alpha => a >= self.threshold.max(1),
                    MonoSource::Coverage => a > 0,
                };
                *p = if include { [0, 0, 0, 255] } else { [255; 4] };
            } else if p[3] < if self.layered { 1 } else { self.alpha.max(1) } {
                p.copy_from_slice(&[255, 255, 255, 0]);
            } else {
                p[3] = 255;
            }
        }
        // VTracer samples just five rows to decide whether to key out
        // transparent pixels. Supply a clear last row outside the viewBox
        // so isolated transparent holes are keyed too.
        let keyed = !bw && pixels.as_chunks::<4>().0.iter().any(|p| p[3] == 0);
        let input_height = h + u32::from(keyed);
        if keyed {
            pixels.resize((w * input_height * 4) as usize, 0);
        }
        let input = ColorImage {
            pixels,
            width: w as usize,
            height: input_height as usize,
        };
        // The input is already keyed and thresholded. Compare it directly,
        // including dimensions, before reusing any clusters. Session checks
        // the clustering parameters independently on every render.
        let mut session = cache
            .take()
            .filter(|s| {
                let old = s.image();
                old.width == input.width && old.height == input.height && old.pixels == input.pixels
            })
            .unwrap_or_else(|| vtracer::Session::new(input));
        let svg =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| session.render_svg(&config)))
                .map_err(|_| anyhow::anyhow!(tr!("描摹失败，请调整参数")))??;
        if w * h <= 1_048_576 {
            *cache = Some(session)
        }
        let svg = if bw && self.ink != [0; 3] && svg.contains("<path") {
            let [r, g, b] = self.ink;
            ensure!(
                svg.contains("fill=\"#000000\""),
                tr!("无法设置单色描摹颜色")
            );
            svg.replace(
                "fill=\"#000000\"",
                &format!("fill=\"#{r:02x}{g:02x}{b:02x}\""),
            )
        } else {
            svg
        };
        // Keep the original canvas size even if clustering used a reduced bitmap.
        let dimensions = format!(r#"width="{w}" height="{input_height}""#);
        ensure!(svg.contains(&dimensions), tr!("无法确定 SVG 画布大小"));
        let viewport =
            format!(r#"width="{original_w}" height="{original_h}" viewBox="0 0 {w} {h}""#);
        Ok(svg.replacen(&dimensions, &viewport, 1))
    }
}
