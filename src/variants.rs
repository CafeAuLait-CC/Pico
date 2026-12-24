//! Render every variant from the same immutable document. Resampling the
//! previous output loses detail and would rasterize SVG before enlargement.
use crate::{
    edit::check_size,
    files::{self, Export, Format, Source},
    sizing::{Mode, Sizing},
};
use anyhow::{Context, Result, ensure};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Icon,
    LongEdge,
    Scale,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub edges: Vec<u32>,
    pub base: u32,
    pub fill: bool,
    pub nearest: bool,
    pub format: Format,
    pub quality: u8,
}
impl Default for Plan {
    fn default() -> Self {
        Self {
            kind: Kind::Icon,
            edges: vec![16, 32, 48, 64, 128, 256, 512],
            base: 320,
            fill: false,
            nearest: false,
            format: Format::Png,
            quality: 90,
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub name: String,
    pub sizing: Sizing,
}

impl Plan {
    pub fn switch(&mut self, kind: Kind) {
        self.kind = kind;
        self.edges = match kind {
            Kind::Icon => Self::default().edges,
            Kind::LongEdge => vec![320, 640, 1280],
            Kind::Scale => vec![1, 2, 3],
        };
    }
    pub fn add(&mut self, edge: u32) -> Result<()> {
        ensure!(self.edges.len() < 12, tr!("每次最多导出 12 种尺寸"));
        ensure!(!self.edges.contains(&edge), tr!("已添加此尺寸"));
        ensure!(
            (1..=if self.kind == Kind::Scale { 8 } else { 32768 }).contains(&edge),
            tr!("尺寸超出范围")
        );
        self.edges.push(edge);
        self.edges.sort_unstable();
        Ok(())
    }
    pub fn settings(&self) -> Export {
        Export {
            format: self.format,
            quality: self.quality,
            ..Default::default()
        }
    }
    pub fn target(&self, source: (u32, u32), name: &str, index: usize) -> Result<Target> {
        check_size(source)?;
        let (w, h) = source;
        let n = *self.edges.get(index).context(tr!("未选择尺寸"))?;
        ensure!(
            matches!(self.format, Format::Png | Format::WebP | Format::Jpeg),
            tr!("输出格式无效")
        );
        ensure!((1..=32768).contains(&n), tr!("尺寸超出范围"));
        let (mode, size) = match self.kind {
            Kind::Icon => (
                if self.fill {
                    Mode::Cover
                } else {
                    Mode::Contain
                },
                (n, n),
            ),
            Kind::LongEdge => {
                let edge = w.max(h);
                let f = |x: u32| ((x * n + edge / 2) / edge).max(1);
                (Mode::Proportional, (f(w), f(h)))
            }
            Kind::Scale => {
                ensure!(
                    (1..=8).contains(&n) && self.base > 0 && self.base <= 32768 / n,
                    tr!("倍率超出宽度上限")
                );
                let width = n * self.base;
                (
                    Mode::Proportional,
                    (width, ((h * width + w / 2) / w).max(1)),
                )
            }
        };
        check_size(size)?;
        let stem = Path::new(name)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .chars()
            .take(40)
            .collect::<String>();
        let stem = if stem.trim().is_empty() {
            "Pico"
        } else {
            &stem
        };
        let ext = self.format.ext();
        let name = match self.kind {
            Kind::Scale if n == 1 => format!("{stem}.{ext}"),
            Kind::Scale => format!("{stem}@{n}x.{ext}"),
            _ => format!("{stem}-{}x{}.{ext}", size.0, size.1),
        };
        let sizing = Sizing {
            mode,
            nearest: self.nearest,
            ..Sizing::new(size)
        };
        Ok(Target { name, sizing })
    }
    pub fn targets(&self, size: (u32, u32), name: &str) -> Result<Vec<Target>> {
        ensure!(
            (1..=12).contains(&self.edges.len()),
            tr!("请选择 1 至 12 种尺寸")
        );
        let mut result = vec![];
        for i in 0..self.edges.len() {
            let item = self.target(size, name, i)?;
            ensure!(!result.contains(&item), tr!("尺寸重复"));
            result.push(item);
        }
        Ok(result)
    }
    pub fn save(&self, src: &Source, name: &str, root: &Path) -> Result<(PathBuf, usize)> {
        self.save_with_progress(src, name, root, |_| true)
    }
    pub fn save_with_progress(
        &self,
        src: &Source,
        name: &str,
        root: &Path,
        progress: impl FnMut(usize) -> bool,
    ) -> Result<(PathBuf, usize)> {
        let items = self.targets(src.pixels.dimensions(), name)?;
        let settings = self.settings();
        files::save_series(root, name, tr!("多尺寸"), items, progress, |item| {
            let pixels = item.render(src)?;
            let bytes = settings
                .encode(&pixels.pixels)
                .with_context(|| trf!("无法编码 {}", item.name))?;
            Ok((item.name, bytes))
        })
    }
}
impl Target {
    pub fn render(&self, src: &Source) -> Result<Source> {
        let pixels = self
            .sizing
            .render(&src.pixels, src.svg.as_deref().map(Vec::as_slice))?;
        Ok(Source {
            pixels: Arc::new(pixels),
            svg: None,
        })
    }
}
