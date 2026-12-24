//! Project pointer travel onto the original diagonal. Resolve the actual
//! rounded, rotated footprint before placing the fixed opposite corner.
use super::*;
#[derive(Clone, Copy, Debug)]
pub struct Resize {
    initial: Rect,
    width: u32,
    east: bool,
    south: bool,
}
impl Resize {
    pub fn start(canvas: (u32, u32), stamp: &Stamp, east: bool, south: bool) -> Option<Self> {
        if stamp.quad.is_some() {
            return None;
        }
        let p = stamp.placement(canvas, None)?;
        Some(Self {
            initial: p.bounds(stamp),
            width: p.unrotated.0,
            east,
            south,
        })
    }
    pub fn update(self, canvas: (u32, u32), stamp: &mut Stamp, delta: (f32, f32)) -> bool {
        let r = self.initial;
        let (w, h) = (r.w as f32, r.h as f32);
        let dx = if self.east { delta.0 } else { -delta.0 };
        let dy = if self.south { delta.1 } else { -delta.1 };
        let scale = 1. + (w * dx + h * dy) / (w * w + h * h);
        let step = if stamp.modules {
            stamp.module_side()
        } else {
            1
        };
        let limit = (stamp.max_width(canvas).max(self.width) / step).max(1);
        let mut hi = ((scale * self.width as f32 / step as f32).round() as u32).clamp(1, limit);
        let mut lo = 1;
        let fixed = (
            if self.east { r.x } else { r.x + r.w },
            if self.south { r.y } else { r.y + r.h },
        );
        let mut trial = stamp.clone();
        let mut best = None;
        while lo <= hi {
            let mid = lo + (hi - lo) / 2;
            trial.width_px = Some(mid * step);
            if let Some(p) = trial.placement(canvas, None) {
                let x = fixed.0 as i32 - if self.east { 0 } else { p.width as i32 };
                let y = fixed.1 as i32 - if self.south { 0 } else { p.height as i32 };
                if x >= 0
                    && y >= 0
                    && x as u32 + p.width <= canvas.0
                    && y as u32 + p.height <= canvas.1
                {
                    p.place(&mut trial, x, y);
                    best = Some((trial.width_px, trial.anchor));
                    lo = mid + 1;
                    continue;
                }
            }
            hi = mid - 1;
        }
        if let Some(pair) = best
            && pair != (stamp.width_px, stamp.anchor)
        {
            (stamp.width_px, stamp.anchor) = pair;
            return true;
        }
        false
    }
}
