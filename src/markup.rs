//! Resolution-independent, antialiased annotations. Coordinates are in document
//! pixels. Each application is one undoable raster edit.
use crate::{edit::Rect, files, mask::Color};
use anyhow::{Context, Result, ensure};
use image::RgbaImage;
use std::fmt::Write;
mod archive;
pub mod fonts;
pub use archive::Annotations;
mod line;
mod measure;
pub use line::{Ends, Pattern};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Arrow,
    Box,
    Ellipse,
    Line,
    Pen,
    Marker,
    Lens,
    Number,
    Text,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub measure: Option<(u32, u32)>,
    pub measure_size: u32,
    pub pattern: Pattern,
    pub ends: Ends,
    pub align: Align,
    pub lens: Lens,
    pub shape: Shape,
    pub points: Vec<(u32, u32)>,
    pub color: Color,
    pub width: u32,
    pub size: u32,
    pub opacity: u8,
    pub label: String,
    pub number: u32,
    pub filled: bool,
    pub boxed: bool,
    pub leader: bool,
    pub bold: bool,
    pub family: String,
}

impl Mark {
    pub fn new((w, h): (u32, u32)) -> Self {
        let edge = w.min(h);
        Self {
            measure: None,
            measure_size: (edge / 36).clamp(12, 96),
            pattern: Pattern::Solid,
            ends: Ends::End,
            align: Align::Left,
            lens: Lens::new(edge),
            shape: Shape::Arrow,
            points: vec![],
            color: [229, 65, 38],
            width: (edge / 180).clamp(2, 32),
            size: (edge / 20).clamp(14, 128),
            opacity: 100,
            label: String::new(),
            number: 1,
            filled: false,
            boxed: false,
            leader: false,
            bold: true,
            family: String::new(),
        }
    }
    pub fn ready(&self) -> bool {
        !self.points.is_empty()
            && match self.shape {
                Shape::Text => !self.label.trim().is_empty(),
                Shape::Number | Shape::Pen | Shape::Marker | Shape::Lens => true,
                _ => self.points.first() != self.points.last(),
            }
    }

