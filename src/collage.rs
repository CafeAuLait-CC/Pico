//! The thumbnail preview and the final full resolution collage use the same
//! integer layout. Only one full-resolution input needs to be decoded at a time.
use crate::{
    edit::{Edit, Rect, check_size},
    files::{self, Source},
    mask::Color,
};
use anyhow::{Context, Result, ensure};
use image::{Rgba, RgbaImage};
use std::{path::PathBuf, sync::Arc};

mod legend;
mod rows;
pub use legend::{Legend, Strip};
pub type Size = (u32, u32);
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Layout {
    #[default]
    Vertical,
    Horizontal,
    Grid,
    Justified,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Collage {
    pub layout: Layout,
    pub legend: Legend,
    /// Width of a vertical stack, height of a horizontal strip, or side of
    /// a square grid cell. Justified uses the total width including margins.
    pub edge: Option<u32>,
    pub columns: u32,
    pub gap: u32,
    /// Radius as a percentage of the shorter side of each photo.
    pub rounding: u8,
    pub margin: bool,
    pub fill: bool,
    pub background: Option<Color>,
}
impl Default for Collage {
    fn default() -> Self {
        Self {
            layout: Layout::Vertical,
            legend: Legend::Off,
            edge: None,
            columns: 3,
            gap: 0,
            rounding: 0,
            margin: false,
            fill: false,
            background: Some([255; 3]),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Tile {
    pub input: Size,
    pub crop: Option<Rect>,
    pub dest: Rect,
    pub strip: Option<Strip>,
}
#[derive(Debug)]
pub struct Sheet {
    pub size: Size,
    pub tiles: Vec<Tile>,
    pub rounding: u8,
    pub background: Option<Color>,
}

pub fn scaled(n: u32, edge: u32, base: u32) -> u32 {
    ((n * edge + base / 2) / base).max(1)
}

impl Collage {
    fn caption_color(&self) -> Color {
        match self.background {
            Some([r, g, b]) if (r as u32) * 3 + (g as u32) * 6 + (b as u32) < 1200 => [245; 3],
            _ => [35; 3],
        }
    }
    pub fn arrange(&self, sizes: &[Size]) -> Result<Sheet> {
        use Layout::*;
        ensure!(
            (1..=128).contains(&sizes.len()),
            tr!("一次可拼接 1 至 128 张图片")
        );
        ensure!(
            (1..=12).contains(&self.columns) && self.gap <= 1024,
            tr!("列数或间距超出范围")
        );
        ensure!(self.rounding <= 50, tr!("图片圆角应在 0% 到 50% 之间"));
        for &size in sizes {
            check_size(size)?
        }
        if self.layout == Justified {
            return self.justified(sizes);
        }
        let first = sizes[0];
        let edge = self.edge.unwrap_or(match self.layout {
            Vertical => first.0,
            Horizontal => first.1,
            Justified => unreachable!(),
            Grid => first.0.max(first.1).min(640),
        });
        ensure!((1..=32768).contains(&edge), tr!("请缩小拼接尺寸"));
        let gap = self.gap;
        let margin = if self.margin { gap } else { 0 };
        let count = sizes.len() as u32;
        let cols = self.columns.min(count);
        let stride = edge + gap;
        let labelled = self.layout == Grid && self.legend != Legend::Off;
        ensure!(
            !labelled || edge >= 96,
            tr!("显示题注时，请将方格边长调至至少 96 像素")
        );
        let em = edge.div_ceil(16).max(10);
        let strip_height = if labelled { 2 * em } else { 0 };
        let row_stride = stride + strip_height;
        let color = self.caption_color();
        let mut tiles = Vec::with_capacity(sizes.len());
        let mut cursor = margin;
        for (i, &(w, h)) in sizes.iter().enumerate() {
            let i = i as u32;
            let mut crop = None;
            let mut strip = None;
            let dest = match self.layout {
                Vertical => {
                    let height = scaled(h, edge, w);
                    let y = cursor;
                    cursor += height + gap;
                    Rect {
                        x: margin,
                        y,
                        w: edge,
                        h: height,
                    }
                }
                Horizontal => {
                    let width = scaled(w, edge, h);
                    let x = cursor;
                    cursor += width + gap;
                    Rect {
                        x,
                        y: margin,
                        w: width,
                        h: edge,
                    }
                }
                Justified => unreachable!(),
                Grid => {
                    let x = margin + i % cols * stride;
                    let y = margin + i / cols * row_stride;
                    if labelled {
                        strip = Some(Strip {
                            area: Rect {
                                x,
                                y: y + edge,
                                w: edge,
                                h: strip_height,
                            },
                            style: self.legend,
                            em,
                            color,
                        });
                    }
                    if self.fill {
                        let side = w.min(h);
                        if w != h {
                            crop = Some(Rect {
                                x: (w - side) / 2,
                                y: (h - side) / 2,
                                w: side,
                                h: side,
                            })
                        }
                        Rect {
                            x,
                            y,
                            w: edge,
                            h: edge,
                        }
                    } else {
                        let dw = scaled(w, edge, w.max(h));
                        let dh = scaled(h, edge, w.max(h));
                        Rect {
                            x: x + (edge - dw) / 2,
                            y: y + (edge - dh) / 2,
                            w: dw,
                            h: dh,
                        }
                    }
                }
            };
            ensure!(
                cursor <= 32768 + gap,
                tr!("拼图过长，请缩小尺寸或减少图片数量")
            );
            tiles.push(Tile {
                input: (w, h),
                crop,
                dest,
                strip,
            });
        }
        let border = margin * 2;
        let size = match self.layout {
            Vertical => (edge + border, cursor - gap + margin),
            Horizontal => (cursor - gap + margin, edge + border),
            Justified => unreachable!(),
            Grid => (
                cols * stride - gap + border,
                count.div_ceil(cols) * row_stride - gap + border,
            ),
        };
        check_size(size).context(tr!("拼图过大，请缩小尺寸"))?;
        Ok(Sheet {
            size,
            tiles,
            rounding: self.rounding,
            background: self.background,
        })
    }
}
impl Sheet {
    pub fn radius(rounding: u8, w: u32, h: u32) -> f32 {
        w.min(h) as f32 * f32::from(rounding.min(50)) / 100.
    }
    pub fn render(
        &self,
        paths: &[PathBuf],
        mut progress: impl FnMut(usize) -> bool,
    ) -> Result<Source> {
        ensure!(paths.len() == self.tiles.len(), tr!("文件列表已更改"));
        check_size(self.size)?;
        let bg = self
            .background
            .map_or(Rgba([0; 4]), |[r, g, b]| Rgba([r, g, b, 255]));
        let mut dst = RgbaImage::from_pixel(self.size.0, self.size.1, bg);
        for (i, (path, tile)) in paths.iter().zip(&self.tiles).enumerate() {
            ensure!(progress(i), tr!("已停止拼接"));
            let mut src = files::open(path).with_context(|| trf!("无法打开 {}", path.display()))?;
            ensure!(
                src.pixels.dimensions() == tile.input,
                trf!("图片已发生变化，请重新添加 {}", path.display())
            );
            if let Some(crop) = tile.crop {
                src = src.edited(Edit::Crop(crop))?
            }
            let Rect { x, y, w, h } = tile.dest;
            if (w, h) != src.pixels.dimensions() {
                src = src.edited(Edit::Resize((w, h), false))?
            }
            if self.rounding == 0 {
                crate::composite::overlay(&mut dst, src.pixels.as_ref(), x.into(), y.into());
            } else {
                crate::frame::rounded_tile(
                    &mut dst,
                    &src.pixels,
                    (x, y),
                    Self::radius(self.rounding, w, h),
                );
            }
            if let Some(strip) = tile.strip {
                let caption = strip.raster(&strip.text(path, i, paths.len()))?;
                crate::composite::overlay(
                    &mut dst,
                    &caption,
                    strip.area.x.into(),
                    strip.area.y.into(),
                );
            }
        }
        Ok(Source {
            pixels: Arc::new(dst),
            svg: None,
        })
    }
}
