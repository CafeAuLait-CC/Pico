//! Build bounds once per opacity or color-distance bucket. Slider updates
//! then need only an indexed lookup, regardless of the original image size.
use crate::{
    edit::{Rect, check_size},
    mask::{self, Color},
};
use anyhow::{Result, ensure};
use image::RgbaImage;
use rayon::prelude::*;

/// Difference from the inferred matte, weighted by pixel coverage.
pub(crate) fn contrast([r, g, b, a]: [u8; 4], color: Option<Color>) -> u8 {
    match color {
        Some([red, green, blue]) => {
            let d = r.abs_diff(red).max(g.abs_diff(green)).max(b.abs_diff(blue));
            (u16::from(d) * u16::from(a)).div_ceil(255) as u8
        }
        None => a,
    }
}

#[derive(Clone, Copy)]
struct Extent {
    left: u32,
    top: u32,
    right: u32,
    bottom: u32,
}
const EMPTY: Extent = Extent {
    left: u32::MAX,
    top: u32::MAX,
    right: 0,
    bottom: 0,
};
impl Extent {
    fn add(&mut self, x: u32, y: u32) {
        self.left = self.left.min(x);
        self.top = self.top.min(y);
        self.right = self.right.max(x + 1);
        self.bottom = self.bottom.max(y + 1);
    }
    fn merge(&mut self, b: Self) {
        self.left = self.left.min(b.left);
        self.top = self.top.min(b.top);
        self.right = self.right.max(b.right);
        self.bottom = self.bottom.max(b.bottom);
    }
    fn rect(self) -> Option<Rect> {
        if self.left == u32::MAX {
            return None;
        }
        Some(Rect {
            x: self.left,
            y: self.top,
            w: self.right - self.left,
            h: self.bottom - self.top,
        })
    }
}
pub struct Trim {
    dim: (u32, u32),
    pub color: Option<Color>,
    pub threshold: u8,
    pub margin: u32,
    levels: Box<[Extent; 256]>,
}
impl Trim {
    pub fn scan(src: &RgbaImage, solid: bool) -> Result<Self> {
        let dim = src.dimensions();
        check_size(dim)?;
        let color = if solid {
            Some(mask::edge_color(src)?.0)
        } else {
            None
        };
        let mut levels = src
            .par_chunks_exact(dim.0 as usize * 4)
            .enumerate()
            .with_min_len(32)
            .fold(
                || Box::new([EMPTY; 256]),
                |mut bins, (y, row)| {
                    for (x, &pixel) in row.as_chunks::<4>().0.iter().enumerate() {
                        let score = contrast(pixel, color);
                        if score > 0 {
                            bins[score as usize].add(x as u32, y as u32);
                        }
                    }
                    bins
                },
            )
            .reduce(
                || Box::new([EMPTY; 256]),
                |mut a, b| {
                    for (p, &q) in a.iter_mut().zip(b.iter()) {
                        p.merge(q);
                    }
                    a
                },
            );
        let mut extent = EMPTY;
        for bucket in levels.iter_mut().rev() {
            let prev = *bucket;
            *bucket = extent;
            extent.merge(prev);
        }
        ensure!(
            levels[0].rect().is_some(),
            if solid {
                tr!("没有检测到与边缘颜色不同的内容")
            } else {
                tr!("整张图片均为透明")
            }
        );
        let threshold = if solid && levels[8].rect().is_some() {
            8
        } else {
            0
        };
        Ok(Self {
            dim,
            color,
            threshold,
            margin: 0,
            levels,
        })
    }
    pub fn selection(&self) -> Option<Rect> {
        Some(
            self.levels[self.threshold as usize]
                .rect()?
                .expanded(self.margin, self.dim),
        )
    }
}

/// Pull visible pixels from either side of a selection. Find their bounds
/// before allocating the RGBA result, so a small selection on a large
/// photograph doesn't require another full-size buffer.
pub fn cutout(src: &RgbaImage, mask: &RgbaImage, outside: bool) -> Result<RgbaImage> {
    extract(src, mask, outside).map(|(_, img)| img)
}
pub fn extract(src: &RgbaImage, mask: &RgbaImage, outside: bool) -> Result<(Rect, RgbaImage)> {
    use anyhow::Context as _;
    check_size(src.dimensions())?;
    ensure!(
        src.dimensions() == mask.dimensions(),
        tr!("选区与图像尺寸不一致")
    );
    let width = src.width() as usize;
    let coverage = |a: u8, m: u8| {
        let v = if outside { 255 - m } else { m };
        ((u16::from(a) * u16::from(v) + 127) / 255) as u8
    };
    let pixels = src.as_chunks::<4>().0;
    let values = mask.as_chunks::<4>().0;
    let extent = pixels
        .par_chunks_exact(width)
        .zip(values.par_chunks_exact(width))
        .enumerate()
        .with_min_len(16)
        .fold(
            || EMPTY,
            |mut result, (y, (row, weights))| {
                let visible = |i: usize| coverage(row[i][3], weights[i][0]) > 0;
                if let Some(x) = (0..width).find(|&i| visible(i)) {
                    let end = (x..width).rfind(|&i| visible(i)).unwrap();
                    result.add(x as u32, y as u32);
                    result.add(end as u32, y as u32);
                }
                result
            },
        )
        .reduce(
            || EMPTY,
            |mut a, b| {
                a.merge(b);
                a
            },
        );
    let rect = extent.rect().context(tr!("该区域没有可见像素"))?;
    let mut result = rect.crop(src)?;
    result
        .as_chunks_mut::<4>()
        .0
        .par_chunks_exact_mut(rect.w as usize)
        .enumerate()
        .for_each(|(y, row)| {
            let start = (rect.y as usize + y) * width + rect.x as usize;
            for (p, m) in row.iter_mut().zip(&values[start..]) {
                p[3] = coverage(p[3], m[0]);
                if p[3] == 0 {
                    *p = [0; 4];
                }
            }
        });
    Ok((rect, result))
}

/// Measure the grayscale mask before tinting. A feathered pixel can belong
/// to both bounds but contributes only its actual weight to covered area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaskStats {
    pub inside: Option<Rect>,
    pub outside: Option<Rect>,
    pub fraction: f64,
}

impl MaskStats {
    pub fn measure(mask: &RgbaImage) -> Self {
        let w = mask.width().max(1) as usize;
        let (inside, outside, total) = mask
            .as_chunks::<4>()
            .0
            .par_chunks_exact(w)
            .enumerate()
            .with_min_len(16)
            .fold(
                || (EMPTY, EMPTY, 0u64),
                |(mut inside, mut outside, mut total), (y, row)| {
                    for (x, p) in row.iter().enumerate() {
                        let a = p[0];
                        total += u64::from(a);
                        if a > 0 {
                            inside.add(x as u32, y as u32);
                        }
                        if a < 255 {
                            outside.add(x as u32, y as u32);
                        }
                    }
                    (inside, outside, total)
                },
            )
            .reduce(
                || (EMPTY, EMPTY, 0),
                |(mut a, mut b, t), (c, d, u)| {
                    a.merge(c);
                    b.merge(d);
                    (a, b, t + u)
                },
            );
        Self {
            inside: inside.rect(),
            outside: outside.rect(),
            fraction: total as f64 / ((mask.len() / 4).max(1) as f64 * 255.),
        }
    }
}
