use image::{Rgba, RgbaImage};
use pico::files::{Trace, TraceMode, raster};

fn trace() -> Trace {
    Trace {
        mode: TraceMode::Exact,
        ..Default::default()
    }
}

#[test]
fn half_alpha_runs_merge_without_an_embedded_image() {
    let src = RgbaImage::from_fn(60, 40, |x, y| {
        if x < 20 && y < 20 {
            Rgba([255, 0, 0, 85])
        } else if x > 30 {
            Rgba([0, 255, 0, 192])
        } else {
            Rgba([0; 4])
        }
    });
    let svg = trace().run(&src).unwrap();
    let xml = std::str::from_utf8(&svg).unwrap();
    assert!(!xml.contains("<image"));
    assert_eq!(xml.matches('M').count(), 2);
    assert!(xml.contains("fill-opacity"));
    let result = raster(&svg, None).unwrap();
    assert_eq!(src, result);
    let scaled = raster(&svg, Some((180, 120))).unwrap();
    for (x, y, p) in scaled.enumerate_pixels() {
        assert_eq!(*p, src[(x / 3, y / 3)]);
    }
}

#[test]
fn irregular_runs_and_big_flat_art_keep_their_pixels() {
    let mixed = RgbaImage::from_fn(71, 33, |x, y| {
        Rgba([
            if x % 7 > y % 4 { 255 } else { 0 },
            0,
            255,
            ((x * 37 + y * 83) % 255 + 1) as u8,
        ])
    });
    let svg = trace().run(&mixed).unwrap();
    assert_eq!(mixed, raster(&svg, None).unwrap());
    let flat = RgbaImage::from_pixel(5000, 900, Rgba([12, 34, 56, 255]));
    let svg = trace().run(&flat).unwrap();
    assert!(svg.len() < 250);
    assert!(std::str::from_utf8(&svg).unwrap().contains("h5000v900"));
}

#[test]
fn excessive_palette_fails_early() {
    let src = RgbaImage::from_fn(128, 128, |x, y| Rgba([x as u8, y as u8, 15, 255]));
    assert!(trace().run(&src).is_err());
}

#[test]
fn monochrome_trace_preserves_holes_and_uses_requested_paint() {
    use pico::files::MonoSource::*;
    for source in [Dark, Light, Alpha, Coverage] {
        let src = RgbaImage::from_fn(64, 64, |x, y| {
            let d = (x.abs_diff(32)).pow(2) + (y.abs_diff(32)).pow(2);
            let ring = (81..=625).contains(&d);
            Rgba(match (source, ring) {
                (Light, true) => [255; 4],
                (Light, false) => [0, 0, 0, 255],
                (Dark, true) => [18, 20, 22, 255],
                (Dark, false) => [255; 4],
                (Coverage, true) => [201, 44, 16, 255],
                (Coverage, false) => [255, 255, 255, 0],
                (Alpha, true) => [255, 255, 255, 110],
                (Alpha, false) => [50, 40, 30, 109],
            })
        });
        let trace = Trace {
            source,
            mode: TraceMode::Mono,
            threshold: 110,
            ink: [225, 61, 21],
            ..Default::default()
        };
        let bytes = trace.run(&src).unwrap();
        let xml = std::str::from_utf8(&bytes).unwrap();
        assert!(xml.contains("#e13d15") && !xml.contains("<image"));
        let pixels = raster(&bytes, Some((128, 128))).unwrap();
        assert_eq!(pixels[(64, 64)][3], 0);
        assert_eq!(pixels[(0, 0)][3], 0);
        assert_eq!(pixels[(96, 64)].0, [225, 61, 21, 255]);
    }
}

