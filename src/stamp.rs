//! Relative-size watermarks, shared by single exports and the batch queue.
mod cutout;
pub use cutout::Cutout;
mod lift;
mod project;
mod resize;
pub use crate::composite::Blend;
use crate::{
    edit::{Edit, Rect, Transform, check_size, resize},
    files::{self, Source},
    geometry::{BoundsMode, Warp},
    markup::{Mark, Shape},
    mask::Color,
};
use anyhow::{Context, Result, ensure};
use image::{RgbaImage, imageops};
pub use lift::Lift;
pub use resize::Resize;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stamp {
    pub text: String,
    #[serde(default)]
    pub family: String,
    #[serde(default)]
    pub fields: bool,
    #[serde(skip)]
    pub logo: Option<Arc<RgbaImage>>,
    #[serde(skip)]
    pub svg: Option<Arc<Vec<u8>>>,
    /// Logo has one pixel per QR module, including the quiet zone.
    #[serde(skip)]
    pub modules: bool,
    #[serde(skip)]
    pub lift: Option<Lift>,
    /// Destination edges in clockwise order, for single-image overlays only.
    #[serde(skip)]
    pub quad: Option<crate::geometry::Corners>,
    pub color: Color,
    pub opacity: u8,
    #[serde(default)]
    pub blend: Blend,
    pub angle: i32,
    pub width: u8,
    pub width_px: Option<u32>,
    pub flip: bool,
    pub margin: u8,
    pub tile: bool,
    pub gap: u8,
    /// Normalized placement in the available space, in millionths.
    pub anchor: (u32, u32),
}
impl Default for Stamp {
    fn default() -> Self {
        Self {
            text: String::new(),
            family: String::new(),
            fields: false,
            logo: None,
            svg: None,
            modules: false,
            lift: None,
            quad: None,
            color: [63; 3],
            opacity: 55,
            blend: Blend::Normal,
            angle: 0,
            width: 24,
            width_px: None,
            flip: false,
            margin: 4,
            tile: false,
            gap: 40,
            anchor: (UNIT, UNIT),
        }
    }
}
impl Stamp {
    pub fn overlay(canvas: (u32, u32), image: Arc<RgbaImage>) -> Self {
        let initial = image.width().min((canvas.0 / 2).max(1));
        let mut s = Self {
            logo: Some(image),
            width_px: Some(initial),
            opacity: 100,
            margin: 0,
            anchor: (UNIT / 2, UNIT / 2),
            ..Default::default()
        };
        s.width_px = Some(initial.min(s.max_width(canvas)));
        s
    }
    pub fn from_source(canvas: (u32, u32), source: Source) -> Self {
        let mut config = Self::overlay(canvas, source.pixels);
        config.svg = source.svg;
        config
    }
    pub fn qr(
        canvas: (u32, u32),
        code: &crate::qr::Matrix,
        ink: Color,
        pitch: u32,
    ) -> Result<Self> {
        let side = code.side();
        let limit = canvas.0.min(canvas.1) / side;
        ensure!(
            limit > 0,
            trf!("当前画布太小，至少需要 {side} × {side} 像素")
        );
        let mut s = Self::from_source(canvas, code.render(1, ink)?);
        s.modules = true;
        s.width_px = Some(side * pitch.clamp(1, limit));
        Ok(s)
    }
    pub fn module_side(&self) -> u32 {
        self.logo.as_ref().map_or(1, |l| l.width().max(1))
    }
    pub fn max_width(&self, (w, h): (u32, u32)) -> u32 {
        let Some(img) = &self.logo else { return w };
        let ratio = img.height().max(1) as f64 / img.width().max(1) as f64;
        let (s, c) = (self.angle as f64).to_radians().sin_cos();
        let bound =
            (w as f64 / (c.abs() + s.abs() * ratio)).min(h as f64 / (s.abs() + c.abs() * ratio));
        ((bound + 1e-9).floor() as u32).clamp(1, 32768)
    }
    pub fn ready(&self) -> bool {
        self.logo.is_some() || !self.text.trim().is_empty()
    }

