//! Exercise repeated full-size mask previews on a 12 MP photo-sized buffer.
use image::{Rgba, RgbaImage};
use pico::{
    mask::{Key, Match, Scope},
    refine::{Refinement, Stroke},
};
use std::{sync::Arc, time::Instant};
fn main() -> anyhow::Result<()> {
    let src = Arc::new(RgbaImage::from_fn(4032, 3024, |x, y| {
        let v = ((x * 17 + y * 41) % 31) as u8;
        if ((x as i64 - 2016).pow(2) + (y as i64 - 1500).pow(2)) < 1_420_000 {
            Rgba([20 + v, 60, 96, 255])
        } else {
            Rgba([255 - v, 253 - v / 2, 250 - v / 3, 255])
        }
    }));
    for (point, tol) in [((0, 0), 0), ((0, 0), 40), ((2016, 1500), 30)] {
        let start = Instant::now();
        let stroke = Stroke::wand(&src, point, tol, true)?;
        let elapsed = start.elapsed();
        let pico::refine::Footprint::Wand(area) = &stroke.shape else {
            unreachable!()
        };
        let mut mask = image::GrayImage::new(src.width(), src.height());
        let start = Instant::now();
        stroke.paint(&mut mask);
        let replay = start.elapsed();
        let [r, g, b, _] = src[point].0;
        let key = Key {
            mode: Match::Sample([r, g, b], tol),
            scope: Scope::Point(point.0, point.1),
            ..Default::default()
        };
        let start = Instant::now();
        let reference = key.mask(&src);
        let normal = start.elapsed();
        assert!(mask == reference);
        println!(
            "wand {} pixels, build {:.1} ms, replay {:.1} ms, full {:.1} ms",
            area.count(),
            elapsed.as_secs_f64() * 1000.,
            replay.as_secs_f64() * 1000.,
            normal.as_secs_f64() * 1000.
        );
    }
    let key = Key {
        mode: Match::Sample([245, 245, 245], 35),
        scope: Scope::Border,
        radius: 2,
        target: None,
        ..Default::default()
    };
    let mut refine = Refinement::default();
    refine.strokes.push(Arc::new(Stroke {
        shape: pico::refine::Footprint::Brush,
        add: false,
        limit: Some(([30, 60, 96], 26)),
        diameter: 180,
        softness: 15,
        points: vec![(900, 1200), (800, 1500)],
    }));
    let mut cache = Default::default();
    for i in 0..5 {
        refine.extend((830 + i * 12, 1540 + i * 75));
        let t = Instant::now();
        let preview = key.preview(&src, &refine, false, &mut cache)?;
        let cached = t.elapsed();
        let t = Instant::now();
        let full = key.refined(&src, &refine, false)?;
        let fresh = t.elapsed();
        assert!(full == preview);
        println!(
            "step {i} preview {:6.1} ms, full {:6.1} ms",
            cached.as_secs_f64() * 1000.,
            fresh.as_secs_f64() * 1000.
        );
    }
    for gradient in [false, true] {
        let mut key = Key {
            scope: Scope::All,
            ramp: gradient.then_some(pico::mask::Ramp([[240; 3], [218; 3], [210; 3], [255; 3]])),
            falloff: 10,
            ..Default::default()
        };
        key.extra[0] = Some(pico::mask::Pin {
            color: [20, 60, 96],
            point: (2050, 1550),
        });
        let mut cache = Default::default();
        for tol in [4, 10, 18, 26, 40] {
            key.mode = Match::Sample([241, 246, 245], tol);
            let t = Instant::now();
            let preview = key.preview(&src, &Default::default(), false, &mut cache)?;
            let cached = t.elapsed();
            let t = Instant::now();
            let full = key.apply(&src, false);
            let fresh = t.elapsed();
            assert!(full == preview);
            println!(
                "gradient {gradient} tol {tol}: preview {:5.1} ms, full {:5.1} ms",
                cached.as_secs_f64() * 1000.,
                fresh.as_secs_f64() * 1000.
            );
        }
    }
    Ok(())
}