    fn content(&self) -> String {
        let (x1, y1) = self.points[0];
        let (x2, y2) = *self.points.last().unwrap();
        let (x, y) = (x1.min(x2), y1.min(y2));
        let (w, h) = (x1.abs_diff(x2).max(1), y1.abs_diff(y2).max(1));
        let [r, g, b] = self.color;
        let color = format!("#{r:02x}{g:02x}{b:02x}");
        let stroke = self.width.max(1);
        let size = self.size.max(1);
        let mut line = format!(
            r#"stroke="{color}" stroke-width="{stroke}" stroke-linejoin="round" stroke-linecap="round" fill="none""#
        );
        line.push_str(&self.pattern.style(stroke));
        let shape = if self.filled {
            format!(r#"fill="{color}""#)
        } else {
            line.clone()
        };
        let fonts = FONTS;
        match self.shape {
            Shape::Box => format!(r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" {shape}/>"#),
            Shape::Ellipse => format!(
                r#"<ellipse cx="{}" cy="{}" rx="{}" ry="{}" {shape}/>"#,
                x as f64 + w as f64 / 2.,
                y as f64 + h as f64 / 2.,
                w as f64 / 2.,
                h as f64 / 2.
            ),
            Shape::Arrow => self.arrow(&line, &color),
            Shape::Line => format!(r#"<path d="M{x1} {y1}L{x2} {y2}" {line}/>"#),
            Shape::Pen | Shape::Marker => {
                let width = if self.shape == Shape::Marker {
                    stroke * 4
                } else {
                    stroke
                };
                if self.points.len() == 1 {
                    return format!(
                        r#"<circle cx="{x1}" cy="{y1}" r="{}" fill="{color}"/>"#,
                        width as f32 / 2.
                    );
                }
                let mut path = format!("M{x1} {y1}");
                for &(x, y) in &self.points[1..] {
                    let _ = write!(path, "L{x} {y}");
                }
                format!(
                    r#"<path d="{path}" stroke="{color}" stroke-width="{width}" stroke-linejoin="round" stroke-linecap="round" fill="none"/>"#
                )
            }
            Shape::Number => {
                let ink = if u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114 > 160_000
                {
                    "black"
                } else {
                    "white"
                };
                let radius = size as f32 * 0.5;
                let font_size = size as f32 * if self.number < 100 { 0.56 } else { 0.40 };
                format!(
                    r#"<circle cx="{x1}" cy="{y1}" r="{radius}" fill="{color}"/><text x="{x1}" y="{}" font-family="{fonts}" font-size="{font_size}" font-weight="bold" text-anchor="middle" fill="{ink}">{}</text>"#,
                    y1 as f32 + font_size * 0.35,
                    self.number
                )
            }
            Shape::Text => self.caption(&color, &fonts::stack(&self.family), self.leader),
            Shape::Lens => String::new(), // composited from full resolution pixels in render()
        }
    }

    pub fn apply(&self, src: &RgbaImage) -> Result<RgbaImage> {
        render(src, std::iter::once(self))
    }
    pub fn nudge(&mut self, dx: i32, dy: i32, dim: (u32, u32)) {
        let (mut x, mut y) = (dx, dy);
        for &(a, b) in &self.points {
            x = x.clamp(-(a as i32), dim.0 as i32 - 1 - a as i32);
            y = y.clamp(-(b as i32), dim.1 as i32 - 1 - b as i32);
        }
        for (u, v) in &mut self.points {
            *u = u.saturating_add_signed(x);
            *v = v.saturating_add_signed(y);
        }
    }

    fn group(&self) -> String {
        let alpha = self.opacity as f32 / 100.
            * if self.shape == Shape::Marker {
                0.38
            } else {
                1.
            };
        let label = self.metric().map_or(String::new(), |m| m.svg(self.color));
        format!(r#"<g opacity="{alpha}">{}{label}</g>"#, self.content())
    }
}

fn layer<'a>(
    (w, h): (u32, u32),
    marks: impl IntoIterator<Item = &'a Mark>,
) -> Result<resvg::usvg::Tree> {
    let mut doc = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}">"#);
    for mark in marks {
        ensure!(mark.ready(), tr!("请在图片上添加标注"));
        ensure!(mark.shape != Shape::Lens, tr!("放大镜标注需要位图"));
        doc.push_str(&mark.group());
    }
    doc.push_str("</svg>");
    crate::edit::check_size((w, h))?;
    files::svg_tree(doc.as_bytes())
}

fn painted(tree: resvg::usvg::Tree, (w, h): (u32, u32)) -> Result<(Rect, RgbaImage)> {
    // Include antialiasing outside the measured stroke, then clip to canvas.
    // Only rasterize the painted region, even on a large photo.
    let bounds = tree
        .root()
        .abs_stroke_bounding_box()
        .context(tr!("标注不可见，或未找到可用字体"))?;
    let x = (bounds.left().floor() - 2.).max(0.) as u32;
    let y = (bounds.top().floor() - 2.).max(0.) as u32;
    let r = ((bounds.right().ceil() + 2.) as u32).min(w);
    let b = ((bounds.bottom().ceil() + 2.) as u32).min(h);
    ensure!(r > x && b > y, tr!("标注在画布外"));
    let area = Rect {
        x,
        y,
        w: r - x,
        h: b - y,
    };
    let overlay = files::render_tree(&tree, Some((area.w, area.h)), Some(((w, h), area)))?;
    ensure!(
        overlay.pixels().any(|p| p[3] > 0),
        tr!("标注在画布外，或未找到可用字体")
    );
    Ok((area, overlay))
}

/// Group consecutive vector marks, preserving layer order across lenses.
/// Each lens reads the same unannotated source, never another callout.
pub fn render<'a>(src: &RgbaImage, marks: impl IntoIterator<Item = &'a Mark>) -> Result<RgbaImage> {
    let size = src.dimensions();
    crate::edit::check_size(size)?;
    let marks: Vec<_> = marks.into_iter().collect();
    ensure!(!marks.is_empty(), tr!("请在图片上添加标注"));
    let mut out = src.clone();
    for group in marks.chunk_by(|a, b| a.shape != Shape::Lens && b.shape != Shape::Lens) {
        if group[0].shape == Shape::Lens {
            group[0].magnify(src, &mut out)?;
        } else {
            let (area, overlay) = painted(layer(size, group.iter().copied())?, size)?;
            crate::composite::overlay(&mut out, &overlay, area.x.into(), area.y.into());
        }
    }
    Ok(out)
}

/// Both layers are normalized before nesting. Text is converted to outlines,
/// so labels survive export to systems without the same set of fonts.
pub(crate) fn annotate<'a>(
    src: &files::Source,
    marks: impl IntoIterator<Item = &'a Mark>,
) -> Result<files::Source> {
    let svg = src
        .svg
        .as_deref()
        .context(tr!("底图已转为位图，无法保留矢量标注"))?;
    let (w, h) = src.pixels.dimensions();
    let marks: Vec<_> = marks.into_iter().collect();
    ensure!(!marks.is_empty(), tr!("请在图片上添加标注"));
    let lenses = marks.iter().filter(|m| m.shape == Shape::Lens).count();
    let mut base = String::from_utf8(files::vector_fragment(
        svg,
        (w, h),
        (lenses > 0).then(|| "bg_".to_string()),
    )?)?;
    let id = "pico_lens_";
    if lenses > 0 {
        // usvg expands local references when normalizing SVG for export.
        ensure!(
            base.len().saturating_mul(lenses + 1) <= 32 << 20,
            tr!("放大镜展开后超过 32 MB，请关闭保留矢量标注")
        );
        base = format!(r#"<g id="{id}base">{base}</g>"#);
    }
    let mut data = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{w}" height="{h}">{base}"#
    );
    for (i, group) in marks
        .chunk_by(|a, b| a.shape != Shape::Lens && b.shape != Shape::Lens)
        .enumerate()
    {
        if group[0].shape == Shape::Lens {
            data.push_str(&group[0].vector_lens((w, h), id, i)?);
        } else {
            let tree = layer((w, h), group.iter().copied())?;
            data.push_str(&tree.to_string(&resvg::usvg::WriteOptions {
                indent: resvg::usvg::Indent::None,
                ..Default::default()
            }));
            painted(tree, (w, h))?;
        }
        ensure!(data.len() <= 32 << 20, tr!("矢量图超过 32 MB"));
    }
    data.push_str("</svg>");
    files::decode(data.into_bytes(), true)
}

