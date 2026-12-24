//! Split the current document into numbered files without resampling.
//! Grid boundaries are cumulative so the last tile absorbs any remainder.
mod gaps;
mod motion;
use crate::{
    edit::{Rect, check_size},
    files::{self, Export, Format},
};
use anyhow::{Result, ensure};
pub use gaps::Gaps;
use image::RgbaImage;
pub use motion::Strip;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Method {
    Grid,
    Height,
    Width,
    Free,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Slices {
    pub method: Method,
    pub rows: u32,
    pub cols: u32,
    pub gap: u32,
    pub margin: u32,
    pub length: u32,
    pub areas: Vec<Rect>,
    pub breaks: Vec<u32>,
    pub skipped: BTreeSet<usize>,
    pub format: Format,
    pub quality: u8,
}
impl Default for Slices {
    fn default() -> Self {
        Self {
            method: Method::Grid,
            rows: 3,
            cols: 3,
            gap: 0,
            margin: 0,
            length: 1080,
            areas: vec![],
            breaks: vec![],
            skipped: Default::default(),
            format: Format::Png,
            quality: 90,
        }
    }
}
impl Slices {
    pub fn tiles(&self, (w, h): (u32, u32)) -> Result<Vec<Rect>> {
        check_size((w, h))?;
        let (cols, rows) = match self.method {
            Method::Free => {
                ensure!(self.areas.len() <= 400, tr!("单次最多导出 400 张"));
                ensure!(
                    self.areas.iter().all(|r| r.w > 0
                        && r.h > 0
                        && r.x.saturating_add(r.w) <= w
                        && r.y.saturating_add(r.h) <= h),
                    tr!("选区超出图片边界")
                );
                return Ok(self.areas.clone());
            }
            Method::Grid => (self.cols, self.rows),
            Method::Height => {
                ensure!(self.length > 0, tr!("高度须大于零"));
                (1, h.div_ceil(self.length))
            }
            Method::Width => {
                ensure!(self.length > 0, tr!("宽度须大于零"));
                (w.div_ceil(self.length), 1)
            }
        };
        ensure!(
            (1..=w).contains(&cols) && (1..=h).contains(&rows),
            tr!("行列数超过图片尺寸")
        );
        ensure!(
            cols * rows <= 400,
            tr!("单次最多切分 400 张，请调整分割尺寸")
        );
        if self.method != Method::Grid && !self.breaks.is_empty() {
            let total = if self.method == Method::Width { w } else { h };
            ensure!(
                self.breaks.len() + 1 == (rows * cols) as usize
                    && self.breaks[0] > 0
                    && self.breaks.last().copied().unwrap() < total
                    && self.breaks.windows(2).all(|pair| pair[0] < pair[1]),
                tr!("请恢复默认分割线")
            );
        }
        let (gap, margin) = if self.method == Method::Grid {
            (self.gap, self.margin)
        } else {
            (0, 0)
        };
        let usable = |span: u32, n: u32| -> Result<u32> {
            let used = u64::from(gap) * u64::from(n - 1) + u64::from(margin) * 2;
            ensure!(
                used + u64::from(n) <= u64::from(span),
                tr!("间距或外边距过大，请留出切片空间")
            );
            Ok(span - used as u32)
        };
        let w = usable(w, cols)?;
        let h = usable(h, rows)?;
        let edge = |i: u32, n: u32, span: u32, fixed: bool| {
            if fixed {
                if !self.breaks.is_empty() && i > 0 && i < n {
                    self.breaks[i as usize - 1]
                } else {
                    i.saturating_mul(self.length).min(span)
                }
            } else {
                span * i / n
            }
        };
        let mut tiles = vec![];
        for row in 0..rows {
            let top = |j| edge(j, rows, h, self.method == Method::Height);
            for col in 0..cols {
                let left = |i| edge(i, cols, w, self.method == Method::Width);
                let x = left(col);
                let y = top(row);
                tiles.push(Rect {
                    x: x + margin + col * gap,
                    y: y + margin + row * gap,
                    w: left(col + 1) - x,
                    h: top(row + 1) - y,
                });
            }
        }
        Ok(tiles)
    }
    pub fn borders(&self, dim: (u32, u32)) -> Result<Vec<u32>> {
        ensure!(
            matches!(self.method, Method::Height | Method::Width),
            tr!("仅支持按宽度或高度切分")
        );
        Ok(self
            .tiles(dim)?
            .iter()
            .skip(1)
            .map(|r| {
                if self.method == Method::Width {
                    r.x
                } else {
                    r.y
                }
            })
            .collect())
    }
    pub fn move_border(&mut self, dim: (u32, u32), i: usize, p: u32) {
        let Ok(mut borders) = self.borders(dim) else {
            return;
        };
        if i >= borders.len() {
            return;
        }
        let lo = if i == 0 { 0 } else { borders[i - 1] };
        let hi = borders
            .get(i + 1)
            .copied()
            .unwrap_or(if self.method == Method::Width {
                dim.0
            } else {
                dim.1
            });
        borders[i] = p.clamp(lo + 1, hi - 1);
        self.breaks = borders;
    }
    /// Move cuts to the nearest four-line flat band if one exists. Search
    /// no more than a quarter of the shorter neighboring strip so two cuts
    /// cannot converge, even after manual placement.
    pub fn snap(&self, src: &RgbaImage) -> Result<Vec<u32>> {
        let vertical = self.method == Method::Width;
        let (w, h) = src.dimensions();
        let (end, span) = if vertical { (w, h) } else { (h, w) };
        let borders = self.borders((w, h))?;
        let pixel = |a, b| {
            let [r, g, b, alpha] = if vertical { src[(a, b)] } else { src[(b, a)] }.0;
            let premul = |c: u8| ((u16::from(c) * u16::from(alpha) + 127) / 255) as u8;
            [premul(r), premul(g), premul(b), alpha]
        };
        let blank = |at: u32| {
            if at < 2 || at + 2 > end {
                return false;
            }
            let reference = pixel(at, 0);
            (at - 2..at + 2).all(|line| {
                (0..span).all(|x| {
                    pixel(line, x)
                        .into_iter()
                        .zip(reference)
                        .all(|(a, b)| a.abs_diff(b) <= 12)
                })
            })
        };
        Ok(borders
            .iter()
            .enumerate()
            .map(|(i, &p)| {
                let lo = if i == 0 { 0 } else { borders[i - 1] };
                let hi = borders.get(i + 1).copied().unwrap_or(end);
                let radius = ((hi - p).min(p - lo) / 4).min(120);
                (0..=radius)
                    .flat_map(|d| [p - d, p + d])
                    .find(|&at| blank(at))
                    .unwrap_or(p)
            })
            .collect())
    }
    pub fn save(&self, src: &RgbaImage, root: &Path, name: &str) -> Result<(PathBuf, usize)> {
        self.save_with_progress(src, root, name, |_| true)
    }
    pub fn save_with_progress(
        &self,
        src: &RgbaImage,
        root: &Path,
        name: &str,
        progress: impl FnMut(usize) -> bool,
    ) -> Result<(PathBuf, usize)> {
        let tiles = self.tiles(src.dimensions())?;
        self.write_tiles(tiles, root, name, progress, |r| r.crop(src))
    }
    pub fn png_tiles(&self, source: &files::LongPng) -> Result<Vec<Rect>> {
        ensure!(self.method == Method::Height, tr!("原图分页需要按高度分割"));
        let (w, h) = source.original();
        let preview = source.preview().dimensions();
        // Round absolute boundaries, never individual heights. All adjacent
        // pages share an identical endpoint even for non-integral factors.
        let map = |y: u32| {
            ((u64::from(y) * u64::from(h) + u64::from(preview.1) / 2) / u64::from(preview.1)) as u32
        };
        let mut tiles = self.tiles(preview)?;
        for r in &mut tiles {
            let start = map(r.y);
            *r = Rect {
                x: 0,
                y: start,
                w,
                h: map(r.y + r.h) - start,
            };
        }

        Ok(tiles)
    }
    pub fn save_png_strips(
        &self,
        source: &files::LongPng,
        root: &Path,
        progress: impl FnMut(usize) -> bool,
    ) -> Result<(PathBuf, usize)> {
        let mut rows = source.rows()?;
        let name = source
            .path()
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        self.write_tiles(self.png_tiles(source)?, root, &name, progress, |r| {
            rows.strip(r.y, r.h)
        })
    }
    fn write_tiles(
        &self,
        tiles: Vec<Rect>,
        root: &Path,
        name: &str,
        progress: impl FnMut(usize) -> bool,
        mut extract: impl FnMut(Rect) -> Result<RgbaImage>,
    ) -> Result<(PathBuf, usize)> {
        ensure!(
            matches!(self.format, Format::Png | Format::WebP | Format::Jpeg),
            tr!("不支持此切片格式")
        );
        ensure!(
            tiles
                .iter()
                .enumerate()
                .any(|(i, _)| !self.skipped.contains(&i)),
            tr!("请选择要导出的区域")
        );
        let export = Export {
            format: self.format,
            quality: self.quality,
            ..Default::default()
        };
        let selected = tiles
            .into_iter()
            .enumerate()
            .filter(|(i, _)| !self.skipped.contains(i));
        files::save_series(root, name, tr!("切片"), selected, progress, |(i, r)| {
            Ok((
                format!("{:03}.{}", i + 1, self.format.ext()),
                export.encode(&extract(r)?)?,
            ))
        })
    }
}
