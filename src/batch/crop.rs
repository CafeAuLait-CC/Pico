//! Explicitly opt in to reusing a selection across files. Fixed coordinates
//! are never silently clamped when a smaller input can't contain the box.
use crate::edit::{Rect, check_size};
use anyhow::{Result, ensure};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Placement {
    Relative,
    Fixed,
    Insets,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Crop {
    pub template: (u32, u32),
    pub rect: Rect,
    pub mode: Placement,
}

impl Crop {
    pub fn resolve(self, size: (u32, u32)) -> Result<Rect> {
        check_size(size)?;
        check_size(self.template)?;
        let (w, h) = size;
        let (tw, th) = self.template;
        let Rect {
            x,
            y,
            w: width,
            h: height,
        } = self.rect;
        ensure!(
            width > 0
                && height > 0
                && x.saturating_add(width) <= tw
                && y.saturating_add(height) <= th,
            tr!("裁剪框不在样图内")
        );
        Ok(match self.mode {
            Placement::Relative => {
                // Round paired edges rather than widths, and keep one pixel
                // even for a thin edge selection on a much smaller input.
                let scale = |p: u32, len: u32, src: u32, dst: u32| {
                    let project = |edge: u32| (edge * dst + src / 2) / src;
                    let a = project(p).min(dst - 1);
                    let b = project(p + len).max(a + 1);
                    (a, b - a)
                };
                let (x, w) = scale(x, width, tw, w);
                let (y, h) = scale(y, height, th, h);
                Rect { x, y, w, h }
            }
            Placement::Fixed => {
                ensure!(
                    x + width <= w && y + height <= h,
                    trf!("图片 {w} × {h} 太小，无法容纳固定裁剪框")
                );
                self.rect
            }
            Placement::Insets => {
                let dx = tw - width;
                let dy = th - height;
                ensure!(
                    w > dx && h > dy,
                    trf!("图片 {w} × {h} 太小，裁去边缘后没有剩余内容")
                );
                Rect {
                    x,
                    y,
                    w: w - dx,
                    h: h - dy,
                }
            }
        })
    }
}
