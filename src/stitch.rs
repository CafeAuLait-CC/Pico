//! Axis-aligned screenshot stitching. Score possible suffix/prefix matches in the
//! scrolling area, ignoring edge scrollbars. Ambiguous offsets stay at zero.
use crate::{
    collage::{Collage, Layout, Sheet, Size},
    edit::{Rect, check_size},
    files,
};
use anyhow::{Context, Result, ensure};
use image::RgbaImage;
use std::path::PathBuf;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stitch {
    pub horizontal: bool,
    /// Sizes of the top and bottom bars, or left and right bars when horizontal.
    pub header: u32,
    pub footer: u32,
    // Extra pixels to remove from images 2..=n after excluding fixed bars.
    pub overlaps: Vec<u32>,
}

impl Stitch {
    /// Treat the scrolling dimension as y. Map coordinates at read and crop
    /// boundaries so horizontal inputs never require rotated pixel buffers.
    fn axes(&self, (x, y): Size) -> Size {
        if self.horizontal { (y, x) } else { (x, y) }
    }
    fn match_edge(&self, w: u32, other: u32) -> Result<()> {
        ensure!(
            w == other,
            "{}",
            if self.horizontal {
                tr!("请使用高度相同的截图")
            } else {
                tr!("请使用宽度相同的截图")
            }
        );
        Ok(())
    }
    pub fn layout(&self) -> Layout {
        if self.horizontal {
            Layout::Horizontal
        } else {
            Layout::Vertical
        }
    }
    fn content(&self, size: Size) -> Result<u32> {
        check_size(size)?;
        let h = size
            .1
            .saturating_sub(self.header)
            .saturating_sub(self.footer);
        ensure!(h > 0, tr!("固定栏超出图片范围"));
        Ok(h)
    }
    pub fn arrange(&self, mut design: Collage, sizes: &[Size]) -> Result<Sheet> {
        ensure!(
            (2..=128).contains(&sizes.len()),
            tr!("长截图需要 2 至 128 张图片")
        );
        ensure!(
            self.overlaps.is_empty() || self.overlaps.len() + 1 == sizes.len(),
            tr!("列表已更改，请重新识别")
        );
        design.layout = self.layout();
        let mut parts = vec![];
        let mut crops = vec![];
        let mut prev = 0;
        for (i, &size) in sizes.iter().enumerate() {
            let size = self.axes(size);
            let h = self.content(size)?;
            let (w, full) = size;
            self.match_edge(w, self.axes(sizes[0]).0)?;
            let mut y = 0;
            if i > 0 {
                let rows = self.overlaps.get(i - 1).copied().unwrap_or(0);
                ensure!(
                    rows <= prev && rows < h,
                    trf!("第 {} 张的重叠区域超出范围", i + 1)
                );
                y = self.header + rows;
            }
            prev = h;
            let end = if i + 1 == sizes.len() {
                full
            } else {
                full - self.footer
            };
            let (w, h) = self.axes((w, end - y));
            let (x, y) = self.axes((0, y));
            crops.push(Rect { x, y, w, h });
            parts.push((w, h));
        }
        design.gap = 0;
        design.rounding = 0;
        let mut sheet = design.arrange(&parts)?;
        for ((tile, &input), crop) in sheet.tiles.iter_mut().zip(sizes).zip(crops) {
            tile.input = input;
            tile.crop = ((crop.w, crop.h) != input).then_some(crop);
        }
        Ok(sheet)
    }

    pub fn detect(
        &self,
        paths: &[PathBuf],
        mut progress: impl FnMut(usize) -> bool,
    ) -> Result<Vec<u32>> {
        ensure!(
            (2..=128).contains(&paths.len()),
            tr!("长截图需要 2 至 128 张图片")
        );
        let mut last: Option<(u32, Vec<Line>)> = None;
        let mut seams = vec![];
        for (i, path) in paths.iter().enumerate() {
            ensure!(progress(i), tr!("已停止识别"));
            let src = files::open(path).with_context(|| trf!("无法打开第 {} 张图片", i + 1))?;
            let size = self.axes(src.pixels.dimensions());
            let h = self.content(size)?;
            let lines = fingerprint(&src.pixels, self, h);
            if let Some((w, previous)) = last {
                self.match_edge(w, size.0)?;
                seams.push(overlap(&previous, &lines).unwrap_or(0));
            }
            last = Some((size.0, lines));
        }
        Ok(seams)
    }
}

