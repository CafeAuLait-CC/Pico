//! Fit a portion of the source into a fixed-size destination without ever
//! allocating the full, potentially extremely wide or tall, scaled image.
mod padding;
use crate::edit::{Rect, check_size};
use anyhow::{Result, ensure};
use image::{RgbaImage, imageops};
pub use padding::Padding;
use rayon::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Mode {
    #[default]
    Proportional,
    Stretch,
    Cover,
    Contain,
}
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sizing {
    pub mode: Mode,
    pub size: (u32, u32),
    pub position: u8,
    pub circle: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub vector_clip: bool,
    pub nearest: bool,
    #[serde(default, skip_serializing_if = "Padding::clear")]
    pub padding: Padding,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub from: Rect,
    pub to: Rect,
}

fn inside((w, h): (u32, u32), (a, b): (u32, u32), pos: u8) -> Rect {
    let offset = |space: u32| (space * pos.min(100) as u32 + 50) / 100;
    let (w, h) = if w * b > h * a {
        (a, ((h * a + w / 2) / w).max(1))
    } else {
        (((w * b + h / 2) / h).max(1), b)
    };
    Rect {
        x: offset(a - w),
        y: offset(b - h),
        w,
        h,
    }
}
impl Sizing {
    pub fn new(size: (u32, u32)) -> Self {
        Self {
            mode: Mode::Proportional,
            size,
            position: 50,
            circle: false,
            vector_clip: false,
            nearest: false,
            padding: Padding::Clear,
        }
    }
    pub fn can_clip(self) -> bool {
        !self.nearest
            && (self.circle || self.mode == Mode::Cover)
            && !(self.mode == Mode::Contain && self.padding.raster())
    }
    pub fn placement(self, source: (u32, u32)) -> Result<Placement> {
        check_size(source)?;
        check_size(self.size)?;
        let mut from = Rect::full(source);
        let mut to = Rect::full(self.size);
        match self.mode {
            Mode::Cover => from = inside(self.size, source, self.position),
            Mode::Contain => to = inside(source, self.size, self.position),
            _ => {}
        }
        Ok(Placement { from, to })
    }
    // Signed travel (in destination pixels) for a drag from 0 to 100%.
    pub fn travel(self, source: (u32, u32)) -> Option<(bool, f32)> {
        let Placement { from, to } = self.placement(source).ok()?;
        let dx =
            (self.size.0 - to.w) as f32 - (source.0 - from.w) as f32 * to.w as f32 / from.w as f32;
        let dy =
            (self.size.1 - to.h) as f32 - (source.1 - from.h) as f32 * to.h as f32 / from.h as f32;
        if dx != 0. {
            Some((true, dx))
        } else if dy != 0. {
            Some((false, dy))
        } else {
            None
        }
    }
    pub fn render(self, src: &RgbaImage, svg: Option<&[u8]>) -> Result<RgbaImage> {
        ensure!(
            !self.circle || self.size.0 == self.size.1,
            tr!("圆形头像需要相同的宽和高")
        );
        let source = src.dimensions();
        let Placement { from, to } = self.placement(source)?;
        let size = (to.w, to.h);
        let layer = if let Some(bytes) = svg
            && !self.nearest
        {
            crate::files::raster_part(bytes, Some(size), Some((source, from)))?
        } else {
            from.resampled(src, size, self.nearest)?
        };
        let mut out = if self.mode == Mode::Contain {
            self.padding.compose(src, layer, to, self.size)?
        } else {
            layer
        };
        if self.circle {
            let radius = self.size.0 as f32 / 2.;
            out.par_chunks_exact_mut(self.size.0 as usize * 4)
                .enumerate()
                .for_each(|(y, row)| {
                    let dy = y as f32 + 0.5 - radius;
                    for (x, p) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        let dx = x as f32 + 0.5 - radius;
                        let fraction = (radius + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0., 1.);
                        p[3] = (p[3] as f32 * fraction).round() as u8;
                        if p[3] == 0 {
                            *p = [0; 4];
                        }
                    }
                });
        }
        Ok(out)
    }
}

pub mod sheet;
