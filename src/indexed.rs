//! Palette PNG export. The lossless path keeps exact RGBA entries, even RGB
//! hidden behind zero alpha. The optional reduced palette works on a bounded
//! histogram in premultiplied RGBA, reserving fully transparent pixels.
use anyhow::{Result, ensure};
use image::RgbaImage;
use png::{BitDepth, ColorType, Compression, Encoder};
use rayon::prelude::*;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub enum PngMode {
    #[default]
    Fast,
    Optimize,
    Indexed,
}
type Pixel = [u8; 4];
struct Indexed {
    colors: Vec<Pixel>,
    indices: Vec<u8>,
}
impl Indexed {
    fn exact(img: &RgbaImage, limit: usize) -> Option<Self> {
        let mut lookup = HashMap::with_capacity(limit);
        let mut colors = vec![];
        let mut indices = Vec::with_capacity(img.len() / 4);
        for &p in img.as_chunks::<4>().0 {
            let index = lookup.entry(p).or_insert_with(|| {
                colors.push(p);
                (colors.len() - 1) as u8
            });
            if colors.len() > limit {
                return None;
            }
            indices.push(*index);
        }
        Some(Self { colors, indices })
    }
    fn encode(self, w: u32, h: u32, dpi: Option<u16>) -> Result<Vec<u8>> {
        let mut out = vec![];
        let mut encoder = Encoder::new(&mut out, w, h);
        encoder.set_pixel_dims(density(dpi));
        encoder.set_color(ColorType::Indexed);
        let depth = match self.colors.len() {
            1..=2 => BitDepth::One,
            3..=4 => BitDepth::Two,
            5..=16 => BitDepth::Four,
            _ => BitDepth::Eight,
        };
        encoder.set_depth(depth);
        encoder.set_compression(Compression::Balanced);
        encoder.set_filter(png::Filter::NoFilter);
        let palette: Vec<u8> = self
            .colors
            .iter()
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect();
        encoder.set_palette(palette);
        if let Some(last) = self.colors.iter().rposition(|p| p[3] < 255) {
            let alpha: Vec<u8> = self.colors[..=last].iter().map(|p| p[3]).collect();
            encoder.set_trns(alpha)
        }
        let mut writer = encoder.write_header()?;
        let bits = depth as usize;
        if bits == 8 {
            writer.write_image_data(&self.indices)?
        } else {
            let stride = (w as usize * bits).div_ceil(8);
            let mut packed = vec![0; stride * h as usize];
            for (input, row) in self
                .indices
                .chunks_exact(w as usize)
                .zip(packed.chunks_exact_mut(stride))
            {
                for (x, &idx) in input.iter().enumerate() {
                    let pos = x * bits;
                    row[pos / 8] |= idx << (8 - bits - pos % 8);
                }
            }
            writer.write_image_data(&packed)?
        }
        writer.finish()?;
        Ok(out)
    }
}

fn density(dpi: Option<u16>) -> Option<png::PixelDimensions> {
    dpi.map(|dpi| {
        let ppm = (u32::from(dpi) * 10000 + 127) / 254;
        png::PixelDimensions {
            xppu: ppm,
            yppu: ppm,
            unit: png::Unit::Meter,
        }
    })
}
fn optimized(img: &RgbaImage, dpi: Option<u16>) -> Result<Vec<u8>> {
    let mono = img.pixels().all(|p| p[0] == p[1] && p[1] == p[2]);
    let opaque = img.pixels().all(|p| p[3] == 255);
    let mut out = Vec::new();
    let mut encoder = Encoder::new(&mut out, img.width(), img.height());
    let (kind, channels) = match (mono, opaque) {
        (true, true) => (ColorType::Grayscale, 1),
        (true, false) => (ColorType::GrayscaleAlpha, 2),
        (false, true) => (ColorType::Rgb, 3),
        (false, false) => (ColorType::Rgba, 4),
    };
    encoder.set_pixel_dims(density(dpi));
    encoder.set_color(kind);
    encoder.set_depth(BitDepth::Eight);
    encoder.set_compression(Compression::Balanced);
    let mut writer = encoder.write_header()?;
    if channels == 4 {
        writer.write_image_data(img)?
    } else {
        let mut flat = Vec::with_capacity(img.len() / 4 * channels);
        for p in img.as_chunks::<4>().0 {
            if channels == 2 {
                flat.extend_from_slice(&[p[0], p[3]])
            } else {
                flat.extend_from_slice(&p[..channels])
            }
        }
        writer.write_image_data(&flat)?;
    }
    writer.finish()?;
    Ok(out)
}

const BINS: usize = 1 << 18;
fn slot([r, g, b, a]: Pixel) -> usize {
    if a == 0 {
        return BINS;
    }
    let alpha = if a == 255 { 7 } else { a as usize * 7 / 255 };
    (alpha << 15) | ((r as usize >> 3) << 10) | ((g as usize >> 3) << 5) | (b as usize >> 3)
}

