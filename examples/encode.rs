//! Reproducible export timings on a non-uniform HD raster with alpha.
use image::{Rgba, RgbaImage};
use pico::{
    edit::{Edit, flatten},
    files::{Export, Format},
};
use std::{hint::black_box, time::Instant};

fn measure<T>(name: &str, f: impl Fn() -> T) {
    black_box(f());
    let mut samples = std::array::from_fn::<_, 5, _>(|_| {
        let t = Instant::now();
        black_box(f());
        t.elapsed()
    });
    samples.sort();
    println!("{name:20} {:7.2} ms", samples[2].as_secs_f64() * 1000.);
}
fn main() {
    let img = RgbaImage::from_fn(1920, 1080, |x, y| {
        Rgba([
            (x + 3 * y) as u8,
            ((x * y / 109) % 256) as u8,
            (x / 2) as u8,
            (x * 2).min(255) as u8,
        ])
    });
    let photo = Export {
        format: Format::Jpeg,
        quality: 93,
        ..Default::default()
    };
    let small = Export {
        limit_kib: Some(190),
        ..photo
    };
    measure("alpha flatten", || flatten(&img, [221, 183, 166]));
    measure("sharpen", || Edit::Sharpen(45).apply(&img).unwrap());
    measure("JPEG Q93", || photo.encode(&img).unwrap());
    measure("JPEG max 190 KB", || small.encode(&img).unwrap());
    let palette = Export {
        png: pico::indexed::PngMode::Indexed,
        ..Default::default()
    };
    let limited = Export {
        png_limit_kib: Some(150),
        png_allow_shrink: true,
        ..palette
    };
    measure("PNG 256", || palette.encode(&img).unwrap());
    measure("PNG max 150 KB", || limited.encode(&img).unwrap());
    for cfg in [photo, small, palette, limited] {
        let r = cfg.encode_detailed(&img).unwrap();
        println!("{}", r.summary());
    }
}
