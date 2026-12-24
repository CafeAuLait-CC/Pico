//! Separable Lanczos resampling on premultiplied channels. Filtering one row at
//! a time avoids allocating an input_width × output_height float buffer (which
//! could exceed 16 GB when stretching a very wide image into a tall one).
use crate::edit::Rect;
use image::RgbaImage;
use rayon::prelude::*;

struct Kernel {
    offset: usize,
    weights: Vec<f32>,
}
fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-10 {
        return 1.;
    }
    let t = x * std::f64::consts::PI;
    t.sin() / t
}
fn kernels(src: usize, dst: usize) -> Vec<Kernel> {
    let ratio = src as f64 / dst as f64;
    let scale = ratio.max(1.);
    (0..dst)
        .map(|i| {
            if src == dst {
                return Kernel {
                    offset: i,
                    weights: vec![1.],
                };
            }
            let center = (i as f64 + 0.5) * ratio - 0.5;
            let offset = (center - 3. * scale).ceil().max(0.) as usize;
            let end = ((center + 3. * scale).floor() as usize + 1).min(src);
            let mut weights: Vec<_> = (offset..end)
                .map(|j| {
                    let x = (j as f64 - center) / scale;
                    (sinc(x) * sinc(x / 3.)) as f32
                })
                .collect();
            let sum = weights.iter().sum::<f32>();
            for weight in &mut weights {
                *weight /= sum;
            }
            Kernel { offset, weights }
        })
        .collect()
}

type Lin = [f32; 4];

#[inline(always)]
fn premultiply([r, g, b, a]: [u8; 4]) -> Lin {
    let a = a as f32;
    [r as f32 * a, g as f32 * a, b as f32 * a, a]
}
#[inline(always)]
fn straight([r, g, b, a]: Lin) -> [u8; 4] {
    if a < 0.5 {
        return [0; 4];
    }
    let inv = a.recip();
    [
        (r * inv + 0.5) as u8,
        (g * inv + 0.5) as u8,
        (b * inv + 0.5) as u8,
        (a + 0.5) as u8,
    ]
}

#[inline(always)]
fn add(acc: &mut Lin, p: Lin, weight: f32) {
    for i in 0..4 {
        acc[i] += p[i] * weight;
    }
}
#[inline]
fn horizontal(row: &[Lin], kernel: &Kernel) -> Lin {
    let mut sum = [0.; 4];
    for (&p, &weight) in row[kernel.offset..].iter().zip(&kernel.weights) {
        add(&mut sum, p, weight)
    }
    sum
}
fn nearest(src: &RgbaImage, rect: Rect, (w, h): (u32, u32)) -> RgbaImage {
    let index = |i: u32, n: u32, d: u32| ((i * 2 + 1) * n) / (2 * d);
    let cols: Vec<_> = (0..w)
        .map(|x| (rect.x + index(x, rect.w, w)) as usize)
        .collect();
    let input = src.as_chunks::<4>().0;
    let mut dst = RgbaImage::new(w, h);
    dst.as_chunks_mut::<4>()
        .0
        .par_chunks_exact_mut(w as usize)
        .enumerate()
        .for_each(|(i, out)| {
            let y = (rect.y + index(i as u32, rect.h, h)) as usize;
            let row = &input[y * src.width() as usize..];
            for (pixel, &x) in out.iter_mut().zip(&cols) {
                *pixel = row[x];
            }
        });
    dst
}
pub(crate) fn resize(src: &RgbaImage, (w, h): (u32, u32), pixel: bool) -> RgbaImage {
    resize_area(src, Rect::full(src.dimensions()), (w, h), pixel)
}

