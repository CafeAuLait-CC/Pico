//! Fixed-seed contiguous color selection. Evaluate small neighborhoods
//! on demand, large ones in parallel. Undo keeps either scanline spans
//! or one bit per input pixel, whichever costs less.
use super::*;
use crate::{
    edit::{Rect, check_size},
    mask::{Scope, visit},
};
use anyhow::{Result, ensure};

#[derive(Debug, PartialEq)]
pub struct Island {
    point: (u32, u32),
    tolerance: u8,
    storage: Storage,
}

#[derive(Debug)]
enum Storage {
    Ready(Area),
    Deferred(Arc<RgbaImage>, std::sync::OnceLock<Area>),
}

impl PartialEq for Storage {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Ready(a), Self::Ready(b)) => a == b,
            (Self::Deferred(a, _), Self::Deferred(b, _)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

#[derive(Debug, PartialEq)]
struct Area {
    rect: Rect,
    data: Pixels,
    count: usize,
}
type Span = [u16; 3];
#[derive(Debug, PartialEq)]
enum Pixels {
    Runs(Box<[Span]>),
    Bits { width: usize, selected: Box<[u8]> },
}
fn collect(
    (w, h): (u32, u32),
    (x, y): (u32, u32),
    max_runs: usize,
    claim: impl FnMut(usize) -> bool,
) -> (Vec<Span>, Rect, usize) {
    let mut runs = Vec::<Span>::new();
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    let mut count = 0;
    visit((w, h), Scope::Point(x, y), &[], claim, |j, start, end| {
        x0 = x0.min(start as u32);
        y0 = y0.min(j as u32);
        x1 = x1.max(end as u32);
        y1 = y1.max(j as u32 + 1);
        count += end - start;
        if runs.len() <= max_runs {
            runs.push([j as u16, start as u16, end as u16])
        }
    });
    (
        runs,
        Rect {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        },
        count,
    )
}
fn validate(src: &RgbaImage, (x, y): (u32, u32)) -> Result<()> {
    let (w, h) = src.dimensions();
    check_size((w, h))?;
    ensure!(x < w && y < h, tr!("取样位置超出图片范围"));
    ensure!(src[(x, y)][3] > 0, tr!("请点击可见的颜色"));
    Ok(())
}

impl Stroke {
    pub fn wand(src: &RgbaImage, point: (u32, u32), tolerance: u8, add: bool) -> Result<Self> {
        validate(src, point)?;
        Ok(Self::from_island(
            Island {
                point,
                tolerance,
                storage: Storage::Ready(Area::select(src, point, tolerance)),
            },
            add,
        ))
    }
    /// Delay flooding until the worker renders the newest preview revision.
    /// Every snapshot shares the immutable document pixels. Drawing multiple
    /// masks for that snapshot performs the flood only once.
    pub fn deferred_wand(
        src: Arc<RgbaImage>,
        point: (u32, u32),
        tolerance: u8,
        add: bool,
    ) -> Result<Self> {
        validate(&src, point)?;
        Ok(Self::from_island(
            Island {
                point,
                tolerance,
                storage: Storage::Deferred(src, Default::default()),
            },
            add,
        ))
    }
    fn from_island(region: Island, add: bool) -> Self {
        Self {
            points: vec![region.point],
            shape: Footprint::Wand(Arc::new(region)),
            limit: None,
            diameter: 1,
            softness: 0,
            add,
        }
    }
}
impl Island {
    fn area(&self) -> &Area {
        match &self.storage {
            Storage::Ready(a) => a,
            Storage::Deferred(src, cache) => {
                cache.get_or_init(|| Area::select(src, self.point, self.tolerance))
            }
        }
    }
    pub fn tolerance(&self) -> u8 {
        self.tolerance
    }
    pub fn bounds(&self) -> Rect {
        self.area().rect
    }
    pub fn count(&self) -> usize {
        self.area().count
    }
    pub fn ready_count(&self) -> Option<usize> {
        match &self.storage {
            Storage::Ready(a) => Some(a.count),
            Storage::Deferred(_, cache) => cache.get().map(|a| a.count),
        }
    }
    pub(super) fn draw(&self, mask: &mut GrayImage, origin: (u32, u32), add: bool) {
        self.area().draw(mask, origin, add)
    }
}
impl Area {
    fn select(src: &RgbaImage, (x, y): (u32, u32), tol: u8) -> Self {
        let (w, h) = src.dimensions();
        let [r, g, b, _] = src[(x, y)].0;
        let sample = [r, g, b];
        let center = lab(sample);
        let threshold = (tol as f32).powi(2);
        let pixels = src.as_chunks::<4>().0;
        let mut bits = vec![0u8; pixels.len().div_ceil(8)];
        let max_runs = bits.len() / size_of::<Span>();
        // When repeated Lab conversion becomes expensive, switch to a
        // parallel pass with one byte per pixel for cheap visited flags.
        let mut budget = (pixels.len() / 128).max(8192);
        let mut result = collect((w, h), (x, y), max_runs, |i| {
            if budget == 0 {
                return false;
            }
            let byte = &mut bits[i / 8];
            let bit = 1 << (i % 8);
            if *byte & bit != 0 {
                return false;
            }
            let [r, g, b, a] = pixels[i];
            if a == 0 {
                return false;
            }
            if [r, g, b] != sample {
                if tol == 0 {
                    return false;
                }
                budget -= 1;
                let c = lab([r, g, b]);
                let d = (c[0] - center[0]).powi(2)
                    + (c[1] - center[1]).powi(2)
                    + (c[2] - center[2]).powi(2);
                if d > threshold {
                    return false;
                }
            }
            *byte |= bit;
            true
        });
        if budget == 0 {
            use crate::mask::{Key, Match};
            let mut mask = GrayImage::new(w, h);
            Key {
                mode: Match::Sample(sample, tol),
                ..Default::default()
            }
            .threshold(src, &mut mask, None);
            let raw = mask.as_mut();
            result = collect((w, h), (x, y), max_runs, |i| {
                if raw[i] != 255 || pixels[i][3] == 0 {
                    return false;
                }
                raw[i] = 128;
                true
            });
            if result.0.len() > max_runs {
                use rayon::prelude::*;
                bits.par_iter_mut()
                    .zip(raw.par_chunks(8))
                    .for_each(|(b, pixels)| {
                        *b = pixels
                            .iter()
                            .enumerate()
                            .fold(0u8, |b, (i, &c)| b | (u8::from(c == 128) << i));
                    });
            }
        }
        let (runs, rect, count) = result;
        let data = if runs.len() > max_runs {
            Pixels::Bits {
                width: w as usize,
                selected: bits.into_boxed_slice(),
            }
        } else {
            Pixels::Runs(runs.into_boxed_slice())
        };
        Self { rect, data, count }
    }
    pub(super) fn draw(&self, mask: &mut GrayImage, (ox, oy): (u32, u32), add: bool) {
        let r = self.rect;
        let w = mask.width() as usize;
        let value = if add { 255 } else { 0 };
        let right = ox.saturating_add(mask.width());
        let bottom = oy.saturating_add(mask.height());
        if w == 0 || ox >= r.x + r.w || oy >= r.y + r.h || right <= r.x || bottom <= r.y {
            return;
        }
        let out = mask.as_mut();
        match &self.data {
            Pixels::Runs(spans) => {
                for &[j, left, end] in spans {
                    let y = j as u32;
                    let start = (left as u32).max(ox);
                    let end = (end as u32).min(right);
                    if y >= oy && y < bottom && start < end {
                        let k = (y - oy) as usize * w;
                        out[k + (start - ox) as usize..k + (end - ox) as usize].fill(value)
                    }
                }
            }
            Pixels::Bits { width, selected } => {
                for y in oy.max(r.y)..bottom.min(r.y + r.h) {
                    let k = (y - oy) as usize * w;
                    for x in ox.max(r.x)..right.min(r.x + r.w) {
                        let i = y as usize * width + x as usize;
                        if selected[i / 8] & (1 << (i % 8)) != 0 {
                            out[k + (x - ox) as usize] = value
                        }
                    }
                }
            }
        }
    }
}
