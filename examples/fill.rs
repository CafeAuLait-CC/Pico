//! Compare full-resolution color changes with a cached 12MP selection.
use image::{Rgba, RgbaImage};
use pico::{frame::Gradient, mask::Key};
use std::{sync::Arc, time::Instant};

fn main() -> anyhow::Result<()> {
    let src = Arc::new(RgbaImage::from_fn(4032, 3024, |x, y| {
        if x > 1900 && (480..2550).contains(&y) {
            Rgba([32, 63, 110, 255])
        } else {
            Rgba([255, 255, 255, if x < 45 { 0 } else { 255 }])
        }
    }));
    let mut cache = Default::default();
    for (label, g, skip_hidden) in [
        ("solid", None, false),
        ("linear 90", Some(Gradient::default()), false),
        (
            "linear 17",
            Some(Gradient {
                angle: 17,
                ..Default::default()
            }),
            false,
        ),
        (
            "radial",
            Some(Gradient {
                radial: true,
                ..Default::default()
            }),
            false,
        ),
        ("skip hidden", None, true),
    ] {
        let k = Key {
            gradient: g,
            skip_hidden,
            ..Default::default()
        };
        let render = |cache: &mut _| k.preview(&src, &Default::default(), false, cache);
        let reference = render(&mut cache)?;
        assert!(reference == k.apply(&src, false));
        let mut ms = vec![];
        for _ in 0..9 {
            let start = Instant::now();
            std::hint::black_box(render(&mut cache)?);
            ms.push(start.elapsed());
        }
        ms.sort();
        println!("{label:12} {:.2} ms", ms[4].as_secs_f32() * 1000.);
    }
    Ok(())
}
