//! Screenshot callouts with independent source and destination centers.
//! Coordinates are pixel centers. Edges use one pixel of fractional coverage.
use super::Mark;
use crate::{composite::over, geometry::bilinear};
use anyhow::{Result, ensure};
use image::RgbaImage;
use rayon::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lens {
    pub diameter: u32,
    pub factor: u8,
    pub connector: bool,
}
impl Lens {
    pub fn new(edge: u32) -> Self {
        Self {
            diameter: (edge / 3).clamp(24, 800),
            factor: 3,
            connector: true,
        }
    }
}

impl Mark {
    fn check_lens(&self, (w, h): (u32, u32)) -> Result<()> {
        let Lens {
            diameter, factor, ..
        } = self.lens;
        ensure!(
            self.ready()
                && self.points.iter().all(|&(x, y)| x < w && y < h)
                && (2..=8).contains(&factor)
                && (16..=1600).contains(&diameter)
                && self.opacity <= 100,
            tr!("放大镜参数超出范围")
        );
        Ok(())
    }

    pub(super) fn magnify(&self, src: &RgbaImage, out: &mut RgbaImage) -> Result<()> {
        let Lens {
            diameter,
            factor,
            connector,
        } = self.lens;
        let (w, h) = src.dimensions();
        self.check_lens((w, h))?;
        let (sx, sy) = self.points[0];
        let (cx, cy) = *self.points.last().unwrap();
        let (sx, sy, cx, cy) = (sx as f32, sy as f32, cx as f32, cy as f32);
        let zoom = factor as f32;
        let r = diameter as f32 / 2.;
        let source_r = r / zoom;
        let width = (self.width.max(1) as f32).min(r * 0.4);
        let alpha = self.opacity as f32 * 2.55;
        let [red, green, blue] = self.color;
        let ink = |p: &mut [u8; 4], coverage: f32| {
            over(
                p,
                [
                    red,
                    green,
                    blue,
                    (alpha * coverage.clamp(0., 1.)).round() as u8,
                ],
            );
        };
        let (dx, dy) = (cx - sx, cy - sy);
        let distance = dx.hypot(dy);
        if connector && distance > r + source_r + width {
            let line = (width * 0.35).max(0.75).min(source_r * 0.55);
            let (u, v) = (dx / distance, dy / distance);
            let begin = source_r;
            let end = distance - r;
            // Limit connector work to a narrow band along its centerline.
            let horizontal = dx.abs() >= dy.abs();
            let (a, b, m, n, limit, cross) = if horizontal {
                (sx, sy, u, v, w, h)
            } else {
                (sy, sx, v, u, h, w)
            };
            let (start, stop) = (a + m * begin, a + m * end);
            for i in
                (start.min(stop).floor() as u32)..=(start.max(stop).ceil() as u32).min(limit - 1)
            {
                let along = (i as f32 - a) / m;
                let center = b + along * n;
                let delta = (line + 1.) / m.abs();
                for j in ((center - delta) as u32)..=((center + delta) as u32).min(cross - 1) {
                    let d = i as f32 - a;
                    let e = j as f32 - b;
                    let t = d * m + e * n;
                    if t >= begin && t <= end {
                        let pos = if horizontal { (i, j) } else { (j, i) };
                        ink(&mut out[pos].0, line + 0.5 - (d * n - e * m).abs());
                    }
                }
            }
            let side = source_r + line + 1.;
            for y in (sy - side) as u32..=(sy + side).min((h - 1) as f32) as u32 {
                for x in (sx - side) as u32..=(sx + side).min((w - 1) as f32) as u32 {
                    let d = (x as f32 - sx).hypot(y as f32 - sy);
                    ink(&mut out[(x, y)].0, line + 0.5 - (d - source_r).abs())
                }
            }
        }
        let start = (cy - r - 1.) as usize;
        let end = ((cy + r + 2.) as usize).min(h as usize);
        let l = (cx - r - 1.) as usize;
        let right = ((cx + r + 2.) as usize).min(w as usize);
        out.as_chunks_mut::<4>()
            .0
            .par_chunks_exact_mut(w as usize)
            .enumerate()
            .take(end)
            .skip(start)
            .for_each(|(y, row)| {
                let b = y as f32 - cy;
                for (i, dst) in row[l..right].iter_mut().enumerate() {
                    let a = (l + i) as f32 - cx;
                    let d = (a * a + b * b).sqrt();
                    let cover = (r + 0.5 - d).clamp(0., 1.);
                    if cover == 0. {
                        continue;
                    }
                    let inside = (r - width + 0.5 - d).clamp(0., 1.);
                    let mut color = [red, green, blue, (cover * alpha).round() as u8];
                    if inside > 0. {
                        let mut sample = [255; 4];
                        over(
                            &mut sample,
                            bilinear(
                                src,
                                (sx + a / zoom) as f64 + 0.5,
                                (sy + b / zoom) as f64 + 0.5,
                                false,
                            ),
                        );
                        for c in 0..3 {
                            color[c] = (color[c] as f32 * (1. - inside) + sample[c] as f32 * inside)
                                .round() as u8;
                        }
                    }
                    over(dst, color)
                }
            });
        Ok(())
    }
}

impl Mark {
    pub(super) fn vector_lens(&self, dim: (u32, u32), prefix: &str, i: usize) -> Result<String> {
        self.check_lens(dim)?;
        let center = |&(x, y): &(u32, u32)| (x as f32 + 0.5, y as f32 + 0.5);
        let (x, y) = center(&self.points[0]);
        let (cx, cy) = center(self.points.last().unwrap());
        let r = self.lens.diameter as f32 * 0.5;
        let z = self.lens.factor as f32;
        let source = r / z;
        let width = (self.width.max(1) as f32).min(r * 0.4);
        let [red, green, blue] = self.color;
        let ink = format!("#{red:02x}{green:02x}{blue:02x}");
        let opacity = self.opacity as f32 / 100.;
        let (dx, dy) = (cx - x, cy - y);
        let d = dx.hypot(dy);
        let connector = if self.lens.connector && d > r + source + width {
            let line = (width * 0.35).max(0.75).min(source * 0.55) * 2.;
            let (a, b) = (x + dx * source / d, y + dy * source / d);
            format!(
                r#"<g fill="none" stroke="{ink}" stroke-width="{line}"><circle cx="{x}" cy="{y}" r="{source}"/><path d="M{a} {b}L{cx} {cy}"/></g>"#
            )
        } else {
            String::new()
        };
        let inner = r - width;
        let (tx, ty) = (cx - x * z, cy - y * z);
        Ok(format!(
            r##"<defs><clipPath id="{prefix}{i}"><circle cx="{cx}" cy="{cy}" r="{inner}"/></clipPath></defs>
            <g opacity="{opacity}">{connector}<circle cx="{cx}" cy="{cy}" r="{r}" fill="{ink}"/>
                <g clip-path="url(#{prefix}{i})"><circle cx="{cx}" cy="{cy}" r="{r}" fill="white"/>
                <use xlink:href="#{prefix}base" transform="matrix({z} 0 0 {z} {tx} {ty})"/></g>
            </g>"##
        ))
    }
}
