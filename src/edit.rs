use crate::mask::{Color, Key};
use anyhow::{Context, Result, ensure};
use image::{RgbImage, Rgba, RgbaImage, imageops};
use rayon::prelude::*;

pub fn check_size((w, h): (u32, u32)) -> Result<()> {
    ensure!(
        w > 0 && h > 0 && w <= 32768 && h <= 32768 && u64::from(w) * u64::from(h) <= 64_000_000,
        tr!("尺寸须在 1 至 32768 之间，总像素不超过 6400 万")
    );
    Ok(())
}

pub fn flatten(src: &RgbaImage, bg: Color) -> RgbImage {
    let mut dst = RgbImage::new(src.width(), src.height());
    dst.as_chunks_mut::<3>()
        .0
        .par_chunks_mut(4096)
        .zip(src.as_chunks::<4>().0.par_chunks(4096))
        .for_each(|(out, input)| {
            for (q, p) in out.iter_mut().zip(input) {
                let a = p[3] as u32;
                *q = std::array::from_fn(|c| {
                    ((p[c] as u32 * a + bg[c] as u32 * (255 - a) + 127) / 255) as u8
                });
            }
        });
    dst
}

pub fn resize(src: &RgbaImage, (w, h): (u32, u32), pixel: bool) -> Result<RgbaImage> {
    check_size((w, h))?;
    check_size(src.dimensions())?;
    Ok(crate::sample::resize(src, (w, h), pixel))
}

