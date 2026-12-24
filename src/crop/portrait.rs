//! Portrait framing only consumes anonymous on-image rectangles. It does
//! not infer identities or official document requirements.
use super::{Rect, reduced};
use crate::edit::check_size;
use anyhow::{Result, ensure};

#[derive(Clone, Debug)]
pub struct Portrait {
    boxes: Vec<Rect>,
    pub index: Option<usize>,
    pub coverage: u8,
    size: (u32, u32),
}
impl Portrait {
    pub fn new(size: (u32, u32), mut boxes: Vec<Rect>) -> Result<Self> {
        check_size(size)?;
        ensure!(!boxes.is_empty(), tr!("未检测到人脸，可手动拖动裁剪框"));
        ensure!(
            boxes.iter().all(|r| r.w > 0
                && r.h > 0
                && r.x < size.0
                && r.y < size.1
                && r.w <= size.0 - r.x
                && r.h <= size.1 - r.y),
            tr!("人像范围无效")
        );
        boxes.sort_by_key(|r| (r.x + r.w / 2, r.y));
        // Start with the largest subject. Left to right navigation is stable
        // even when Vision returns observations in a different order.
        let index = boxes
            .iter()
            .enumerate()
            .min_by_key(|(_, r)| std::cmp::Reverse(r.w * r.h))
            .map(|(i, _)| i);
        Ok(Self {
            boxes,
            index,
            coverage: 78,
            size,
        })
    }
    pub fn boxes(&self) -> &[Rect] {
        &self.boxes
    }
    pub fn step(&mut self, delta: i32) {
        let n = self.boxes.len() as i64;
        self.index = match delta {
            0 => None,
            _ => Some(
                (self
                    .index
                    .map_or(if delta > 0 { -1 } else { 0 }, |i| i as i64)
                    + delta as i64)
                    .rem_euclid(n) as usize,
            ),
        };
    }
    pub fn subject(&self) -> Rect {
        if let Some(r) = self.index.and_then(|i| self.boxes.get(i)) {
            return *r;
        }
        let (x, y, w, h) = self
            .boxes
            .iter()
            .fold((self.size.0, self.size.1, 0, 0), |(x, y, w, h), r| {
                (x.min(r.x), y.min(r.y), w.max(r.x + r.w), h.max(r.y + r.h))
            });
        Rect {
            x,
            y,
            w: w - x,
            h: h - y,
        }
    }
    pub fn frame(&self, ratio: (u32, u32)) -> Rect {
        let (w, h) = self.size;
        let r = self.subject();
        let frac = self.coverage.clamp(35, 100) as f64 / 100.;
        let (u, v) = reduced(ratio);
        let (cw, ch) = if u == 0 {
            (
                ((r.w as f64 / frac).ceil() as u32).min(w),
                ((r.h as f64 / frac).ceil() as u32).min(h),
            )
        } else {
            let scale = (r.w as f64 / u as f64).max(r.h as f64 / v as f64) / frac;
            let limit = (w as f64 / u as f64).min(h as f64 / v as f64);
            let scale = if u.max(v) <= 32 && limit >= 1. {
                scale.ceil().min(limit.floor())
            } else {
                scale.min(limit)
            };
            (
                ((u as f64 * scale).round() as u32).clamp(1, w),
                ((v as f64 * scale).round() as u32).clamp(1, h),
            )
        };
        let center = |start: u32, extent: u32, crop: u32, limit: u32, vertical: bool| {
            let space = crop as f64 - extent as f64;
            let offset = if vertical && space > 0. {
                space * 0.30
            } else {
                space * 0.50
            };
            ((start as f64 - offset).round().max(0.) as u32).min(limit - crop)
        };
        Rect {
            x: center(r.x, r.w, cw, w, false),
            y: center(r.y, r.h, ch, h, true),
            w: cw,
            h: ch,
        }
    }
}