#[test]
fn legacy_recipes_and_custom_alpha() {
    use pico::files::Contour;
    for (old, mode) in [(true, Contour::Pixel), (false, Contour::Smooth)] {
        let trace: Trace = serde_json::from_value(
            serde_json::json!({"mode":"Color","threshold":90,"colors":15,"speckle":1,"pixel":old}),
        )
        .unwrap();
        assert_eq!(trace.contour, mode);
        assert_eq!(trace.alpha, 128);
        assert_eq!(
            trace,
            serde_json::from_slice(&serde_json::to_vec(&trace).unwrap()).unwrap()
        );
    }
    let src = RgbaImage::from_fn(75, 55, |x, y| {
        Rgba([
            50,
            110,
            60,
            if y == 0 {
                0
            } else if x < 25 {
                65
            } else if x < 50 {
                66
            } else {
                255
            },
        ])
    });
    let trace = Trace {
        alpha: 66,
        contour: Contour::Polygon,
        ..Default::default()
    };
    let svg = trace.run(&src).unwrap();
    let dst = raster(&svg, None).unwrap();
    assert_eq!(dst[(10, 20)][3], 0);
    assert_eq!(dst[(40, 20)][3], 255);
    assert_eq!(dst[(60, 20)][3], 255);
}
#[test]
fn color_trace_keeps_isolated_transparent_cutouts() {
    use pico::files::Contour::*;
    for contour in [Pixel, Polygon, Smooth, Compact] {
        let src = RgbaImage::from_fn(180, 120, |x, y| {
            Rgba(if (17..32).contains(&x) && (8..21).contains(&y) {
                [22, 33, 44, 0]
            } else if x < 90 {
                [172, 20, 37, 255]
            } else {
                [0, 87, 153, 255]
            })
        });
        let trace = Trace {
            contour,
            ..Default::default()
        };
        let svg = trace.run(&src).unwrap();
        let dst = raster(&svg, None).unwrap();
        assert_eq!(dst.dimensions(), src.dimensions());
        assert_eq!(
            dst[(24, 14)][3],
            0,
            "contour={contour:?}: {}",
            String::from_utf8_lossy(&svg)
        );
        for pos in [(6, 14), (94, 20), (32, 90)] {
            assert_eq!(dst[pos][3], 255);
        }
    }
}

#[test]
fn interactive_trace_matches_fresh_after_each_setting_or_image_change() {
    use pico::files::{Contour, MonoSource};
    let mut cache = Default::default();
    let art = [(84, 62), (84, 62), (62, 84)];
    for (i, (w, h)) in art.into_iter().enumerate() {
        let src = RgbaImage::from_fn(w, h, |x, y| {
            Rgba([
                if x > w / 2 { 190 } else { 22 + i as u8 * 8 },
                y as u8,
                84,
                if y < h / 2 { 120 } else { 255 },
            ])
        });
        let mut trace = Trace::default();
        for step in 0..8 {
            match step {
                0 => {}
                1 => trace.alpha = 100,
                2 => trace.contour = Contour::Compact,
                3 => trace.colors = 2,
                4 => trace.speckle = 4,
                5 => {
                    trace.mode = TraceMode::Mono;
                    trace.source = MonoSource::Alpha
                }
                6 => trace.ink = [65, 32, 11],
                _ => trace.mode = TraceMode::Exact,
            }
            assert_eq!(
                trace.run_cached(&src, &mut cache).unwrap(),
                trace.run(&src).unwrap(),
                "{trace:?}"
            );
        }
    }
}

#[test]
fn layered_color_coverage_survives_repaint_and_cache_invalidation() {
    use pico::files::{self, Contour::*};
    for contour in [Smooth, Compact, Pixel, Polygon] {
        let mut cache = Default::default();
        for levels in [
            [0, 16, 64, 99, 145, 202, 255],
            [0, 50, 66, 117, 185, 243, 255],
        ] {
            let img = RgbaImage::from_fn(350, 160, |x, y| {
                let a = levels[(x / 50) as usize];
                Rgba(if y < 80 {
                    [222, 65, 23, a]
                } else {
                    [37, 80, 122, a]
                })
            });
            let trace = Trace {
                layered: true,
                contour,
                ..Default::default()
            };
            let svg = trace.run_cached(&img, &mut cache).unwrap();
            assert_eq!(svg, trace.run(&img).unwrap());
            let xml = std::str::from_utf8(&svg).unwrap();
            assert!(xml.contains("<mask") && !xml.contains("<image"));
            let src = files::decode(svg, true).unwrap();
            let mut paints = pico::vector::Repaint::new(&src).unwrap();
            let original = paints.colors()[0].0;
            paints.change(original, [200, 44, 56]);
            let adjusted = paints.render().unwrap();
            for (i, alpha) in levels.into_iter().enumerate() {
                for y in [32, 120] {
                    let pos = (25 + 50 * i as u32, y);
                    let actual = src.pixels[pos][3];
                    assert!(
                        actual.abs_diff(alpha) <= 2,
                        "{contour:?}, {pos:?}: {actual} expected {alpha}"
                    );
                    assert!(
                        adjusted.pixels[pos][3].abs_diff(alpha) <= 2,
                        "Repaint: {pos:?} got {:?}",
                        adjusted.pixels[pos]
                    );
                }
            }
        }
    }
}

