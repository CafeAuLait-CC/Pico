//! Map visible pixels to a fixed set of inks. The ordered pattern is anchored
//! to image coordinates, so flat areas stay still across animation frames.
use crate::mask::Color;
use anyhow::{Result, ensure};
use image::RgbaImage;
use rayon::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Poster {
    pub colors: Vec<Color>,
    pub dither: u8,
    pub grain: u8,
}

impl Default for Poster {
    fn default() -> Self {
        Self {
            colors: vec![
                [28, 34, 54],
                [76, 110, 166],
                [218, 71, 47],
                [249, 211, 130],
                [255, 249, 231],
            ],
            dither: 0,
            grain: 1,
        }
    }
}

const RANK: [[u8; 8]; 8] = [
    [0, 48, 12, 60, 3, 51, 15, 63],
    [32, 16, 44, 28, 35, 19, 47, 31],
    [8, 56, 4, 52, 11, 59, 7, 55],
    [40, 24, 36, 20, 43, 27, 39, 23],
    [2, 50, 14, 62, 1, 49, 13, 61],
    [34, 18, 46, 30, 33, 17, 45, 29],
    [10, 58, 6, 54, 9, 57, 5, 53],
    [42, 26, 38, 22, 41, 25, 37, 21],
];

type Point = [f32; 3];
fn delta(a: Color, b: Color) -> Point {
    [0, 1, 2].map(|i| a[i] as f32 - b[i] as f32)
}
fn dot(a: Point, b: Point) -> f32 {
    30. * a[0] * b[0] + 59. * a[1] * b[1] + 11. * a[2] * b[2]
}
#[derive(Clone, Copy)]
struct Pair {
    first: Color,
    second: Color,
    count: u8,
}

struct Maps {
    colors: Vec<Color>,
    lines: Vec<Vec<(Color, Point, f32)>>,
    strength: f32,
}
impl Maps {
    fn new(poster: &Poster) -> Self {
        let mut colors = poster.colors.clone();
        colors.sort_unstable();
        colors.dedup();
        let lines = colors
            .iter()
            .map(|&c| {
                colors
                    .iter()
                    .copied()
                    .filter(|&d| d != c)
                    .map(|d| {
                        let v = delta(d, c);
                        (d, v, 1. / dot(v, v))
                    })
                    .collect()
            })
            .collect();
        Self {
            colors,
            lines,
            strength: 64. * poster.dither as f32 / 100.,
        }
    }
    fn lookup(&self, src: Color) -> Pair {
        let mut nearest = 0;
        let mut best = f32::MAX;
        for (i, &ink) in self.colors.iter().enumerate() {
            let diff = delta(src, ink);
            let distance = dot(diff, diff);
            if distance < best {
                nearest = i;
                best = distance;
            }
        }
        let ink = self.colors[nearest];
        let mut pair = Pair {
            first: ink,
            second: ink,
            count: 0,
        };
        if self.strength == 0. || best == 0. {
            return pair;
        }
        // Starting at the nearest ink, find the segment whose projection
        // reduces color error the most. Tie-break on shorter segments to
        // avoid black/white noise near a gray ink.
        let residual = delta(src, ink);
        let mut score = 0.;
        let mut inverse = 0.;
        let mut amount = 0.;
        for &(color, axis, inv) in &self.lines[nearest] {
            let dot = dot(residual, axis);
            if dot <= 0. {
                continue;
            }
            let gain = dot * dot * inv;
            if gain > score + 0.5 || ((gain - score).abs() <= 0.5 && inv > inverse) {
                score = gain;
                inverse = inv;
                amount = dot * inv;
                pair.second = color;
            }
        }
        let n = (amount * self.strength).round().min(32.) as u8;
        // Always use the same end of the threshold matrix for the lower
        // code, even when the identity of the closest ink changes.
        if pair.first < pair.second {
            std::mem::swap(&mut pair.first, &mut pair.second);
            pair.count = 64 - n;
        } else {
            pair.count = n;
        }
        pair
    }
}

impl Poster {
    pub fn valid(&self) -> bool {
        (2..=8).contains(&self.colors.len()) && self.dither <= 100 && (1..=8).contains(&self.grain)
    }
    pub fn apply(&self, src: &RgbaImage) -> Result<RgbaImage> {
        ensure!(self.valid(), tr!("限定色板参数无效"));
        crate::edit::check_size(src.dimensions())?;
        let map = Maps::new(self);
        let grain = self.grain as usize;
        let mut out = src.clone();
        out.as_chunks_mut::<4>()
            .0
            .par_chunks_mut(src.width() as usize)
            .enumerate()
            .for_each(|(y, row)| {
                let ranks = &RANK[(y / grain) % 8];
                let mut prev = None;
                let mut pair = Pair {
                    first: [0; 3],
                    second: [0; 3],
                    count: 0,
                };
                for (x, p) in row.iter_mut().enumerate() {
                    let [r, g, b, a] = *p;
                    if a == 0 {
                        continue;
                    }
                    let c = [r, g, b];
                    if prev != Some(c) {
                        pair = map.lookup(c);
                        prev = Some(c);
                    }
                    let ink = if ranks[(x / grain) % 8] < pair.count {
                        pair.second
                    } else {
                        pair.first
                    };
                    p[..3].copy_from_slice(&ink);
                }
            });
        Ok(out)
    }
}