mod caption;
mod lens;
pub use caption::Align;
pub use lens::Lens;
mod geometry;
mod session;
pub use geometry::Grip;
pub use session::Ink;

pub(crate) const FONTS: &str = "Helvetica Neue, Arial, PingFang SC, Hiragino Sans GB, Microsoft YaHei, Noto Sans CJK SC, DejaVu Sans, sans-serif";
pub(crate) fn escape(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn tight_render_matches_full_canvas() {
        let dims = (725, 619);
        let canvas = RgbaImage::from_pixel(dims.0, dims.1, Rgba([135, 196, 192, 255]));
        for shape in [
            Shape::Arrow,
            Shape::Box,
            Shape::Ellipse,
            Shape::Line,
            Shape::Pen,
            Shape::Marker,
            Shape::Number,
            Shape::Text,
        ] {
            for origin in [(0, 0), (316, 254), (687, 549)] {
                let mut m = Mark::new(dims);
                m.shape = shape;
                m.points = vec![
                    origin,
                    (origin.0 + 13, origin.1 + 52),
                    (origin.0 + 36, origin.1 + 30),
                ];
                m.size = 37;
                m.width = 9;
                m.number = 23;
                m.label = "标注 ✦ 12\nPico".into();
                m.filled = shape == Shape::Text;
                let svg = format!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" width="725" height="619">{}</svg>"#,
                    m.group()
                );
                let overlay = files::raster(svg.as_bytes(), None).unwrap();
                let mut reference = canvas.clone();
                crate::composite::overlay(&mut reference, &overlay, 0, 0);
                let actual = m.apply(&canvas).unwrap();
                let mut n = 0;
                for (x, y, p) in actual.enumerate_pixels() {
                    assert_eq!(p[3], 255);
                    if *p != reference[(x, y)] {
                        n += 1;
                    }
                }
                assert!(n == 0, "{shape:?} {origin:?} has {n} different pixels");
            }
        }
    }
}
