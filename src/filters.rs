//! Small, deterministic photo adjustments. All filters leave alpha intact.
use crate::mask::Color;
use image::RgbaImage;
use rayon::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Duotone {
    pub dark: Color,
    pub light: Color,
    pub mix: u8,
}
impl Default for Duotone {
    fn default() -> Self {
        Self {
            dark: [32, 39, 67],
            light: [255, 219, 170],
            mix: 100,
        }
    }
}
impl Duotone {
    pub fn apply(self, src: &RgbaImage) -> RgbaImage {
        let palette: [Color; 256] = std::array::from_fn(|n| {
            std::array::from_fn(|i| {
                ((self.dark[i] as usize * (255 - n) + self.light[i] as usize * n + 127) / 255) as u8
            })
        });
        let mix = self.mix.min(100) as u16;
        let mut out = src.clone();
        out.as_chunks_mut::<4>().0.par_iter_mut().for_each(|p| {
            let [r, g, b, _] = *p;
            let y = (54 * r as usize + 183 * g as usize + 19 * b as usize + 128) >> 8;
            for (c, tint) in p.iter_mut().zip(palette[y]) {
                *c = ((u16::from(*c) * (100 - mix) + u16::from(tint) * mix + 50) / 100) as u8;
            }
        });
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Vignette {
    /// Relative center, normalized to [0,1] on each axis.
    pub center: (f32, f32),
    /// Percentage of the shorter radius left untouched.
    pub clear: u8,
    pub strength: u8,
    pub brighten: bool,
}
impl Default for Vignette {
    fn default() -> Self {
        Self {
            center: (0.5, 0.5),
            clear: 36,
            strength: 50,
            brighten: false,
        }
    }
}

impl Vignette {
    pub fn apply(self, src: &RgbaImage) -> RgbaImage {
        let mut out = src.clone();
        let (w, h) = src.dimensions();
        if w == 0 || h == 0 {
            return out;
        }
        let dist = |n: u32, size: u32, center: f32| {
            if size == 1 {
                return 0.;
            }
            let d = n as f32 / (size - 1) as f32 - center.clamp(0., 1.);
            d * d * 4.
        };
        let dx: Vec<_> = (0..w).map(|x| dist(x, w, self.center.0)).collect();
        let strength = self.strength.min(100) as f32 / 100.;
        let start = self.clear.min(100) as f32 / 100.;
        let falloff = 1. / (std::f32::consts::SQRT_2 - start);
        let tint = if self.brighten { 255. } else { 0. };
        out.as_chunks_mut::<4>()
            .0
            .par_chunks_mut(w as usize)
            .enumerate()
            .for_each(|(y, row)| {
                let dy = dist(y as u32, h, self.center.1);
                for (p, d) in row.iter_mut().zip(&dx) {
                    let t = (((d + dy).sqrt() - start) * falloff).clamp(0., 1.);
                    let blend = t * t * (3. - 2. * t) * strength;
                    for c in &mut p[..3] {
                        *c = (*c as f32 + (tint - *c as f32) * blend).round() as u8;
                    }
                }
            });
        out
    }
}

/// Alpha-weighted bilateral smoothing. Use the maximum channel difference
/// to protect chromatic edges even when their luminances coincide.
pub fn denoise(src: &RgbaImage, amount: u8) -> RgbaImage {
    let mut out = src.clone();
    let (w, h) = (src.width() as usize, src.height() as usize);
    if amount == 0 || w == 0 || h == 0 {
        return out;
    }
    let sigma = 3. + amount.min(100) as f32 * 0.50;
    let range: [u32; 256] =
        std::array::from_fn(|n| (256. * (-0.5 * (n as f32 / sigma).powi(2)).exp()).round() as u32);
    let pixels = src.as_chunks::<4>().0;
    // 5x5 separable spatial kernel [1,4,6,4,1]. Max channel accumulation
    // is 256 * 256 * 255 * 255 so it fits in a u32.
    let kernel = [1u32, 4, 6, 4, 1];
    out.as_chunks_mut::<4>()
        .0
        .par_chunks_mut(w)
        .enumerate()
        .for_each(|(y, row)| {
            let top = y.saturating_sub(2);
            let bottom = (y + 3).min(h);
            for (x, p) in row.iter_mut().enumerate() {
                let [r, g, b, a] = *p;
                if a == 0 {
                    continue;
                }
                let left = x.saturating_sub(2);
                let right = (x + 3).min(w);
                let mut total = 0u32;
                let mut rgb = [0u32; 3];
                for k in top..bottom {
                    let stripe = &pixels[k * w + left..k * w + right];
                    let ky = kernel[k + 2 - y];
                    for (&[u, v, z, alpha], &kx) in stripe.iter().zip(&kernel[left + 2 - x..]) {
                        let diff = r.abs_diff(u).max(g.abs_diff(v)).max(b.abs_diff(z));
                        let weight = range[diff as usize] * ky * kx * alpha as u32;
                        total += weight;
                        rgb[0] += weight * u as u32;
                        rgb[1] += weight * v as u32;
                        rgb[2] += weight * z as u32;
                    }
                }
                for (c, sum) in p.iter_mut().zip(rgb) {
                    *c = ((sum + total / 2) / total) as u8
                }
            }
        });
    out
}
