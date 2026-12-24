//! HSL adjustments keyed to the original hue. Blend between neighbouring
//! controls on the hue circle before applying a single transformation.
use crate::{colors::Hsv, mask::Color};

const ANGLES: [u16; 9] = [0, 30, 60, 120, 180, 240, 270, 315, 360];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shift {
    pub hue: i8,
    pub saturation: i8,
    pub light: i8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mixer {
    pub bands: [Shift; 8],
    pub solo: Option<u8>,
}

impl Mixer {
    pub fn nearest(c: Color) -> Option<usize> {
        let h = Hsv::from_rgb(c, 0.);
        if h.v * h.s < 3. / 255. {
            return None;
        }
        let angle = h.h * 360.;
        let i = ANGLES.partition_point(|&v| v as f32 <= angle).clamp(1, 8);
        Some(
            if angle - ANGLES[i - 1] as f32 <= ANGLES[i] as f32 - angle {
                i - 1
            } else {
                i % 8
            },
        )
    }
    pub fn blank(&self) -> bool {
        self == &Self::default()
    }
    pub(crate) fn valid(self) -> bool {
        self.solo.is_none_or(|i| i < 8)
            && self.bands.iter().all(|s| {
                s.hue.unsigned_abs() <= 60
                    && s.saturation.unsigned_abs() <= 100
                    && s.light.unsigned_abs() <= 100
            })
    }
    fn table(self) -> Box<[[f32; 4]; 361]> {
        Box::new(std::array::from_fn(|degree| {
            let i = ANGLES.partition_point(|&d| d <= degree as u16).clamp(1, 8);
            let t = (degree as f32 - ANGLES[i - 1] as f32) / (ANGLES[i] - ANGLES[i - 1]) as f32;
            let t = t * t * (3. - 2. * t);
            let (a, b) = (self.bands[i - 1], self.bands[i % 8]);
            let mix = |a: i8, b: i8| a as f32 * (1. - t) + b as f32 * t;
            [
                mix(a.hue, b.hue) / 360.,
                mix(a.saturation, b.saturation) / 100.,
                mix(a.light, b.light) / 100.,
                match self.solo.map(usize::from) {
                    Some(k) if k == i - 1 => 1. - t,
                    Some(k) if k == i % 8 => t,
                    Some(_) => 0.,
                    None => 1.,
                },
            ]
        }))
    }
    pub(super) fn mapper(self) -> impl Fn(&mut [u8; 4]) -> f32 + Send + Sync {
        let lut = self.table();
        move |p| {
            if p[3] == 0 {
                return 1.;
            }
            let mut hsv = Hsv::from_rgb([p[0], p[1], p[2]], 0.);
            let chroma = hsv.v * hsv.s;
            if chroma == 0. {
                return if self.solo.is_some() { 0. } else { 1. };
            }
            let h = hsv.h * 360.;
            let i = (h as usize).min(359);
            // Suppress noise in near-neutral pixels whose hue is unstable.
            let strength = (chroma * 12.).min(1.);
            let at = |j: usize| lut[i][j] + (lut[i + 1][j] - lut[i][j]) * (h - i as f32);
            let keep = at(3);
            let [rotate, sat, light] = std::array::from_fn(|j| at(j) * strength);
            if rotate == 0. && sat == 0. && light == 0. {
                return keep;
            }
            let l = hsv.v - 0.5 * chroma;
            let s = (chroma / (2. * l.min(1. - l)) * (1. + sat)).clamp(0., 1.);
            let l = if light > 0. {
                l + (1. - l) * light
            } else {
                l * (1. + light)
            };
            hsv.h += rotate;
            hsv.v = l + s * l.min(1. - l);
            hsv.s = if hsv.v == 0. {
                0.
            } else {
                2. * (1. - l / hsv.v)
            };
            p[..3].copy_from_slice(&hsv.rgb());
            keep
        }
    }
}
