//! Linear-light channel correction with a shoulder above the sampled neutral.
//! The sampled patch becomes neutral and highlights still reach white.
use crate::mask::Color;
use image::RgbaImage;
use rayon::prelude::*;

#[derive(Default, Clone, Copy)]
struct Sum {
    channels: [u64; 3],
    weight: u64,
}
impl Sum {
    fn add(&mut self, color: Color, weight: u64) {
        self.weight += weight;
        for (sum, c) in self.channels.iter_mut().zip(color) {
            *sum += weight * u64::from(c);
        }
    }
    fn merge(&mut self, other: Sum) {
        self.weight += other.weight;
        for (a, b) in self.channels.iter_mut().zip(other.channels) {
            *a += b;
        }
    }
    fn mean(&self) -> Option<Color> {
        (self.weight > 0).then(|| {
            self.channels
                .map(|v| ((v + self.weight / 2) / self.weight) as u8)
        })
    }
}

pub fn neutral_at(src: &RgbaImage, (x, y): (u32, u32)) -> Option<Color> {
    let center = src.get_pixel_checked(x, y)?.0;
    if center[3] < 8 {
        return None;
    }
    let mut sum = Sum::default();
    for v in y.saturating_sub(2)..=y.saturating_add(2).min(src.height() - 1) {
        for u in x.saturating_sub(2)..=x.saturating_add(2).min(src.width() - 1) {
            let [r, g, b, a] = src[(u, v)].0;
            let diff = r
                .abs_diff(center[0])
                .max(g.abs_diff(center[1]))
                .max(b.abs_diff(center[2]));
            sum.add(
                [r, g, b],
                u64::from(a) * u64::from(32u8.saturating_sub(diff)),
            );
        }
    }
    sum.mean().filter(|c| {
        let lo = *c.iter().min().unwrap();
        let hi = *c.iter().max().unwrap();
        lo >= 12 && hi < 255 && lo as u16 * 3 >= hi as u16
    })
}

/// Select the brightest fifth of moderately neutral, unclipped pixels.
/// Reject tiny candidate areas instead of changing a whole frame from a speck.
pub fn estimate_neutral(src: &RgbaImage) -> Option<Color> {
    let (bins, total) = src
        .as_chunks::<4>()
        .0
        .par_chunks(65536)
        .map(|pixels| {
            let mut bins = [Sum::default(); 64];
            let mut total = 0u64;
            for &[r, g, b, a] in pixels {
                if a == 0 {
                    continue;
                }
                total += u64::from(a);
                let hi = r.max(g).max(b);
                let lo = r.min(g).min(b);
                if (60..253).contains(&hi) && lo as u16 * 3 >= hi as u16 * 2 {
                    bins[(super::luma([r, g, b]) as usize / 4).min(63)]
                        .add([r, g, b], u64::from(a));
                }
            }
            (bins, total)
        })
        .reduce(
            || ([Sum::default(); 64], 0),
            |(mut bins, n), (more, m)| {
                for (bin, other) in bins.iter_mut().zip(more) {
                    bin.merge(other)
                }
                (bins, n + m)
            },
        );
    let count = bins.iter().map(|b| b.weight).sum::<u64>();
    if count * 100 < total {
        return None;
    }
    let mut sum = Sum::default();
    for bin in bins.into_iter().rev() {
        sum.merge(bin);
        if sum.weight * 5 >= count {
            break;
        }
    }
    sum.mean()
}

fn linear(v: u8) -> f32 {
    let s = v as f32 / 255.;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}
fn srgb(l: f32) -> u8 {
    let s = if l <= 0.0031308 {
        12.92 * l
    } else {
        1.055 * l.powf(1. / 2.4) - 0.055
    };
    (255. * s).round() as u8
}
pub(super) fn tables(balance: Option<Color>, ev: i32) -> [[u8; 256]; 3] {
    let values = balance.unwrap_or([128; 3]).map(|v| linear(v.clamp(1, 254)));
    let gray = values[0] * 0.2126 + values[1] * 0.7152 + values[2] * 0.0722;
    let exposure = 2f32.powf(ev as f32 * 0.1);
    values.map(|pivot| {
        std::array::from_fn(|n| {
            let light = linear(n as u8);
            let adjusted = if light <= pivot {
                light * (gray / pivot)
            } else {
                gray + (light - pivot) * ((1. - gray) / (1. - pivot))
            };
            srgb(adjusted * exposure)
        })
    })
}
