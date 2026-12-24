use super::{Mark, Shape};
type Pixel = (u32, u32);

impl Mark {
    /// Constrain the endpoint in document coordinates, including reversed
    /// drags. Shift creates circles/squares or snaps to multiples of 45°.
    pub fn constrained(&self, at: Pixel, (w, h): Pixel) -> Pixel {
        use Shape::*;
        let Some(&(x, y)) = self.points.first() else {
            return at;
        };
        let dx = at.0.abs_diff(x);
        let dy = at.1.abs_diff(y);
        let length = match self.shape {
            Box | Ellipse => dx.max(dy),
            Arrow | Line => {
                if (dy as f32) < dx as f32 * 0.414_213_57 {
                    return (at.0, y);
                }
                if (dx as f32) < dy as f32 * 0.414_213_57 {
                    return (x, at.1);
                }
                (dx + dy).div_ceil(2)
            }
            _ => return at,
        };
        let length = length
            .min(if at.0 < x { x } else { w - 1 - x })
            .min(if at.1 < y { y } else { h - 1 - y });
        (
            if at.0 < x { x - length } else { x + length },
            if at.1 < y { y - length } else { y + length },
        )
    }

    /// (left, top, right, bottom) in image pixels. Text uses the same system
    /// font fallback and shaping as rendering, including mixed CJK captions.
    pub fn bounds(&self) -> Option<[f32; 4]> {
        let &(x, y) = self.points.first()?;
        let (x, y) = (x as f32, y as f32);
        let size = self.size as f32;
        if self.shape == Shape::Lens {
            let &(cx, cy) = self.points.last()?;
            let (cx, cy, r) = (cx as f32, cy as f32, self.lens.diameter as f32 / 2.);
            return Some([cx - r, cy - r, cx + r, cy + r]);
        }
        if self.shape == Shape::Text {
            let s = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1">{}</svg>"#,
                self.caption("black", &super::fonts::stack(&self.family), false)
            );
            if let Ok(tree) = crate::files::svg_tree(s.as_bytes())
                && let Some(r) = tree.root().abs_stroke_bounding_box()
                && r.width() > 0.
                && r.height() > 0.
            {
                return Some([r.left(), r.top(), r.right(), r.bottom()]);
            }
            return Some([x, y, x + size * self.label.chars().count() as f32, y + size]);
        }
        let pad = match self.shape {
            Shape::Number => size * 0.5,
            Shape::Marker => self.width as f32 * 2.,
            Shape::Arrow => self.width as f32 * 2.2,
            _ => self.width as f32 * 0.5,
        };
        let mut b = [x, y, x, y];
        for &(x, y) in &self.points {
            b[0] = b[0].min(x as f32);
            b[1] = b[1].min(y as f32);
            b[2] = b[2].max(x as f32);
            b[3] = b[3].max(y as f32);
        }
        let mut bounds = [b[0] - pad, b[1] - pad, b[2] + pad, b[3] + pad];
        if let Some(m) = self.metric() {
            let [l, t, r, b] = m.rect;
            bounds = [
                bounds[0].min(l),
                bounds[1].min(t),
                bounds[2].max(r),
                bounds[3].max(b),
            ];
        }
        Some(bounds)
    }

    pub fn hit(&self, at: Pixel, slop: f32) -> bool {
        use Shape::*;
        if !self.ready() {
            return false;
        }
        let (x, y) = (at.0 as f32, at.1 as f32);
        if let Some(m) = self.metric() {
            let [l, t, r, b] = m.rect;
            if (l - slop..=r + slop).contains(&x) && (t - slop..=b + slop).contains(&y) {
                return true;
            }
        }
        let (x1, y1) = self.points[0];
        let (x2, y2) = *self.points.last().unwrap();
        let (a, b, c, d) = (
            x1.min(x2) as f32,
            y1.min(y2) as f32,
            x1.max(x2) as f32,
            y1.max(y2) as f32,
        );
        let width = self.width as f32;
        let radius = slop + width * 0.5;
        match self.shape {
            Lens => {
                let r = self.lens.diameter as f32 / 2.;
                (x - x2 as f32).hypot(y - y2 as f32) <= r + slop
                    || self.lens.connector
                        && (x - x1 as f32).hypot(y - y1 as f32)
                            <= r / self.lens.factor.max(2) as f32 + slop
            }
            Number => (x - a).hypot(y - b) <= slop + self.size as f32 * 0.5,
            Text => self.bounds().is_some_and(|[l, t, r, b]| {
                if x >= l - slop && x <= r + slop && y >= t - slop && y <= b + slop {
                    return true;
                }
                if !self.leader || self.points.len() < 2 {
                    return false;
                }
                let (u, v) = (x2 as f32, y2 as f32);
                let (dx, dy) = ((l + r) / 2. - u, (t + b) / 2. - v);
                let f = (((x - u) * dx + (y - v) * dy) / (dx * dx + dy * dy).max(1.)).clamp(0., 1.);
                (x - u).hypot(y - v) <= slop + (self.size as f32 * 0.15).max(2.)
                    || (x - u - f * dx).hypot(y - v - f * dy)
                        <= slop + (self.size as f32 * 0.04).max(0.5)
            }),
            Box => {
                x >= a - radius
                    && x <= c + radius
                    && y >= b - radius
                    && y <= d + radius
                    && (self.filled
                        || x <= a + radius
                        || x >= c - radius
                        || y <= b + radius
                        || y >= d - radius)
            }
            Ellipse => {
                let (rx, ry) = ((c - a) * 0.5, (d - b) * 0.5);
                let (dx, dy) = ((x - a - rx).abs(), (y - b - ry).abs());
                (dx / (rx + radius)).hypot(dy / (ry + radius)) <= 1.
                    && (self.filled
                        || rx <= radius
                        || ry <= radius
                        || (dx / (rx - radius)).hypot(dy / (ry - radius)) >= 1.)
            }
            _ => {
                let r = if self.shape == Marker {
                    slop + 2. * width
                } else {
                    radius
                };
                if self.points.len() == 1 {
                    return (x - a).hypot(y - b) <= r;
                }
                let arrow = self.shape == Arrow;
                self.points.windows(2).any(|pair| {
                    let [(u, v), (s, t)] = [pair[0], pair[1]].map(|(u, v)| (u as f32, v as f32));
                    let (dx, dy) = (s - u, t - v);
                    let length2 = dx * dx + dy * dy;
                    let h = (((x - u) * dx + (y - v) * dy) / length2.max(1.)).clamp(0., 1.);
                    let dist = (x - u - h * dx).hypot(y - v - h * dy);
                    dist <= r
                        || (arrow
                            && ((self.ends.last() && (1. - h) * length2.sqrt() <= 4.5 * width)
                                || (self.ends.first() && h * length2.sqrt() <= 4.5 * width))
                            && dist <= slop + 2.2 * width)
                })
            }
        }
    }
}

