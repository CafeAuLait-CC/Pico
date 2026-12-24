//! Estimate coverage from colors on the two sides of an imperfect edge.
//! Large images use a rolling window with one column sum per worker.
//! Unknown mask values and invisible RGB never become color references.
use super::*;

#[derive(Clone, Copy, Default)]
struct Samples([[u32; 4]; 2]);

impl Samples {
    #[inline]
    fn update<const ADD: bool>(&mut self, other: Self) {
        for (a, b) in self
            .0
            .iter_mut()
            .flatten()
            .zip(other.0.into_iter().flatten())
        {
            if ADD { *a += b } else { *a -= b }
        }
    }
    #[inline]
    fn pixel(p: [u8; 4], coverage: u8) -> Self {
        let mut pair = Self::default();
        if !(25..=230).contains(&coverage) {
            let [r, g, b, a] = p.map(u32::from);
            pair.0[usize::from(coverage > 127)] = [r * a, g * a, b * a, a];
        }
        pair
    }
    fn estimate(self, p: [u8; 4], prior: u8) -> u8 {
        let [lo, hi] = self.0;
        if lo[3] == 0 || hi[3] == 0 || p[3] == 0 {
            return prior;
        }
        let mean = |s: [u32; 4]| [0, 1, 2].map(|i| s[i] as f32 / s[3] as f32);
        let (a, b) = (mean(lo), mean(hi));
        let axis = [0, 1, 2].map(|i| b[i] - a[i]);
        let point = [0, 1, 2].map(|i| p[i] as f32 - a[i]);
        let dot = |x: [f32; 3], y: [f32; 3]| x[0] * y[0] + x[1] * y[1] + x[2] * y[2];
        let span = dot(axis, axis);
        if span <= 20. * 20. {
            return prior;
        }
        let t = (dot(point, axis) / span).clamp(-1.5, 2.5);
        let residual = [0, 1, 2].map(|i| point[i] - t * axis[i]);
        // An unrelated third color is not evidence of either side.
        // Permit some extrapolation when one side is contaminated.
        let error = dot(residual, residual);
        let tolerance = span * 0.045 + 20. * 20.;
        let confidence = ((span - 400.) / 2500.).min(1.) * (1.5 - error / tolerance).clamp(0., 1.);
        (prior as f32 * (1. - confidence) + 255. * t.clamp(0., 1.) * confidence).round() as u8
    }
}

pub(super) fn align(src: &RgbaImage, mask: &GrayImage, radius: u8) -> GrayImage {
    let (w, h) = (src.width() as usize, src.height() as usize);
    if w == 0 || h == 0 || radius == 0 {
        return mask.clone();
    }
    // A one-pixel adjustment still needs several samples on both sides.
    // Use the wider window only for evidence, never for the editing band.
    let band = usize::from(radius.min(12));
    let r = band.max(6);
    let input = src.as_chunks::<4>().0;
    let mut out = GrayImage::new(src.width(), src.height());
    const ROWS: usize = 64;
    out.par_chunks_mut(w * ROWS).enumerate().for_each_init(
        || (vec![Samples::default(); w], vec![0u32; w]),
        |(columns, sides), (stripe, chunk)| {
            columns.fill(Samples::default());
            sides.fill(0);
            // Lower and upper halves count pixels on each side of 50%.
            // Even the largest 25×25 area fits safely in either half.
            let support = |y: usize| {
                mask.as_raw()[y * w..][..w]
                    .iter()
                    .map(|&a| if a < 128 { 1u32 } else { 1 << 16 })
            };
            let start = stripe * ROWS;
            let source = |y: usize| {
                input[y * w..][..w]
                    .iter()
                    .zip(&mask.as_raw()[y * w..])
                    .map(|(&p, &a)| Samples::pixel(p, a))
            };
            for y in start.saturating_sub(r)..(start + r).min(h) {
                for (s, v) in columns.iter_mut().zip(source(y)) {
                    s.update::<true>(v);
                }
            }
            for y in start.saturating_sub(band)..(start + band).min(h) {
                for (total, add) in sides.iter_mut().zip(support(y)) {
                    *total += add;
                }
            }
            for (offset, row) in chunk.chunks_exact_mut(w).enumerate() {
                let y = start + offset;
                if y + band < h {
                    for (total, add) in sides.iter_mut().zip(support(y + band)) {
                        *total += add;
                    }
                }
                let mut bounds: u32 = sides.iter().take(band).sum();
                if y + r < h {
                    for (s, v) in columns.iter_mut().zip(source(y + r)) {
                        s.update::<true>(v);
                    }
                }
                let mut local = Samples::default();
                for &col in columns.iter().take(r) {
                    local.update::<true>(col);
                }
                for (x, value) in row.iter_mut().enumerate() {
                    if x + r < w {
                        local.update::<true>(columns[x + r]);
                    }
                    let i = y * w + x;
                    if x + band < w {
                        bounds += sides[x + band];
                    }
                    let old = mask.as_raw()[i];
                    *value = if bounds & 0xffff != 0 && bounds >> 16 != 0 {
                        local.estimate(input[i], old)
                    } else {
                        old
                    };
                    if x >= band {
                        bounds -= sides[x - band];
                    }
                    if x >= r {
                        local.update::<false>(columns[x - r]);
                    }
                }
                if y >= band {
                    for (total, drop) in sides.iter_mut().zip(support(y - band)) {
                        *total -= drop;
                    }
                }
                if y >= r {
                    for (s, v) in columns.iter_mut().zip(source(y - r)) {
                        s.update::<false>(v);
                    }
                }
            }
        },
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rolling_windows_agree_with_direct_sampling_across_stripes() {
        for (w, h) in [(1, 130), (37, 1), (19, 131), (2, 2)] {
            let image = RgbaImage::from_fn(w, h, |x, y| {
                image::Rgba([
                    (9 * x + y * 2) as u8,
                    (x * 2 + y * 17) as u8,
                    (y * 113) as u8,
                    ((y ^ x) * 45) as u8,
                ])
            });
            let mask = GrayImage::from_fn(w, h, |x, y| image::Luma([((x ^ y) * 83) as u8]));
            for band in [1u32, 4, 12] {
                let radius = band.max(6);
                let actual = align(&image, &mask, band as u8);
                for (x, y, p) in actual.enumerate_pixels() {
                    let old = mask[(x, y)][0];
                    let mut boundary = false;
                    let mut local = Samples::default();
                    for j in y.saturating_sub(radius)..=(y + radius).min(h - 1) {
                        for i in x.saturating_sub(radius)..=(x + radius).min(w - 1) {
                            let alpha = mask[(i, j)][0];
                            local.update::<true>(Samples::pixel(image[(i, j)].0, alpha));
                            if x.abs_diff(i).max(y.abs_diff(j)) <= band
                                && (alpha < 128) != (old < 128)
                            {
                                boundary = true;
                            }
                        }
                    }
                    let expected = if boundary {
                        local.estimate(image[(x, y)].0, old)
                    } else {
                        old
                    };
                    assert_eq!(p[0], expected);
                }
            }
        }
    }
}
