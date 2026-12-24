//! Compose the photo or solid background, silhouette shadow, then foreground.
//! Corner coverage is shared by the foreground and its shadow.
mod gradient;
use crate::{backdrop::Photo, edit::check_size, mask::Color};
use anyhow::Result;
pub use gradient::Gradient;
use image::{GrayImage, Rgba, RgbaImage};
use rayon::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shadow {
    pub opacity: u8,
    pub blur: u8,
    pub offset: i32,
}
impl Default for Shadow {
    fn default() -> Self {
        Self {
            opacity: 25,
            blur: 18,
            offset: 8,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    /// Left, right, top and bottom, in image pixels.
    pub pad: [u32; 4],
    pub radius: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub vector_clip: bool,
    pub background: Option<Color>,
    pub gradient: Option<Gradient>,
    #[serde(skip)]
    pub photo: Option<Photo>,
    pub shadow: Option<Shadow>,
}

struct Layer<'a> {
    pixels: &'a RgbaImage,
    radius: f32,
}

impl Layer<'_> {
    fn at(&self, x: u32, y: u32) -> Rgba<u8> {
        let mut p = self.pixels[(x, y)];
        let r = self.radius;
        let dy = r - y.min(self.pixels.height() - 1 - y) as f32 - 0.5;
        if dy > 0. {
            let dx = r - x.min(self.pixels.width() - 1 - x) as f32 - 0.5;
            if dx > 0. {
                let coverage = (r + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0., 1.);
                p[3] = (p[3] as f32 * coverage).round() as u8;
            }
        }
        p
    }
    fn paint(&self, out: &mut RgbaImage, (left, top): (u32, u32)) {
        let (w, h) = self.pixels.dimensions();
        if left >= out.width() || top >= out.height() {
            return;
        }
        let stride = out.width() as usize * 4;
        out.par_chunks_exact_mut(stride)
            .skip(top as usize)
            .take(h as usize)
            .enumerate()
            .for_each(|(y, row)| {
                for (x, q) in row.as_chunks_mut::<4>().0[left as usize..]
                    .iter_mut()
                    .take(w as usize)
                    .enumerate()
                {
                    let p = self.at(x as u32, y as u32);
                    crate::composite::over(q, p.0);
                }
            });
    }
    fn shadow(&self, out: &mut RgbaImage, origin: (u32, u32), shadow: Shadow) {
        let opacity = shadow.opacity.min(100) as f32 / 100.;
        if opacity == 0. {
            return;
        }
        let (w, h) = self.pixels.dimensions();
        let sigma = shadow.blur.min(96) as u32;
        // A broad shadow needs little high-frequency detail. Average alpha
        // in blocks, and do the convolution on this reduced grid, including
        // transparent margins on all four sides to avoid edge extension.
        let step = (sigma / 4).max(1);
        let blur = sigma as f32 / step as f32;
        let guard = (blur * 3.5).ceil() as u32 + 2;
        let mw = w.div_ceil(step) + 2 * guard;
        let mh = h.div_ceil(step) + 2 * guard;
        let mut alpha = GrayImage::new(mw, mh);
        alpha
            .par_chunks_exact_mut(mw as usize)
            .skip(guard as usize)
            .take(h.div_ceil(step) as usize)
            .enumerate()
            .for_each(|(j, row)| {
                let y = j as u32 * step;
                for x in (0..w).step_by(step as usize) {
                    let mut sum = 0;
                    for v in y..(y + step).min(h) {
                        for u in x..(x + step).min(w) {
                            sum += self.at(u, v)[3] as u32;
                        }
                    }
                    row[(guard + x / step) as usize] =
                        ((sum + step * step / 2) / (step * step)) as u8;
                }
            });
        let mask = if sigma == 0 {
            alpha
        } else {
            crate::feather::gaussian(&alpha, blur)
        };
        let position = |d: f32| (d + 0.5) / step as f32 + guard as f32 - 0.5;
        let width = out.width();
        out.par_chunks_exact_mut(4 * width as usize)
            .enumerate()
            .for_each(|(y, row)| {
                let v = position(y as f32 - origin.1 as f32 - shadow.offset as f32);
                if !(0.0..(mh - 1) as f32).contains(&v) {
                    return;
                }
                let y = v as u32;
                let t = v.fract();
                for (x, q) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let u = position(x as f32 - origin.0 as f32);
                    if !(0.0..(mw - 1) as f32).contains(&u) {
                        continue;
                    }
                    let sample = |j| {
                        let x = u as u32;
                        let a = mask[(x, j)][0] as f32;
                        a + u.fract() * (mask[(x + 1, j)][0] as f32 - a)
                    };
                    let a = sample(y);
                    let cover = ((a + t * (sample(y + 1) - a)) * opacity).round() as u8;
                    if cover > 0 {
                        crate::composite::over(q, [0, 0, 0, cover]);
                    }
                }
            })
    }
}
impl Frame {
    pub fn canvas(&self, (w, h): (u32, u32)) -> Result<(u32, u32)> {
        check_size((w, h))?;
        let [left, right, top, bottom] = self.pad;
        let size = (
            w.saturating_add(left).saturating_add(right),
            h.saturating_add(top).saturating_add(bottom),
        );
        check_size(size)?;
        Ok(size)
    }
    pub fn apply(&self, src: &RgbaImage) -> Result<RgbaImage> {
        let (w, h) = src.dimensions();
        let size = self.canvas((w, h))?;
        let [left, _, top, _] = self.pad;
        let base = self.background.map_or([0; 4], |[r, g, b]| [r, g, b, 255]);
        let mut out = match (&self.photo, self.gradient) {
            (Some(photo), _) => photo.place(size)?,
            (None, Some(gradient)) => gradient.raster(size)?,
            _ => RgbaImage::from_pixel(size.0, size.1, Rgba(base)),
        };
        let layer = Layer {
            pixels: src,
            radius: (self.radius as f32).min(w.min(h) as f32 / 2.),
        };
        if let Some(shadow) = self.shadow {
            layer.shadow(&mut out, (left, top), shadow);
        }
        layer.paint(&mut out, (left, top));
        Ok(out)
    }
}

pub(crate) fn rounded_tile(dst: &mut RgbaImage, src: &RgbaImage, at: (u32, u32), radius: f32) {
    Layer {
        pixels: src,
        radius,
    }
    .paint(dst, at);
}
