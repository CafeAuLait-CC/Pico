//! A soft selection captured at full precision from another tool. Keep
//! only its nonzero bounding box, even if the document is much larger.
use super::*;
use crate::{
    edit::{Rect, check_size},
    trim::MaskStats,
};
use anyhow::{Context as _, Result};
use rayon::prelude::*;

#[derive(Debug, PartialEq)]
pub struct Patch {
    bounds: Rect,
    samples: GrayImage,
}

impl Stroke {
    pub fn from_mask(mask: &RgbaImage) -> Result<Self> {
        check_size(mask.dimensions())?;
        let bounds = MaskStats::measure(mask)
            .inside
            .context(tr!("选区为空，请先选择要处理的区域"))?;
        let Rect { x, y, w, h } = bounds;
        let mut samples = GrayImage::new(w, h);
        samples
            .par_chunks_exact_mut(w as usize)
            .enumerate()
            .for_each(|(j, row)| {
                let start = (y as usize + j) * mask.width() as usize + x as usize;
                let input = &mask.as_chunks::<4>().0[start..];
                for (q, p) in row.iter_mut().zip(input) {
                    *q = p[0]
                }
            });
        Ok(Self {
            shape: Footprint::Mask(Arc::new(Patch { bounds, samples })),
            limit: None,
            diameter: 1,
            softness: 0,
            add: true,
            points: Vec::new(),
        })
    }
}

impl Patch {
    pub fn bounds(&self) -> Rect {
        self.bounds
    }
    pub(super) fn draw(&self, mask: &mut GrayImage, (ox, oy): (u32, u32), add: bool) {
        let r = self.bounds;
        let start = ox.max(r.x);
        let end = ox.saturating_add(mask.width()).min(r.x + r.w);
        let top = oy.max(r.y);
        let bottom = oy.saturating_add(mask.height()).min(r.y + r.h);
        if start >= end || top >= bottom {
            return;
        }
        let width = mask.width() as usize;
        let n = (end - start) as usize;
        mask.par_chunks_exact_mut(width)
            .skip((top - oy) as usize)
            .take((bottom - top) as usize)
            .enumerate()
            .for_each(|(j, row)| {
                let k = (top - r.y + j as u32) as usize * r.w as usize + (start - r.x) as usize;
                let a = &self.samples.as_raw()[k..k + n];
                let left = (start - ox) as usize;
                let dst = &mut row[left..left + n];
                if add {
                    for (d, s) in dst.iter_mut().zip(a) {
                        *d = (*d).max(*s)
                    }
                } else {
                    for (d, s) in dst.iter_mut().zip(a) {
                        *d = (*d).min(255 - *s)
                    }
                }
            })
    }
}
