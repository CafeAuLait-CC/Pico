//! cargo run --release --example bench
use image::{Rgba, RgbaImage};
use pico::edit::{Edit, Paint, Rect};
use pico::mask::{Key, Match, Scope};
use std::time::Instant;

fn main() {
    let dims = (1920, 1080);
    let src = RgbaImage::from_fn(dims.0, dims.1, |x, y| {
        Rgba([
            (x / 4) as u8,
            (y / 3) as u8,
            (x + y) as u8,
            if x < 128 { x as u8 * 2 } else { 255 },
        ])
    });
    let flat = RgbaImage::from_fn(dims.0, dims.1, |x, y| {
        if x > 400 && x < 1500 && y > 120 && y < 950 && x % 32 != 0 {
            Rgba([28, 90, 120, 255])
        } else {
            Rgba([255; 4])
        }
    });
    for (name, key) in [
        ("pure white", Key::default()),
        (
            "sample Lab",
            Key {
                mode: Match::Sample([250; 3], 20),
                ..Key::default()
            },
        ),
        (
            "border",
            Key {
                scope: Scope::Border,
                ..Key::default()
            },
        ),
        (
            "cleanup r6",
            Key {
                radius: 6,
                ..Key::default()
            },
        ),
        (
            "align r6",
            Key {
                align: 6,
                ..Key::default()
            },
        ),
        (
            "grow r8",
            Key {
                grow: 8,
                ..Key::default()
            },
        ),
        (
            "feather 1",
            Key {
                feather: 1.,
                ..Key::default()
            },
        ),
        (
            "feather 8",
            Key {
                feather: 8.,
                ..Key::default()
            },
        ),
    ] {
        let t = Instant::now();
        std::hint::black_box(key.apply(&flat, false));
        println!("{name:18} {:7.1} ms", t.elapsed().as_secs_f64() * 1000.);
    }
    for diameter in [64, 256, 512] {
        let stroke = pico::refine::Stroke {
            shape: pico::refine::Footprint::Brush,
            limit: None,
            diameter,
            softness: 65,
            add: true,
            points: (0..700)
                .map(|i| (225 + i * 2, (525. + 182. * (i as f32 / 90.).sin()) as u32))
                .collect(),
        };
        let mut mask = image::GrayImage::new(dims.0, dims.1);
        let t = Instant::now();
        stroke.paint(&mut mask);
        std::hint::black_box(mask);
        let stroke_ms = t.elapsed().as_secs_f64() * 1000.;
        if diameter == 512 {
            let paint = pico::brush::Brush {
                effect: Paint::Tone(pico::tone::Tone {
                    ev: 5,
                    ..Default::default()
                }),
                strokes: vec![stroke.into()],
            };
            let mut cache = pico::brush::SelectionCache::default();
            std::hint::black_box(paint.preview(&src, false, &mut cache).unwrap());
            for reuse in [false, true] {
                let mut times = std::array::from_fn::<_, 5, _>(|_| {
                    let t = Instant::now();
                    std::hint::black_box(
                        if reuse {
                            paint.preview(&src, false, &mut cache)
                        } else {
                            paint.apply(&src, false)
                        }
                        .unwrap(),
                    );
                    t.elapsed()
                });
                times.sort();
                println!(
                    "local cache {reuse} {:7.2} ms",
                    times[2].as_secs_f64() * 1000.
                );
            }
        }
        println!("stroke {diameter} px      {stroke_ms:7.2} ms");
    }
    let large = RgbaImage::from_pixel(4032, 3024, Rgba([245, 239, 210, 255]));
    let mut arrow = pico::markup::Mark::new(large.dimensions());
    arrow.points = vec![(2331, 1569), (2687, 1710)];
    let mut times = std::array::from_fn::<_, 5, _>(|_| {
        let t = Instant::now();
        std::hint::black_box(arrow.apply(&large).unwrap());
        t.elapsed()
    });
    times.sort();
    println!(
        "12MP arrow         {:7.2} ms",
        times[2].as_secs_f64() * 1000.
    );
    let key = Key {
        mode: Match::Sample([148, 96, 85], 28),
        falloff: 16,
        ..Key::default()
    };
    let mut map = pico::remap::Palette::default();
    map.tolerance = 28;
    map.falloff = 16;
    for col in [[148, 96, 85], [90, 31, 135], [7, 29, 56]] {
        map.change(col, Some([16, 59, 90])).unwrap();
    }
    for (name, run) in [
        (
            "sample Lab flat",
            &(|| key.apply(&flat, false)) as &dyn Fn() -> RgbaImage,
        ),
        ("sample Lab varied", &|| key.apply(&src, false)),
        ("remap varied", &|| map.apply(&src, false)),
    ] {
        let mut times = std::array::from_fn::<_, 9, _>(|_| {
            let t = Instant::now();
            std::hint::black_box(run());
            t.elapsed()
        });
        times.sort();
        println!("{name:18} {:7.2} ms", times[4].as_secs_f64() * 1000.);
    }
    for (name, op) in [
        ("resize 50%", Edit::Resize((960, 540), false)),
        ("resize 200%", Edit::Resize((3840, 2160), false)),
        ("nearest", Edit::Resize((3840, 2160), true)),
        ("soft blur", Edit::Region(Rect::full(dims), Paint::Blur(4))),
        (
            "strong blur",
            Edit::Region(Rect::full(dims), Paint::Blur(48)),
        ),
        ("mosaic", Edit::Region(Rect::full(dims), Paint::Mosaic(24))),
        ("sharpen", Edit::Sharpen(50)),
        ("denoise", Edit::Denoise(40)),
        ("duotone", Edit::Duotone(Default::default())),
        ("vignette", Edit::Vignette(Default::default())),
    ] {
        let t = Instant::now();
        std::hint::black_box(op.apply(&src).unwrap());
        println!("{name:18} {:7.1} ms", t.elapsed().as_secs_f64() * 1000.);
    }
}
