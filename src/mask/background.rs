use crate::tone::Tone;
use image::{GrayImage, RgbaImage};
use rayon::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Defocus {
    pub blur: u8,
    pub desaturate: u8,
    pub ev: i8,
}

impl Default for Defocus {
    fn default() -> Self {
        Self {
            blur: 12,
            desaturate: 0,
            ev: 0,
        }
    }
}

impl Defocus {
    pub(super) fn apply(self, src: &RgbaImage, mask: &GrayImage, amount: u8) -> RgbaImage {
        let mut out = crate::blur::weighted(src, self.blur.min(64) as f32, Some(mask));
        let adjust = (self.desaturate != 0 || self.ev != 0).then(|| {
            Tone {
                saturation: -i32::from(self.desaturate.min(100)),
                ev: i32::from(self.ev.clamp(-30, 30)),
                ..Default::default()
            }
            .mapper()
        });
        let amount = u32::from(amount.min(100));
        out.as_chunks_mut::<4>()
            .0
            .par_chunks_mut(4096)
            .zip(src.as_chunks::<4>().0.par_chunks(4096))
            .zip(mask.par_chunks(4096))
            .for_each(|((dst, input), weights)| {
                for ((p, q), &m) in dst.iter_mut().zip(input).zip(weights) {
                    if m == 0 || q[3] == 0 {
                        *p = *q;
                        continue;
                    }
                    // Near a narrow, faint selection the weighted kernel may
                    // have no contributors. Keep the source as a fallback.
                    if p[3] == 0 {
                        *p = *q;
                    }
                    if let Some(adjust) = &adjust {
                        adjust(p)
                    }
                    let a = u32::from(m) * amount;
                    for i in 0..3 {
                        p[i] = ((u32::from(p[i]) * a + u32::from(q[i]) * (25500 - a) + 12750)
                            / 25500) as u8;
                    }
                    p[3] = q[3];
                }
            });
        out
    }
}
