//! Stateless, sequential batch processing. Each successful output is committed
//! separately, so one corrupt input cannot roll back other images.
mod adjustment;
mod crop;
pub mod duplicates;
pub mod similar;
pub use crop::{Crop, Placement};
mod margins;
mod naming;
mod recipe;
use crate::{
    edit::Edit,
    files::{self, Export},
    mask::{self, Key, Scope},
};
pub use adjustment::{Adjustment, Cover};
use anyhow::{Context, Result, ensure};
pub use margins::Margins;
pub use naming::Naming;
pub use recipe::Recipe;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Background {
    #[default]
    Keep,
    Auto,
    Vector,
    #[cfg(target_os = "macos")]
    Subject,
    #[cfg(target_os = "macos")]
    Detect(Key),
    Custom(Key),
}

impl Background {
    pub fn parameters(self) -> Option<Key> {
        match self {
            Self::Custom(k) => Some(k),
            #[cfg(target_os = "macos")]
            Self::Detect(k) => Some(k),
            _ => None,
        }
    }
    /// Capture only portable controls. Subject pixels and correction paths
    /// belong to the current document. Run detection anew on every input.
    pub fn capture(edit: &Edit) -> Option<Self> {
        match edit {
            Edit::Key(k) if !matches!(k.scope, Scope::Point(..)) => Some(Self::Custom(*k)),
            #[cfg(target_os = "macos")]
            Edit::Refine(k, r) if matches!(r.seed, crate::refine::Seed::Subject(_)) => {
                Some(Self::Detect(*k))
            }
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Axis {
    #[default]
    Long,
    Short,
    Width,
    Height,
}
impl Axis {
    /// Resolve after trimming. Refuse impossible panoramas before allocation.
    pub fn dimensions(self, (w, h): (u32, u32), target: u32, enlarge: bool) -> Result<(u32, u32)> {
        crate::edit::check_size((w, h))?;
        ensure!((1..=32768).contains(&target), tr!("无效的缩放尺寸"));
        let edge = match self {
            Self::Long => w.max(h),
            Self::Short => w.min(h),
            Self::Width => w,
            Self::Height => h,
        };
        if edge == target || (!enlarge && edge < target) {
            return Ok((w, h));
        }
        let scale = |n: u32| ((n * target + edge / 2) / edge).max(1);
        let dim = (scale(w), scale(h));
        crate::edit::check_size(dim)
            .with_context(|| trf!("等比缩放后为 {} × {}，请降低目标尺寸", dim.0, dim.1))?;
        Ok(dim)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    #[serde(default)]
    pub direction: crate::scan::Direction,
    #[serde(default)]
    pub level_text: bool,
    #[serde(default)]
    pub scan: crate::scan::Scan,
    pub export: Export,
    pub max_side: Option<u32>,
    #[serde(default)]
    pub axis: Axis,
    #[serde(default)]
    pub enlarge: bool,
    pub fit: Option<crate::sizing::Sizing>,
    #[serde(default)]
    pub matte: Option<mask::Color>,
    pub background: Background,
    pub trim: bool,
    #[serde(default)]
    pub margins: Margins,
    pub crop: Option<Crop>,
}

#[derive(Clone, Debug)]
pub struct Output {
    pub path: PathBuf,
    pub size: usize,
    pub dimensions: Option<(u32, u32)>,
    pub removed: Option<usize>,
    pub compression: Option<crate::compress::CompressionInfo>,
}

impl Plan {
    fn single_size(&self) -> bool {
        !matches!(
            self.export.format,
            files::Format::Ico | files::Format::Icns | files::Format::Pdf
        )
    }
    /// A cheap projection for queue rows. Never estimate from content
    /// when a later operation requires knowing the actual pixel values.
    pub fn projected_size<'a>(
        &self,
        mut dim: (u32, u32),
        steps: impl IntoIterator<Item = &'a Adjustment>,
    ) -> Result<Option<(u32, u32)>> {
        if !self.single_size() || self.export.may_shrink() {
            return Ok(None);
        }
        crate::edit::check_size(dim)?;
        for step in steps {
            let Some(next) = step.dimensions(dim)? else {
                return Ok(None);
            };
            dim = next;
        }
        if let Some(crop) = self.crop {
            let r = crop.resolve(dim)?;
            dim = (r.w, r.h);
        }
        dim = self.direction.dimensions(dim);
        if let Some(fit) = self.fit {
            crate::edit::check_size(fit.size)?;
            return Ok(Some(fit.size));
        }
        if self.trim || self.level_text {
            return Ok(None);
        }
        if let Some(target) = self.max_side {
            dim = self.axis.dimensions(dim, target, self.enlarge)?;
        }
        Ok(Some(dim))
    }
    pub fn convert(self, input: &Path) -> Result<Vec<u8>> {
        self.export
            .encode_source(&self.process(input, &[], None)?)
            .map(|file| file.data)
    }
    pub fn process(
        self,
        input: &Path,
        steps: &[Adjustment],
        stamp: Option<&crate::stamp::Stamp>,
    ) -> Result<files::Source> {
        self.process_source(files::open(input)?, steps, stamp)
    }
    pub fn process_source(
        self,
        mut src: files::Source,
        steps: &[Adjustment],
        stamp: Option<&crate::stamp::Stamp>,
    ) -> Result<files::Source> {
        for (i, step) in steps.iter().enumerate() {
            src = step
                .apply(&src)
                .with_context(|| trf!("第 {} 步「{}」失败", i + 1, step.label()))?;
        }
        if let Some(crop) = self.crop {
            let area = crop.resolve(src.pixels.dimensions())?;
            src = src.edited(Edit::Crop(area))?;
        }
        src = crate::scan::Correction {
            direction: self.direction,
            level_text: self.level_text,
            scan: self.scan,
        }
        .apply(src)?;
        let key = match self.background {
            Background::Keep => None,
            Background::Vector => {
                src = crate::vector::Repaint::without_background(&src)?;
                None
            }
            Background::Auto => Some(mask::background(&src.pixels)?),
            #[cfg(target_os = "macos")]
            Background::Detect(key) => {
                let seed = crate::refine::Seed::Subject(std::sync::Arc::new(
                    crate::subject::background(&src.pixels)?,
                ));
                src = src.edited(Edit::Refine(
                    key,
                    crate::refine::Refinement {
                        seed,
                        ..Default::default()
                    },
                ))?;
                None
            }
            #[cfg(target_os = "macos")]
            Background::Subject => {
                let mask = crate::subject::background(&src.pixels)?;
                let pixels = std::sync::Arc::make_mut(&mut src.pixels);
                for (pixel, &weight) in pixels.pixels_mut().zip(mask.iter()) {
                    pixel[3] = ((u32::from(pixel[3]) * u32::from(255 - weight) + 127) / 255) as u8;
                }
                src.svg = None;
                None
            }
            Background::Custom(key) => {
                ensure!(
                    !matches!(key.scope, Scope::Point(..)),
                    tr!("指定取样点不适用于批量处理")
                );
                Some(key)
            }
        };
        if let Some(k) = key {
            src = src.edited(Edit::Key(k))?;
        }
        if self.background != Background::Keep {
            ensure!(
                src.pixels.pixels().any(|p| p[3] != 0),
                tr!("处理结果完全透明，已跳过")
            )
        }
        if self.trim {
            src = self.margins.apply(src, self.export)?;
        }
        if let Some(fit) = self.fit {
            ensure!(
                matches!(
                    fit.mode,
                    crate::sizing::Mode::Cover | crate::sizing::Mode::Contain
                ),
                tr!("请选择铺满或留边")
            );
            src = src.edited(Edit::Fit(fit))?;
        } else if let Some(limit) = self.max_side {
            let size = src.pixels.dimensions();
            let dim = self.axis.dimensions(size, limit, self.enlarge)?;
            if dim != size {
                src = src.edited(Edit::Resize(dim, false))?;
            }
        }
        if let Some(color) = self.matte {
            src = src.edited(Edit::Frame(crate::frame::Frame {
                background: Some(color),
                ..Default::default()
            }))?;
        }
        if let Some(mark) = stamp {
            src.pixels = std::sync::Arc::new(mark.apply(&src.pixels)?);
            src.svg = None;
        }
        Ok(src)
    }
    pub fn run(self, input: &Path, dir: &Path) -> Result<Output> {
        self.run_stamped(input, dir, None)
    }
    pub fn run_stamped(
        self,
        input: &Path,
        dir: &Path,
        stamp: Option<&crate::stamp::Stamp>,
    ) -> Result<Output> {
        self.run_with(input, dir, &[], stamp)
    }
    pub fn run_with(
        self,
        input: &Path,
        dir: &Path,
        steps: &[Adjustment],
        stamp: Option<&crate::stamp::Stamp>,
    ) -> Result<Output> {
        self.run_named(input, dir, steps, stamp, &Naming::default(), 0)
    }
    pub fn run_named(
        self,
        input: &Path,
        dir: &Path,
        steps: &[Adjustment],
        stamp: Option<&crate::stamp::Stamp>,
        naming: &Naming,
        index: usize,
    ) -> Result<Output> {
        ensure!(dir.is_dir(), tr!("无效的输出目录"));
        let stem = naming.stem(input, index)?;
        let stamp = stamp
            .map(|s| naming.watermark(s, input, index))
            .transpose()?;
        let src = self.process(input, steps, stamp.as_ref())?;
        let files::Encoded {
            data: bytes,
            compression,
        } = self.export.encode_source(&src)?;
        let dimensions = self
            .single_size()
            .then(|| compression.map_or(src.pixels.dimensions(), |c| c.size));
        let mut output = store(dir, &stem, self.export.format, bytes, compression, None)?;
        output.dimensions = dimensions;
        Ok(output)
    }
}

/// Copy the original compressed pixels, bypassing the entire conversion plan.
pub fn clean_named(input: &Path, dir: &Path, naming: &Naming, index: usize) -> Result<Output> {
    ensure!(dir.is_dir(), tr!("无效的输出目录"));
    let stem = naming.stem(input, index)?;
    let result = crate::cleanup::read(input)?;
    let removed = result.original.saturating_sub(result.bytes.len());
    store(dir, &stem, result.format, result.bytes, None, Some(removed))
}

fn store(
    dir: &Path,
    stem: &str,
    format: files::Format,
    bytes: Vec<u8>,
    compression: Option<crate::compress::CompressionInfo>,
    removed: Option<usize>,
) -> Result<Output> {
    Ok(Output {
        path: files::save_numbered(dir, stem, format, &bytes)?,
        size: bytes.len(),
        dimensions: None,
        removed,
        compression,
    })
}

/// Compare number runs by value without parsing a machine-sized integer.
/// The original spelling breaks ties so page2 precedes page02.
pub fn name_order(a: &Path, b: &Path) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let name = |p: &Path| {
        p.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase()
    };
    let (a, b) = (name(a), name(b));
    let (mut left, mut right) = (a.as_bytes(), b.as_bytes());
    let mut tie = Ordering::Equal;
    while !left.is_empty() && !right.is_empty() {
        if left[0].is_ascii_digit() && right[0].is_ascii_digit() {
            let count = |x: &[u8]| x.iter().take_while(|v| v.is_ascii_digit()).count();
            let (x, y) = (count(left), count(right));
            let (l, r) = (&left[..x], &right[..y]);
            let significant = |s: &[u8]| s.iter().take_while(|v| **v == b'0').count();
            let (l, r) = (&l[significant(l)..], &r[significant(r)..]);
            let ord = l.len().cmp(&r.len()).then_with(|| l.cmp(r));
            if ord != Ordering::Equal {
                return ord;
            }
            tie = tie.then(x.cmp(&y));
            (left, right) = (&left[x..], &right[y..]);
        } else {
            let ord = left[0].cmp(&right[0]);
            if ord != Ordering::Equal {
                return ord;
            }
            (left, right) = (&left[1..], &right[1..]);
        }
    }
    left.len().cmp(&right.len()).then(tie)
}

pub mod folders;
pub use folders::{Inputs, expand};
