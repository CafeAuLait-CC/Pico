//! A separate shareable comparison, with no edits to either document.
//! Joined images keep their aspect ratios. Split images use the same
//! registered pixels as the difference map.
use super::Comparison;
use crate::{collage::scaled, edit::check_size};
use anyhow::{Result, ensure};
use image::{Rgba, RgbaImage};
use rayon::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pair {
    pub stacked: bool,
    pub split: bool,
    pub reversed: bool,
    pub position: u8,
    pub gap: u8,
}
impl Default for Pair {
    fn default() -> Self {
        Self {
            stacked: false,
            split: false,
            reversed: false,
            position: 50,
            gap: 0,
        }
    }
}
impl Pair {
    fn axes(self, (w, h): (u32, u32)) -> (u32, u32) {
        if self.stacked { (h, w) } else { (w, h) }
    }

    pub(super) fn render(self, map: &Comparison, base: &RgbaImage) -> Result<RgbaImage> {
        let (span, breadth) = self.axes(base.dimensions());
        if self.split {
            ensure!(
                span > 1 && (1..=99).contains(&self.position),
                tr!("图片过窄或分隔位置超出范围")
            );
            let cut = ((span * self.position as u32 + 50) / 100).clamp(1, span - 1) as usize;
            let mut out = base.clone();
            let stride = base.width() as usize * 4;
            out.par_chunks_exact_mut(stride)
                .zip(map.reference.par_chunks_exact(stride))
                .enumerate()
                .for_each(|(j, (row, other))| {
                    if self.stacked {
                        if (j < cut) != self.reversed {
                            row.copy_from_slice(other);
                        }
                    } else if self.reversed {
                        row[cut * 4..].copy_from_slice(&other[cut * 4..]);
                    } else {
                        row[..cut * 4].copy_from_slice(&other[..cut * 4]);
                    }
                });
            return Ok(out);
        }
        let (a, b) = self.axes(map.native);
        let other = scaled(a, breadth, b);
        let gap = self.gap as u32;
        let size = self.axes((span + other + gap, breadth));
        check_size(size)
            .map_err(|_| anyhow::anyhow!(tr!("对比图过大，请缩小当前图片或改用分割视图")))?;
        let resized;
        let reference = if other == span
            && map.overlap == crate::edit::Rect::full(base.dimensions())
            && map.native == base.dimensions()
        {
            map.reference.as_ref()
        } else if b == breadth {
            map.source.as_ref()
        } else {
            resized = crate::sample::resize(&map.source, self.axes((other, breadth)), false);
            &resized
        };
        let (left, right) = if self.reversed {
            (base, reference)
        } else {
            (reference, base)
        };
        let offset = self.axes(left.dimensions()).0 + gap;
        let (x, y) = self.axes((offset, 0));
        let mut dst = RgbaImage::from_pixel(size.0, size.1, Rgba([255; 4]));
        image::imageops::replace(&mut dst, left, 0, 0);
        image::imageops::replace(&mut dst, right, x.into(), y.into());
        Ok(dst)
    }
}
