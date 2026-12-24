//! A shared soft selection for localized edits. The selection is rebuilt from
//! immutable strokes, so changing the effect never filters previous previews.
mod outside;
use crate::{
    edit::{Paint, Rect, check_size},
    mask::Key,
    refine::{Footprint, Refinement, Seed, Stroke},
};
use anyhow::{Result, ensure};
use image::{GrayImage, Rgba, RgbaImage};
pub use outside::Outside;
use rayon::prelude::*;
use std::sync::{Arc, Weak};

#[derive(Clone, Debug, PartialEq)]
pub struct Brush {
    pub effect: Paint,
    pub strokes: Vec<Arc<Stroke>>,
}

fn mix(a: Rgba<u8>, b: Rgba<u8>, weight: u8) -> Rgba<u8> {
    if weight == 255 {
        return b;
    }
    let y = u32::from(weight);
    let old = u32::from(a[3]) * (255 - y);
    let new = u32::from(b[3]) * y;
    let sum = old + new;
    if sum < 128 {
        return Rgba([0; 4]);
    }
    let channel = |i: usize| ((a[i] as u32 * old + b[i] as u32 * new + sum / 2) / sum) as u8;
    Rgba([
        channel(0),
        channel(1),
        channel(2),
        ((sum + 127) / 255) as u8,
    ])
}

fn bounds(size: (u32, u32), strokes: &[Arc<Stroke>]) -> Result<Option<Rect>> {
    let (w, h) = size;
    let (mut x, mut y, mut right, mut bottom) = (w, h, 0, 0);
    for s in strokes {
        let patch = match &s.shape {
            Footprint::Wand(region) => Some(region.bounds()),
            Footprint::Mask(region) => Some(region.bounds()),
            _ => None,
        };
        if let Some(r) = patch {
            ensure!(r.x + r.w <= w && r.y + r.h <= h, tr!("选区超出图片范围"));
            x = x.min(r.x);
            y = y.min(r.y);
            right = right.max(r.x + r.w);
            bottom = bottom.max(r.y + r.h);
            continue;
        }
        let margin = if matches!(s.shape, Footprint::Lasso | Footprint::Marquee { .. }) {
            2
        } else {
            s.diameter.clamp(1, 2048) / 2 + 2
        };
        for &(u, v) in &s.points {
            ensure!(u < w && v < h, tr!("画笔位置超出图片范围"));
            x = x.min(u.saturating_sub(margin));
            y = y.min(v.saturating_sub(margin));
            right = right.max((u + margin).min(w));
            bottom = bottom.max((v + margin).min(h));
        }
    }
    if right == 0 {
        return Ok(None);
    }
    Ok(Some(Rect {
        x,
        y,
        w: right - x,
        h: bottom - y,
    }))
}

