//! Lay out text in the document's font stack. An opaque label gets a
//! contrasting foreground with padding based on the actual shaped ink.
use super::{Mark, escape};
use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

impl Mark {
    pub(super) fn caption(&self, color: &str, fonts: &str, leader: bool) -> String {
        let (x, y) = self.points[0];
        let size = self.size.max(1);
        let em = size as f32;
        let ink = if self.boxed {
            contrast(self.color)
        } else {
            color
        };
        let weight = if self.bold { "bold" } else { "normal" };
        let border = if self.filled && !self.boxed {
            format!(
                r#"stroke="white" stroke-width="{}" paint-order="stroke fill" stroke-linejoin="round""#,
                em / 9.
            )
        } else {
            String::new()
        };
        let anchor = match self.align {
            Align::Left => "start",
            Align::Center => "middle",
            Align::Right => "end",
        };
        let mut content = String::new();
        for (row, line) in self.label.split('\n').enumerate() {
            let baseline = em * (row as f32 * 1.30 + 0.86);
            let cuts = super::fonts::runs(line, &self.family, self.bold);
            let mut runs = String::new();
            let split = !cuts.is_empty();
            let mut start = 0;
            for end in cuts.into_iter().chain([line.len()]) {
                let part = escape(&line[start..end]);
                if start == 0 {
                    runs.push_str(&part);
                } else {
                    // A y-only position creates a fresh shaping chunk while
                    // keeping the previous run's exact horizontal advance.
                    let _ = write!(runs, r#"<tspan y="{baseline}">{part}</tspan>"#);
                }
                start = end;
            }
            let anchor = if split { "start" } else { anchor };
            let row = format!(
                r#"<text text-anchor="{anchor}" x="0" y="{baseline}" font-family="{fonts}" font-size="{size}" font-weight="{weight}" fill="{ink}" {border} xml:space="preserve">{runs}</text>"#
            );
            if split && self.align != Align::Left {
                let doc = format!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1">{row}</svg>"#
                );
                if let Ok(tree) = crate::files::svg_tree(doc.as_bytes())
                    && let Some(bounds) = tree.root().abs_stroke_bounding_box()
                {
                    let offset = if self.align == Align::Center {
                        -(bounds.left() + bounds.right()) / 2.
                    } else {
                        -bounds.right()
                    };
                    let _ = write!(content, r#"<g transform="translate({offset} 0)">{row}</g>"#);
                    continue;
                }
            }
            content.push_str(&row);
        }
        if self.boxed || self.align != Align::Left {
            let doc = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1">{content}</svg>"#
            );
            if let Ok(tree) = crate::files::svg_tree(doc.as_bytes())
                && let Some(bounds) = tree.root().abs_stroke_bounding_box()
            {
                // Keep the block's left edge anchored as the lines are aligned.
                if !self.boxed {
                    let left = x as f32 - bounds.left();
                    return format!(r#"<g transform="translate({left} {y})">{content}</g>"#);
                }
                let (dx, dy) = (em * 0.36, em * 0.25);
                let (w, h) = (bounds.width() + dx * 2., bounds.height() + dy * 2.);
                let (u, v) = (dx - bounds.x(), dy - bounds.y());
                let line = if leader && let Some(&(tx, ty)) = self.points.get(1) {
                    let stroke = (em * 0.08).max(1.);
                    let dot = (em * 0.15).max(2.);
                    let (cx, cy) = (x as f32 + w / 2., y as f32 + h / 2.);
                    format!(
                        r#"<path d="M{cx} {cy}L{tx} {ty}" stroke="{color}" stroke-width="{stroke}"/><circle cx="{tx}" cy="{ty}" r="{dot}" fill="{color}" stroke="{ink}" stroke-width="{stroke}"/>"#
                    )
                } else {
                    String::new()
                };
                return format!(
                    r#"{line}<g transform="translate({x} {y})"><rect width="{w}" height="{h}" rx="{}" fill="{color}"/><g transform="translate({u} {v})">{content}</g></g>"#,
                    em * 0.18
                );
            }
        }
        format!(r#"<g transform="translate({x} {y})">{content}</g>"#)
    }
}

impl Mark {
    /// Keep a newly placed label within the image if there is room for it.
    /// Subsequent deliberate moves can still place it partially off canvas.
    pub fn contain_caption(&mut self, size: (u32, u32)) -> bool {
        if self.shape != super::Shape::Text || !self.ready() {
            return false;
        }
        let Some([l, t, r, b]) = self.bounds() else {
            return false;
        };
        let delta = |lo: f32, hi: f32, limit: u32| {
            let min = (-lo).ceil() as i32;
            let max = (limit as f32 - hi).floor() as i32;
            0.clamp(min, max.max(min))
        };
        let before = self.points[0];
        // Keep the endpoint fixed when the text box needs to move.
        self.points[0] = (
            before
                .0
                .saturating_add_signed(delta(l, r, size.0))
                .min(size.0.saturating_sub(1)),
            before
                .1
                .saturating_add_signed(delta(t, b, size.1))
                .min(size.1.saturating_sub(1)),
        );
        before != self.points[0]
    }

    /// Place the label on the roomier side for a click. A drag moves
    /// just the label, with its endpoint pinned to the original click.
    pub fn start_callout(&mut self, dim: (u32, u32)) {
        if self.shape != super::Shape::Text || !self.leader || self.points.is_empty() {
            return;
        }
        let target = self.points[0];
        let [l, t, r, b] = self.bounds().unwrap_or([0.; 4]);
        let gap = self.size as f32;
        let origin = |pos: u32, length: f32, edge: u32| {
            let n = if pos < edge / 2 {
                pos as f32 + gap
            } else {
                pos as f32 - length - gap
            };
            (n.round() as u32).min(edge.saturating_sub(1))
        };
        self.points = vec![
            (
                origin(target.0, r - l, dim.0),
                origin(target.1, b - t, dim.1),
            ),
            target,
        ];
        self.contain_caption(dim);
    }
    /// A drop near an edge can push the clamped box back onto the
    /// target. Prefer the same automatic placement as a single click.
    pub fn finish_caption(&mut self, dim: (u32, u32)) -> bool {
        let adjusted = self.contain_caption(dim);
        if self.shape == super::Shape::Text
            && self.leader
            && let Some(&(x, y)) = self.points.get(1)
            && let Some([l, t, r, b]) = self.bounds()
            && (l..=r).contains(&(x as f32))
            && (t..=b).contains(&(y as f32))
        {
            self.points[0] = (x, y);
            self.start_callout(dim);
            return true;
        }
        adjusted
    }
    pub fn caption_style(&mut self, style: u8, dim: (u32, u32)) {
        if self.shape != super::Shape::Text {
            return;
        }
        self.filled = style == 1;
        self.boxed = style == 2 || style == 3;
        self.leader = style == 3;
        if !self.leader {
            self.points.truncate(1);
        } else if self.points.len() == 1
            && let Some([l, t, r, b]) = self.bounds()
        {
            // Converting an existing box leaves it in place.
            let gap = self.size as f32;
            let tip = |lo: f32, hi: f32, n: u32| {
                let pos = if lo > n as f32 - hi {
                    lo - gap
                } else {
                    hi + gap
                };
                (pos.round() as u32).min(n.saturating_sub(1))
            };
            self.points.push((tip(l, r, dim.0), tip(t, b, dim.1)));
        }
    }

    /// Fit the actual glyphs, including outline or backing. Never enlarge or
    /// alter the selected mark if it cannot fit at the minimum label size.
    pub fn place_caption(&mut self, (w, h): (u32, u32), bottom: bool) -> bool {
        if self.shape != super::Shape::Text || self.label.trim().is_empty() {
            return false;
        }
        let pad = (w.min(h) / 24).max(1) as f32;
        let mut m = self.clone();
        m.points = vec![(0, 0)];
        let mut lo = 8;
        let mut hi = self.size.min(256);
        let mut placed = None;
        while lo <= hi {
            m.size = if placed.is_none() && hi == self.size {
                hi
            } else {
                (lo + hi) / 2
            };
            let Some([l, t, r, b]) = m.bounds() else {
                return false;
            };
            let dx = ((w as f32 - r - l) / 2.).round().max(0.);
            let dy = if bottom {
                (h as f32 - b - pad).floor()
            } else {
                ((h as f32 - b - t) / 2.).round()
            };
            if dx + l >= pad - 0.5
                && dx + r <= w as f32 - pad + 0.5
                && dy + t >= pad - 0.5
                && dy + b <= h as f32 - pad + 0.5
                && dy >= 0.
            {
                placed = Some((m.size, (dx as u32, dy as u32)));
                lo = m.size + 1;
            } else {
                hi = m.size - 1;
            }
        }
        if let Some((size, point)) = placed {
            self.size = size;
            self.points = vec![point];
            true
        } else {
            false
        }
    }
}

pub(super) fn contrast(color: crate::mask::Color) -> &'static str {
    let [r, g, b] = color;
    let linear = |v: u8| {
        let p = v as f32 / 255.;
        if p <= 0.04045 {
            p / 12.92
        } else {
            ((p + 0.055) / 1.055).powf(2.4)
        }
    };
    if 0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b) > 0.179 {
        "black"
    } else {
        "white"
    }
}
