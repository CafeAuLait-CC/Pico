//! A single-channel Gaussian. Accumulate vertical contributions into one
//! padded scanline, then convolve it horizontally. No full-frame f32 copies.
use image::GrayImage;
use rayon::prelude::*;

pub fn gaussian(mask: &GrayImage, sigma: f32) -> GrayImage {
    let (w, h) = (mask.width() as usize, mask.height() as usize);
    if sigma < 0.1 || !sigma.is_finite() || w == 0 || h == 0 {
        return mask.clone();
    }
    let sigma = sigma.min(64.);
    // Same default support as image::GaussianBlurParameters::new_from_sigma.
    let r = (((sigma - 0.8) / 0.3 + 1.) * 2. + 1.).max(3.) as usize / 2;
    let mut kernel: Vec<_> = (0..=r)
        .map(|i| (-0.5 * (i as f32 / sigma).powi(2)).exp())
        .collect();
    let norm = kernel[0] + 2. * kernel[1..].iter().sum::<f32>();
    kernel.iter_mut().for_each(|v| *v /= norm);
    let mut out = GrayImage::new(w as u32, h as u32);
    let line = |row: usize| &mask.as_raw()[row * w..][..w];
    out.par_chunks_exact_mut(w).enumerate().for_each_init(
        || (vec![0.; w + 2 * r], vec![0.; w]),
        |(pad, sum), (y, dst)| {
            let v = &mut pad[r..][..w];
            for (p, &q) in v.iter_mut().zip(line(y)) {
                *p = q as f32 * kernel[0];
            }
            for (i, &k) in kernel.iter().enumerate().skip(1) {
                let top = line(y.saturating_sub(i));
                let bottom = line((y + i).min(h - 1));
                for ((p, &a), &b) in v.iter_mut().zip(top).zip(bottom) {
                    *p += (a as f32 + b as f32) * k;
                }
            }
            for (p, &a) in sum.iter_mut().zip(v.iter()) {
                *p = 0.5 + a * kernel[0];
            }
            let (first, last) = (v[0], v[w - 1]);
            pad[..r].fill(first);
            pad[r + w..].fill(last);
            for (i, &k) in kernel.iter().enumerate().skip(1) {
                for ((p, &a), &b) in sum.iter_mut().zip(&pad[r - i..]).zip(&pad[r + i..]) {
                    *p += (a + b) * k;
                }
            }
            for (p, &a) in dst.iter_mut().zip(sum.iter()) {
                *p = a as u8;
            }
        },
    );
    out
}

#[cfg(test)]
mod tests {
    use super::gaussian;
    use image::{GrayImage, Luma, imageops};
    #[test]
    fn matches_gaussian_reference() {
        for (w, h) in [(191, 137), (17, 3), (1, 1), (1, 29)] {
            let mask = GrayImage::from_fn(w, h, |x, y| {
                Luma([((x * 37 + y * 91 + x * y * 151) % 256) as u8])
            });
            for sigma in [0.1, 0.6, 1., 1.4, 2.6, 4., 8.] {
                let dst = gaussian(&mask, sigma);
                let reference = imageops::blur(&mask, sigma);
                let error = dst
                    .iter()
                    .zip(reference.iter())
                    .map(|(&x, &y)| x.abs_diff(y))
                    .max()
                    .unwrap();
                assert!(error <= 1, "{w}×{h} sigma {sigma} error {error}");
            }
        }
    }
}