#[derive(Default, Clone)]
struct Sum {
    count: u32,
    channels: [u64; 4],
}
impl Sum {
    fn add(&mut self, p: Pixel) {
        let a = p[3] as u64;
        self.count += 1;
        for (s, &v) in self.channels[..3].iter_mut().zip(&p) {
            *s += v as u64 * a;
        }
        self.channels[3] += a * 255;
    }
    fn mean(&self) -> [f32; 4] {
        self.channels.map(|s| s as f32 / (self.count as f32 * 255.))
    }
}

#[derive(Clone, Copy)]
struct Bin {
    slot: usize,
    weight: f32,
    color: [f32; 4],
}

struct Cluster {
    bins: Vec<Bin>,
    center: [f32; 4],
    axis: usize,
    error: f64,
}
impl Cluster {
    fn new(bins: Vec<Bin>) -> Self {
        let mut sum = [0.; 4];
        let mut total = 0.;
        for bin in &bins {
            total += bin.weight as f64;
            for (x, c) in sum.iter_mut().zip(bin.color) {
                *x += bin.weight as f64 * c as f64
            }
        }
        let center = sum.map(|v| (v / total) as f32);
        let mut variance = [0.; 4];
        for bin in &bins {
            for i in 0..4 {
                variance[i] += (bin.color[i] - center[i]).powi(2) as f64 * bin.weight as f64;
            }
        }
        let metric = [0.8, 1.2, 0.7, 1.6];
        let (axis, error) = (0..4)
            .map(|i| (i, variance[i] * metric[i]))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        Self {
            bins,
            center,
            axis,
            error,
        }
    }
    fn split(mut self) -> (Self, Self) {
        let i = self.axis;
        self.bins
            .sort_unstable_by(|a, b| a.color[i].total_cmp(&b.color[i]));
        let at = self
            .bins
            .partition_point(|v| v.color[i] < self.center[i])
            .clamp(1, self.bins.len() - 1);
        let rest = self.bins.split_off(at);
        (Self::new(self.bins), Self::new(rest))
    }
}
fn nearest(p: [f32; 4], centers: &[[f32; 4]]) -> usize {
    let mut best = 0;
    let mut distance = f32::INFINITY;
    for (i, c) in centers.iter().enumerate() {
        let [r, g, b, a] = std::array::from_fn(|j| p[j] - c[j]);
        let d = 0.8 * r * r + 1.2 * g * g + 0.7 * b * b + 1.6 * a * a;
        if d < distance {
            distance = d;
            best = i;
        }
    }
    best
}

fn quantize(img: &RgbaImage, limit: usize) -> Indexed {
    Histogram::new(img).reduce(img, limit)
}

// A capped export tests several palettes at a given resolution. Build the
// premultiplied histogram at most once, only if exact colors didn't fit.
#[derive(Clone)]
struct Histogram {
    transparent: bool,
    bins: Vec<Bin>,
}
impl Histogram {
    fn new(img: &RgbaImage) -> Self {
        let mut histogram = vec![Sum::default(); BINS + 1];
        let pixels = img.as_chunks::<4>().0;
        for &p in pixels {
            histogram[slot(p)].add(p)
        }
        let transparent = histogram[BINS].count != 0;
        let bins: Vec<_> = histogram
            .into_iter()
            .take(BINS)
            .enumerate()
            .filter(|(_, s)| s.count > 0)
            .map(|(slot, s)| Bin {
                slot,
                weight: s.count as f32,
                color: s.mean(),
            })
            .collect();

        Self { transparent, bins }
    }
    fn reduce(self, img: &RgbaImage, limit: usize) -> Indexed {
        let pixels = img.as_chunks::<4>().0;
        let transparent = self.transparent;
        let bins = self.bins;
        let mut clusters = Vec::new();
        if !bins.is_empty() {
            clusters.push(Cluster::new(bins));
        }
        while clusters.len() < limit - usize::from(transparent) {
            let Some((index, _)) = clusters
                .iter()
                .enumerate()
                .filter(|(_, c)| c.bins.len() > 1)
                .max_by(|(_, a), (_, b)| a.error.total_cmp(&b.error))
            else {
                break;
            };
            let (a, b) = clusters.swap_remove(index).split();
            clusters.push(a);
            clusters.push(b);
        }
        let centers: Vec<_> = clusters.iter().map(|c| c.center).collect();
        let mut colors: Vec<_> = centers
            .iter()
            .map(|&[r, g, b, a]| {
                let straight = |v: f32| (v * 255. / a.max(1.)).round() as u8;
                [straight(r), straight(g), straight(b), a.round() as u8]
            })
            .collect();
        let mut lookup = vec![0; BINS + 1];
        if transparent {
            lookup[BINS] = colors.len() as u8;
            colors.push([0; 4]);
        }
        let bins: Vec<_> = clusters.into_iter().flat_map(|c| c.bins).collect();
        let entries: Vec<_> = bins
            .par_iter()
            .map(|b| (b.slot, nearest(b.color, &centers) as u8))
            .collect();
        for (slot, i) in entries {
            lookup[slot] = i;
        }
        let indices = pixels.par_iter().map(|&p| lookup[slot(p)]).collect();
        Indexed { colors, indices }
    }
}

