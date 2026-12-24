//! Compare exact-path SVG sizes and verify round trips on opaque pixel art.
use image::{Rgba, RgbaImage};
use pico::{
    files::{Trace, TraceMode},
    poster::Poster,
};
use std::time::Instant;
fn main() -> anyhow::Result<()> {
    let sample = pico::files::decode(include_bytes!("../assets/cape.svg").to_vec(), true)?;
    let coast = Poster::default().apply(&sample.pixels)?;
    let rings = RgbaImage::from_fn(1024, 1024, |x, y| {
        let r = (x.abs_diff(511).pow(2) + y.abs_diff(511).pow(2)).isqrt();
        if r < 500 && r % 24 < 18 {
            Rgba([0, 0, 255, 160])
        } else {
            Rgba([0; 4])
        }
    });
    let pattern = RgbaImage::from_fn(512, 512, |x, y| {
        if (x + y) % 2 == 0 {
            Rgba([12, 20, 35, 255])
        } else {
            Rgba([0; 4])
        }
    });
    for (label, pixels) in [("poster", coast), ("rings", rings), ("checker", pattern)] {
        let start = Instant::now();
        let svg = Trace {
            mode: TraceMode::Exact,
            ..Default::default()
        }
        .run(&pixels)?;
        let elapsed = start.elapsed();
        let path = std::str::from_utf8(&svg)?;
        println!(
            "{label} {} bytes, {} loops, {:.2?}",
            svg.len(),
            path.matches(['M', 'm']).count() - 1,
            elapsed
        );
        let output = pico::files::raster(&svg, None)?;
        anyhow::ensure!(
            output == pixels,
            "{} bad pixels",
            output
                .pixels()
                .zip(pixels.pixels())
                .filter(|(p, q)| p != q)
                .count()
        );
    }
    Ok(())
}
