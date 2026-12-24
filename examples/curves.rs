//! 12 MP timing comparison. Times the CPU pixel work before GPUI upload.
use image::{Rgba, RgbaImage};
use pico::{
    edit::Rect,
    tone::{Curve, Shift, Tone},
};
use std::{hint::black_box, time::Instant};

fn measure(label: &str, mut work: impl FnMut() -> RgbaImage) {
    black_box(work());
    let mut samples = std::array::from_fn::<_, 7, _>(|_| {
        let start = Instant::now();
        let img = work();
        let elapsed = start.elapsed();
        black_box(img);
        elapsed
    });
    samples.sort();
    println!("{label:24} {:.2} ms", samples[3].as_secs_f64() * 1000.);
}
fn main() {
    let photo = RgbaImage::from_fn(4000, 3000, |x, y| {
        Rgba([
            (x / 6 + y / 10) as u8,
            (x * y / 2000) as u8,
            (y / 10 + x / 113) as u8,
            255,
        ])
    });
    let target = pico::files::decode(include_bytes!("../assets/cape.svg").to_vec(), true).unwrap();
    let grade = pico::grade::Grade::new(pico::grade::Profile::measure(&target.pixels).unwrap());
    let mut poster = pico::poster::Poster {
        colors: pico::colors::dominant(&target.pixels)
            .iter()
            .map(|p| p.color)
            .collect(),
        ..Default::default()
    };
    measure("reference match", || grade.apply(&photo).unwrap());
    measure("solid palette", || poster.apply(&photo).unwrap());
    poster.dither = 100;
    measure("dither palette", || poster.apply(&photo).unwrap());
    let full = Rect::full(photo.dimensions());
    let crop = Rect {
        x: 2237,
        y: 1102,
        w: 800,
        h: 540,
    };
    let mut basic = Tone::default();
    basic.curves.0[0] = Curve::CONTRAST;
    basic.curves.0[3] = Curve::LIFT;
    let mut mixed = basic;
    mixed.shadows = 25;
    mixed.mixer.bands[1] = Shift {
        hue: 10,
        saturation: 28,
        light: -8,
    };
    let new_proxy = || full.resampled(&photo, (1440, 1080), false).unwrap();
    measure("initial downsample", new_proxy);
    let preview = new_proxy();
    let zoom = crop.resampled(&photo, (crop.w, crop.h), false).unwrap();
    for (label, op) in [("curves", basic), ("curves + HSL", mixed)] {
        measure(&format!("{label} full"), || op.apply(&photo));
        measure(&format!("{label} draft"), || op.apply(&preview));
        measure(&format!("{label} zoomed"), || op.apply(&zoom));
    }
}