#[test]
fn layered_smooth_alpha_and_uniform_opacity() {
    for flat in [Some(87), None] {
        let img = RgbaImage::from_fn(510, 120, |x, _| {
            Rgba([225, 67, 31, flat.unwrap_or((x / 2 + 1) as u8)])
        });
        let trace = Trace {
            layered: true,
            contour: pico::files::Contour::Pixel,
            speckle: 0,
            ..Default::default()
        };
        let svg = trace.run(&img).unwrap();
        let rendered = raster(&svg, None).unwrap();
        let mut sum = 0usize;
        for x in 0..510 {
            let a = img[(x, 60)][3];
            let b = rendered[(x, 60)][3];
            assert!(a.abs_diff(b) <= 18, "{x} {a} actual {b}");
            sum += a.abs_diff(b) as usize;
        }
        assert!(sum <= 510 * 9);
    }
}

#[test]
fn single_ink_layers_ignore_source_paint_and_retain_nearby_opacities() {
    use pico::files::{Contour, MonoSource};
    // Nine adjacent translucent values would collapse into one fixed-width bin.
    let src = RgbaImage::from_fn(550, 64, |x, y| {
        let a = match x / 50 {
            0 => 0,
            10 => 255,
            i => 125 + i as u8 * 3,
        };
        Rgba([x as u8, y as u8, 160, a])
    });
    let mut cache = Default::default();
    for ink in [[51, 33, 200], [189, 153, 32]] {
        let trace = Trace {
            mode: TraceMode::Mono,
            source: MonoSource::Coverage,
            threshold: 254,
            speckle: 0,
            ink,
            contour: Contour::Pixel,
            ..Default::default()
        };
        let data = trace.run_cached(&src, &mut cache).unwrap();
        assert_eq!(data, trace.run(&src).unwrap());
        assert!(!std::str::from_utf8(&data).unwrap().contains("<image"));
        let img = raster(&data, None).unwrap();
        let mut errors = 0u32;
        for x in (25..550).step_by(50) {
            let p = img[(x, 32)].0;
            let alpha = src[(x, 32)][3];
            errors += p[3].abs_diff(alpha) as u32;
            assert!(p[3].abs_diff(alpha) <= 3, "{x} {p:?} expected {alpha}");
            if alpha != 0 {
                assert!((0..3).all(|i| p[i].abs_diff(ink[i]) <= 2))
            }
        }
        assert!(errors <= 10);
    }
}

#[test]
fn exact_contours_keep_all_four_by_four_binary_shapes() {
    // 256 tiles per row. Split the 65,536 shapes across 16 documents
    // so the test stays comfortably under the segmented-region limit.
    for group in 0..16 {
        let art = RgbaImage::from_fn(256 * 5, 16 * 5, |x, y| {
            let bits: u32 = group * 4096 + (y / 5) * 256 + x / 5;
            let (col, row) = (x % 5, y % 5);
            if col < 4 && row < 4 && bits & (1 << (col + 4 * row)) != 0 {
                Rgba([255, 0, 255, 144])
            } else {
                Rgba([0; 4])
            }
        });
        let svg = trace().run(&art).unwrap();
        let output = raster(&svg, None).unwrap();
        assert!(art.pixels().eq(output.pixels()), "group {group}");
    }
}

#[test]
fn exact_contours_separate_point_contacts_and_join_nested_boundaries() {
    let art = RgbaImage::from_fn(90, 90, |x, y| {
        let border = x.min(89 - x).min(y.min(89 - y));
        if border < 4 || (10..20).contains(&border) || (x == y && border >= 30) {
            Rgba([255, 0, 0, 192])
        } else {
            Rgba([0; 4])
        }
    });
    let svg = trace().run(&art).unwrap();
    let xml = std::str::from_utf8(&svg).unwrap();
    assert_eq!(xml.matches('Z').count(), 34);
    assert_eq!(raster(&svg, None).unwrap(), art);
    let zoom = raster(&svg, Some((270, 270))).unwrap();
    assert!(
        zoom.enumerate_pixels()
            .all(|(x, y, p)| *p == art[(x / 3, y / 3)])
    );
}

#[test]
fn exact_filled_staircase_uses_a_single_contour() {
    let art = RgbaImage::from_fn(512, 512, |x, y| {
        if x <= y {
            Rgba([10, 23, 94, 255])
        } else {
            Rgba([0; 4])
        }
    });
    let svg = trace().run(&art).unwrap();
    let xml = std::str::from_utf8(&svg).unwrap();
    assert_eq!(xml.matches('Z').count(), 1);
    assert!(svg.len() < 3000);
    assert_eq!(raster(&svg, None).unwrap(), art);
}
