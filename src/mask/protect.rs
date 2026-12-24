//! A final exclusion based on the source pixels. It does not cut paths
//! through the initial flood fill or change the meaning of inversion.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Protection {
    pub colors: [Option<Color>; 4],
    pub tolerance: u8,
}

impl Default for Protection {
    fn default() -> Self {
        Self {
            colors: [None; 4],
            tolerance: 8,
        }
    }
}

impl Protection {
    pub fn valid(&self) -> bool {
        self.tolerance <= 100 && self.colors.iter().any(Option::is_some)
    }
    pub(super) fn exclude(
        &self,
        src: &RgbaImage,
        mask: &mut GrayImage,
        dst: Option<&mut RgbaImage>,
    ) {
        let refs = self
            .colors
            .iter()
            .flatten()
            .copied()
            .map(lab)
            .collect::<Vec<_>>();
        let radius = f32::from(self.tolerance);
        let end = radius * 1.25;
        let remaining = |c: Color| -> u8 {
            if radius == 0. {
                return if self.colors.contains(&Some(c)) {
                    0
                } else {
                    255
                };
            }
            let p = lab(c);
            let d2 = refs
                .iter()
                .fold(f32::INFINITY, |best, &q| best.min(distance::squared(p, q)));
            if d2 <= radius * radius {
                0
            } else if d2 >= end * end {
                255
            } else {
                let f = (d2.sqrt() - radius) / (end - radius);
                (255. * f * f * (3. - 2. * f)).round() as u8
            }
        };
        // Fringe correction can change RGB even where the final mask is
        // zero. Undo that correction in protected areas, including the
        // transition, without allocating another image.
        let apply = |m: &mut [u8], pixels: &[[u8; 4]], mut out: Option<&mut [[u8; 4]]>| {
            let mut last = None;
            for (i, (a, original)) in m.iter_mut().zip(pixels).enumerate() {
                if *a == 0 && out.is_none() {
                    continue;
                }
                let [r, g, b, _] = *original;
                let c = [r, g, b];
                let keep = match last {
                    Some((prev, v)) if prev == c => v,
                    _ => {
                        let v = remaining(c);
                        last = Some((c, v));
                        v
                    }
                };
                if keep == 255 {
                    continue;
                }
                let blend = |a: u8, b: u8| {
                    ((a as u32 * keep as u32 + b as u32 * (255 - keep as u32) + 127) / 255) as u8
                };
                *a = blend(*a, 0);
                if let Some(dst) = out.as_mut() {
                    for (v, &p) in dst[i].iter_mut().zip(original) {
                        *v = blend(*v, p);
                    }
                }
            }
        };
        let chunks = mask
            .par_chunks_mut(8192)
            .zip(src.as_chunks::<4>().0.par_chunks(8192));
        if let Some(out) = dst {
            chunks
                .zip(out.as_chunks_mut::<4>().0.par_chunks_mut(8192))
                .for_each(|((m, p), o)| apply(m, p, Some(o)))
        } else {
            chunks.for_each(|(m, p)| apply(m, p, None))
        }
    }
}
