//! Separate visible islands in a transparent image. Keep a one-byte label
//! map so nested outlines never leak each other's pixels when cropped.
use crate::{
    edit::{Rect, check_size},
    files,
    mask::{Scope, visit_reusing},
};
use anyhow::{Context, Result, ensure};
use image::{Rgba, RgbaImage};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Clone)]
pub struct Pieces {
    pixels: Arc<RgbaImage>,
    labels: Arc<Vec<u8>>,
    groups: Vec<u8>,
    boxes: Vec<Rect>,
}
impl Pieces {
    pub fn scan(pixels: Arc<RgbaImage>) -> Result<Self> {
        let dim = pixels.dimensions();
        check_size(dim)?;
        let (w, h) = dim;
        let mut labels: Vec<_> = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| if p[3] == 0 { 0 } else { 255u8 })
            .collect();
        let mut boxes = Vec::new();
        let mut queue = VecDeque::new();
        for i in 0..labels.len() {
            if labels[i] != 255 {
                continue;
            }
            ensure!(
                boxes.len() < 250,
                tr!("独立图形超过 250 个，请提高透明阈值或去除小块")
            );
            let id = (boxes.len() + 1) as u8;
            let first = Scope::Point(i as u32 % w, i as u32 / w);
            let (mut x, mut y, mut right, mut bottom) = (w, h, 0, 0);
            visit_reusing(
                dim,
                first,
                &[],
                &mut queue,
                |i| {
                    if labels[i] != 255 {
                        return false;
                    }
                    labels[i] = id;
                    true
                },
                |j, start, end| {
                    x = x.min(start as u32);
                    y = y.min(j as u32);
                    right = right.max(end as u32);
                    bottom = bottom.max(j as u32 + 1);
                },
            );
            boxes.push(Rect {
                x,
                y,
                w: right - x,
                h: bottom - y,
            });
        }
        ensure!(
            !boxes.is_empty(),
            tr!("没有可见图形，请降低透明阈值或去小块的像素数")
        );
        Ok(Self {
            pixels,
            labels: Arc::new(labels),
            groups: (0..=boxes.len() as u8).collect(),
            boxes,
        })
    }
    pub fn bounds(&self) -> &[Rect] {
        &self.boxes
    }
    pub fn hit(&self, x: u32, y: u32) -> Option<usize> {
        if x >= self.pixels.width() || y >= self.pixels.height() {
            return None;
        }
        let id = self.labels[(y * self.pixels.width() + x) as usize];
        self.groups[id as usize].checked_sub(1).map(usize::from)
    }
    /// Remap at most 250 labels, sharing the image and ownership map with
    /// every undo step. Group order follows the earliest member.
    pub fn grouped(&self, indices: &[usize]) -> Result<(Self, usize)> {
        let &first = indices.iter().min().context(tr!("请先选择图形"))?;
        ensure!(
            indices.iter().all(|&i| i < self.boxes.len()),
            tr!("图形编号超出范围")
        );
        let mut boxes = Vec::new();
        let mut remap = vec![0; self.boxes.len() + 1];
        for (i, &r) in self.boxes.iter().enumerate() {
            if i != first && indices.contains(&i) {
                let prior: &mut Rect = &mut boxes[first];
                let (right, bottom) = (
                    (prior.x + prior.w).max(r.x + r.w),
                    (prior.y + prior.h).max(r.y + r.h),
                );
                prior.x = prior.x.min(r.x);
                prior.y = prior.y.min(r.y);
                prior.w = right - prior.x;
                prior.h = bottom - prior.y;
                remap[i + 1] = (first + 1) as u8;
            } else {
                boxes.push(r);
                remap[i + 1] = boxes.len() as u8;
            }
        }
        let groups = self
            .groups
            .iter()
            .map(|&label| remap[label as usize])
            .collect();
        Ok((
            Self {
                groups,
                boxes,
                pixels: self.pixels.clone(),
                labels: self.labels.clone(),
            },
            first,
        ))
    }
    pub fn extract(&self, index: usize) -> Result<files::Source> {
        let r = self.boxes.get(index).context(tr!("图形编号超出范围"))?;
        let w = self.pixels.width();
        let pixels = RgbaImage::from_fn(r.w, r.h, |x, y| {
            let at = (r.x + x, r.y + y);
            if self.groups[self.labels[(at.1 * w + at.0) as usize] as usize] as usize == index + 1 {
                self.pixels[at]
            } else {
                Rgba([0; 4])
            }
        });
        Ok(files::Source {
            pixels: pixels.into(),
            svg: None,
        })
    }
    pub fn save(&self, root: &Path, name: &str) -> Result<PathBuf> {
        self.save_with_progress(root, name, |_| true)
            .map(|(path, _)| path)
    }
    pub fn save_with_progress(
        &self,
        root: &Path,
        name: &str,
        progress: impl FnMut(usize) -> bool,
    ) -> Result<(PathBuf, usize)> {
        let sum: u64 = self.boxes.iter().map(|r| r.w as u64 * r.h as u64).sum();
        ensure!(sum <= 256_000_000, tr!("图形外框重叠过多，请先分区裁剪"));
        files::save_series(
            root,
            name,
            tr!("图形"),
            0..self.boxes.len(),
            progress,
            |i| {
                let pixels = self.extract(i)?.pixels;
                Ok((
                    format!("{:03}.png", i + 1),
                    files::Export::default().encode(&pixels)?,
                ))
            },
        )
    }
}