    /// Resolve the text once for a whole queue of differently sized photos.
    pub fn prepared(mut self) -> Result<Self> {
        if self.logo.is_none() && !self.fields {
            self.logo = Some(Arc::new(self.text_image()?));
        }
        Ok(self)
    }

    fn text_image(&self) -> Result<RgbaImage> {
        ensure!(!self.fields, tr!("请先按文件解析水印字段"));
        let count = self.text.chars().count() as u32;
        ensure!((1..=256).contains(&count), tr!("水印文字限 256 个字符"));
        let size = (24000 / count).clamp(64, 192);
        let dim = ((size + size / 4) * count + size, size * 2);
        let mut mark = Mark::new(dim);
        mark.shape = Shape::Text;
        mark.label = self.text.clone();
        ensure!(
            crate::markup::fonts::valid(&self.family),
            tr!("字体名称无效")
        );
        mark.family.clone_from(&self.family);
        mark.size = size;
        mark.color = self.color;
        mark.points.push((size / 4, size / 4));
        let caption = mark.apply(&RgbaImage::new(dim.0, dim.1))?;
        Edit::Transform(Transform::Trim).apply(&caption)
    }

    pub fn apply(&self, src: &RgbaImage) -> Result<RgbaImage> {
        let layer = self.layer(src.dimensions())?;
        Ok(layer.composite(src, self))
    }
    /// Positions can be edited while the background worker still draws the
    /// last preview. Reuse measured text bounds only for identical text.
    pub fn placement(&self, canvas: (u32, u32), previous: Option<&Layer>) -> Option<Placement> {
        if self.tile || !self.ready() {
            return None;
        }
        let base = if let Some(image) = &self.logo {
            image.dimensions()
        } else {
            let old = previous?;
            if old.config.logo.is_some()
                || self.text != old.config.text
                || self.family != old.config.family
            {
                return None;
            }
            old.source_size
        };
        self.layout(canvas, base).ok()
    }
    fn layout(&self, (w, h): (u32, u32), base: (u32, u32)) -> Result<Placement> {
        check_size((w, h))?;
        check_size(base)?;
        if let Some(q) = self.quad {
            ensure!(
                self.logo.is_some()
                    && self.width_px.is_some()
                    && !self.tile
                    && !self.modules
                    && self.lift.is_none(),
                tr!("此贴图不支持透视")
            );
            let r = project::checked_bounds(q, (w, h))?;
            return Ok(Placement {
                unrotated: base,
                width: r.w,
                height: r.h,
                x: Travel::new(w, r.w, 0),
                y: Travel::new(h, r.h, 0),
            });
        }
        let (sw, sh) = (base.0 as f64, base.1 as f64);
        let (s, c) = (self.angle as f64).to_radians().sin_cos();
        let (bw, bh) = (sw * c.abs() + sh * s.abs(), sw * s.abs() + sh * c.abs());
        let margin = if self.tile {
            0
        } else {
            w.min(h) * u32::from(self.margin.min(40)) / 100
        };
        let desired = self
            .width_px
            .map_or(w as f64 * self.width.clamp(1, 100) as f64 / 100., |v| {
                v as f64
            });
        let scale = (desired / sw)
            .min((w - 2 * margin) as f64 / bw)
            .min((h - 2 * margin) as f64 / bh);
        let dim = (
            (sw * scale + 1e-9).floor().max(1.) as u32,
            (sh * scale + 1e-9).floor().max(1.) as u32,
        );

        let (a, b) = Warp::Straighten((self.angle % 360) * 10, BoundsMode::Expand).size(dim)?;
        Ok(Placement {
            unrotated: dim,
            width: a,
            height: b,
            x: Travel::new(w, a, margin),
            y: Travel::new(h, b, margin),
        })
    }
    /// Keep both drawings as paths. The fragments need separate ID namespaces
    /// even when a user inserts the same SVG more than once.
    pub fn vector_overlay(&self, src: &Source) -> Result<Source> {
        let (w, h) = src.pixels.dimensions();
        ensure!(self.quad.is_none(), tr!("透视贴图需要转为位图"));
        ensure!(self.blend == Blend::Normal, tr!("混合模式需要位图合成"));
        let background = src.svg.as_ref().context(tr!("底图已转为位图"))?;
        let svg = self.svg.as_ref().context(tr!("贴图需要为 SVG"))?;
        let placement = self
            .placement((w, h), None)
            .context(tr!("无法确定贴图位置"))?;
        let r = placement.bounds(self);
        let (lw, lh) = placement.unrotated;
        let base = String::from_utf8(files::vector_fragment(
            background,
            (w, h),
            Some("bg_".into()),
        )?)?;
        let top = String::from_utf8(files::vector_fragment(svg, (lw, lh), Some("fg_".into()))?)?;
        let (s, c) = crate::geometry::rotation((self.angle % 360) * 10);
        let flip = if self.flip { -1. } else { 1. };
        let (a, b) = (c * flip, s * flip);
        let x = r.x as f64 + (r.w as f64 - a * lw as f64 + s * lh as f64) / 2.;
        let y = r.y as f64 + (r.h as f64 - b * lw as f64 - c * lh as f64) / 2.;
        let opacity = self.opacity.min(100) as f32 / 100.;
        ensure!(opacity > 0., tr!("贴图完全透明"));
        let xml = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}">{base}<g opacity="{opacity}" transform="matrix({a} {b} {} {c} {x} {y})">{top}</g></svg>"#,
            -s
        );
        ensure!(
            xml.len() <= 32 << 20,
            tr!("合成的 SVG 超过 32 MB，请关闭保留矢量贴图")
        );
        files::decode(xml.into_bytes(), true)
    }
    pub fn layer(&self, (w, h): (u32, u32)) -> Result<Layer> {
        check_size((w, h))?;
        ensure!(self.ready(), tr!("请输入文字或选择水印图片"));
        let text;
        let base = if let Some(logo) = &self.logo {
            logo.as_ref()
        } else {
            text = self.text_image()?;
            &text
        };
        let layout = self.layout((w, h), base.dimensions())?;
        let dim = layout.unrotated;
        if self.modules {
            ensure!(
                dim.0.is_multiple_of(base.width()) && dim.1 == dim.0,
                tr!("二维码尺寸必须按整格缩放")
            );
        }
        let mut stamp = if let Some(q) = self.quad {
            project::render(base, self.svg.as_deref().map(Vec::as_slice), self.flip, q)?
        } else {
            let mut stamp = if let Some(svg) = &self.svg
                && !self.modules
            {
                files::raster(svg, Some(dim))?
            } else {
                resize(base, dim, self.modules)?
            };
            if self.flip {
                imageops::flip_horizontal_in_place(&mut stamp);
            }
            if self.angle != 0 {
                stamp =
                    Warp::Straighten((self.angle % 360) * 10, BoundsMode::Expand).apply(&stamp)?;
            }
            stamp
        };
        let mut visible = false;
        for p in stamp.pixels_mut() {
            p[3] = ((u32::from(p[3]) * u32::from(self.opacity.min(100)) + 50) / 100) as u8;
            visible |= p[3] > 0;
        }
        ensure!(visible, tr!("叠加内容完全透明，请增大尺寸或不透明度"));
        Ok(Layer {
            config: self.clone(),
            image: stamp,
            source_size: base.dimensions(),
            layout,
            canvas: (w, h),
        })
    }
}
const UNIT: u32 = 1_000_000;

