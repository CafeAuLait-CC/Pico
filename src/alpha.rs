//! Straight-alpha editing. Remove a known matte using the *original* coverage,
//! before remapping opacity. Fully transparent RGB is never reconstructed.
mod pieces;
use crate::mask::Color;
use anyhow::{Result, ensure};
use image::RgbaImage;
pub use pieces::Pieces;
use rayon::prelude::*;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub struct Stencil {
    pub name: String,
    pub source_size: (u32, u32),
    pub alpha: bool,
    pub invert: bool,
    size: (u32, u32),
    channels: Arc<Vec<[u8; 2]>>,
}
impl Stencil {
    pub fn new(source: &crate::files::Source, name: String, size: (u32, u32)) -> Result<Self> {
        crate::edit::check_size(size)?;
        let source_size = source.pixels.dimensions();
        let resized;
        let image = if size == source_size {
            source.pixels.as_ref()
        } else {
            resized = source.edited(crate::edit::Edit::Resize(size, false))?;
            &resized.pixels
        };
        let channels: Vec<_> = image
            .as_chunks::<4>()
            .0
            .par_iter()
            .map(|&[r, g, b, a]| {
                let y = (54 * r as u32 + 183 * g as u32 + 19 * b as u32 + 128) >> 8;
                [((y * a as u32 + 127) / 255) as u8, a]
            })
            .collect();
        let alpha = channels.iter().any(|p| p[1] < 255);
        Ok(Self {
            name,
            source_size,
            size,
            channels: Arc::new(channels),
            alpha,
            invert: false,
        })
    }
    fn coverage(&self, index: usize) -> u8 {
        let v = self.channels[index][self.alpha as usize];
        if self.invert { 255 - v } else { v }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Output {
    #[default]
    Image,
    Mask,
    Inverted,
}
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Alpha {
    #[serde(default)]
    pub specks: u16,
    pub low: u8,
    pub high: u8,
    pub opacity: u8,
    pub matte: Option<Color>,
    pub amount: u8,
    pub clean: bool,
    pub output: Output,
}
impl Default for Alpha {
    fn default() -> Self {
        Self {
            specks: 0,
            low: 0,
            high: 255,
            opacity: 100,
            matte: None,
            amount: 100,
            clean: false,
            output: Output::Image,
        }
    }
}
impl Alpha {
    pub fn normalized(mut self) -> Self {
        if self.output != Output::Image {
            self.clean = false;
            self.matte = None;
        }
        if self.matte.is_none() {
            self.amount = 100;
        }
        self
    }

    pub fn apply(&self, src: &RgbaImage) -> Result<RgbaImage> {
        self.with_mask(src, None)
    }
    pub fn with_mask(&self, src: &RgbaImage, mask: Option<&Stencil>) -> Result<RgbaImage> {
        ensure!(
            mask.is_none_or(|m| m.size == src.dimensions()),
            tr!("蒙版尺寸与图片不一致")
        );
        ensure!(
            self.low < self.high && self.opacity <= 100 && self.amount <= 100,
            tr!("请检查透明度参数")
        );
        let range = (self.high - self.low) as u32;
        let opacity: [u8; 256] = std::array::from_fn(|level| {
            let v = (level as u8).saturating_sub(self.low) as u32;
            ((v.min(range) * 255 * self.opacity as u32 + 50 * range) / (100 * range)) as u8
        });
        let mut img = src.clone();
        let amount = self.amount as i32;
        img.as_chunks_mut::<4>()
            .0
            .par_chunks_mut(16384)
            .enumerate()
            .for_each(|(block, pixels)| {
                for (i, p) in pixels.iter_mut().enumerate() {
                    let a = p[3] as i32;
                    let coverage = mask.map_or(a as usize, |m| {
                        (m.coverage(block * 16384 + i) as usize * a as usize + 127) / 255
                    });
                    let out = opacity[coverage];
                    if self.output != Output::Image {
                        let v = if self.output == Output::Inverted {
                            255 - out
                        } else {
                            out
                        };
                        *p = [v, v, v, 255];
                        continue;
                    }
                    if out == 0 && self.clean {
                        *p = [0; 4];
                        continue;
                    }
                    if let Some(bg) = self.matte
                        && a > 0
                        && a < 255
                    {
                        for i in 0..3 {
                            let foreground =
                                ((255 * p[i] as i32 - (255 - a) * bg[i] as i32 + a / 2) / a)
                                    .clamp(0, 255);
                            p[i] = ((p[i] as i32 * (100 - amount) + foreground * amount + 50) / 100)
                                as u8;
                        }
                    }
                    p[3] = out;
                }
            });
        if self.specks > 0 {
            // Removal only. Never expose hidden RGB by filling holes in alpha.
            let mut plane = image::GrayImage::from_fn(img.width(), img.height(), |x, y| {
                let p = img[(x, y)];
                image::Luma([match self.output {
                    Output::Image => p[3],
                    Output::Mask => p[0],
                    Output::Inverted => 255 - p[0],
                }])
            });
            crate::mask::patches::clean(&mut plane, self.specks, 0);
            for (p, &v) in img.pixels_mut().zip(plane.as_raw()) {
                if v == 0 {
                    match self.output {
                        Output::Image if self.clean => p.0 = [0; 4],
                        Output::Image => p[3] = 0,
                        Output::Mask => p.0 = [0, 0, 0, 255],
                        Output::Inverted => p.0 = [255; 4],
                    }
                }
            }
        }
        Ok(img)
    }
}
