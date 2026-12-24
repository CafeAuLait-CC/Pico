use super::Mark;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ends {
    End,
    Start,
    Both,
}
impl Ends {
    pub(super) fn first(self) -> bool {
        self != Self::End
    }
    pub(super) fn last(self) -> bool {
        self != Self::Start
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
    Solid,
    Dash,
    Dot,
}
impl Pattern {
    pub(super) fn style(self, w: u32) -> String {
        // Round caps extend by half a stroke on each end. Use a very
        // short positive dash so SVG renderers keep the dots.
        let w = w as f32;
        let (on, off) = match self {
            Self::Solid => return String::new(),
            Self::Dash => (w * 3.5, w * 2.75),
            Self::Dot => (w * 0.02, w * 2.45),
        };
        format!(r#" stroke-dasharray="{on} {off}""#)
    }
}

impl Mark {
    pub(super) fn arrow(&self, line: &str, color: &str) -> String {
        let (x, y) = self.points[0];
        let (u, v) = *self.points.last().unwrap();
        let (x, y, u, v) = (x as f64, y as f64, u as f64, v as f64);
        let (dx, dy) = (u - x, v - y);
        let len = dx.hypot(dy);
        let frac = if self.ends == Ends::Both { 0.42 } else { 0.58 };
        let head = (self.width.max(1) as f64 * 4.5).min(len * frac);
        let (a, b) = (head * dx / len, head * dy / len);
        let first = self.ends.first();
        let last = self.ends.last();
        let start = if first { 0.75 } else { 0. };
        let end = if last { 0.75 } else { 0. };
        let mut xml = format!(
            r#"<path d="M{} {}L{} {}" {line}/>"#,
            x + start * a,
            y + start * b,
            u - end * a,
            v - end * b
        );
        let point = |x: f64, y: f64, a: f64, b: f64| {
            let (p, q) = (x - a, y - b);
            format!(
                r#"<path d="M{x} {y}L{} {} {} {}Z" fill="{color}"/>"#,
                p - 0.48 * b,
                q + 0.48 * a,
                p + 0.48 * b,
                q - 0.48 * a
            )
        };
        if first {
            xml.push_str(&point(x, y, -a, -b))
        }
        if last {
            xml.push_str(&point(u, v, a, b))
        }
        xml
    }
}
