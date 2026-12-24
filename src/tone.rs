//! Alpha-weighted luminance histogram, automatic levels and local tonal controls.
mod balance;
pub mod curve;
mod mixer;
use crate::colors::Hsv;
pub use balance::{estimate_neutral, neutral_at};
pub use curve::{Curve, Curves};
use image::RgbaImage;
pub use mixer::{Mixer, Shift};
use rayon::prelude::*;

#[derive(Clone)]
pub struct Histogram(pub [u64; 256], u64);

impl Histogram {
    /// Number of completely transparent pixels with residual color data.
    pub fn hidden_rgb(&self) -> u64 {
        self.1
    }

    pub fn measure(src: &RgbaImage) -> Self {
        src.as_chunks::<4>()
            .0
            .par_chunks(65536)
            .map(|pixels| {
                let mut bins = [0u64; 256];
                let mut hidden = 0u64;
                for &[r, g, b, a] in pixels {
                    let l = (54 * r as usize + 183 * g as usize + 19 * b as usize + 128) >> 8;
                    bins[l] += a as u64;
                    hidden += u64::from(a == 0 && r | g | b != 0);
                }
                Self(bins, hidden)
            })
            .reduce(
                || Self([0; 256], 0),
                |mut a, b| {
                    a.1 += b.1;
                    for (n, count) in a.0.iter_mut().zip(b.0) {
                        *n += count;
                    }
                    a
                },
            )
    }

    /// Discard 0.5% at each end, avoid stretching nearly uniform artwork.
    pub fn levels(&self) -> Option<(u8, u8)> {
        let threshold = self.0.iter().sum::<u64>() / 200;
        let mut sum = 0;
        let lo = self.0.iter().position(|n| {
            sum += n;
            sum > threshold
        })?;
        sum = 0;
        let hi = self.0.iter().rposition(|n| {
            sum += n;
            sum > threshold
        })?;
        (hi >= lo + 32 && (lo > 0 || hi < 255)).then_some((lo as u8, hi as u8))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tone {
    #[serde(default, skip_serializing_if = "Mixer::blank")]
    pub mixer: Mixer,
    #[serde(default, skip_serializing_if = "Curves::blank")]
    pub curves: Curves,
    pub balance: Option<[u8; 3]>,
    /// Tenths of an exposure stop.
    pub ev: i32,
    pub light: i32,
    pub contrast: i32,
    pub saturation: i32,
    pub warmth: i32,
    pub gamma: i32,
    pub opacity: i32,
    pub invert: bool,
    pub levels: Option<(u8, u8)>,
    /// Keep explicit points across documents. Older recipes used only auto levels.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fixed_levels: bool,
    pub shadows: i32,
    pub highlights: i32,
    pub hue: i32,
    pub tint: i32,
    pub mono: bool,
}

impl Tone {
    pub fn automatic_levels(&self) -> bool {
        self.levels.is_some() && !self.fixed_levels
    }
    pub fn points(&self) -> (u8, u8) {
        self.levels.filter(|(lo, hi)| lo < hi).unwrap_or((0, 255))
    }
    pub fn set_points(&mut self, lo: u8, hi: u8) {
        self.levels = (lo < hi && (lo, hi) != (0, 255)).then_some((lo, hi));
        self.fixed_levels = self.levels.is_some()
    }
    pub fn apply(self, src: &RgbaImage) -> RgbaImage {
        let mut out = src.clone();
        out.as_chunks_mut::<4>()
            .0
            .par_iter_mut()
            .for_each(self.mapper());
        out
    }

    // Prepare lookup tables once, then apply to a full image or selected pixels.
    pub(crate) fn mapper(self) -> impl Fn(&mut [u8; 4]) + Sync + Send {
        let mixer = (!self.mixer.blank()).then(|| self.mixer.mapper());
        let calibration = (self.balance.is_some() || self.ev != 0)
            .then(|| balance::tables(self.balance, self.ev));
        let c = (1. + self.contrast as f32 / 100.).powi(2);
        let s = 1. + self.saturation as f32 / 100.;
        let exposure = self.light as f32 * 2.55;
        let temp = self.warmth as f32 * 0.65;
        let tint = self.tint as f32 * 0.4;
        let bias = [temp + tint * 0.5, -tint, -temp + tint * 0.5];
        let gamma = 2f32.powf(-self.gamma as f32 / 65.);
        let (black, white) = self.points();
        let scale = 255. / (white - black) as f32;
        // A single LUT covers levels, contrast, exposure, midtones and negative.
        let table: [u8; 256] = std::array::from_fn(|v| {
            let leveled = (v as f32 - black as f32) * scale;
            let value = (leveled - 127.5) * c + 127.5 + exposure;
            let value = if self.gamma == 0 {
                value
            } else {
                (value / 255.).max(0.).powf(gamma) * 255.
            };
            let result = value.round() as u8;
            if self.invert { 255 - result } else { result }
        });
        let channels = self.curves.combine(table);
        let alpha = (1. + self.opacity as f32 / 100.).clamp(0., 1.);
        let simple = self.hue == 0
            && self.saturation == 0
            && self.tint == 0
            && self.warmth == 0
            && self.shadows == 0
            && self.highlights == 0;
        move |p: &mut [u8; 4]| {
            let keep = mixer.as_ref().map_or(1., |mix| mix(p));
            if let Some(tables) = &calibration {
                for i in 0..3 {
                    p[i] = tables[i][p[i] as usize];
                }
            }
            if simple {
                for i in 0..3 {
                    p[i] = channels[i][p[i] as usize];
                }
            } else {
                let mut rgb = [p[0], p[1], p[2]];
                if self.hue != 0 {
                    let mut hsv = Hsv::from_rgb(rgb, 0.);
                    hsv.h += self.hue as f32 / 360.;
                    rgb = hsv.rgb();
                }
                let y = luma(rgb);
                let t = y / 255.;
                let delta = self.shadows as f32 * (1. - t).powi(3) * 1.25
                    + self.highlights as f32 * t.powi(3) * 1.25;
                for i in 0..3 {
                    let value = y + (rgb[i] as f32 - y) * s + bias[i] + delta;
                    p[i] = channels[i][value.round() as u8 as usize];
                }
            }
            if self.mono || keep < 1. {
                let gray = luma([p[0], p[1], p[2]]);
                if self.mono || keep == 0. {
                    p[..3].fill(gray.round() as u8)
                } else {
                    for v in &mut p[..3] {
                        *v = (gray + (*v as f32 - gray) * keep).round() as u8
                    }
                }
            }
            p[3] = (p[3] as f32 * alpha).round() as u8;
        }
    }
}

fn luma([r, g, b]: [u8; 3]) -> f32 {
    r as f32 * 0.2126 + g as f32 * 0.7152 + b as f32 * 0.0722
}
