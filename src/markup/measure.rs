//! Distances in the original image coordinate system. The badge is part
//! of the mark and moves with it, independent of screen zoom.
use super::{Mark, Shape, caption::contrast};

pub(super) struct Metric {
    pub rect: [f32; 4],
    size: f32,
    value: String,
}
impl Mark {
    pub fn measurement(&self) -> Option<String> {
        if !self.ready() {
            return None;
        }
        let (x, y) = self.points[0];
        let (u, v) = *self.points.last()?;
        let (w, h) = (x.abs_diff(u), y.abs_diff(v));
        match self.shape {
            Shape::Arrow | Shape::Line => {
                let value = (w as f64).hypot(h as f64);
                let rounded = (value * 10.).round() / 10.;
                Some(format!("{rounded} px"))
            }
            Shape::Box | Shape::Ellipse => Some(format!("{} × {} px", w.max(1), h.max(1))),
            _ => None,
        }
    }
    pub(super) fn metric(&self) -> Option<Metric> {
        let (cw, ch) = self.measure?;
        let value = self.measurement()?;
        let (x, y) = self.points[0];
        let (u, v) = *self.points.last()?;
        let width = value.chars().count() as f32 * 0.63 + 0.85;
        let size = (self.measure_size as f32)
            .min(cw as f32 / width)
            .min(ch as f32 / 1.55);
        let (w, h) = (width * size, 1.55 * size);
        let cx = (x as f32 + u as f32) / 2.;
        let cy = if matches!(self.shape, Shape::Box | Shape::Ellipse) {
            y.min(v) as f32
        } else {
            (y as f32 + v as f32) / 2.
        };
        let l = (cx - w / 2.).clamp(0., (cw as f32 - w).max(0.));
        let t = (cy - h / 2.).clamp(0., (ch as f32 - h).max(0.));
        Some(Metric {
            rect: [l, t, l + w, t + h],
            size,
            value,
        })
    }
}
impl Metric {
    pub fn svg(self, color: [u8; 3]) -> String {
        let [x, y, right, bottom] = self.rect;
        let size = self.size;
        let (w, h) = (right - x, bottom - y);
        let ink = contrast(color);
        let [r, g, b] = color;
        format!(
            r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{}" fill="#{r:02x}{g:02x}{b:02x}"/><text x="{}" y="{}" font-family="Menlo, DejaVu Sans Mono, monospace" font-weight="bold" font-size="{size}" text-anchor="middle" fill="{ink}">{}</text>"##,
            size * 0.18,
            x + w / 2.,
            y + h / 2. + size * 0.34,
            self.value
        )
    }
}
