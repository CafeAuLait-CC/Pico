//! Source-over in straight alpha, using integer weights and rounding once.
//! A translucent foreground over an opaque background must stay opaque.
use image::RgbaImage;
use rayon::prelude::*;

#[inline]
pub(crate) fn over(dst: &mut [u8; 4], src: [u8; 4]) {
    let a = src[3] as u32;
    if a == 0 {
        return;
    }
    if a == 255 || dst[3] == 0 {
        *dst = src;
        return;
    }
    let w = a * 255;
    let v = dst[3] as u32 * (255 - a);
    let alpha = w + v;
    for i in 0..3 {
        dst[i] = ((w * src[i] as u32 + v * dst[i] as u32 + alpha / 2) / alpha) as u8;
    }
    dst[3] = ((alpha + 127) / 255) as u8;
}

pub(crate) fn overlay(dst: &mut RgbaImage, src: &RgbaImage, x: i64, y: i64) {
    blit(dst, src, x, y, over)
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Blend {
    #[default]
    Normal,
    Multiply,
    Screen,
}
impl Blend {
    /// The blend mode applies to the overlap only. Uncovered parts keep their
    /// original RGB, even where the destination happens to be transparent.
    fn pixel(self, dst: &mut [u8; 4], src: [u8; 4]) {
        let (a, b) = (src[3] as u32, dst[3] as u32);
        if a == 0 {
            return;
        }
        if b == 0 || self == Self::Normal {
            return over(dst, src);
        }
        let (top, bottom, both) = (a * (255 - b), b * (255 - a), a * b);
        let alpha = top + bottom + both;
        // Max numerator plus rounding is 255^4 + 255^3/2, within u32.
        let divisor = alpha * 255;
        for i in 0..3 {
            let (s, d) = (src[i] as u32, dst[i] as u32);
            let mix = if self == Self::Multiply {
                s * d
            } else {
                255 * 255 - (255 - s) * (255 - d)
            };
            let value = (s * top + d * bottom) * 255 + mix * both;
            dst[i] = ((value + divisor / 2) / divisor) as u8;
        }
        dst[3] = ((alpha + 127) / 255) as u8;
    }
    pub(crate) fn place(self, dst: &mut RgbaImage, src: &RgbaImage, x: i64, y: i64) {
        if self == Self::Normal {
            overlay(dst, src, x, y)
        } else {
            blit(dst, src, x, y, |d, s| self.pixel(d, s))
        }
    }
}
fn blit(
    dst: &mut RgbaImage,
    src: &RgbaImage,
    x: i64,
    y: i64,
    put: impl Fn(&mut [u8; 4], [u8; 4]) + Sync,
) {
    fn overlap(dest: u32, src: u32, d: i64) -> (usize, usize, usize) {
        let start = d.clamp(0, dest as i64);
        let skip = d.saturating_neg().clamp(0, src as i64);
        let len = (dest as i64 - start).min(src as i64 - skip);
        (start as usize, skip as usize, len as usize)
    }
    let (dx, sx, w) = overlap(dst.width(), src.width(), x);
    let (dy, sy, h) = overlap(dst.height(), src.height(), y);
    if w == 0 || h == 0 {
        return;
    }
    let sw = src.width() as usize;
    let dw = dst.width() as usize;
    let input = &src.as_chunks::<4>().0[sy * sw..][..h * sw];
    let output = &mut dst.as_chunks_mut::<4>().0[dy * dw..][..h * dw];
    let row = |(dst, src): (&mut [[u8; 4]], &[[u8; 4]])| {
        for (q, &p) in dst[dx..dx + w].iter_mut().zip(&src[sx..sx + w]) {
            put(q, p)
        }
    };
    if w * h >= 131072 {
        output
            .par_chunks_exact_mut(dw)
            .zip(input.par_chunks_exact(sw))
            .for_each(row);
    } else {
        output
            .chunks_exact_mut(dw)
            .zip(input.chunks_exact(sw))
            .for_each(row);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;
    #[test]
    fn blended_channels_follow_coverage_for_all_alpha_pairs() {
        for mode in [Blend::Multiply, Blend::Screen] {
            for a in 0..=255 {
                for b in 0..=255 {
                    let top = [45, 255, 0, a];
                    let base = [180, 255, 0, b];
                    let mut actual = base;
                    mode.pixel(&mut actual, top);
                    let (s, d) = (a as f64 / 255., b as f64 / 255.);
                    let opacity = s + d * (1. - s);
                    assert_eq!(actual[3], (opacity * 255.).round() as u8);
                    if opacity > 0. {
                        let mix = if mode == Blend::Multiply {
                            45. * 180. / 255.
                        } else {
                            255. - 210. * 75. / 255.
                        };
                        let expected =
                            (s * (1. - d) * 45. + d * (1. - s) * 180. + s * d * mix) / opacity;
                        assert!((actual[0] as f64 - expected).abs() <= 0.500001);
                        assert_eq!(&actual[1..3], &[255, 0]);
                    }
                }
            }
        }
    }
    #[test]
    fn all_alpha_pairs_round_to_nearest() {
        for a in 0..=255 {
            for b in 0..=255 {
                let mut dst = [100, 193, 6, a];
                over(&mut dst, [255, 0, 81, b]);
                let s = b as f64 / 255.;
                let d = a as f64 / 255. * (1. - s);
                assert_eq!(dst[3], ((s + d) * 255.).round() as u8);
                if a == 255 {
                    assert_eq!(dst[3], 255);
                }
                if s + d > 0. {
                    let expected = (s * 255. + d * 100.) / (s + d);
                    assert!((dst[0] as f64 - expected).abs() < 0.500001);
                }
            }
        }
    }
    #[test]
    fn signed_clipping_and_parallel_overlay() {
        let src = RgbaImage::from_fn(502, 391, |x, y| Rgba([x as u8, y as u8, 0, 255]));
        for (x, y) in [
            (-14, 3),
            (21, -25),
            (-470, -387),
            (498, 392),
            (i64::MIN, i64::MAX),
        ] {
            let mut out = RgbaImage::new(500, 400);
            overlay(&mut out, &src, x, y);
            for (u, v, p) in out.enumerate_pixels() {
                let a = (u as i64).saturating_sub(x);
                let b = (v as i64).saturating_sub(y);
                let expected = if (0..502).contains(&a) && (0..391).contains(&b) {
                    src[(a as u32, b as u32)]
                } else {
                    Rgba([0; 4])
                };
                assert_eq!(*p, expected);
            }
        }
    }
}
