//! Reference matching without a dependency on the original photo or path.
//! Match robust luminance percentiles separately from the two opponent-color
//! means and spreads. Alpha weights every measurement, never the adjustment.
use crate::edit::check_size;
use anyhow::{Result, ensure};
use image::RgbaImage;
use rayon::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    light: [u8; 7],
    // Tenths of a channel value, in R-G and B-G.
    cast: [i16; 2],
    spread: [u16; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grade {
    pub reference: Profile,
    pub light: u8,
    pub color: u8,
}

struct Stats {
    hist: [u64; 256],
    sum: [i64; 2],
    squares: [i64; 2],
}
impl Stats {
    fn empty() -> Self {
        Self {
            hist: [0; 256],
            sum: [0; 2],
            squares: [0; 2],
        }
    }
    fn merge(mut self, other: Self) -> Self {
        for (a, b) in self.hist.iter_mut().zip(other.hist) {
            *a += b;
        }
        for i in 0..2 {
            self.sum[i] += other.sum[i];
            self.squares[i] += other.squares[i];
        }
        self
    }
}
fn luma([r, g, b, _]: [u8; 4]) -> usize {
    (54 * r as usize + 183 * g as usize + 19 * b as usize + 128) >> 8
}
impl Profile {
    pub fn measure(src: &RgbaImage) -> Result<Self> {
        check_size(src.dimensions())?;
        let summary = src
            .as_chunks::<4>()
            .0
            .par_chunks(65536)
            .map(|row| {
                let mut s = Stats::empty();
                for &pixel in row {
                    let [r, g, b, a] = pixel;
                    if a == 0 {
                        continue;
                    }
                    let w = i64::from(a);
                    s.hist[luma(pixel)] += w as u64;
                    for (i, v) in [r, b].into_iter().enumerate() {
                        let d = i64::from(v) - i64::from(g);
                        s.sum[i] += d * w;
                        s.squares[i] += d * d * w;
                    }
                }
                s
            })
            .reduce(Stats::empty, Stats::merge);
        let total: u64 = summary.hist.iter().sum();
        ensure!(total != 0, tr!("图片完全透明，无法匹配色调"));
        let mut cdf = summary.hist;
        for i in 1..256 {
            cdf[i] += cdf[i - 1];
        }
        let light = [2, 10, 25, 50, 75, 90, 98]
            .map(|n| cdf.partition_point(|&v| v * 100 < total * n) as u8);
        let means = summary.sum.map(|v| v as f64 / total as f64);
        let cast = means.map(|m| (m * 10.).round() as i16);
        let spread = std::array::from_fn(|i| {
            let variance = summary.squares[i] as f64 / total as f64 - means[i].powi(2);
            (variance.max(0.).sqrt() * 10.).round() as u16
        });
        Ok(Self {
            light,
            cast,
            spread,
        })
    }

    /// Collapse repeated quantiles (common in logos), constrain slopes on
    /// both sides, and anchor pure white and black. This prevents reversals,
    /// exaggerated banding and clipped highlights on dissimilar pictures.
    fn transfer(self, target: Self, strength: f32) -> [f32; 256] {
        let mut out = std::array::from_fn(|i| i as f32);
        if strength == 0. || self.light == target.light {
            return out;
        }
        let mut prev = 0;
        let mut value = 0.;
        let mut i = 0;
        while i <= self.light.len() {
            let (x, goal) = if i == self.light.len() {
                i += 1;
                (255, 255.)
            } else {
                let k = self.light[i];
                let mut sum = 0;
                let start = i;
                while i < self.light.len() && self.light[i] == k {
                    sum += usize::from(target.light[i]);
                    i += 1;
                }
                if k == 0 || k == 255 {
                    continue;
                }
                let aim = if target.light[6] - target.light[0] < 8 {
                    // A flat reference is useful for tint but has no contrast.
                    k as f32 + target.light[3] as f32 - self.light[3] as f32
                } else {
                    sum as f32 / (i - start) as f32
                };
                (k as usize, aim)
            };
            let span = (x - prev) as f32;
            let left = (255 - x) as f32;
            let low = (value + 0.25 * span).max(255. - 3. * left);
            let high = (value + 3. * span).min(255. - 0.25 * left);
            let next = goal.clamp(low, high);
            for (k, y) in out[prev + 1..=x].iter_mut().enumerate() {
                let adj = value + (next - value) * ((k + 1) as f32 / span);
                *y += (adj - *y) * strength;
            }
            prev = x;
            value = next;
        }
        out
    }
}

impl Grade {
    pub fn new(reference: Profile) -> Self {
        Self {
            reference,
            light: 65,
            color: 65,
        }
    }
    pub fn valid(self) -> bool {
        self.light <= 100
            && self.color <= 100
            && self.reference.light.is_sorted()
            && self.reference.cast.iter().all(|v| v.unsigned_abs() <= 2550)
            && self.reference.spread.iter().all(|&v| v <= 2550)
    }
    pub fn apply(self, src: &RgbaImage) -> Result<RgbaImage> {
        ensure!(self.valid(), tr!("参考调色参数无效"));
        if self.light == 0 && self.color == 0 {
            return Ok(src.clone());
        }
        let source = Profile::measure(src)?;
        self.apply_measured(src, source)
    }
    pub fn apply_measured(self, src: &RgbaImage, source: Profile) -> Result<RgbaImage> {
        ensure!(self.valid(), tr!("参考调色参数无效"));
        ensure!(Self::new(source).valid(), tr!("输入色调参数无效"));
        let target = self.reference;
        if source == target {
            return Ok(src.clone());
        }
        let levels = source.transfer(target, self.light as f32 / 100.);
        let mix = self.color as f32 / 100.;
        let factors: [(f32, f32); 2] = std::array::from_fn(|i| {
            let scale = ((target.spread[i] as f32 + 100.) / (source.spread[i] as f32 + 100.))
                .clamp(0.5, 1.6);
            let offset = (target.cast[i] as f32 - scale * source.cast[i] as f32) * 0.1;
            (1. + mix * (scale - 1.), mix * offset.clamp(-88., 88.))
        });
        let mut dst = src.clone();
        dst.as_chunks_mut::<4>().0.par_iter_mut().for_each(|pixel| {
            let [r, g, b, alpha] = *pixel;
            if alpha == 0 {
                return;
            }
            let level = (54. * r as f32 + 183. * g as f32 + 19. * b as f32) / 256.;
            let index = luma(*pixel);
            let y = (level + levels[index] - index as f32).clamp(0., 255.);
            let chroma = |i: usize, c: u8| {
                let (scale, offset) = factors[i];
                (c as f32 - g as f32) * scale + offset
            };
            let cr = chroma(0, r);
            let cb = chroma(1, b);
            let green = -(54. * cr + 19. * cb) / 256.;
            let offsets = [green + cr, green, green + cb];
            // Keep hue and luma by reducing chroma as a unit at gamut edges.
            let min = offsets[0].min(offsets[1]).min(offsets[2]);
            let max = offsets[0].max(offsets[1]).max(offsets[2]);
            let mut scale = 1.;
            if y + max > 255. {
                scale = (255. - y) / max;
            }
            if y + min < 0. {
                scale = scale.min(-y / min);
            }
            for i in 0..3 {
                pixel[i] = (y + offsets[i] * scale).round() as u8;
            }
        });
        Ok(dst)
    }
}
