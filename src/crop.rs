//! Side handles keep the opposite edge fixed. With a locked aspect ratio,
//! center the perpendicular axis, sliding only as needed to fit the canvas.
mod portrait;
use crate::edit::Rect;
pub use portrait::Portrait;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    Left,
    Top,
    Right,
    Bottom,
}

pub fn reduced((mut w, mut h): (u32, u32)) -> (u32, u32) {
    if w == 0 || h == 0 {
        return (0, 0);
    }
    let (x, y) = (w, h);
    while h != 0 {
        (w, h) = (h, w % h)
    }
    (x / w, y / w)
}

impl Rect {
    pub fn pull(self, side: Side, edge: u32, limits: (u32, u32), ratio: (u32, u32)) -> Self {
        let (w, h) = limits;
        let (rw, rh) = reduced(ratio);
        let fit = |extent: u32, cross: u32, a: u32, b: u32| {
            if a == 0 {
                return (extent, cross);
            }
            let r = Self::between((0, 0), (extent - 1, cross - 1), (a, b));
            (r.w, r.h)
        };
        let center = |old: u32, extent: u32, new: u32, limit: u32| {
            ((old * 2 + extent).saturating_sub(new) / 2).min(limit - new)
        };
        match side {
            Side::Left | Side::Right => {
                let right = self.x + self.w;
                let width = if side == Side::Left {
                    right.saturating_sub(edge).max(1)
                } else {
                    edge.min(w).saturating_sub(self.x).max(1)
                };
                let (width, height) = if rw == 0 {
                    (width, self.h)
                } else {
                    fit(width, h, rw, rh)
                };
                Rect {
                    x: if side == Side::Left {
                        right - width
                    } else {
                        self.x
                    },
                    y: center(self.y, self.h, height, h),
                    w: width,
                    h: height,
                }
            }
            Side::Top | Side::Bottom => {
                let bottom = self.y + self.h;
                let height = if side == Side::Top {
                    bottom.saturating_sub(edge).max(1)
                } else {
                    edge.min(h).saturating_sub(self.y).max(1)
                };
                let (height, width) = if rh == 0 {
                    (height, self.w)
                } else {
                    fit(height, w, rh, rw)
                };
                Rect {
                    x: center(self.x, self.w, width, w),
                    y: if side == Side::Top {
                        bottom - height
                    } else {
                        self.y
                    },
                    w: width,
                    h: height,
                }
            }
        }
    }
}