// Anchor the mosaic grid at the image origin. Adding a distant stroke must
// not move block boundaries or change already painted cells.
fn mosaic(src: &RgbaImage, r: Rect, block: u32) -> RgbaImage {
    let x0 = r.x / block;
    let y0 = r.y / block;
    RgbaImage::from_fn(
        (r.x + r.w).div_ceil(block) - x0,
        (r.y + r.h).div_ceil(block) - y0,
        |i, j| {
            let x = (x0 + i) * block;
            let y = (y0 + j) * block;
            let mut sum = [0u32; 4];
            let mut n = 0;
            for b in y..(y + block).min(src.height()) {
                for a in x..(x + block).min(src.width()) {
                    let p = src[(a, b)];
                    for c in 0..3 {
                        sum[c] += p[c] as u32 * p[3] as u32;
                    }
                    sum[3] += p[3] as u32;
                    n += 1;
                }
            }
            let opacity = (sum[3] + n / 2) / n;
            if opacity == 0 {
                return Rgba([0; 4]);
            }
            let channel = |c: usize| ((sum[c] + sum[3] / 2) / sum[3]) as u8;
            Rgba([channel(0), channel(1), channel(2), opacity as u8])
        },
    )
}
/// Most recent editable selection, before final feathering or effects.
/// Keep a weak handle to verify source identity for color-dependent strokes.
/// Appended strokes can reuse every pixel. An extended final stroke needs
/// only the segment starting at the previous end. Undo, substitution and
/// tool changes rebuild the mask instead of trusting the stroke count.
#[derive(Default)]
pub struct SelectionCache {
    pub(crate) photo: Option<crate::backdrop::Prepared>,
    distances: Option<crate::mask::Distances>,
    last: Option<Selection>,
    source: Weak<RgbaImage>,
    seed: Option<(Key, Seed)>,
}
struct Selection {
    area: Rect,
    mask: GrayImage,
    finished: Option<crate::mask::Finished>,
    strokes: Vec<Arc<Stroke>>,
}
impl Selection {
    fn resume(&self, strokes: &[Arc<Stroke>]) -> Option<(usize, usize)> {
        if strokes.len() < self.strokes.len() {
            return None;
        }
        for (i, (a, b)) in self.strokes.iter().zip(strokes).enumerate() {
            if Arc::ptr_eq(a, b) {
                continue;
            }
            if i + 1 == self.strokes.len()
                && a.shape == Footprint::Brush
                && b.shape == Footprint::Brush
                && a.limit == b.limit
                && (a.add, a.diameter, a.softness) == (b.add, b.diameter, b.softness)
                && b.points.starts_with(&a.points)
            {
                return Some((i, a.points.len().saturating_sub(1)));
            }
            return None;
        }
        Some((self.strokes.len(), 0))
    }
}
impl SelectionCache {
    pub fn bind(&mut self, src: &Arc<RgbaImage>) {
        let source = Arc::downgrade(src);
        if !self.source.ptr_eq(&source) {
            self.last = None;
            self.seed = None;
            self.distances = None;
            self.photo = None;
            self.source = source
        }
    }

