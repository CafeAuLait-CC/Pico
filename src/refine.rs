//! Sparse, non-destructive corrections for colour keys and foreground masks.
use crate::mask::{Color, lab};
mod lasso;
mod marquee;
mod patch;
mod wand;
pub use patch::Patch;
pub use wand::Island;
#[derive(Clone, Debug, PartialEq)]
pub enum Footprint {
    Brush,
    Lasso,
    Marquee { oval: bool },
    Wand(Arc<Island>),
    Mask(Arc<Patch>),
}
use image::{GrayImage, RgbaImage};
pub use lasso::valid as valid_lasso;
use std::sync::Arc;

#[derive(Clone, Default, Debug, PartialEq)]
pub enum Seed {
    #[default]
    Color,
    Subject(Arc<GrayImage>),
    Blank,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub shape: Footprint,
    /// The color and Lab distance fixed at pointer-down, before effects.
    pub limit: Option<(Color, u8)>,
    pub diameter: u32,
    pub softness: u8,
    pub add: bool,
    pub points: Vec<(u32, u32)>,
}

#[derive(Default, Clone, Debug, PartialEq)]
pub struct Refinement {
    pub seed: Seed,
    pub strokes: Vec<Arc<Stroke>>,
}

impl Refinement {
    pub fn simple(&self) -> bool {
        matches!(self.seed, Seed::Color) && self.strokes.is_empty()
    }
    pub fn empty(&self) -> bool {
        matches!(self.seed, Seed::Blank) && self.strokes.is_empty()
    }
    pub fn extend(&mut self, p: (u32, u32)) -> bool {
        let Some(last) = self.strokes.last_mut() else {
            return false;
        };
        if !matches!(last.shape, Footprint::Brush | Footprint::Lasso)
            || last.points.last() == Some(&p)
        {
            return false;
        }
        Arc::make_mut(last).points.push(p);
        true
    }
    pub(crate) fn paint(&self, mask: &mut GrayImage, src: &RgbaImage) {
        for stroke in &self.strokes {
            stroke.paint_from(mask, (0, 0), 0, src)
        }
    }
}
impl Stroke {
    /// Draw just the geometric footprint, independent of source pixels.
    pub fn paint(&self, mask: &mut GrayImage) {
        self.raster(mask, (0, 0), 0, |_, _| 255)
    }
    pub(crate) fn paint_from(
        &self,
        mask: &mut GrayImage,
        origin: (u32, u32),
        start: usize,
        src: &RgbaImage,
    ) {
        let Some((sample, tol)) = self.limit else {
            self.raster(mask, origin, start, |_, _| 255);
            return;
        };
        let center = lab(sample);
        let distance = tol as f32;
        let inner = distance * 0.75;
        self.raster(mask, origin, start, |x, y| {
            let [r, g, b, a] = src[(x, y)].0;
            if a == 0 {
                return 0;
            }
            if [r, g, b] == sample {
                return 255;
            }
            if tol == 0 {
                return 0;
            }
            let value = lab([r, g, b]);
            let d = (value[0] - center[0]).powi(2)
                + (value[1] - center[1]).powi(2)
                + (value[2] - center[2]).powi(2);
            if d <= inner * inner {
                return 255;
            }
            if d >= distance * distance {
                return 0;
            }
            let f = (distance - d.sqrt()) / (distance - inner);
            (255. * f * f * (3. - 2. * f)).round() as u8
        })
    }
    #[inline]
    fn blend(&self, pixel: &mut u8, coverage: u8, w: u8) {
        let coverage = ((u16::from(coverage) * u16::from(w) + 127) / 255) as u8;
        *pixel = if self.add {
            (*pixel).max(coverage)
        } else {
            (*pixel).min(255 - coverage)
        };
    }
    fn raster(
        &self,
        mask: &mut GrayImage,
        (ox, oy): (u32, u32),
        start: usize,
        weight: impl Fn(u32, u32) -> u8 + Sync,
    ) {
        match &self.shape {
            Footprint::Mask(area) => return area.draw(mask, (ox, oy), self.add),
            Footprint::Wand(area) => return area.draw(mask, (ox, oy), self.add),
            Footprint::Lasso => return lasso::paint(self, mask, (ox, oy), weight),
            Footprint::Marquee { oval } => {
                return marquee::paint(self, mask, (ox, oy), *oval, weight);
            }
            Footprint::Brush => {}
        }
        let points = &self.points[start..];
        if points.is_empty() {
            return;
        }
        let (w, h) = mask.dimensions();
        let radius = self.diameter.clamp(1, 2048) as f32 / 2.;
        let soft = radius * self.softness.min(100) as f32 / 100.;
        let outer = radius + 0.5;
        let transition = (soft + 1.).min(outer);
        if w == 0 || h == 0 {
            return;
        }
        let mut strips = Vec::new();
        let mut segment = |(x, y): (u32, u32), (u, v): (u32, u32)| {
            let (x, y, u, v) = (
                x as f32 - ox as f32,
                y as f32 - oy as f32,
                u as f32 - ox as f32,
                v as f32 - oy as f32,
            );
            let (dx, dy) = (u - x, v - y);
            // Long diagonals only touch a narrow band, not their entire bounds.
            let n =
                ((dx.abs().max(dy.abs()) / (radius * 2.).max(16.)).ceil() as u32).clamp(1, 2048);
            let inv = 1. / (dx * dx + dy * dy).max(1.);
            for k in 0..n {
                let t = k as f32 / n as f32;
                let z = (k + 1) as f32 / n as f32;
                let (x1, x2) = (x + dx * t, x + dx * z);
                let (y1, y2) = (y + dy * t, y + dy * z);
                let top = (y1.min(y2) - outer) as u32;
                let bottom = ((y1.max(y2) + outer).ceil() as u32).min(h);
                let left = (x1.min(x2) - outer) as u32;
                let right = ((x1.max(x2) + outer).ceil() as u32).min(w);
                if top < bottom && left < right {
                    strips.push(Strip {
                        x,
                        y,
                        dx,
                        dy,
                        inv,
                        top: top as usize,
                        bottom: bottom as usize,
                        left: left as usize,
                        right: right as usize,
                    });
                }
            }
        };
        if points.len() == 1 {
            segment(points[0], points[0])
        } else {
            for p in points.windows(2) {
                segment(p[0], p[1]);
            }
        }
        // All segments in one stroke use the same add/remove mode. Accumulate
        // the minimum squared distance per scanline and do sqrt, rounding and
        // blending only once, no matter how many brush samples overlap.
        let Some(top) = strips.iter().map(|s| s.top).min() else {
            return;
        };
        let bottom = strips.iter().map(|s| s.bottom).max().unwrap();
        let pitch = w as usize;
        let pixels = &mut mask.as_mut()[top * pitch..bottom * pitch];
        let render = |scratch: &mut Vec<f32>, (band, rows): (usize, &mut [u8])| {
            let start = top + band * 16;
            let visible: Vec<_> = strips
                .iter()
                .filter(|s| s.top < start + 16 && s.bottom > start)
                .collect();
            let Some(left) = visible.iter().map(|s| s.left).min() else {
                return;
            };
            let right = visible.iter().map(|s| s.right).max().unwrap();
            scratch.resize(right - left, 0.);
            for (row, pixels) in rows.chunks_exact_mut(pitch).enumerate() {
                let j = start + row;
                scratch.fill(outer * outer);
                for s in &visible {
                    if j < s.top || j >= s.bottom {
                        continue;
                    }
                    let b = j as f32 - s.y;
                    let chunk = &mut scratch[s.left - left..s.right - left];
                    for (col, best) in chunk.iter_mut().enumerate() {
                        let a = (s.left + col) as f32 - s.x;
                        let t = ((a * s.dx + b * s.dy) * s.inv).clamp(0., 1.);
                        let d = (a - t * s.dx).powi(2) + (b - t * s.dy).powi(2);
                        *best = best.min(d);
                    }
                }
                for (col, (pixel, &d2)) in pixels[left..right]
                    .iter_mut()
                    .zip(scratch.iter())
                    .enumerate()
                {
                    if d2 < outer * outer {
                        let coverage = (255. * (outer - d2.sqrt()) / transition).round() as u8;
                        let w = weight(ox + (left + col) as u32, oy + j as u32);
                        self.blend(pixel, coverage, w);
                    }
                }
            }
        };
        use rayon::prelude::*;
        if bottom - top < 64 && strips.len() < 10 {
            let mut scratch = Vec::new();
            for band in pixels.chunks_mut(16 * pitch).enumerate() {
                render(&mut scratch, band)
            }
        } else {
            pixels
                .par_chunks_mut(16 * pitch)
                .enumerate()
                .for_each_init(Vec::new, render)
        }
    }
}

struct Strip {
    x: f32,
    y: f32,
    dx: f32,
    dy: f32,
    inv: f32,
    top: usize,
    bottom: usize,
    left: usize,
    right: usize,
}
