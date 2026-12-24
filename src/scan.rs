//! Estimate the paper white point on a sparse grid. A high percentile in
//! each block ignores most text, and interpolation avoids seams on folds.
mod direction;
mod skew;
pub use direction::{Aspect, Direction, Mirror, Turn};
use image::RgbaImage;
use rayon::prelude::*;
pub use skew::skew;

#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Paper {
    #[default]
    Original,
    Color,
    Gray,
    Mono,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scan {
    pub mode: Paper,
    pub ink: u8,
}
impl Default for Scan {
    fn default() -> Self {
        Self {
            mode: Paper::Original,
            ink: 50,
        }
    }
}

/// Per-source corrections shared by batch conversion and PDF assembly.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Correction {
    pub direction: Direction,
    pub level_text: bool,
    pub scan: Scan,
}
impl Correction {
    pub fn apply(self, mut src: crate::files::Source) -> anyhow::Result<crate::files::Source> {
        use crate::edit::Edit;
        use anyhow::Context;
        src = self.direction.apply(src)?;
        if self.level_text {
            let angle = skew(&src.pixels).context(tr!("未找到清晰的文字行，无法自动拉直"))?;
            if angle != 0 {
                src = src.edited(Edit::Warp(
                    crate::geometry::Warp::Straighten(angle, crate::geometry::BoundsMode::Expand),
                    Default::default(),
                ))?;
            }
        }
        if self.scan.mode != Paper::Original {
            self.scan.enhance(std::sync::Arc::make_mut(&mut src.pixels));
            src.svg = None;
        }
        Ok(src)
    }
}

fn luma(p: &[u8; 4]) -> u8 {
    ((54 * p[0] as u32 + 183 * p[1] as u32 + 19 * p[2] as u32 + 128) >> 8) as u8
}

fn white(tile: &[u32; 256], count: u32) -> f32 {
    let mut skip = count / 8;
    for n in (0..256).rev() {
        if tile[n] > skip {
            // Do not lift large dark objects to white.
            return (n as f32).max(112.);
        }
        skip -= tile[n];
    }
    255.
}

fn axis(len: usize, cells: usize) -> Vec<(usize, usize, f32)> {
    (0..len)
        .map(|x| {
            let f = ((x as f32 + 0.5) * cells as f32 / len as f32 - 0.5).max(0.);
            let i = f as usize;
            (i, (i + 1).min(cells - 1), f - i as f32)
        })
        .collect()
}

impl Scan {
    pub fn enhance(self, src: &mut RgbaImage) {
        let (w, h) = (src.width() as usize, src.height() as usize);
        if w == 0 || h == 0 || self.mode == Paper::Original {
            return;
        }
        let step = (w.min(h) / 18).clamp(16, 256);
        let (cols, rows) = (w.div_ceil(step), h.div_ceil(step));
        let pixels = src.as_chunks_mut::<4>().0;
        let paper: Vec<f32> = (0..cols * rows)
            .into_par_iter()
            .map(|i| {
                let (x, y) = (i % cols, i / cols);
                let mut bins = [0u32; 256];
                let mut count = 0;
                for j in y * h / rows..(y + 1) * h / rows {
                    for p in &pixels[j * w + x * w / cols..j * w + (x + 1) * w / cols] {
                        bins[luma(p) as usize] += u32::from(p[3]);
                        count += u32::from(p[3]);
                    }
                }
                white(&bins, count)
            })
            .collect();
        let (xs, ys) = (axis(w, cols), axis(h, rows));
        let strength = self.ink.min(100) as f32 * 0.01;
        let ink = 1. + strength * 1.6;
        let threshold = 0.52 + 0.45 * strength;
        pixels
            .par_chunks_exact_mut(w)
            .zip(ys)
            .for_each(|(row, (y0, y1, fy))| {
                let point = |x: usize| paper[y0 * cols + x] * (1. - fy) + paper[y1 * cols + x] * fy;
                for (p, &(a, b, fx)) in row.iter_mut().zip(&xs) {
                    if p[3] == 0 {
                        continue;
                    }
                    let text_white = point(a) * (1. - fx) + point(b) * fx;
                    let offset = 0.976 * text_white;
                    let scale = 255. * ink / offset;
                    let stretch = |v: u8| (255.5 + (v as f32 - offset) * scale) as u8;
                    match self.mode {
                        Paper::Original => (),
                        Paper::Color => p[..3].iter_mut().for_each(|c| *c = stretch(*c)),
                        mode => {
                            let v = luma(p);
                            let c = if mode == Paper::Gray {
                                stretch(v)
                            } else if v as f32 >= threshold * text_white {
                                255
                            } else {
                                0
                            };
                            p[..3].fill(c);
                        }
                    }
                }
            });
    }
}

