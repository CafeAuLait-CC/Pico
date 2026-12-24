//! Separable blur with fixed-point premultiplied storage. Small radii use a
//! Gaussian kernel. Larger radii use three moving averages with approximately
//! the same variance, keeping the cost per pixel independent of blur strength.
use image::RgbaImage;
use rayon::prelude::*;
type Sample = [u16; 4];

enum Filter {
    Gaussian(Vec<f32>),
    Boxes([usize; 3]),
}

impl Filter {
    fn new(sigma: f32) -> Self {
        if sigma <= 3. {
            let n = (3. * sigma).ceil() as i32;
            let mut kernel: Vec<_> = (-n..=n)
                .map(|i| (-0.5 * (i as f32 / sigma).powi(2)).exp())
                .collect();
            let sum = kernel.iter().sum::<f32>();
            kernel.iter_mut().for_each(|w| *w /= sum);
            Self::Gaussian(kernel)
        } else {
            let n = sigma.round().min(128.) as usize;
            Self::Boxes([n - 1, n, n])
        }
    }
    fn support(&self) -> usize {
        match self {
            Self::Gaussian(k) => k.len() / 2,
            Self::Boxes(r) => r.iter().sum(),
        }
    }
    fn line(&self, src: &mut [Sample], temp: &mut [Sample]) {
        match self {
            Self::Gaussian(k) => {
                for (i, q) in temp.iter_mut().enumerate() {
                    let mut sum = [0f32; 4];
                    for (j, &weight) in k.iter().enumerate() {
                        let p = src[(i + j).saturating_sub(k.len() / 2).min(src.len() - 1)];
                        for c in 0..4 {
                            sum[c] += p[c] as f32 * weight;
                        }
                    }
                    *q = sum.map(|v| (v + 0.5) as u16)
                }
            }
            Self::Boxes([a, b, c]) => {
                average(src, temp, *a);
                average(temp, src, *b);
                average(src, temp, *c);
            }
        }
    }
}

fn average(src: &[Sample], dst: &mut [Sample], radius: usize) {
    let inv = 1. / (radius * 2 + 1) as f32;
    let last = src.len() - 1;
    let mut acc = src[0].map(|v| (radius + 1) as u32 * v as u32);
    for i in 1..=radius {
        for (sum, value) in acc.iter_mut().zip(src[i.min(last)]) {
            *sum += value as u32;
        }
    }
    for (i, p) in dst.iter_mut().enumerate() {
        *p = acc.map(|v| (v as f32 * inv + 0.5) as u16);
        let a = src[i.saturating_sub(radius)];
        let b = src[(i + radius + 1).min(last)];
        for c in 0..4 {
            acc[c] = acc[c] + b[c] as u32 - a[c] as u32;
        }
    }
}

fn premultiply([r, g, b, a]: [u8; 4]) -> Sample {
    [r, g, b, 255].map(|v| v as u16 * a as u16)
}
fn straight([r, g, b, a]: Sample) -> [u8; 4] {
    if a < 128 {
        return [0; 4];
    }
    let inv = 255. / a as f32;
    [
        (r as f32 * inv + 0.5) as u8,
        (g as f32 * inv + 0.5) as u8,
        (b as f32 * inv + 0.5) as u8,
        ((a + 127) / 255) as u8,
    ]
}

pub(crate) fn blur(src: &RgbaImage, sigma: f32) -> RgbaImage {
    weighted(src, sigma, None)
}
/// Ignore unselected pixels in the filter itself, as opposed to blurring
/// foreground colors into the background then masking the result.
pub(crate) fn weighted(src: &RgbaImage, sigma: f32, mask: Option<&image::GrayImage>) -> RgbaImage {
    debug_assert!(mask.is_none_or(|m| m.dimensions() == src.dimensions()));
    let (width, height) = src.dimensions();
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || sigma <= 0. {
        return src.clone();
    }
    let filter = Filter::new(sigma);
    let input = src.as_chunks::<4>().0;
    let mut horizontal = vec![[0u16; 4]; w * h];
    horizontal
        .par_chunks_exact_mut(w)
        .zip(input.par_chunks_exact(w))
        .enumerate()
        .for_each_init(
            || vec![[0; 4]; w],
            |line, (y, (dst, src))| {
                if let Some(mask) = mask {
                    let row = &mask.as_raw()[y * w..][..w];
                    for ((v, &p), &coverage) in line.iter_mut().zip(src).zip(row) {
                        // Give mixed edge pixels less influence on the color
                        // estimate while leaving the final feather unchanged.
                        let mut p = p;
                        let m = u32::from(coverage);
                        p[3] = ((u32::from(p[3]) * m * m + 32512) / 65025) as u8;
                        *v = premultiply(p)
                    }
                } else {
                    for (v, &p) in line.iter_mut().zip(src) {
                        *v = premultiply(p)
                    }
                }
                filter.line(line, dst)
            },
        );

    // Work on non-overlapping output bands. Neighbouring bands read a halo
    // from the horizontal buffer, so they join exactly even at large radii.
    let mut out = RgbaImage::new(width, height);
    let pad = filter.support();
    let band = (pad * 2).max(128);
    out.as_chunks_mut::<4>()
        .0
        .par_chunks_mut(w * band)
        .enumerate()
        .for_each(|(i, dst)| {
            let y = i * band;
            let top = y.saturating_sub(pad);
            let n = dst.len() / w;
            let len = (y + n + pad).min(h) - top;
            let mut line = vec![[0; 4]; len];
            let mut temp = line.clone();
            for x in 0..w {
                for (j, v) in line.iter_mut().enumerate() {
                    *v = horizontal[(top + j) * w + x]
                }
                filter.line(&mut line, &mut temp);
                for j in 0..n {
                    dst[j * w + x] = straight(temp[y - top + j])
                }
            }
        });
    out
}

#[cfg(test)]
mod tests {
    use super::blur;
    use image::{Rgba, RgbaImage};
    #[test]
    fn transpose_equivalence_across_band_boundaries() {
        let src = RgbaImage::from_fn(53, 447, |x, y| {
            Rgba([(x * y) as u8, (y * 37) as u8, x as u8, 159])
        });
        let swapped = image::imageops::rotate90(&src);
        for radius in [1.2, 4., 32., 64.] {
            let a = blur(&src, radius);
            let b = image::imageops::rotate270(&blur(&swapped, radius));
            assert!(a.iter().zip(b.iter()).all(|(a, b)| a.abs_diff(*b) <= 1));
        }
    }
    #[test]
    fn tiny_and_transparent_edges() {
        let color = Rgba([102, 51, 153, 2]);
        for dims in [(1, 1), (91, 1), (1, 512)] {
            let src = RgbaImage::from_pixel(dims.0, dims.1, color);
            assert_eq!(blur(&src, 64.), src);
        }
        let mut src = RgbaImage::from_pixel(40, 20, Rgba([255, 0, 0, 0]));
        for y in 0..20 {
            src[(20, y)] = Rgba([0, 0, 255, 255]);
        }
        let out = blur(&src, 9.);
        assert!(
            out.pixels()
                .all(|p| p[0] == 0 && (p[3] == 0 || p[2] == 255))
        );
    }
}