#[derive(Clone, Copy)]
pub struct Grip {
    pub position: Pixel,
    fixed: Pixel,
    first: bool,
}
impl Mark {
    pub fn grips(&self) -> Vec<Grip> {
        if !self.ready() {
            return vec![];
        }
        let a = self.points[0];
        let b = *self.points.last().unwrap();
        let points = match self.shape {
            Shape::Box | Shape::Ellipse => vec![a, (a.0, b.1), (b.0, a.1), b],
            Shape::Text if self.leader && self.points.len() == 2 => vec![a, b],
            Shape::Lens if a == b => vec![a],
            Shape::Line | Shape::Arrow | Shape::Lens => vec![a, b],
            _ => return vec![],
        };
        points
            .iter()
            .enumerate()
            .map(|(index, &position)| Grip {
                position,
                fixed: points[points.len() - 1 - index],
                first: index == 0 && points.len() > 1,
            })
            .collect()
    }
    pub fn adjust(&mut self, grip: Grip, to: Pixel, dim: Pixel, shift: bool) {
        if !self.ready()
            || to.0 >= dim.0
            || to.1 >= dim.1
            || grip.fixed.0 >= dim.0
            || grip.fixed.1 >= dim.1
        {
            return;
        }
        let point = if shift {
            let old = self.points[0];
            self.points[0] = grip.fixed;
            let p = self.constrained(to, dim);
            self.points[0] = old;
            p
        } else {
            to
        };
        if point == grip.fixed {
            return;
        }
        self.points = if grip.first {
            vec![point, grip.fixed]
        } else {
            vec![grip.fixed, point]
        };
    }
}