/// Recover translucent pigment from a light page. The darkest channel gives
/// the minimum coverage needed to represent this RGB over white. Removing
/// the paper contribution before changing that coverage avoids pale fringes.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LineArt {
    /// Known flat backing color. None uses the existing paper correction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matte: Option<[u8; 3]>,
    pub shadow: bool,
    pub tint: Option<[u8; 3]>,
    /// Differences from paper at or below this value become transparent.
    pub cutoff: u8,
    /// Differences at and above this value keep the source alpha.
    pub solid: u8,
}

impl Default for LineArt {
    fn default() -> Self {
        Self {
            shadow: true,
            matte: None,
            tint: None,
            cutoff: 15,
            solid: 185,
        }
    }
}

impl LineArt {
    pub fn color_to_alpha(matte: [u8; 3]) -> Self {
        Self {
            matte: Some(matte),
            shadow: false,
            cutoff: 0,
            solid: 255,
            tint: None,
        }
    }
    // For each channel find the smallest coverage that can represent the
    // observed pixel over this matte with an in-gamut foreground. Round up,
    // so even an extremely faint mark can be recomposited onto the original.
    fn separate(self, src: &RgbaImage, bg: [u8; 3]) -> RgbaImage {
        let minimum: [[u8; 256]; 3] = bg.map(|b| {
            std::array::from_fn(|value| {
                let c = value as u8;
                if c == b {
                    return 0;
                }
                let room = if c < b { b } else { 255 - b };
                (u16::from(c.abs_diff(b)) * 255).div_ceil(u16::from(room)) as u8
            })
        });
        let lo = u32::from(self.cutoff.min(254));
        let span = u32::from(self.solid).max(lo + 1) - lo;
        let mut dst = src.clone();
        dst.as_chunks_mut::<4>()
            .0
            .par_chunks_mut(4096)
            .for_each(|chunk| {
                for p in chunk {
                    let a = minimum[0][p[0] as usize]
                        .max(minimum[1][p[1] as usize])
                        .max(minimum[2][p[2] as usize]);
                    let opacity = (u32::from(p[3]) * u32::from(a).saturating_sub(lo).min(span)
                        + span / 2)
                        / span;
                    if opacity == 0 {
                        *p = [0; 4];
                        continue;
                    }
                    let amount = u32::from(a);
                    for k in 0..3 {
                        let pigment = 255 * u32::from(p[k]) - (255 - amount) * u32::from(bg[k]);
                        p[k] = ((pigment + amount / 2) / amount) as u8;
                    }
                    p[3] = opacity as u8;
                }
            });
        dst
    }
    pub fn apply(self, src: &RgbaImage) -> RgbaImage {
        if let Some(bg) = self.matte {
            return self.separate(src, bg);
        }
        let mut dst = src.clone();
        if self.shadow {
            Scan {
                mode: Paper::Color,
                ink: 0,
            }
            .enhance(&mut dst);
        }
        let lo = self.cutoff.min(254) as u32;
        let span = (self.solid as u32).max(lo + 1) - lo;
        dst.as_chunks_mut::<4>()
            .0
            .par_chunks_mut(4096)
            .for_each(|tile| {
                for p in tile {
                    let [r, g, b, a] = *p;
                    let paper = r.min(g).min(b) as u32;
                    let dark = 255 - paper;
                    let alpha =
                        ((a as u32 * dark.saturating_sub(lo).min(span) + span / 2) / span) as u8;
                    if alpha == 0 {
                        *p = [0; 4];
                        continue;
                    }
                    let [r, g, b] = self.tint.unwrap_or_else(|| {
                        [r, g, b].map(|v| (((v as u32 - paper) * 255 + dark / 2) / dark) as u8)
                    });
                    *p = [r, g, b, alpha];
                }
            });
        dst
    }
}
