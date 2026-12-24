//! A visibility-aware comparison of two decoded images. The distance map
//! and a cumulative histogram are shared by all threshold previews.
mod align;
mod changes;
pub use align::estimate;
mod loss;
mod pair;
pub use loss::Loss;
mod registration;
use crate::{
    edit::{Edit, Rect, check_size},
    files::Source,
};
use anyhow::{Result, ensure};
use image::{GrayImage, RgbaImage};
pub use pair::Pair;
use rayon::prelude::*;
pub use registration::Registration;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Mode {
    #[default]
    Highlight,
    Mask,
    Reference,
    Overlay,
    Pair(Pair),
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Stats {
    pub count: u32,
    pub bounds: Option<Rect>,
}
impl Stats {
    fn add(&mut self, r: Rect, count: u32) {
        self.count += count;
        self.bounds = Some(if let Some(s) = self.bounds {
            let x = s.x.min(r.x);
            let y = s.y.min(r.y);
            Rect {
                x,
                y,
                w: (s.x + s.w).max(r.x + r.w) - x,
                h: (s.y + s.h).max(r.y + r.h) - y,
            }
        } else {
            r
        });
    }
}

#[derive(Debug, PartialEq)]
pub struct Comparison {
    pub native: (u32, u32),
    pub overlap: Rect,
    pub reference: Arc<RgbaImage>,
    pub maximum: u8,
    source: Arc<RgbaImage>,
    differences: GrayImage,
    bins: Box<[Stats; 256]>,
}

// Max deviation of opacity and visible channels against black and white.
// Channel values behind fully transparent pixels cannot raise a difference.
fn deviation(a: &[u8; 4], b: &[u8; 4]) -> u8 {
    if a[3] == 255 && b[3] == 255 {
        return (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap();
    }
    let alpha = a[3] as i32 - b[3] as i32;
    let mut distance = alpha.abs() * 255;
    for k in 0..3 {
        let delta = a[k] as i32 * a[3] as i32 - b[k] as i32 * b[3] as i32;
        distance = distance.max(delta.abs()).max((delta - alpha * 255).abs());
    }
    ((distance + 254) / 255) as u8
}

impl Comparison {
    pub fn new(base: &RgbaImage, reference: Source) -> Result<Self> {
        Self::aligned(base, reference, None)
    }
    pub fn aligned(
        base: &RgbaImage,
        reference: Source,
        offset: Option<(i32, i32)>,
    ) -> Result<Self> {
        let size = base.dimensions();
        check_size(size)?;
        let native = reference.pixels.dimensions();
        check_size(native)?;
        let source = reference.pixels.clone();
        let (reference, overlap) = registration::align(size, reference, offset)?;
        let mut differences = GrayImage::new(size.0, size.1);
        let mut bins = differences
            .par_chunks_mut(size.0 as usize)
            .enumerate()
            .fold(
                || Box::new([Stats::default(); 256]),
                |mut bins, (y, row)| {
                    if y < overlap.y as usize || y >= (overlap.y + overlap.h) as usize {
                        return bins;
                    }
                    let left_x = overlap.x as usize;
                    let start = y * size.0 as usize + left_x;
                    let end = start + overlap.w as usize;
                    let row = &mut row[left_x..left_x + overlap.w as usize];
                    let left = &base.as_chunks::<4>().0[start..end];
                    let right = &reference.as_chunks::<4>().0[start..end];
                    for (x, ((a, b), p)) in left.iter().zip(right).zip(row).enumerate() {
                        *p = deviation(a, b);
                        if *p != 0 {
                            bins[*p as usize].add(
                                Rect {
                                    x: x as u32 + overlap.x,
                                    y: y as u32,
                                    w: 1,
                                    h: 1,
                                },
                                1,
                            );
                        }
                    }
                    bins
                },
            )
            .reduce(
                || Box::new([Stats::default(); 256]),
                |mut dst, src| {
                    for (a, b) in dst.iter_mut().zip(src.iter()) {
                        if let Some(r) = b.bounds {
                            a.add(r, b.count);
                        }
                    }
                    dst
                },
            );
        let maximum = bins.iter().rposition(|s| s.count > 0).unwrap_or(0) as u8;
        let mut sum = Stats::default();
        for bin in bins.iter_mut().rev() {
            let current = std::mem::replace(bin, sum);
            if let Some(r) = current.bounds {
                sum.add(r, current.count);
            }
        }
        Ok(Self {
            native,
            overlap,
            reference,
            maximum,
            source,
            differences,
            bins,
        })
    }
    pub fn above(&self, threshold: u8) -> Stats {
        self.bins[usize::from(threshold)]
    }

    pub fn render(&self, base: &RgbaImage, mode: Mode, threshold: u8) -> Result<RgbaImage> {
        ensure!(
            base.dimensions() == self.differences.dimensions(),
            tr!("对比图尺寸已变化，请重新选择")
        );
        if let Mode::Pair(pair) = mode {
            return pair.render(self, base);
        }
        if mode == Mode::Reference {
            return Ok(self.reference.as_ref().clone());
        }
        let mut out = base.clone();
        out.as_chunks_mut::<4>()
            .0
            .par_iter_mut()
            .zip(self.reference.as_chunks::<4>().0.par_iter())
            .zip(self.differences.par_iter())
            .for_each(|((p, q), &d)| {
                let hit = d > threshold;
                *p = match mode {
                    Mode::Highlight if hit => [231, 64, 28, 255],
                    Mode::Highlight => {
                        let y = crate::mask::luma(p);
                        let grey = (245 - ((255 - y) * p[3] as u32 * 3 / (255 * 5))) as u8;
                        [grey, grey, grey, 255]
                    }
                    Mode::Mask => {
                        let v = 255 * u8::from(hit);
                        [v, v, v, 255]
                    }
                    Mode::Overlay => {
                        let a = p[3] as u32;
                        let b = q[3] as u32;
                        let total = a + b;
                        if let Some(denominator) = std::num::NonZeroU32::new(total) {
                            let mut mix = [0; 4];
                            for k in 0..3 {
                                mix[k] = ((p[k] as u32 * a + q[k] as u32 * b + total / 2)
                                    / denominator) as u8;
                            }
                            mix[3] = total.div_ceil(2) as u8;
                            mix
                        } else {
                            [0; 4]
                        }
                    }
                    Mode::Reference | Mode::Pair(_) => unreachable!(),
                }
            });
        Ok(out)
    }
}
