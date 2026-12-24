//! Solid sticker outlines around the alpha silhouette. The squared Euclidean
//! distance transform costs linear time even for very wide strokes.
use crate::{
    edit::check_size,
    mask::{Color, Scope, connected},
};
use anyhow::{Result, ensure};
use image::{GrayImage, RgbaImage};
use rayon::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Outline {
    pub width: u8,
    pub threshold: u8,
    pub expand: bool,
    pub exterior: bool,
    pub color: Color,
}
impl Default for Outline {
    fn default() -> Self {
        Self {
            width: 8,
            threshold: 128,
            expand: true,
            exterior: true,
            color: [255; 3],
        }
    }
}

#[derive(Clone, Copy)]
struct Site {
    x: i32,
    dy2: i32,
    start: i32,
}

// Lower envelope of parabolas (x - i)^2 + vertical[i]^2. Keep each site's
// first winning column as an integer. 32768 columns fit safely in i32.
fn scan(row: &mut [u8], sites: &mut Vec<Site>, radius: u8) {
    sites.clear();
    for (x, &dy) in row.iter().enumerate() {
        if dy > radius {
            continue;
        }
        let x = x as i32;
        let dy2 = i32::from(dy).pow(2);
        let mut start = 0;
        while let Some(s) = sites.last() {
            let n = x * x + dy2 - s.x * s.x - s.dy2;
            let d = 2 * (x - s.x);
            start = (n + d - 1).div_euclid(d);
            if start > s.start {
                break;
            }
            sites.pop();
        }
        sites.push(Site {
            x,
            dy2,
            start: start.max(0),
        });
    }
    if sites.is_empty() {
        row.fill(0);
        return;
    }
    let mut i = 0;
    let r = i32::from(radius);
    for (x, v) in row.iter_mut().enumerate() {
        let x = x as i32;
        while i + 1 < sites.len() && x >= sites[i + 1].start {
            i += 1;
        }
        let s = sites[i];
        let d2 = (x - s.x).pow(2) + s.dy2;
        *v = if d2 <= r * r {
            255
        } else if d2 >= (r + 1) * (r + 1) {
            0
        } else {
            ((r as f32 + 1. - (d2 as f32).sqrt()) * 255.).round() as u8
        };
    }
}

fn distance(mask: &mut GrayImage, radius: u8) {
    let w = mask.width() as usize;
    let pixels = mask.as_mut();
    for i in (w..pixels.len()).step_by(w) {
        let (above, rest) = pixels.split_at_mut(i);
        for (a, &b) in rest[..w].iter_mut().zip(&above[i - w..]) {
            *a = (*a).min(b.saturating_add(1));
        }
    }
    for i in (w..pixels.len()).step_by(w).rev() {
        let (above, rest) = pixels.split_at_mut(i);
        for (a, &b) in above[i - w..].iter_mut().zip(&rest[..w]) {
            *a = (*a).min(b.saturating_add(1));
        }
    }
    pixels
        .par_chunks_exact_mut(w)
        .for_each_init(Vec::new, |sites, row| scan(row, sites, radius));
}

impl Outline {
    pub fn apply(self, src: &RgbaImage) -> Result<RgbaImage> {
        self.render(src, false)
    }
    pub(crate) fn render(self, src: &RgbaImage, allow_empty: bool) -> Result<RgbaImage> {
        let (w, h) = src.dimensions();
        check_size((w, h))?;
        ensure!(
            (1..=192).contains(&self.width),
            tr!("描边宽度须在 1 到 192 像素之间")
        );
        let pad = if self.expand {
            u32::from(self.width)
        } else {
            0
        };
        let size = (w + pad * 2, h + pad * 2);
        check_size(size)?;
        let mut mask = GrayImage::from_pixel(size.0, size.1, image::Luma([255]));
        let pitch = size.0 as usize;
        let p = pad as usize;
        mask.par_chunks_exact_mut(pitch)
            .skip(p)
            .zip(src.par_chunks_exact(4 * w as usize))
            .for_each(|(row, input)| {
                for (d, rgba) in row[p..].iter_mut().zip(input.as_chunks::<4>().0) {
                    if rgba[3] >= self.threshold.max(1) {
                        *d = 0;
                    }
                }
            });
        if !mask.contains(&0) {
            ensure!(allow_empty, tr!("没有达到阈值的主体，请降低不透明度阈值"));
            // A fade or a pause can leave no visible silhouette. Keep even
            // faint pixels, with the same padding as the other frames.
            let mut canvas = RgbaImage::new(size.0, size.1);
            image::imageops::replace(&mut canvas, src, pad.into(), pad.into());
            return Ok(canvas);
        }
        let outside = self.exterior.then(|| {
            let mut exterior = mask.clone();
            connected(&mut exterior, Scope::Border, &[]);
            exterior
        });
        distance(&mut mask, self.width);
        let [r, g, b] = self.color;
        let mut out = RgbaImage::new(size.0, size.1);
        out.as_chunks_mut::<4>()
            .0
            .par_chunks_mut(pitch)
            .enumerate()
            .for_each(|(y, row)| {
                let input = if (p..p + h as usize).contains(&y) {
                    let offset = (y - p) * w as usize;
                    Some(&src.as_chunks::<4>().0[offset..offset + w as usize])
                } else {
                    None
                };
                for (x, q) in row.iter_mut().enumerate() {
                    let i = y * pitch + x;
                    let a = mask.as_raw()[i];
                    let pix = input
                        .and_then(|s| s.get(x.wrapping_sub(p)))
                        .copied()
                        .unwrap_or([0; 4]);
                    // Underpaint antialiased boundary pixels to avoid a seam.
                    // Keep translucency inside the object and in enclosed holes.
                    let threshold = self.threshold.max(1);
                    let paint = || {
                        if pix[3] < threshold {
                            return outside.as_ref().is_none_or(|e| e.as_raw()[i] != 0);
                        }
                        let is_outside = |x: usize, y: usize| {
                            if x >= pitch || y >= size.1 as usize {
                                return false;
                            }
                            if let Some(e) = &outside {
                                return e.as_raw()[y * pitch + x] != 0;
                            }
                            let (u, v) = (x.wrapping_sub(p), y.wrapping_sub(p));
                            u >= w as usize
                                || v >= h as usize
                                || src[(u as u32, v as u32)][3] < threshold
                        };
                        is_outside(x.wrapping_sub(1), y)
                            || is_outside(x + 1, y)
                            || is_outside(x, y.wrapping_sub(1))
                            || is_outside(x, y + 1)
                    };
                    if a == 0 || pix[3] == 255 || !paint() {
                        *q = pix;
                    } else {
                        *q = [r, g, b, a];
                        crate::composite::over(q, pix);
                    }
                }
            });
        Ok(out)
    }
}