#[derive(Clone, Copy)]
struct Travel {
    pad: u32,
    range: u32,
}
impl Travel {
    fn new(outer: u32, inner: u32, margin: u32) -> Self {
        let free = outer.saturating_sub(inner);
        let pad = margin.min(free / 2);
        Self {
            pad,
            range: free - 2 * pad,
        }
    }
    fn offset(self, anchor: u32) -> u32 {
        self.pad
            + ((self.range as u64 * anchor.min(UNIT) as u64 + (UNIT / 2) as u64) / UNIT as u64)
                as u32
    }
    fn anchor(self, position: i32, prev: u32) -> u32 {
        if self.range == 0 {
            return prev;
        }
        let offset = position
            .saturating_sub(self.pad as i32)
            .clamp(0, self.range as i32) as u64;
        ((offset * UNIT as u64 + self.range as u64 / 2) / self.range as u64) as u32
    }
}

/// Rasterize and rotate once. Changing position or tile spacing can reuse the
/// prepared pixels without shaping text or resampling a logo on each drag.
pub struct Layer {
    config: Stamp,
    image: RgbaImage,
    layout: Placement,
    source_size: (u32, u32),
    canvas: (u32, u32),
}
impl Layer {
    pub fn pixels(&self) -> &RgbaImage {
        &self.image
    }
    pub fn matches(&self, canvas: (u32, u32), config: &Stamp) -> bool {
        let old = &self.config;
        let same = match (&old.logo, &config.logo) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => {
                old.text == config.text && old.color == config.color && old.family == config.family
            }
            _ => false,
        };
        let same_vector = match (&old.svg, &config.svg) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        same && same_vector
            && old.quad.map(project::local) == config.quad.map(project::local)
            && old.modules == config.modules
            && canvas == self.canvas
            && old.tile == config.tile
            && old.angle == config.angle
            && old.opacity == config.opacity
            && old.margin == config.margin
            && old.width == config.width
            && old.width_px == config.width_px
            && old.flip == config.flip
    }
    pub fn composite(&self, src: &RgbaImage, config: &Stamp) -> RgbaImage {
        let stamp = &self.image;
        let (w, h) = src.dimensions();
        let (a, b) = stamp.dimensions();
        let mut out = src.clone();
        if config.tile {
            let spacing = (u32::from(config.gap) * a.max(b) / 100).max(1);
            let (dx, dy) = (i64::from(a + spacing), i64::from(b + spacing));
            let (cx, cy) = (
                (i64::from(w) - i64::from(a)) / 2,
                (i64::from(h) - i64::from(b)) / 2,
            );
            let mut y = cy.rem_euclid(dy) - dy;
            while y < i64::from(h) {
                let stagger = ((y - cy) / dy).rem_euclid(2) * dx / 2;
                let mut x = (cx + stagger).rem_euclid(dx) - dx;
                while x < i64::from(w) {
                    config.blend.place(&mut out, stamp, x, y);
                    x += dx;
                }
                y += dy;
            }
        } else {
            let r = self.bounds(config);
            if config.cut_original(&mut out, r) {
                return out;
            }
            config.blend.place(&mut out, stamp, r.x as i64, r.y as i64);
        }
        out
    }
}

