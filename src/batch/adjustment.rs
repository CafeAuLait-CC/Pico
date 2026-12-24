//! Only retain portable adjustments and explicitly size-checked covers. The allowlist is
//! shared by history replay and versioned batch recipes.
use crate::{
    edit::{Edit, Paint, Rect, Tone, Transform},
    files::Source,
    geometry::{BoundsMode, Warp},
    mask::{Key, Scope},
};
use anyhow::{Result, ensure};

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct Adjustment(Operation);

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
enum Operation {
    Tone(Tone),
    Vignette(crate::filters::Vignette),
    Duotone(crate::filters::Duotone),
    Grade(crate::grade::Grade),
    Poster(crate::poster::Poster),
    Sharpen(u32),
    Denoise(u8),
    Remap(crate::remap::Palette),
    VectorRules(crate::vector::Rules),
    Alpha(crate::alpha::Alpha),
    LineArt(crate::scan::LineArt),
    Transform(Transform),
    Straighten(i32, BoundsMode, crate::scan::Scan),
    Outline(crate::outline::Outline),
    Sheet(crate::sizing::sheet::Sheet),
    Fit(crate::sizing::Sizing),
    Key(Key),
    Blur(u32),
    Mosaic(u32),
    Frame(crate::frame::Frame),
    Cover(Cover),
}