/// The stride belongs to the source, but both filter kernels are clipped
/// to the selected region. No pixels outside the selection enter the filter.
pub(crate) fn resize_area(
    src: &RgbaImage,
    rect: Rect,
    (w, h): (u32, u32),
    pixel: bool,
) -> RgbaImage {
    if (rect.w, rect.h) == (w, h) {
        return if src.dimensions() == (w, h) {
            src.clone()
        } else {
            image::imageops::crop_imm(src, rect.x, rect.y, w, h).to_image()
        };
    }
    if pixel {
        return nearest(src, rect, (w, h));
    }
    let stride = src.width() as usize;
    let start = rect.y as usize * stride + rect.x as usize;
    let (sw, sh) = (rect.w as usize, rect.h as usize);
    let (dw, dh) = (w as usize, h as usize);
    let horiz = kernels(sw, dw);
    let vert = kernels(sh, dh);
    let input = &src.as_chunks::<4>().0[start..];
    let mut dst = RgbaImage::new(w, h);
    let rows = dst
        .as_chunks_mut::<4>()
        .0
        .par_chunks_exact_mut(dw)
        .enumerate();
    if dh > sh && dw < sw {
        // Mixed directions. Reduce first, then expand. Only the six rows
        // covered by a vertical kernel are needed at a time.
        rows.for_each_init(
            || {
                (
                    vec![[0.; 4]; sw],
                    vec![(usize::MAX, vec![[0.; 4]; dw]); 6],
                    vec![[0.; 4]; dw],
                )
            },
            |(raw, cache, tmp), (y, out)| {
                tmp.fill([0.; 4]);
                for (i, &weight) in vert[y].weights.iter().enumerate() {
                    let j = vert[y].offset + i;
                    let (key, row) = &mut cache[j % 6];
                    if *key != j {
                        for (v, &p) in raw.iter_mut().zip(&input[j * stride..]) {
                            *v = premultiply(p)
                        }
                        for (v, k) in row.iter_mut().zip(&horiz) {
                            *v = horizontal(raw, k)
                        }
                        *key = j;
                    }
                    for (v, &p) in tmp.iter_mut().zip(row.iter()) {
                        add(v, p, weight)
                    }
                }
                for (p, &v) in out.iter_mut().zip(tmp.iter()) {
                    *p = straight(v)
                }
            },
        )
    } else {
        rows.for_each_init(
            || vec![[0.; 4]; sw],
            |tmp, (y, out)| {
                tmp.fill([0.; 4]);
                for (i, &weight) in vert[y].weights.iter().enumerate() {
                    let offset = (vert[y].offset + i) * stride;
                    for (v, &p) in tmp.iter_mut().zip(&input[offset..]) {
                        add(v, premultiply(p), weight)
                    }
                }
                for (p, k) in out.iter_mut().zip(&horiz) {
                    *p = straight(horizontal(tmp, k))
                }
            },
        )
    }
    dst
}

/// Downsample a sequential decoder with the same ordering as resize_area.
/// The Lanczos window touches at most seven output rows per input row
/// when shrinking. Reuse those accumulators, never a full input canvas.
pub(crate) fn downsample_rows(
    src: (u32, u32),
    dst: (u32, u32),
    mut next: impl FnMut(&mut [u8]) -> anyhow::Result<()>,
) -> anyhow::Result<RgbaImage> {
    let (sw, sh) = (src.0 as usize, src.1 as usize);
    let (dw, dh) = (dst.0 as usize, dst.1 as usize);
    anyhow::ensure!(
        dw > 0 && dh > 0 && dw <= sw && dh <= sh,
        tr!("缩小尺寸无效")
    );
    let mut pixels = RgbaImage::new(dst.0, dst.1);
    if src == dst {
        for row in pixels.chunks_exact_mut(sw * 4) {
            next(row)?
        }
        return Ok(pixels);
    }
    let horiz = kernels(sw, dw);
    let vert = kernels(sh, dh);
    let mut raw = vec![0; sw * 4];
    let mut linear = vec![[0.; 4]; sw];
    let mut sums = vec![vec![[0.; 4]; sw]; dh.min(7)];
    let mut start = 0;
    let output = pixels.as_chunks_mut::<4>().0;
    for y in 0..sh {
        next(&mut raw)?;
        for (v, &p) in linear.iter_mut().zip(raw.as_chunks::<4>().0) {
            *v = premultiply(p);
        }
        for (i, k) in vert.iter().enumerate().skip(start) {
            if k.offset > y {
                break;
            }
            let slot = i % sums.len();
            let acc = &mut sums[slot];
            let j = y - k.offset;
            let weight = k.weights[j];
            for (v, &p) in acc.iter_mut().zip(&linear) {
                add(v, p, weight);
            }
            if j + 1 == k.weights.len() {
                debug_assert_eq!(i, start);
                for (p, h) in output[i * dw..].iter_mut().zip(&horiz) {
                    *p = straight(horizontal(acc, h));
                }
                acc.fill([0.; 4]);
                start += 1;
            }
        }
    }
    debug_assert_eq!(start, dh);
    Ok(pixels)
}
