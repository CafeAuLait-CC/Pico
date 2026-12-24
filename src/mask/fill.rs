//! Fit the gradient to the selected, visible pixels so an icon on a large
//! transparent canvas can still use the full color range. No extra RGBA layer.
use super::Color;
use crate::frame::Gradient;
use image::{GrayImage, RgbaImage};
use rayon::prelude::*;

pub(super) struct Fill {
    axis: Axis,
    start: [f32; 3],
    delta: [f32; 3],
}
enum Axis {
    Line { dx: f32, dy: f32, origin: f32 },
    Circle { x: f32, y: f32, inverse: f32 },
    Flat,
}

impl Fill {
    pub fn new(g: Gradient, src: &RgbaImage, mask: &GrayImage) -> Option<Self> {
        let width = src.width() as usize;
        if width == 0 || !g.valid() {
            return None;
        }
        let (left, top, right, bottom) = mask
            .par_chunks_exact(width)
            .zip(src.par_chunks_exact(width * 4))
            .enumerate()
            .filter_map(|(y, (row, src))| {
                let selected = |(&a, &[_, _, _, alpha]): (&u8, &[u8; 4])| a != 0 && alpha != 0;
                let mut pairs = row.iter().zip(src.as_chunks::<4>().0);
                let first = pairs.clone().position(selected)?;
                let last = pairs.rposition(selected)?;
                Some((first, y, last, y))
            })
            .reduce_with(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))?;
        let (w, h) = ((right - left) as f32, (bottom - top) as f32);
        let axis = if g.radial {
            let (cx, cy) = (w * g.center.0, h * g.center.1);
            let radius = cx.max(w - cx).hypot(cy.max(h - cy));
            Axis::Circle {
                x: left as f32 + cx,
                y: top as f32 + cy,
                inverse: 1. / radius.max(0.5),
            }
        } else {
            let (dy, dx) = (g.angle as f64).to_radians().sin_cos();
            let (dy, dx) = (dy as f32, dx as f32);
            let span = w * dx.abs() + h * dy.abs();
            if span < 1e-6 {
                Axis::Flat
            } else {
                let (dx, dy) = (dx / span, dy / span);
                let origin = 0.5 - (left as f32 + w * 0.5) * dx - (top as f32 + h * 0.5) * dy;
                Axis::Line { dx, dy, origin }
            }
        };
        let start = g.start.map(f32::from);
        Some(Self {
            axis,
            start,
            delta: std::array::from_fn(|i| g.end[i] as f32 - start[i]),
        })
    }
    #[inline]
    pub fn at(&self, x: f32, y: f32) -> Color {
        let t = match self.axis {
            Axis::Line { dx, dy, origin } => x * dx + y * dy + origin,
            Axis::Circle {
                x: cx,
                y: cy,
                inverse,
            } => ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() * inverse,
            Axis::Flat => 0.,
        }
        .clamp(0., 1.);
        std::array::from_fn(|i| (self.start[i] + t * self.delta[i] + 0.5) as u8)
    }
}
