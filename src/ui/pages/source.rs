use super::*;
use pico::{frames::Navigator, pdf_input::Pdf};
use std::{ops::RangeInclusive, path::Path};

#[derive(Clone)]
pub(super) enum Book {
    Pdf(Pdf),
    Frames(Navigator),
}
impl Book {
    pub fn frames(&self) -> bool {
        matches!(self, Self::Frames(_))
    }
    pub fn count(&self) -> usize {
        match self {
            Self::Pdf(p) => p.count(),
            Self::Frames(f) => f.file().count(),
        }
    }
    pub fn title(&self) -> String {
        match self {
            Self::Pdf(p) => format!("{}.pdf", p.name),
            Self::Frames(f) => f.file().name.clone(),
        }
    }
    pub fn name(&self, i: usize) -> String {
        match self {
            Self::Pdf(p) => format!("{}-{i:03}.png", p.name),
            Self::Frames(f) => {
                let stem = Path::new(&f.file().name)
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy();
                format!("{stem}-{i:04}.png")
            }
        }
    }
    pub fn preview(
        &self,
        i: usize,
        opts: Options,
        cancel: Arc<AtomicBool>,
        effect: Option<&FrameEffect>,
    ) -> anyhow::Result<Page> {
        Ok(match self {
            Self::Pdf(p) => {
                let preview = p.page(i, opts, true)?;
                Page {
                    gif: Default::default(),
                    texture: tasks::texture(&preview.image),
                    size: preview.size,
                    still: None,
                }
            }
            Self::Frames(f) => {
                let still = f.get(i, cancel)?;
                Page::frame(still, effect)?
            }
        })
    }
    pub fn pixels(
        &self,
        i: usize,
        opts: Options,
        still: Option<Arc<pico::frames::Still>>,
    ) -> anyhow::Result<RgbaImage> {
        Ok(match self {
            Self::Pdf(p) => p.page(i, opts, false)?.image,
            Self::Frames(_) => still
                .ok_or_else(|| anyhow::anyhow!(tr!("当前帧未载入")))?
                .image
                .clone(),
        })
    }
    pub fn export(
        &self,
        root: &Path,
        range: RangeInclusive<usize>,
        step: usize,
        opts: Options,
        format: Format,
        progress: impl FnMut(usize) -> bool,
    ) -> anyhow::Result<(PathBuf, usize)> {
        match self {
            Self::Pdf(p) => p.export(root, range, opts, format, progress),
            Self::Frames(f) => f.file().export(root, range, step, format, progress),
        }
    }
}
