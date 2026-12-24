//! Full-resolution rotation and perspective correction on a 12 MP frame.
use image::{Rgba, RgbaImage};
use pico::geometry::{Aspect, BoundsMode, Warp};
use std::{hint::black_box, time::Instant};
fn main() -> anyhow::Result<()> {
    let src = RgbaImage::from_fn(4032, 3024, |x, y| {
        Rgba([(x * y) as u8, (y / 3) as u8, (x / 3) as u8, 255])
    });
    for warp in [
        Warp::Straighten(-137, BoundsMode::Expand),
        Warp::Straighten(450, BoundsMode::Expand),
        Warp::Straighten(27, BoundsMode::Fill),
        Warp::Straighten(900, BoundsMode::Expand),
        Warp::Deskew(
            [(80, 20), (3970, 90), (4000, 3010), (10, 2900)],
            Aspect::Auto,
            4,
        ),
    ] {
        let mut times = Vec::new();
        for _ in 0..5 {
            let now = Instant::now();
            let result = warp.apply(&src)?;
            times.push(now.elapsed());
            black_box(result);
        }
        times.sort();
        println!("{warp:?}   {:.1} ms", times[2].as_secs_f64() * 1000.);
    }
    Ok(())
}
