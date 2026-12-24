//! Simultaneous palette changes. Every lookup is against the original
//! pixel, so two-way swaps and longer cycles don't cascade into each other.
use crate::mask::{Color, lab, luma, shade};
use anyhow::{Result, ensure};
use image::RgbaImage;
use rayon::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pair {
    pub from: Color,
    pub to: Option<Color>,
}
#[derive(Clone, Default, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Palette {
    pairs: Vec<Pair>,
    pub tolerance: u8,
    pub falloff: u8,
    pub shade: bool,
}
impl Palette {
    pub fn pairs(&self) -> &[Pair] {
        &self.pairs
    }
    pub fn find(&self, from: Color) -> Option<Pair> {
        self.pairs.iter().copied().find(|p| p.from == from)
    }
    pub fn change(&mut self, from: Color, to: Option<Color>) -> Result<()> {
        if to == Some(from) {
            self.pairs.retain(|p| p.from != from);
        } else if let Some(p) = self.pairs.iter_mut().find(|p| p.from == from) {
            p.to = to;
        } else {
            ensure!(self.pairs.len() < 12, tr!("最多可同时替换 12 种颜色"));
            self.pairs.push(Pair { from, to });
        }
        Ok(())
    }
    pub fn exchange(&mut self, from: Color) -> Result<()> {
        let to = self
            .find(from)
            .and_then(|p| p.to)
            .ok_or_else(|| anyhow::anyhow!(tr!("请先选择不同的目标颜色")))?;
        ensure!(
            self.find(to).is_none_or(|p| p.to == Some(from)),
            tr!("目标色已有其他替换，请先移除那一组")
        );
        self.change(to, Some(from))
    }
    pub fn apply(&self, src: &RgbaImage, mask: bool) -> RgbaImage {
        let mut out = src.clone();
        let refs: Vec<_> = self.pairs.iter().map(|p| lab(p.from)).collect();
        let inner = self.tolerance as f32;
        let outer = inner + self.falloff as f32;
        let lookup = |color: Color| -> Option<(Pair, u32)> {
            if let Some(p) = self.find(color) {
                return Some((p, 255));
            }
            if outer == 0. {
                return None;
            }
            let [l, a, b] = lab(color);
            let mut best = None;
            let mut distance = f32::MAX;
            for (i, s) in refs.iter().enumerate() {
                let d = (s[0] - l).powi(2) + (s[1] - a).powi(2) + (s[2] - b).powi(2);
                if d < distance {
                    best = Some(self.pairs[i]);
                    distance = d;
                }
            }
            let p = best?;
            if distance <= inner * inner {
                return Some((p, 255));
            }
            if distance >= outer * outer {
                return None;
            }
            let f = (outer - distance.sqrt()) / self.falloff as f32;
            Some((p, (255. * f * f * (3. - 2. * f)).round() as u32))
        };
        out.as_chunks_mut::<4>()
            .0
            .par_chunks_mut(8192)
            .for_each(|block| {
                let mut last = None;
                let mut found = None;
                for pixel in block {
                    let [r, g, b, a] = *pixel;
                    let color = [r, g, b];
                    if a == 0 {
                        if mask {
                            *pixel = [0, 0, 0, 255];
                        }
                        continue;
                    }
                    if last != Some(color) {
                        last = Some(color);
                        found = lookup(color);
                    }
                    if mask {
                        let value = found.map_or(0, |(_, w)| w as u8);
                        *pixel = [value, value, value, 255];
                        continue;
                    }
                    let Some((pair, w)) = found else { continue };
                    let blend =
                        |u: u8, v: u8| ((u as u32 * (255 - w) + v as u32 * w + 127) / 255) as u8;
                    if let Some(mut to) = pair.to {
                        if self.shade {
                            to = shade(to, luma(&pair.from), luma(&color))
                        }
                        for i in 0..3 {
                            pixel[i] = blend(pixel[i], to[i]);
                        }
                    } else {
                        pixel[3] = blend(a, 0);
                    }
                }
            });
        out
    }
}
