//! Edit normalized SVG paints. Only the ranges belonging to color
//! attributes are rewritten. IDs, references, masks and geometry stay intact.
mod background;
mod gradient;
mod pick;
pub use gradient::{Gradient, StopPaint};
mod rules;
use crate::{
    files::{self, Source},
    mask::Color,
};
use anyhow::{Context, Result, ensure};
pub use pick::PaintId;
pub use rules::{Rule, Rules};
use std::{collections::BTreeMap, sync::Arc};

#[derive(Debug, PartialEq)]
pub struct Palette {
    svg: Vec<u8>,
    slots: Vec<Slot>,
    gradients: Vec<Gradient>,
    colors: Vec<(Color, usize)>,
}
// Offsets refer exclusively to normalized SVG. Color and opacity may
// occur in either order, and fill and stroke have independent multipliers.
#[derive(Debug, PartialEq)]
struct Slot {
    color: Color,
    start: usize,
    direct: bool,
    opacity: Opacity,
}
#[derive(Debug, PartialEq)]
enum Opacity {
    Insert(usize, &'static str),
    Existing(std::ops::Range<usize>, f64),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Repaint {
    pub palette: Arc<Palette>,
    pub changes: BTreeMap<Color, Color>,
    multipliers: BTreeMap<Color, u8>,
    overrides: BTreeMap<PaintId, (Color, u8)>,
    offsets: BTreeMap<PaintId, f32>,
}
impl Repaint {
    pub fn new(page: &Source) -> Result<Self> {
        let bytes = page.svg.as_ref().context(tr!("需要原始 SVG 图形"))?;
        let svg = files::vector_copy(bytes, page.pixels.dimensions())?;
        let xml = roxmltree::Document::parse(std::str::from_utf8(&svg)?)?;
        let mut counts = BTreeMap::<Color, usize>::new();
        let mut slots = vec![];
        let mut gradients = Vec::new();
        for node in xml.descendants().filter(|n| n.is_element()) {
            if !matches!(
                node.tag_name().name(),
                "path" | "stop" | "feFlood" | "feDropShadow"
            ) || node
                .ancestors()
                .any(|n| matches!(n.tag_name().name(), "clipPath" | "mask"))
            {
                continue;
            }
            for attr in node.attributes() {
                let name = match attr.name() {
                    "fill" => "fill-opacity",
                    "stroke" => "stroke-opacity",
                    "stop-color" => "stop-opacity",
                    "flood-color" => "flood-opacity",
                    _ => continue,
                };
                let range = attr.range_value();
                if range.len() != 7 || !attr.value().starts_with('#') {
                    continue;
                }
                let Ok(n) = u32::from_str_radix(&attr.value()[1..], 16) else {
                    continue;
                };
                let [_, r, g, b] = n.to_be_bytes();
                let color = [r, g, b];
                *counts.entry(color).or_default() += 1;
                let opacity = if let Some(a) = node.attribute_node(name) {
                    Opacity::Existing(
                        a.range_value(),
                        a.value().parse().context(tr!("无法读取 SVG 透明度"))?,
                    )
                } else {
                    Opacity::Insert(attr.range().start, name)
                };
                if attr.name() == "stop-color" {
                    gradient::record(&mut gradients, node, slots.len())?;
                }
                slots.push(Slot {
                    start: range.start,
                    direct: node.tag_name().name() == "path"
                        && !node.ancestors().any(|a| a.tag_name().name() == "defs"),
                    color,
                    opacity,
                });
                ensure!(counts.len() <= 16384, tr!("SVG 颜色过多，请改用位图换色"));
            }
        }
        ensure!(!slots.is_empty(), tr!("没有可替换的矢量颜色"));
        let mut colors: Vec<_> = counts.into_iter().collect();
        colors.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
        Ok(Self {
            palette: Arc::new(Palette {
                svg,
                slots,
                colors,
                gradients,
            }),
            changes: BTreeMap::new(),
            multipliers: BTreeMap::new(),
            overrides: BTreeMap::new(),
            offsets: BTreeMap::new(),
        })
    }
    pub fn colors(&self) -> &[(Color, usize)] {
        &self.palette.colors
    }
    pub fn current(&self, c: Color) -> Color {
        self.changes.get(&c).copied().unwrap_or(c)
    }
    pub fn change(&mut self, c: Color, to: Color) {
        if to == c {
            self.changes.remove(&c);
        } else {
            self.changes.insert(c, to);
        }
    }
    pub fn adjusted(&self) -> bool {
        !self.changes.is_empty() || !self.multipliers.is_empty() || self.has_individual_edits()
    }
    pub fn opacity(&self, c: Color) -> u8 {
        self.multipliers.get(&c).copied().unwrap_or(100)
    }
    pub fn set_opacity(&mut self, c: Color, percent: u8) {
        if percent >= 100 {
            self.multipliers.remove(&c);
        } else {
            self.multipliers.insert(c, percent);
        }
    }
    pub fn at(&self, c: Color, id: Option<PaintId>) -> (Color, u8) {
        id.and_then(|i| self.overrides.get(&i).copied())
            .unwrap_or_else(|| (self.current(c), self.opacity(c)))
    }
    pub fn individual(&self, c: Color) -> usize {
        self.overrides
            .keys()
            .filter(|id| self.palette.slots[id.0].color == c)
            .count()
    }
    pub fn assign(&mut self, c: Color, id: Option<PaintId>, to: Color, opacity: u8) {
        if let Some(id) = id {
            if self.palette.slots.get(id.0).is_none_or(|s| s.color != c) {
                return;
            }
            if (to, opacity) == self.at(c, None) {
                self.overrides.remove(&id);
            } else {
                self.overrides.insert(id, (to, opacity.min(100)));
            }
        } else {
            self.overrides
                .retain(|id, _| self.palette.slots[id.0].color != c);
            self.change(c, to);
            self.set_opacity(c, opacity);
        }
    }
    pub fn nearest(&self, pixel: Color) -> usize {
        self.closest(pixel, None)
    }
    /// Resolve ties between replacements using the original pixel.
    pub fn nearest_displayed(&self, pixel: Color, original: Color) -> usize {
        self.closest(pixel, Some(original))
    }
    fn closest(&self, pixel: Color, original: Option<Color>) -> usize {
        let distance = |a: Color, b: Color| {
            a.into_iter()
                .zip(b)
                .map(|(x, y)| (x.abs_diff(y) as u32).pow(2))
                .sum::<u32>()
        };
        self.colors()
            .iter()
            .enumerate()
            .min_by_key(|(_, (c, _))| match original {
                Some(src) => (distance(pixel, self.current(*c)), distance(src, *c)),
                None => (distance(pixel, *c), 0),
            })
            .map_or(0, |(i, _)| i)
    }
    pub fn render(&self) -> Result<Source> {
        files::decode(self.markup()?, true)
    }
    /// Temporary viewport pixels. Keep these separate from the full-size source.
    pub fn preview(&self, size: (u32, u32)) -> Result<image::RgbaImage> {
        files::raster(&self.markup()?, Some(size))
    }
    pub fn preview_region(
        &self,
        size: (u32, u32),
        canvas: (u32, u32),
        rect: crate::edit::Rect,
    ) -> Result<image::RgbaImage> {
        files::raster_part(&self.markup()?, Some(size), Some((canvas, rect)))
    }
    fn markup(&self) -> Result<Vec<u8>> {
        let mut bytes = self.palette.svg.clone();
        let mut edits = Vec::new();
        let mut extra = 0usize;
        for (i, slot) in self.palette.slots.iter().enumerate() {
            let (paint, p) = self.at(slot.color, Some(PaintId(i)));
            if paint != slot.color {
                bytes[slot.start..slot.start + 7].copy_from_slice(&pick::hex(paint));
            }
            if p < 100 {
                let factor = f64::from(p) / 100.;
                let (range, text) = match &slot.opacity {
                    Opacity::Existing(range, level) => {
                        (range.clone(), (factor * level).to_string())
                    }
                    Opacity::Insert(at, name) => (*at..*at, format!(r#"{name}="{factor}" "#)),
                };
                extra += text.len().saturating_sub(range.len());
                ensure!(
                    bytes.len() + extra <= 32 << 20,
                    tr!("调整后 SVG 超过 32 MB")
                );
                edits.push((range, text));
            }
        }
        for (&id, position) in &self.offsets {
            let stop = self.stop(id).context(tr!("找不到渐变色标"))?;
            let range = self.palette.gradients[stop.group].stops[stop.index]
                .range
                .clone();
            let text = position.to_string();
            extra += text.len().saturating_sub(range.len());
            ensure!(
                bytes.len() + extra <= 32 << 20,
                tr!("调整后 SVG 超过 32 MB")
            );
            edits.push((range, text));
        }
        if !edits.is_empty() {
            edits.sort_unstable_by_key(|(range, _)| range.start);
            let mut result = Vec::with_capacity(bytes.len() + extra);
            let mut cursor = 0;
            for (range, text) in edits {
                result.extend_from_slice(&bytes[cursor..range.start]);
                result.extend_from_slice(text.as_bytes());
                cursor = range.end;
            }
            result.extend_from_slice(&bytes[cursor..]);
            bytes = result;
        }
        Ok(bytes)
    }
}

/// Reframe normalized paths instead of tracing raster pixels. A nested SVG
/// viewport clips source artwork before a later frame expands the destination.
/// The source markup is never inserted without parsing and normalization.
pub(crate) fn geometry(source: &Source, op: &crate::edit::Edit) -> Result<Option<Source>> {
    use crate::{
        edit::{Edit, Transform, check_size},
        sizing::Mode,
    };
    let Some(svg) = &source.svg else {
        return Ok(None);
    };
    let size = source.pixels.dimensions();
    let (w, h) = size;
    let mut paint = None;
    let mut gradient = None;
    let mut circle = false;
    let mut rounded = None;
    let (dest, matrix) = match op {
        Edit::Transform(t) => match t {
            Transform::Half => (size, format!("-1 0 0 -1 {w} {h}")),
            Transform::Left => ((h, w), format!("0 -1 1 0 0 {w}")),
            Transform::Right => ((h, w), format!("0 1 -1 0 {h} 0")),
            Transform::FlipH => (size, format!("-1 0 0 1 {w} 0")),
            Transform::FlipV => (size, format!("1 0 0 -1 0 {h}")),
            Transform::Trim => return Ok(None),
        },
        Edit::Warp(
            op @ crate::geometry::Warp::Straighten(angle, crate::geometry::BoundsMode::Expand),
            scan,
        ) if scan.mode == crate::scan::Paper::Original => {
            let (dw, dh) = op.size(size)?;
            let (s, c) = crate::geometry::rotation(*angle);
            let x = (dw as f64 - c * w as f64 + s * h as f64) / 2.;
            let y = (dh as f64 - s * w as f64 - c * h as f64) / 2.;
            ((dw, dh), format!("{c} {s} {} {c} {x} {y}", -s))
        }
        Edit::CropTo {
            rect: r,
            size,
            vector: true,
        } => {
            r.check(&source.pixels)?;
            let sx = size.0 as f64 / r.w as f64;
            let sy = size.1 as f64 / r.h as f64;
            (
                *size,
                format!(
                    "{sx} 0 0 {sy} {} {}",
                    -(r.x as f64) * sx,
                    -(r.y as f64) * sy
                ),
            )
        }
        Edit::VectorCrop(r) => {
            r.check(&source.pixels)?;
            ((r.w, r.h), format!("1 0 0 1 -{} -{}", r.x, r.y))
        }
        Edit::Fit(s)
            if (s.mode == Mode::Contain && !s.nearest && !s.circle && !s.padding.raster())
                || s.vector_clip && s.can_clip() =>
        {
            ensure!(
                !s.circle || s.size.0 == s.size.1,
                tr!("圆形头像需要相同的宽和高")
            );
            if s.mode == Mode::Contain {
                paint = s.padding.solid();
            }
            circle = s.circle;
            let crate::sizing::Placement { from, to } = s.placement(size)?;
            let sx = to.w as f64 / from.w as f64;
            let sy = to.h as f64 / from.h as f64;
            let x = to.x as f64 - sx * from.x as f64;
            let y = to.y as f64 - sy * from.y as f64;
            (s.size, format!("{sx} 0 0 {sy} {x} {y}"))
        }
        Edit::Frame(frame)
            if frame.photo.is_none()
                && frame.shadow.is_none()
                && (frame.radius == 0 || frame.vector_clip) =>
        {
            let [x, _, y, _] = frame.pad;
            paint = frame.background;
            gradient = frame.gradient;
            if frame.radius > 0 {
                let r = (frame.radius as f64).min(w.min(h) as f64 / 2.);
                rounded = Some(format!(
                    r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}"/>"#
                ));
            }
            (frame.canvas(size)?, format!("1 0 0 1 {x} {y}"))
        }
        _ => return Ok(None),
    };
    check_size(dest)?;
    let (dw, dh) = dest;
    let base = String::from_utf8(files::vector_copy(svg, size)?)?;
    let background = if let Some(g) = gradient {
        g.paint(dest, &base)?
    } else {
        paint.map_or(String::new(), |[r, g, b]| {
            format!(r##"<rect width="{dw}" height="{dh}" fill="#{r:02x}{g:02x}{b:02x}"/>"##)
        })
    };
    let artwork = format!(r#"<g transform="matrix({matrix})">{base}</g>"#);
    // A border belongs behind the rounded image. For an avatar, clip
    // the background too, using destination rather than source units.
    let clipped = |shape: &str, content: &str| {
        let id = files::local_id(&base, "pico-clip");
        format!(
            r#"<defs><clipPath id="{id}">{shape}</clipPath></defs><g clip-path="url(#{id})">{content}</g>"#
        )
    };
    let content = if let Some(shape) = rounded {
        background + &clipped(&shape, &artwork)
    } else if circle {
        let r = dw as f64 / 2.;
        clipped(
            &format!(r#"<circle cx="{r}" cy="{r}" r="{r}"/>"#),
            &(background + &artwork),
        )
    } else {
        background + &artwork
    };
    let xml = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{dw}" height="{dh}">{content}</svg>"#
    );
    Ok(Some(files::decode(xml.into_bytes(), true)?))
}