// Alternate color channels across a row so equal-luminance color changes
// still prevent a match. Include alpha to distinguish transparent backgrounds.
const SAMPLES: usize = 96;
type Line = [u8; SAMPLES];
fn fingerprint(img: &RgbaImage, spec: &Stitch, h: u32) -> Vec<Line> {
    let y = spec.header;
    let span = spec.axes(img.dimensions()).0;
    let margin = span / 36;
    let width = span - 2 * margin;
    let xs: [u32; SAMPLES] =
        std::array::from_fn(|i| margin + ((i * 2 + 1) as u32 * width) / (2 * SAMPLES as u32));
    (y..y + h)
        .map(|row| {
            std::array::from_fn(|i| {
                let p = img[spec.axes((xs[i], row))].0;
                if i % 7 == 6 {
                    p[3]
                } else {
                    ((p[i % 3] as u32 * p[3] as u32 + 127) / 255) as u8
                }
            })
        })
        .collect()
}

fn diff(a: &Line, b: &Line) -> u32 {
    a.iter().zip(b).map(|(x, y)| x.abs_diff(*y) as u32).sum()
}

// A constant background, a tiny gradient or a periodic ruled sheet does
// not give enough evidence to discard part of an image.
fn overlap(a: &[Line], b: &[Line]) -> Option<u32> {
    exact_overlap(a, b).or_else(|| fuzzy_overlap(a, b))
}

const MIN: usize = 24;

// A diagonal edge or small text may only change a few samples per line.
// Look for an exact, unambiguous run first. The prefix function keeps the
// worst case linear even on a mostly blank page.
fn exact_overlap(a: &[Line], b: &[Line]) -> Option<u32> {
    let limit = a.len().min(b.len());
    if limit < MIN {
        return None;
    }
    let advance = |mut n: usize, line: &Line, prefix: &[usize]| {
        while n > 0 && &b[n] != line {
            n = prefix[n - 1];
        }
        n + usize::from(&b[n] == line)
    };
    let mut prefix = vec![0; limit];
    for i in 1..limit {
        prefix[i] = advance(prefix[i - 1], &b[i], &prefix);
    }
    let n = a[a.len() - limit..]
        .iter()
        .fold(0, |n, line| advance(n, line, &prefix));
    if n < MIN || n == b.len() || prefix[n - 1] >= MIN.min(n / 2) {
        return None;
    }
    let mut changes = 0;
    let mut energy = 0;
    for pair in b[..n].windows(2) {
        // A few sharp differences suffice here. Ignore gentle gradients
        // even when small deltas over many samples add up to a large sum.
        if pair[0]
            .iter()
            .zip(&pair[1])
            .any(|(a, b)| a.abs_diff(*b) >= 12)
        {
            changes += 1;
            energy += diff(&pair[0], &pair[1]);
        }
    }
    (changes >= 6 && energy >= SAMPLES as u32 * 12).then_some(n as u32)
}

fn fuzzy_overlap(a: &[Line], b: &[Line]) -> Option<u32> {
    const N: u32 = SAMPLES as u32;
    let limit = a.len().min(b.len());
    if limit < MIN {
        return None;
    }
    let mut best = (f32::INFINITY, 0);
    let mut second = f32::INFINITY;
    let mut anchors = Vec::with_capacity(13);
    for n in 2..=limit {
        let row = n - 1;
        let energy = diff(&b[row], &b[row - 1]);
        if energy >= N * 4 {
            let i = anchors.partition_point(|&(e, _)| e >= energy);
            if i < 12 {
                anchors.insert(i, (energy, row));
                anchors.truncate(12);
            }
        }
        if n < MIN || anchors.len() < 4 {
            continue;
        }
        let tail = &a[a.len() - n..];
        let mut cost = 0;
        let mut signal = 0;
        for &(power, j) in &anchors {
            cost += diff(&tail[j], &b[j]) + diff(&tail[j - 1], &b[j - 1]);
            signal += power;
        }
        if cost > signal || cost > anchors.len() as u32 * 2 * N * 9 {
            continue;
        }
        let mut check = 0;
        let m = n.min(64);
        for k in 0..m {
            let j = k * (n - 1) / (m - 1);
            check += diff(&tail[j], &b[j]);
        }
        if check > m as u32 * N * 6 {
            continue;
        }
        let score = cost as f32 / (anchors.len() as f32 * 2. * N as f32)
            + check as f32 / (m as f32 * N as f32);
        if score < best.0 {
            second = best.0;
            best = (score, n);
        } else {
            second = second.min(score);
        }
    }
    let n = best.1;
    if n == 0 || n == b.len() || second < best.0 * 1.4 + 1. {
        return None;
    }
    // Verify every matched row, including between the sampled lines.
    let mut total = 0;
    let mut bad = 0;
    for (x, y) in a[a.len() - n..].iter().zip(b) {
        let gap = diff(x, y);
        total += gap;
        if gap > 12 * N {
            bad += 1;
        }
    }
    (total <= 4 * N * n as u32 && bad * 100 <= n).then_some(n as u32)
}