/// Store no underlying text, file names or pixels. Never scale coordinates
/// or silently clip out-of-range rectangles on a different destination.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cover {
    pub size: (u32, u32),
    pub areas: Vec<Rect>,
    pub color: crate::mask::Color,
}
impl Cover {
    pub fn check(&self, dim: (u32, u32)) -> Result<()> {
        crate::edit::check_size(self.size)?;
        let (w, h) = self.size;
        ensure!(
            dim == self.size,
            trf!("{} × {} · 遮盖需 {w} × {h}", dim.0, dim.1)
        );
        ensure!(
            !self.areas.is_empty() && self.areas.iter().all(|a| a.fits(dim)),
            tr!("遮盖范围为空或超出图片边界")
        );
        Ok(())
    }
    pub(crate) fn apply(&self, src: &image::RgbaImage) -> Result<image::RgbaImage> {
        self.check(src.dimensions())?;
        Paint::Cover(Some(self.color)).apply(src, &self.areas)
    }
}
impl Adjustment {
    pub fn capture(op: &Edit, size: (u32, u32)) -> Option<Self> {
        use Operation as O;
        Some(Self(match op {
            Edit::Tone(v) => O::Tone(*v),
            Edit::Vignette(v) => O::Vignette(*v),
            Edit::Duotone(v) => O::Duotone(*v),
            Edit::Grade(v) => O::Grade(*v),
            Edit::Poster(v) => O::Poster(v.clone()),
            Edit::Sharpen(v) => O::Sharpen(*v),
            Edit::Denoise(v) => O::Denoise(*v),
            Edit::Repaint(v) => O::VectorRules(v.rules()?),
            Edit::VectorRules(v) => O::VectorRules(v.clone()),
            Edit::Remap(v) => O::Remap(v.clone()),
            Edit::Alpha(v) => O::Alpha(*v),
            Edit::LineArt(v) => O::LineArt(*v),
            Edit::Transform(v) => O::Transform(*v),
            Edit::Warp(Warp::Straighten(a, b), scan) => O::Straighten(*a, *b, *scan),
            Edit::Outline(v) => O::Outline(*v),
            Edit::Sheet(v) => O::Sheet(*v),
            Edit::Fit(v) => O::Fit(*v),
            Edit::Key(k) if !matches!(k.scope, Scope::Point(..)) => O::Key(*k),
            Edit::Region(r, Paint::Blur(n)) if *r == Rect::full(size) => O::Blur(*n),
            Edit::Region(r, Paint::Mosaic(n)) if *r == Rect::full(size) => O::Mosaic(*n),
            Edit::Regions(areas, Paint::Cover(Some(color))) => {
                let cover = Cover {
                    size,
                    areas: areas.clone(),
                    color: *color,
                };
                cover.check(size).ok()?;
                O::Cover(cover)
            }
            Edit::FixedCover(c) if c.check(size).is_ok() => O::Cover(c.clone()),
            Edit::Frame(f) if f.photo.is_none() => O::Frame(f.clone()),
            _ => return None,
        }))
    }
    pub(super) fn dimensions(&self, dim: (u32, u32)) -> Result<Option<(u32, u32)>> {
        use Operation as O;
        let (w, h) = dim;
        let size = match &self.0 {
            O::Transform(Transform::Trim) => return Ok(None),
            O::Transform(Transform::Left | Transform::Right) => (h, w),
            O::Straighten(angle, bounds, _) => Warp::Straighten(*angle, *bounds).size(dim)?,
            O::Outline(o) if o.expand => {
                let pad = u32::from(o.width) * 2;
                (w + pad, h + pad)
            }
            O::Cover(c) => {
                c.check(dim)?;
                dim
            }
            O::Sheet(sheet) => sheet.layout()?.size,
            O::Frame(f) => f.canvas(dim)?,
            O::Fit(f) => f.size,
            _ => dim,
        };
        crate::edit::check_size(size)?;
        Ok(Some(size))
    }
    pub fn edit(&self, size: (u32, u32)) -> Edit {
        use Operation as O;
        match &self.0 {
            O::Cover(c) => Edit::FixedCover(c.clone()),
            O::Tone(v) => Edit::Tone(*v),
            O::Vignette(v) => Edit::Vignette(*v),
            O::Duotone(v) => Edit::Duotone(*v),
            O::Grade(v) => Edit::Grade(*v),
            O::Poster(v) => Edit::Poster(v.clone()),
            O::Sharpen(v) => Edit::Sharpen(*v),
            O::Denoise(v) => Edit::Denoise(*v),
            O::VectorRules(v) => Edit::VectorRules(v.clone()),
            O::Remap(v) => Edit::Remap(v.clone()),
            O::Alpha(v) => Edit::Alpha(*v),
            O::LineArt(v) => Edit::LineArt(*v),
            O::Transform(v) => Edit::Transform(*v),
            O::Straighten(a, b, scan) => Edit::Warp(Warp::Straighten(*a, *b), *scan),
            O::Outline(v) => Edit::Outline(*v),
            O::Sheet(v) => Edit::Sheet(*v),
            O::Fit(v) => Edit::Fit(*v),
            O::Key(v) => Edit::Key(*v),
            O::Blur(n) => Edit::Region(Rect::full(size), Paint::Blur(*n)),
            O::Mosaic(n) => Edit::Region(Rect::full(size), Paint::Mosaic(*n)),
            O::Frame(f) => Edit::Frame(f.clone()),
        }
    }
    pub fn cover(&self) -> Option<&Cover> {
        if let Operation::Cover(c) = &self.0 {
            Some(c)
        } else {
            None
        }
    }
    pub fn vector_rules(&self) -> Option<&crate::vector::Rules> {
        if let Operation::VectorRules(rules) = &self.0 {
            Some(rules)
        } else {
            None
        }
    }
    pub fn label(&self) -> &'static str {
        if self.vector_rules().is_some() {
            return tr!("矢量换色");
        }
        self.edit((1, 1)).label()
    }

    pub fn apply(&self, source: &Source) -> Result<Source> {
        let mut op = self.edit(source.pixels.dimensions());
        if let Edit::Tone(tone) = &mut op
            && tone.automatic_levels()
        {
            tone.levels = crate::tone::Histogram::measure(&source.pixels).levels();
        }
        let result = source.edited(op)?;
        if matches!(
            self.0,
            Operation::VectorRules(_)
                | Operation::Remap(_)
                | Operation::Alpha(_)
                | Operation::LineArt(_)
                | Operation::Key(_)
        ) {
            ensure!(
                result.pixels.pixels().any(|p| p[3] > 0),
                tr!("结果完全透明")
            );
        }
        Ok(result)
    }
}