    pub(crate) fn keyed(
        &mut self,
        src: &Arc<RgbaImage>,
        key: Key,
        refine: &Refinement,
        initial: impl FnOnce(&mut Option<crate::mask::Distances>) -> GrayImage,
    ) -> (&GrayImage, &mut Option<crate::mask::Finished>) {
        self.bind(src);
        if !self
            .seed
            .as_ref()
            .is_some_and(|(k, s)| *k == key && *s == refine.seed)
        {
            self.seed = Some((key, refine.seed.clone()));
            self.last = None;
        }
        let area = Rect::full(src.dimensions());
        if !self.last.as_ref().is_some_and(|s| {
            s.area == area
                && s.strokes.len() == refine.strokes.len()
                && s.strokes
                    .iter()
                    .zip(&refine.strokes)
                    .all(|(a, b)| Arc::ptr_eq(a, b))
        }) {
            self.render(area, &refine.strokes, src, initial);
        }
        let last = self.last.as_mut().unwrap();
        (&last.mask, &mut last.finished)
    }
    fn update(&mut self, r: Rect, strokes: &[Arc<Stroke>], src: &RgbaImage) -> &GrayImage {
        if self.seed.take().is_some() {
            self.last = None
        }
        if strokes.iter().any(|s| s.limit.is_some())
            && !self
                .source
                .upgrade()
                .is_some_and(|v| std::ptr::eq(v.as_ref(), src))
        {
            self.last = None;
            self.source = Weak::new()
        }
        self.render(r, strokes, src, |_| GrayImage::new(r.w, r.h))
    }
    fn render(
        &mut self,
        r: Rect,
        strokes: &[Arc<Stroke>],
        src: &RgbaImage,
        initial: impl FnOnce(&mut Option<crate::mask::Distances>) -> GrayImage,
    ) -> &GrayImage {
        let reuse = self
            .last
            .take()
            .and_then(|old| old.resume(strokes).map(|at| (old, at)));
        let (mut mask, (index, skip)) = if let Some((old, at)) = reuse {
            if old.area == r {
                (old.mask, at)
            } else {
                let mut mask = GrayImage::new(r.w, r.h);
                image::imageops::replace(
                    &mut mask,
                    &old.mask,
                    i64::from(old.area.x) - i64::from(r.x),
                    i64::from(old.area.y) - i64::from(r.y),
                );
                (mask, at)
            }
        } else {
            (initial(&mut self.distances), (0, 0))
        };
        for (i, stroke) in strokes.iter().enumerate().skip(index) {
            stroke.paint_from(
                &mut mask,
                (r.x, r.y),
                if i == index { skip } else { 0 },
                src,
            );
        }
        &self
            .last
            .insert(Selection {
                area: r,
                finished: None,
                mask,
                strokes: strokes.to_vec(),
            })
            .mask
    }
}
impl Brush {
    pub fn apply(&self, src: &RgbaImage, view_mask: bool) -> Result<RgbaImage> {
        self.preview(src, view_mask, &mut SelectionCache::default())
    }
    pub fn preview(
        &self,
        src: &RgbaImage,
        view_mask: bool,
        cache: &mut SelectionCache,
    ) -> Result<RgbaImage> {
        let (w, h) = src.dimensions();
        check_size((w, h))?;
        let mut out = if view_mask {
            RgbaImage::from_pixel(w, h, Rgba([0, 0, 0, 255]))
        } else {
            src.clone()
        };
        let Some(r) = bounds((w, h), &self.strokes)? else {
            return Ok(out);
        };
        let mask = cache.update(r, &self.strokes, src);
        if !view_mask && self.effect == Paint::Repair {
            crate::repair::apply(src, &mut out, r, mask)?;
            return Ok(out);
        }
        if !view_mask && let Paint::Clone(sample) = self.effect {
            sample.apply(src, &mut out, r, Some(mask));
            return Ok(out);
        }
        let adjust = match self.effect {
            Paint::Tone(t) if !view_mask => Some(t.mapper()),
            _ => None,
        };
        let base = match (view_mask, self.effect) {
            (false, Paint::Blur(n)) => {
                let sigma = n.clamp(1, 64);
                let pad = sigma * 4 + 2;
                let x = r.x.saturating_sub(pad);
                let y = r.y.saturating_sub(pad);
                let tile = Rect {
                    x,
                    y,
                    w: (r.x + r.w + pad).min(w) - x,
                    h: (r.y + r.h + pad).min(h) - y,
                };
                let pixels = crate::blur::blur(&tile.crop(src)?, sigma as f32);
                Some((pixels, x, y, 1))
            }
            (false, Paint::Mosaic(n)) => {
                let n = n.clamp(1, 64);
                Some((mosaic(src, r, n), r.x / n, r.y / n, n))
            }
            _ => None,
        };
        let fill = if let Paint::Cover(Some([r, g, b])) = self.effect {
            Rgba([r, g, b, 255])
        } else {
            Rgba([0; 4])
        };
        out.par_chunks_exact_mut(4 * w as usize)
            .skip(r.y as usize)
            .take(r.h as usize)
            .zip(mask.par_chunks_exact(r.w as usize))
            .enumerate()
            .for_each(|(j, (row, coverage))| {
                let y = r.y + j as u32;
                let line = &mut row.as_chunks_mut::<4>().0[r.x as usize..];
                for (i, (p, &a)) in line.iter_mut().zip(coverage).enumerate() {
                    if a == 0 {
                        continue;
                    }
                    if view_mask {
                        *p = [a, a, a, 255];
                        continue;
                    }
                    if let Some(adjust) = &adjust {
                        let mut rgb = *p;
                        adjust(&mut rgb);
                        *p = mix(Rgba(*p), Rgba(rgb), a).0;
                        continue;
                    }
                    let x = r.x + i as u32;
                    let source = base.as_ref().map_or(fill, |(tile, left, top, n)| {
                        tile[(x / n - left, y / n - top)]
                    });
                    *p = mix(Rgba(*p), source, a).0;
                }
            });
        Ok(out)
    }
}