pub(crate) struct Candidates<'a> {
    img: &'a RgbaImage,
    exact: Option<Indexed>,
    hist: Option<Histogram>,
}
impl<'a> Candidates<'a> {
    pub fn new(img: &'a RgbaImage, top: usize) -> Self {
        Self {
            img,
            exact: Indexed::exact(img, top),
            hist: None,
        }
    }
    pub fn ceiling(&self, top: usize) -> u16 {
        self.exact.as_ref().map_or(top, |p| p.colors.len()) as u16
    }
    pub fn encode(&mut self, limit: u16, dpi: Option<u16>) -> Result<(Vec<u8>, u16)> {
        let palette = self
            .exact
            .take()
            .filter(|p| p.colors.len() <= limit as usize)
            .unwrap_or_else(|| {
                self.hist
                    .get_or_insert_with(|| Histogram::new(self.img))
                    .clone()
                    .reduce(self.img, limit as usize)
            });
        let count = palette.colors.len() as u16;
        Ok((
            palette.encode(self.img.width(), self.img.height(), dpi)?,
            count,
        ))
    }
}

/// Reserve palette slot zero for transparency even if this frame is fully
/// opaque. Color reduction must never map a visible black to that slot.
pub(crate) fn transparent_gif(mut img: RgbaImage, first: bool) -> Result<gif::Frame<'static>> {
    use crate::edit::Rect;
    let mut clear = false;
    let mut visible = false;
    for p in img.as_chunks_mut::<4>().0 {
        if p[3] < 128 {
            *p = [0; 4];
            clear = true;
        } else {
            visible = true;
            p[3] = 255;
        }
    }
    if !visible && !first {
        return Ok(gif::Frame::from_palette_pixels(
            1,
            1,
            vec![0],
            vec![0; 6],
            Some(0),
        ));
    }
    let full = Rect::full(img.dimensions());
    let mut area = full;
    if clear && !first {
        let crop = crate::trim::Trim::scan(&img, false)?
            .selection()
            .unwrap_or(Rect {
                x: 0,
                y: 0,
                w: 1,
                h: 1,
            });
        if u64::from(crop.w) * u64::from(crop.h) * 2 < u64::from(full.w) * u64::from(full.h) {
            area = crop;
            img = area.crop(&img)?;
            clear = img.as_chunks::<4>().0.iter().any(|p| p[3] == 0);
        }
    }
    let limit = if clear { 256 } else { 255 };
    let Indexed {
        mut colors,
        mut indices,
    } = Indexed::exact(&img, limit).unwrap_or_else(|| quantize(&img, limit));
    if let Some(slot) = colors.iter().position(|c| c[3] == 0) {
        if slot != 0 {
            colors.swap(0, slot);
            let slot = slot as u8;
            for p in &mut indices {
                if *p == slot {
                    *p = 0
                } else if *p == 0 {
                    *p = slot
                }
            }
        }
    } else {
        colors.insert(0, [0; 4]);
        for p in &mut indices {
            *p += 1;
        }
    }
    let mut palette = colors
        .into_iter()
        .flat_map(|[r, g, b, _]| [r, g, b])
        .collect::<Vec<_>>();
    if palette.len() < 6 {
        palette.resize(6, 0)
    }
    let mut frame =
        gif::Frame::from_palette_pixels(area.w as u16, area.h as u16, indices, palette, Some(0));
    frame.left = area.x as u16;
    frame.top = area.y as u16;
    Ok(frame)
}

pub fn encode(img: &RgbaImage, mode: PngMode, limit: usize) -> Result<Vec<u8>> {
    with_density(img, mode, limit, None)
}
pub(crate) fn with_density(
    img: &RgbaImage,
    mode: PngMode,
    limit: usize,
    dpi: Option<u16>,
) -> Result<Vec<u8>> {
    let (w, h) = img.dimensions();
    crate::edit::check_size((w, h))?;
    match mode {
        PngMode::Fast if dpi.is_some() => {
            let mut out = vec![];
            let mut encoder = Encoder::new(&mut out, w, h);
            encoder.set_pixel_dims(density(dpi));
            encoder.set_compression(Compression::Fast);
            encoder.set_color(ColorType::Rgba);
            let mut writer = encoder.write_header()?;
            writer.write_image_data(img)?;
            writer.finish()?;
            Ok(out)
        }
        PngMode::Fast => {
            let mut writer = std::io::Cursor::new(vec![]);
            img.write_to(&mut writer, image::ImageFormat::Png)?;
            Ok(writer.into_inner())
        }
        PngMode::Optimize => {
            let flat = optimized(img, dpi)?;
            if let Some(exact) = Indexed::exact(img, 256) {
                let data = exact.encode(w, h, dpi)?;
                if data.len() < flat.len() {
                    return Ok(data);
                }
            }
            Ok(flat)
        }
        PngMode::Indexed => {
            ensure!(
                (2..=256).contains(&limit),
                tr!("调色板颜色数量须在 2 至 256 之间")
            );
            Indexed::exact(img, limit)
                .unwrap_or_else(|| quantize(img, limit))
                .encode(w, h, dpi)
        }
    }
}