pub use crate::tone::Tone;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}
impl Rect {
    /// Pixel-inclusive anchor coordinates, independent of drag direction.
    pub fn between((x, y): (u32, u32), (u, v): (u32, u32), ratio: (u32, u32)) -> Self {
        let (mut w, mut h) = (x.abs_diff(u) + 1, y.abs_diff(v) + 1);
        let (rw, rh) = ratio;
        if rw > 0 && rh > 0 {
            let scale = (w / rw).min(h / rh);
            if scale > 0 && rw.max(rh) <= 32 {
                w = scale * rw;
                h = scale * rh
            } else if w as u64 * rh as u64 > h as u64 * rw as u64 {
                w = ((h as u64 * rw as u64 + rh as u64 / 2) / rh as u64).max(1) as u32
            } else {
                h = ((w as u64 * rh as u64 + rw as u64 / 2) / rw as u64).max(1) as u32
            }
        }
        Self {
            x: if u < x { x + 1 - w } else { x },
            y: if v < y { y + 1 - h } else { y },
            w,
            h,
        }
    }
    pub fn moved(self, dx: i32, dy: i32, (w, h): (u32, u32)) -> Self {
        Self {
            x: self
                .x
                .saturating_add_signed(dx)
                .min(w.saturating_sub(self.w)),
            y: self
                .y
                .saturating_add_signed(dy)
                .min(h.saturating_sub(self.h)),
            ..self
        }
    }
    pub fn contains(self, x: u32, y: u32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    pub fn corners(self) -> [(u32, u32); 4] {
        let x2 = self.x + self.w - 1;
        let y2 = self.y + self.h - 1;
        [(self.x, self.y), (x2, self.y), (x2, y2), (self.x, y2)]
    }
    pub fn full((w, h): (u32, u32)) -> Self {
        Self { x: 0, y: 0, w, h }
    }
    pub fn expanded(self, margin: u32, (width, height): (u32, u32)) -> Self {
        let x = self.x.saturating_sub(margin);
        let y = self.y.saturating_sub(margin);
        Self {
            x,
            y,
            w: (self.x + self.w)
                .saturating_add(margin)
                .min(width)
                .saturating_sub(x),
            h: (self.y + self.h)
                .saturating_add(margin)
                .min(height)
                .saturating_sub(y),
        }
    }
    pub fn fits(self, (width, height): (u32, u32)) -> bool {
        self.w > 0
            && self.h > 0
            && self.w <= width
            && self.h <= height
            && self.x <= width - self.w
            && self.y <= height - self.h
    }
    pub(crate) fn check(self, img: &RgbaImage) -> Result<()> {
        ensure!(self.fits(img.dimensions()), tr!("选区超出图片边界"));
        Ok(())
    }
    /// Crop and resample without allocating an intermediate copy of the selection.
    pub fn resampled(self, img: &RgbaImage, size: (u32, u32), nearest: bool) -> Result<RgbaImage> {
        check_size(img.dimensions())?;
        self.check(img)?;
        check_size(size)?;
        Ok(crate::sample::resize_area(img, self, size, nearest))
    }
    pub fn crop(self, img: &RgbaImage) -> Result<RgbaImage> {
        self.check(img)?;
        let Self { x, y, w, h } = self;
        Ok(imageops::crop_imm(img, x, y, w, h).to_image())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Transform {
    Half,
    Left,
    Right,
    FlipH,
    FlipV,
    Trim,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paint {
    Mosaic(u32),
    Blur(u32),
    Cover(Option<Color>),
    Repair,
    Clone(crate::repair::Sample),
    Tone(Tone),
}
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    Compare(
        std::sync::Arc<crate::compare::Registration>,
        crate::compare::Mode,
        u8,
    ),
    Repaint(crate::vector::Repaint),
    VectorRules(crate::vector::Rules),
    Stamp(crate::stamp::Stamp),
    VectorStamp(crate::stamp::Stamp),
    Marks(Vec<std::sync::Arc<crate::markup::Mark>>),
    ReviseMarks(std::sync::Arc<crate::markup::Annotations>),
    VectorMarks(Vec<std::sync::Arc<crate::markup::Mark>>),
    Stencil(crate::alpha::Alpha, crate::alpha::Stencil),
    Alpha(crate::alpha::Alpha),
    LineArt(crate::scan::LineArt),
    Remap(crate::remap::Palette),
    Key(Key),
    Refine(Key, crate::refine::Refinement),
    ReplaceBackground(Key, crate::refine::Refinement, crate::backdrop::Photo),
    Tone(Tone),
    Crop(Rect),
    VectorCrop(Rect),
    CropTo {
        rect: Rect,
        size: (u32, u32),
        vector: bool,
    },
    Resize((u32, u32), bool),
    Fit(crate::sizing::Sizing),
    Sheet(crate::sizing::sheet::Sheet),
    Transform(Transform),
    Warp(crate::geometry::Warp, crate::scan::Scan),
    Region(Rect, Paint),
    Regions(Vec<Rect>, Paint),
    FixedCover(crate::batch::Cover),
    Brush(crate::brush::Brush),
    Outside(crate::brush::Outside),
    Frame(crate::frame::Frame),
    Outline(crate::outline::Outline),
    Sharpen(u32),
    Denoise(u8),
    Duotone(crate::filters::Duotone),
    Grade(crate::grade::Grade),
    Poster(crate::poster::Poster),
    Vignette(crate::filters::Vignette),
}

impl Edit {
    pub fn apply(self, src: &RgbaImage) -> Result<RgbaImage> {
        use Transform::*;
        Ok(match self {
            Self::Compare(map, mode, t) => map.render(src, mode, t)?,
            Self::VectorRules(_) => anyhow::bail!(tr!("矢量换色需要原始 SVG")),
            Self::Repaint(colors) => (*colors.render()?.pixels).clone(),
            Self::Stamp(stamp) | Self::VectorStamp(stamp) => stamp.apply(src)?,
            Self::ReviseMarks(group) => std::sync::Arc::unwrap_or_clone(group.render()?.pixels),
            Self::Marks(marks) | Self::VectorMarks(marks) => {
                crate::markup::render(src, marks.iter().map(AsRef::as_ref))?
            }
            Self::Stencil(alpha, mask) => alpha.with_mask(src, Some(&mask))?,
            Self::Alpha(alpha) => alpha.apply(src)?,
            Self::LineArt(config) => config.apply(src),
            Self::Remap(changes) => changes.apply(src, false),
            Self::Key(key) => key.apply(src, false),
            Self::Refine(key, r) => key.refined(src, &r, false)?,
            Self::ReplaceBackground(key, r, photo) => {
                photo.behind(key.refined(src, &r, false)?, None)?
            }
            Self::Tone(t) => t.apply(src),
            Self::Crop(r) | Self::VectorCrop(r) => r.crop(src)?,
            Self::CropTo { rect, size, .. } => rect.resampled(src, size, false)?,
            Self::Resize(size, pixel) => resize(src, size, pixel)?,
            Self::Fit(sizing) => sizing.render(src, None)?,
            Self::Sheet(sheet) => sheet.render(src, None)?,
            Self::Warp(warp, scan) => {
                let mut dst = warp.apply(src)?;
                scan.enhance(&mut dst);
                dst
            }
            Self::Transform(op) => match op {
                Half => imageops::rotate180(src),
                Left => crate::geometry::quarter_turn::<false>(src),
                Right => crate::geometry::quarter_turn::<true>(src),
                FlipH => imageops::flip_horizontal(src),
                FlipV => imageops::flip_vertical(src),
                Trim => crate::trim::Trim::scan(src, false)?
                    .selection()
                    .context(tr!("整张图片均为透明"))?
                    .crop(src)?,
            },
            Self::Region(r, paint) => paint.apply(src, &[r])?,
            Self::Brush(b) => b.apply(src, false)?,
            Self::Outside(o) => o.preview(src, false, &mut Default::default())?,
            Self::FixedCover(c) => c.apply(src)?,
            Self::Regions(rects, paint) => paint.apply(src, &rects)?,
            Self::Frame(frame) => frame.apply(src)?,
            Self::Outline(style) => style.apply(src)?,
            Self::Denoise(amount) => crate::filters::denoise(src, amount),
            Self::Duotone(f) => f.apply(src),
            Self::Grade(f) => f.apply(src)?,
            Self::Poster(f) => f.apply(src)?,
            Self::Vignette(f) => f.apply(src),
            Self::Sharpen(amount) => {
                let mut out = crate::blur::blur(src, 1.2);
                out.as_chunks_mut::<4>()
                    .0
                    .par_chunks_mut(4096)
                    .zip(src.as_chunks::<4>().0.par_chunks(4096))
                    .for_each(|(out, input)| {
                        for (p, q) in out.iter_mut().zip(input) {
                            for i in 0..3 {
                                p[i] = (q[i] as f32
                                    + (q[i] as f32 - p[i] as f32) * amount as f32 / 100.)
                                    .round() as u8
                            }
                            p[3] = q[3];
                        }
                    });
                out
            }
        })
    }
}
fn rgba(color: Option<Color>) -> Rgba<u8> {
    match color {
        Some([r, g, b]) => Rgba([r, g, b, 255]),
        None => Rgba([0; 4]),
    }
}

impl Paint {
    pub(crate) fn apply(self, src: &RgbaImage, rects: &[Rect]) -> Result<RgbaImage> {
        if self == Self::Repair {
            return crate::repair::rectangles(src, rects);
        }
        if let Self::Blur(sigma) = self
            && rects == [Rect::full(src.dimensions())]
        {
            return Ok(crate::blur::blur(src, sigma.max(1) as f32));
        }
        let mut out = src.clone();
        if let Self::Tone(tone) = self {
            let adjust = tone.mapper();
            let stride = src.width() as usize;
            for &r in rects {
                r.check(src)?;
                let x = r.x as usize;
                let len = r.w as usize;
                out.as_chunks_mut::<4>()
                    .0
                    .par_chunks_exact_mut(stride)
                    .zip(src.as_chunks::<4>().0.par_chunks_exact(stride))
                    .skip(r.y as usize)
                    .take(r.h as usize)
                    .for_each(|(dst, base)| {
                        // Overlapping selections use the same immutable input.
                        let dst = &mut dst[x..x + len];
                        dst.copy_from_slice(&base[x..x + len]);
                        dst.iter_mut().for_each(&adjust);
                    });
            }
            return Ok(out);
        }
        for &r in rects {
            r.check(src)?;
            if let Self::Clone(sample) = self {
                sample.apply(src, &mut out, r, None);
                continue;
            }
            // Solid redaction overwrites all four channels, even on transparent pixels.
            if let Self::Cover(color) = self {
                let pixel = rgba(color).0;
                let stride = out.width() as usize * 4;
                for y in r.y..r.y + r.h {
                    let start = y as usize * stride + 4 * r.x as usize;
                    let bytes: &mut [u8] = out.as_mut();
                    bytes[start..start + 4 * r.w as usize]
                        .as_chunks_mut::<4>()
                        .0
                        .fill(pixel);
                }
                continue;
            }
            // Always sample the original so overlaps do not accumulate blur.
            let crop = r.crop(src)?;
            let patch = match self {
                Self::Mosaic(block) => {
                    let b = block.max(1);
                    let small = resize(&crop, (r.w.div_ceil(b), r.h.div_ceil(b)), false)?;
                    resize(&small, (r.w, r.h), true)?
                }
                Self::Blur(sigma) => crate::blur::blur(&crop, sigma.max(1) as f32),
                Self::Cover(_) | Self::Repair | Self::Clone(_) | Self::Tone(_) => unreachable!(),
            };
            imageops::replace(&mut out, &patch, r.x as i64, r.y as i64);
        }
        Ok(out)
    }
}

impl Edit {
    pub fn label(&self) -> &'static str {
        self.labels()[crate::i18n::english() as usize]
    }
    // History retains only these two static strings, never the full edit.
    pub(crate) fn labels(&self) -> [&'static str; 2] {
        macro_rules! name {
            ($zh:literal) => {
                [$zh, en!($zh)]
            };
        }
        match self {
            Self::Key(k) | Self::Refine(k, _) if k.defocus.is_some() => name!("背景调整"),
            Self::Key(k) | Self::Refine(k, _) if k.target.is_some() => name!("颜色替换"),
            Self::Refine(_, r) if matches!(r.seed, crate::refine::Seed::Subject(_)) => {
                name!("主体抠图")
            }
            Self::Refine(_, _) | Self::Key(_) => name!("透明抠图"),
            Self::ReplaceBackground(..) => name!("替换背景"),
            Self::Stencil(_, _) => name!("应用蒙版"),
            Self::Alpha(a) if a.output != crate::alpha::Output::Image => name!("提取透明通道"),
            Self::Alpha(_) => name!("调整透明度"),
            Self::Remap(_) => name!("多色替换"),
            Self::LineArt(v) if v.matte.is_some() => name!("颜色转透明"),
            Self::LineArt(_) => name!("提取线稿"),
            Self::Compare(..) => name!("图片对比"),
            Self::Repaint(_) | Self::VectorRules(_) => name!("矢量换色"),
            Self::VectorStamp(_) => name!("矢量贴图"),
            Self::Stamp(s) if s.lift.is_some_and(|l| l.cut) => name!("移动选区"),
            Self::Stamp(s) if s.lift.is_some() => name!("复制选区"),
            Self::Stamp(s) if s.width_px.is_some() => name!("贴图"),
            Self::Stamp(_) => name!("水印"),
            Self::ReviseMarks(_) => name!("修改标注"),
            Self::Marks(_) => name!("标注"),
            Self::VectorMarks(_) => name!("矢量标注"),
            Self::Tone(_) => name!("色彩调整"),
            Self::Crop(_) => name!("裁剪"),
            Self::VectorCrop(_) => name!("矢量裁剪"),
            Self::CropTo { .. } => name!("定尺寸裁剪"),
            Self::Resize(..) => name!("调整尺寸"),
            Self::Fit(s) if s.circle => name!("圆形裁剪"),
            Self::Fit(_) => name!("调整构图"),
            Self::Sheet(_) => name!("照片排版"),
            Self::Transform(t) => match t {
                Transform::Half => name!("旋转 180°"),
                Transform::Left => name!("向左旋转"),
                Transform::Right => name!("向右旋转"),
                Transform::FlipH => name!("水平翻转"),
                Transform::FlipV => name!("垂直翻转"),
                Transform::Trim => name!("裁去透明边缘"),
            },
            Self::Warp(
                crate::geometry::Warp::Straighten(_, crate::geometry::BoundsMode::Expand),
                _,
            ) => name!("旋转"),
            Self::Warp(crate::geometry::Warp::Straighten(..), _) => name!("拉直"),
            Self::Warp(..) => name!("透视校正"),
            Self::Brush(b) if matches!(b.effect, Paint::Tone(_)) => name!("局部调色"),
            Self::Brush(b) if matches!(b.effect, Paint::Clone(_)) => name!("取样修补"),
            Self::Brush(_) => name!("局部画笔"),
            Self::Outside(_) => name!("处理选区外"),
            Self::FixedCover(_) => name!("定点遮盖"),
            Self::Region(_, p) | Self::Regions(_, p) => match p {
                Paint::Repair => name!("局部修补"),
                Paint::Clone(_) => name!("取样修补"),
                Paint::Tone(_) => name!("局部调色"),
                Paint::Mosaic(_) => name!("马赛克"),
                Paint::Blur(_) => name!("模糊"),
                Paint::Cover(Some(_)) => name!("实色遮盖"),
                Paint::Cover(None) => name!("擦除"),
            },
            Self::Frame(_) => name!("画布与背景"),
            Self::Outline(_) => name!("轮廓描边"),
            Self::Denoise(_) => name!("降噪"),
            Self::Duotone(_) => name!("双色调"),
            Self::Grade(_) => name!("参考调色"),
            Self::Poster(_) => name!("限定色板"),
            Self::Vignette(_) => name!("暗角"),
            Self::Sharpen(_) => name!("锐化"),
        }
    }
}