#[derive(Clone, Copy)]
pub struct Placement {
    unrotated: (u32, u32),
    width: u32,
    height: u32,
    x: Travel,
    y: Travel,
}
impl Placement {
    pub fn bounds(&self, config: &Stamp) -> Rect {
        if let Some(q) = config.quad {
            return project::bounds(q);
        }
        Rect {
            x: self.x.offset(config.anchor.0),
            y: self.y.offset(config.anchor.1),
            w: self.width,
            h: self.height,
        }
    }
    pub fn limits(&self, horizontal: bool) -> (u32, u32) {
        let axis = if horizontal { self.x } else { self.y };
        (axis.pad, axis.pad + axis.range)
    }
    pub fn place(&self, config: &mut Stamp, x: i32, y: i32) {
        if let Some(q) = config.quad {
            let (x, y) = (
                x.clamp(0, self.x.range as i32) as u32,
                y.clamp(0, self.y.range as i32) as u32,
            );
            config.quad = Some(project::local(q).map(|(a, b)| (a + x, b + y)));
            return;
        }
        config.anchor = (
            self.x.anchor(x, config.anchor.0),
            self.y.anchor(y, config.anchor.1),
        );
    }
}
impl std::ops::Deref for Layer {
    type Target = Placement;
    fn deref(&self) -> &Self::Target {
        &self.layout
    }
}
