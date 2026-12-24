//! Recursive whitespace cuts for irregular sheets of icons or photos.
//! One bit per pixel. Project only within each child so a tall neighbor
//! cannot block a horizontal gap running through the next column.
use super::*;
use crate::{mask, trim};
use rayon::prelude::*;

#[derive(Clone, Copy)]
pub struct Gaps {
    pub solid: bool,
    pub gap: u32,
    pub threshold: u8,
}
impl Default for Gaps {
    fn default() -> Self {
        Self {
            solid: false,
            gap: 4,
            threshold: 8,
        }
    }
}

struct Sheet {
    words: Vec<u64>,
    stride: usize,
    gap: u32,
}
impl Gaps {
    pub fn detect(self, src: &RgbaImage) -> Result<Vec<Rect>> {
        let dim = src.dimensions();
        check_size(dim)?;
        ensure!(self.gap > 0, tr!("最小间隔须为正数"));
        let color = if self.solid {
            Some(mask::edge_color(src)?.0)
        } else {
            None
        };
        let w = dim.0 as usize;
        let stride = w.div_ceil(64);
        let mut words = vec![0; stride * dim.1 as usize];
        words
            .par_chunks_mut(stride)
            .zip(src.par_chunks_exact(w * 4))
            .with_min_len(32)
            .for_each(|(out, row)| {
                for (bits, chunk) in out.iter_mut().zip(row.as_chunks::<4>().0.chunks(64)) {
                    *bits = chunk.iter().enumerate().fold(0, |acc, (i, &pixel)| {
                        acc | ((trim::contrast(pixel, color) > self.threshold) as u64) << i
                    });
                }
            });
        let sheet = Sheet {
            words,
            stride,
            gap: self.gap,
        };
        let mut out = vec![];
        sheet.walk(Rect::full(dim), 0, &mut out)?;
        ensure!(
            !out.is_empty(),
            tr!("没有找到内容，请调低阈值或更改背景类型")
        );
        ensure!(
            out.len() > 1,
            tr!("没有找到连续留白，请减小间隔或更改背景类型")
        );
        Ok(out)
    }
}

// Half-open runs, joining separated marks when less than gap pixels apart.
fn spans(start: u32, bits: impl Iterator<Item = bool>, gap: u32) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = vec![];
    for (p, occupied) in (start..).zip(bits) {
        if occupied {
            if let Some((_, end)) = out.last_mut()
                && p - *end < gap
            {
                *end = p + 1;
            } else {
                out.push((p, p + 1))
            }
        }
    }
    out
}

impl Sheet {
    fn walk(&self, r: Rect, depth: usize, out: &mut Vec<Rect>) -> Result<()> {
        ensure!(depth < 24, tr!("间隔过于复杂，请增大最小间隔"));
        let start = r.x as usize;
        let end = (r.x + r.w) as usize;
        let first = start / 64;
        let n = end.div_ceil(64) - first;
        let mut cols = vec![0; n];
        let mut rows = Vec::with_capacity(r.h as usize);
        for y in r.y..r.y + r.h {
            let offset = y as usize * self.stride + first;
            let mut any = 0u64;
            for (i, &word) in self.words[offset..offset + n].iter().enumerate() {
                let mut bits = word;
                if i == 0 {
                    bits &= u64::MAX << (start % 64);
                }
                if i == n - 1 {
                    bits &= u64::MAX >> (63 - (end - 1) % 64);
                }
                cols[i] |= bits;
                any |= bits;
            }
            rows.push(any != 0);
        }
        let ys = spans(r.y, rows.into_iter(), self.gap);
        if ys.is_empty() {
            return Ok(());
        }
        let xs = spans(
            r.x,
            (start..end).map(|x| cols[x / 64 - first] & (1 << (x % 64)) != 0),
            self.gap,
        );
        let (x0, x1) = (xs[0].0, xs.last().unwrap().1);
        let (y0, y1) = (ys[0].0, ys.last().unwrap().1);
        ensure!(
            out.len() + xs.len().max(ys.len()) <= 400,
            tr!("检测到超过 400 张切片，请增大间隔或阈值")
        );
        if ys.len() > 1 {
            for (y, bottom) in ys {
                self.walk(
                    Rect {
                        x: x0,
                        y,
                        w: x1 - x0,
                        h: bottom - y,
                    },
                    depth + 1,
                    out,
                )?;
            }
        } else if xs.len() > 1 {
            for (x, right) in xs {
                self.walk(
                    Rect {
                        x,
                        y: y0,
                        w: right - x,
                        h: y1 - y0,
                    },
                    depth + 1,
                    out,
                )?;
            }
        } else {
            out.push(Rect {
                x: x0,
                y: y0,
                w: x1 - x0,
                h: y1 - y0,
            })
        }
        Ok(())
    }
}
