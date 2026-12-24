//! Isolate the cost of matte removal on a cached 12MP selection.
use image::{Rgba, RgbaImage};
use pico::{
    mask::{Key, Match},
    refine::Refinement,
};
use std::{sync::Arc, time::Instant};
fn main() -> anyhow::Result<()> {
    for noise in [false, true] {
        let mut seed = 1u32;
        let src = Arc::new(RgbaImage::from_fn(4032, 3024, |x, y| {
            if noise {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let [a, r, g, b] = seed.to_be_bytes();
                return if a < 32 {
                    Rgba([255; 4])
                } else {
                    Rgba([r, g, b, 255])
                };
            }
            let d = x.abs_diff(2016).max(y.abs_diff(1512));
            let n = match d {
                0..=1280 => 0,
                1281 => 64,
                1282 => 128,
                1283 => 192,
                _ => 255,
            };
            Rgba([n, n, 255, 255])
        }));
        for fringe in [1, 3, 4] {
            let key = Key {
                fringe,
                target: None,
                decontaminate: true,
                mode: Match::White(255),
                ..Default::default()
            };
            let mut cache = Default::default();
            let mut samples = Vec::new();
            for i in 0..if noise { 4 } else { 8 } {
                let start = Instant::now();
                let result = key.preview(&src, &Refinement::default(), false, &mut cache)?;
                samples.push(start.elapsed());
                if !noise && i == 0 {
                    println!(
                        "profile {:?}",
                        [3, 2, 1, 0].map(|d| result[(2016 + 1280 + d, 1512)].0)
                    );
                }
            }
            samples.sort_unstable();
            println!(
                "noise {noise} width {fringe} median {:?}",
                samples[samples.len() / 2]
            );
        }
    }
    Ok(())
}
