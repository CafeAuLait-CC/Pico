use image::{GrayImage, Luma, Rgba, RgbaImage};
use pico::{
    mask::Key,
    refine::{Refinement, Seed, Stroke},
};
use std::sync::Arc;

fn stroke(start: (u32, u32), end: (u32, u32), add: bool) -> Arc<Stroke> {
    Arc::new(Stroke {
        shape: pico::refine::Footprint::Brush,
        limit: None,
        diameter: 5,
        softness: 0,
        add,
        points: vec![start, end],
    })
}
#[test]
fn add_and_protect_restore_existing_alpha() {
    let src = RgbaImage::from_pixel(64, 32, Rgba([35, 40, 45, 128]));
    let key = Key {
        target: None,
        ..Default::default()
    };
    let mut r = Refinement {
        seed: Seed::Blank,
        strokes: vec![stroke((0, 0), (63, 31), true)],
    };
    let cut = key.refined(&src, &r, false).unwrap();
    assert_eq!(cut[(32, 16)][3], 0);
    assert_eq!(cut[(0, 0)][3], 0);
    assert_eq!(cut[(63, 31)][3], 0);
    assert_eq!(cut[(0, 31)][3], 128);
    let previous = r.clone();
    r.strokes.push(stroke((32, 0), (32, 31), false));
    let after = key.refined(&src, &r, false).unwrap();
    assert_eq!(after[(32, 16)], src[(32, 16)]);
    assert_eq!(after[(20, 10)][3], 0);
    assert_eq!(key.refined(&src, &previous, false).unwrap(), cut);
    r.extend((59, 30));
    assert!(!r.extend((59, 30)));
}
#[test]
fn grayscale_grow_preserves_soft_subject_mask() {
    let src = RgbaImage::from_pixel(9, 9, Rgba([128; 4]));
    let mut m = GrayImage::from_pixel(9, 9, Luma([100]));
    m[(4, 4)] = Luma([157]);
    let mut r = Refinement {
        seed: Seed::Subject(Arc::new(m)),
        strokes: vec![],
    };
    let key = Key {
        grow: 1,
        ..Default::default()
    };
    let mask = key.refined(&src, &r, true).unwrap();
    assert_eq!(mask[(3, 4)], Rgba([157, 157, 157, 255]));
    assert_eq!(mask[(2, 4)], Rgba([100, 100, 100, 255]));
    r.seed = Seed::Subject(Arc::new(GrayImage::new(10, 10)));
    assert!(key.refined(&src, &r, false).is_err());
}

#[test]
fn thin_and_soft_strokes() {
    let mut m = GrayImage::new(90, 12);
    let mut stroke = Stroke {
        shape: pico::refine::Footprint::Brush,
        limit: None,
        diameter: 1,
        softness: 0,
        add: true,
        points: vec![(0, 0), (89, 0)],
    };
    stroke.paint(&mut m);
    assert!(m.rows().next().unwrap().all(|p| p[0] == 255));
    assert_eq!(m[(42, 1)][0], 0);
    stroke.points = vec![(45, 6)];
    stroke.softness = 100;
    stroke.diameter = 8;
    stroke.paint(&mut m);
    assert_eq!(m[(45, 6)][0], 255);
    assert!((1..255).contains(&m[(47, 6)][0]));
    assert_eq!(m[(50, 6)][0], 0);
}

#[test]
fn optimized_stroke_matches_per_segment_reference() {
    let (w, h) = (160, 111);
    let points = [
        (0, 1),
        (146, 108),
        (150, 99),
        (150, 99),
        (107, 49),
        (99, 55),
        (111, 57),
        (0, 84),
        (156, 25),
    ];
    let before = GrayImage::from_fn(w, h, |x, y| Luma([(x * 13 + y * 7) as u8]));
    for (diameter, softness) in [
        (1, 0),
        (2, 15),
        (13, 0),
        (19, 90),
        (42, 54),
        (151, 100),
        (512, 71),
    ] {
        for add in [true, false] {
            let stroke = Stroke {
                shape: pico::refine::Footprint::Brush,
                limit: None,
                diameter,
                softness,
                add,
                points: points.to_vec(),
            };
            let mut actual = before.clone();
            stroke.paint(&mut actual);
            let radius = diameter as f32 / 2.;
            let outer = radius + 0.5;
            let transition = (radius * softness as f32 / 100. + 1.).min(outer);
            for (i, j, p) in actual.enumerate_pixels() {
                let mut expected = before[(i, j)][0];
                for pair in points.windows(2) {
                    let [(x, y), (u, v)] = [pair[0], pair[1]].map(|(x, y)| (x as f32, y as f32));
                    let (a, b) = (i as f32 - x, j as f32 - y);
                    let (dx, dy) = (u - x, v - y);
                    let inv = 1. / (dx * dx + dy * dy).max(1.);
                    let t = ((a * dx + b * dy) * inv).clamp(0., 1.);
                    let d = (a - t * dx).powi(2) + (b - t * dy).powi(2);
                    let opacity = (255. * (outer - d.sqrt()) / transition).round() as u8;
                    expected = if add {
                        expected.max(opacity)
                    } else {
                        expected.min(255 - opacity)
                    };
                }
                assert_eq!(p[0], expected, "{diameter} {softness} at {i} {j}");
            }
        }
    }
}

#[test]
fn limited_add_and_restore_use_original_visible_rgb() {
    let src = RgbaImage::from_fn(80, 40, |x, _| {
        Rgba(match x {
            0..=9 => [211, 211, 211, 0],
            10..=19 => [206, 206, 206, 110],
            20..=39 => [211, 211, 211, 155],
            40..=49 => [14, 33, 62, 255],
            _ => [211, 211, 211, 255],
        })
    });
    let k = Key {
        target: None,
        ..Default::default()
    };
    let mut brush = stroke((25, 20), (70, 20), true);
    Arc::make_mut(&mut brush).diameter = 52;
    Arc::make_mut(&mut brush).limit = Some(([211; 3], 18));
    let mut selection = Refinement {
        seed: Seed::Blank,
        strokes: vec![brush],
    };
    let mask = k.refined(&src, &selection, true).unwrap();
    for x in [15, 22, 60] {
        assert_eq!(mask[(x, 20)][0], 255)
    }
    for x in [6, 47] {
        assert_eq!(mask[(x, 20)][0], 0)
    }
    let mut restore = stroke((55, 20), (15, 20), false);
    Arc::make_mut(&mut restore).limit = Some(([211; 3], 0));
    selection.strokes.push(restore);
    let result = k.refined(&src, &selection, false).unwrap();
    assert_eq!(result[(22, 20)], src[(22, 20)]);
    assert_eq!(result[(16, 20)][3], 0);
    assert_eq!(result[(42, 20)], src[(42, 20)]);
    assert_eq!(result[(22, 9)][3], 0);
}

#[test]
fn key_preview_reuses_only_valid_pixels_and_strokes() {
    use pico::mask::{Match, Pin, Scope};
    let mut cache = Default::default();
    let mut src = Arc::new(RgbaImage::from_fn(92, 74, |x, y| {
        Rgba([x as u8 * 2, y as u8 * 3, 111, 195])
    }));
    let mut key = Key {
        mode: Match::Sample([100, 75, 111], 20),
        target: None,
        ..Default::default()
    };
    let mut r = Refinement::default();
    for step in 0..20 {
        match step {
            0 => {}
            1 => r.strokes.push(stroke((5, 62), (72, 62), true)),
            2 => {
                r.extend((64, 30));
            }
            3 => {
                r.strokes.push(stroke((50, 15), (50, 62), false));
            }
            4 => {
                Arc::make_mut(r.strokes.last_mut().unwrap()).limit = Some(([100, 75, 111], 25));
            }
            5 => {
                key.target = Some([5, 6, 7]);
                key.feather = 1.5;
            }
            6 => {
                key.scope = Scope::Point(48, 24);
                key.falloff = 6;
            }
            7 => {
                key.grow = 2;
                key.decontaminate = true;
            }
            8 => key.invert = true,
            9 => key.radius = 2,
            10 => {
                r.strokes.pop();
            }
            11 => {
                key.extra[0] = Some(Pin {
                    color: [150, 180, 111],
                    point: (75, 60),
                })
            }
            12 => src = Arc::new(RgbaImage::from_pixel(92, 74, Rgba([100, 75, 111, 128]))),
            13 => {
                r.seed = Seed::Subject(Arc::new(GrayImage::from_fn(92, 74, |x, _| {
                    Luma([(x * 2) as u8])
                })));
            }
            14 => {
                r.seed = Seed::Subject(Arc::new(GrayImage::from_pixel(92, 74, Luma([51]))));
            }
            15 => r.seed = Seed::Blank,
            16 => {
                key = Key::default();
            }
            17 => {
                r.strokes.clear();
            }
            18 => {
                r.seed = Seed::Color;
            }
            _ => {
                *Arc::make_mut(&mut src) = RgbaImage::from_pixel(92, 74, Rgba([255; 4]));
            }
        }
        for show in [false, true] {
            let preview = key.preview(&src, &r, show, &mut cache).unwrap();
            assert!(
                preview == key.refined(&src, &r, show).unwrap(),
                "step {step}, mask {show}"
            );
        }
    }
}

#[test]
fn area_thresholds_keep_long_lines_and_border_holes() {
    let src = RgbaImage::from_fn(64, 32, |x, y| {
        let mut selected = (2..51).contains(&x) && y == 0
            || (1..5).contains(&x) && (4..8).contains(&y)
            || x >= 20 && y >= 6;
        if (30..34).contains(&x) && (12..16).contains(&y)
            || x == 23 && (8..25).contains(&y)
            || x == 63 && y == 14
        {
            selected = false
        }
        Rgba(if selected { [255; 4] } else { [0, 0, 0, 255] })
    });
    let mask = Key {
        specks: 16,
        holes: 16,
        ..Default::default()
    }
    .mask(&src);
    assert_eq!(mask[(1, 5)][0], 0);
    assert_eq!(mask[(10, 0)][0], 255);
    assert_eq!(mask[(30, 15)][0], 255);
    assert_eq!(mask[(23, 20)][0], 0);
    assert_eq!(mask[(63, 14)][0], 0);
    let smaller = Key {
        specks: 15,
        holes: 15,
        ..Default::default()
    }
    .mask(&src);
    assert_eq!(smaller[(2, 5)][0], 255);
    assert_eq!(smaller[(30, 15)][0], 0);
}
#[test]
fn area_cleanup_follows_inversion_and_preserves_other_soft_edges() {
    let src = Arc::new(RgbaImage::from_pixel(12, 12, Rgba([51, 82, 145, 144])));
    let mut seed = GrayImage::new(12, 12);
    seed[(1, 1)] = Luma([150]);
    for x in 2..11 {
        seed[(x, 2)] = Luma([192]);
    }
    let r = Refinement {
        seed: Seed::Subject(Arc::new(seed)),
        strokes: vec![],
    };
    let mut cache = Default::default();
    for (invert, specks, holes, spot, line) in [
        (false, 1, 0, 0, 192),
        (true, 0, 1, 255, 63),
        (false, 0, 0, 150, 192),
    ] {
        let k = Key {
            target: None,
            invert,
            specks,
            holes,
            ..Default::default()
        };
        let m = k.preview(&src, &r, true, &mut cache).unwrap();
        assert_eq!(m[(1, 1)][0], spot);
        assert_eq!(m[(2, 2)][0], line);
        assert_eq!(m, k.refined(&src, &r, true).unwrap());
    }
}

#[test]
fn skip_hidden_breaks_fill_paths_and_invalidates_preview() {
    use pico::mask::{Match, Scope};
    let src = Arc::new(RgbaImage::from_fn(9, 4, |x, _| {
        Rgba([
            255,
            255,
            255,
            if x == 4 {
                0
            } else if x == 5 {
                1
            } else {
                255
            },
        ])
    }));
    let mut cache = pico::brush::SelectionCache::default();
    let strokes = Refinement {
        seed: Seed::Color,
        strokes: vec![],
    };
    for mode in [Match::White(250), Match::Sample([252; 3], 8)] {
        let mut k = Key {
            mode,
            scope: Scope::Point(0, 0),
            falloff: 8,
            ..Default::default()
        };
        for skip in [false, true, false] {
            k.skip_hidden = skip;
            let out = k.preview(&src, &strokes, true, &mut cache).unwrap();
            assert_eq!(out, k.apply(&src, true));
            assert_eq!(out[(6, 2)][0], if skip { 0 } else { 255 });
            assert_eq!(out[(3, 2)][0], 255);
        }
        k.skip_hidden = true;
        k.invert = true;
        assert_eq!(k.mask(&src)[(5, 2)][0], 255);
        k.feather = 1.;
        k.grow = 1;
        assert_eq!(k.apply(&src, false)[(4, 2)], src[(4, 2)]);
        let brush = Refinement {
            seed: Seed::Blank,
            strokes: vec![stroke((0, 2), (7, 2), true)],
        };
        assert_eq!(k.refined(&src, &brush, true).unwrap()[(4, 2)][0], 0);
    }
}

#[test]
fn anti_alias_estimation_ignores_invisible_foreground_rgb() {
    let src = RgbaImage::from_fn(3, 1, |x, _| {
        Rgba([[255; 4], [128, 128, 255, 255], [0, 0, 255, 0]][x as usize])
    });
    let key = Key {
        decontaminate: true,
        target: None,
        ..Default::default()
    };
    assert_eq!(key.apply(&src, false)[(1, 0)], src[(1, 0)]);
}

#[test]
fn wide_fringe_removes_matte_from_diagonal_across_chunk_boundary() {
    let src = RgbaImage::from_fn(137, 28, |x, y| {
        let b = match x + y {
            0..=71 => 255,
            72 => 192,
            73 => 128,
            74 => 64,
            _ => 0,
        };
        Rgba([b, b, 255, 255])
    });
    let key = Key {
        fringe: 3,
        decontaminate: true,
        target: None,
        ..Default::default()
    };
    let out = key.apply(&src, false);
    let mask = key.mask(&src);
    let recolored = Key {
        target: Some([255, 0, 0]),
        ..key
    }
    .apply(&src, false);
    for y in 0..28 {
        for (k, b) in [192, 128, 64, 0].into_iter().enumerate() {
            let p = (72 + k as u32 - y, y);
            assert_eq!(out[p].0, [0, 0, 255, 255 - b], "at {p:?}");
            assert_eq!(recolored[p].0, [b, 0, 255 - b, 255]);
            assert_eq!(mask[p][0], b);
        }
    }
}

#[test]
fn wider_matte_respects_thin_objects_texture_and_existing_alpha() {
    let key = Key {
        fringe: 4,
        decontaminate: true,
        target: None,
        ..Default::default()
    };
    let src = RgbaImage::from_fn(9, 1, |x, _| {
        Rgba(match x {
            0 | 4 | 8 => [255; 4],
            1 | 3 => [255, 128, 128, 128],
            2 => [255, 0, 0, 255],
            5 => [0, 0, 255, 255],
            6 => [220, 60, 50, 255],
            _ => [90, 90, 90, 255],
        })
    });
    let out = key.apply(&src, false);
    assert_eq!(out[(1, 0)].0, [255, 0, 0, 64]);
    assert_eq!(out[(3, 0)], out[(1, 0)]);
    for i in [2, 5, 6, 7] {
        assert_eq!(out[(i, 0)], src[(i, 0)]);
    }
}

#[test]
fn edge_cache_tracks_brush_identity_and_invalidation_for_both_targets() {
    let src = Arc::new(RgbaImage::from_fn(142, 40, |x, _| {
        let b = match x % 10 {
            0 => 255,
            1 => 192,
            2 => 128,
            3 => 64,
            _ => 0,
        };
        Rgba([b, b, 255, 255])
    }));
    let mut cache = Default::default();
    let mut key = Key {
        fringe: 3,
        decontaminate: true,
        target: None,
        ..Default::default()
    };
    let mut r = Refinement::default();
    for i in 0..12 {
        match i {
            0 => {}
            1 => key.target = Some([202, 5, 9]),
            2 => key.amount = 68,
            3 => key.fringe = 1,
            4 => key.fringe = 3,
            5 => r.strokes.push(stroke((13, 22), (128, 22), true)),
            6 => r.strokes[0] = stroke((10, 13), (82, 28), false),
            7 => r.strokes.clear(),
            8 => key.mode = pico::mask::Match::White(180),
            9 => key.feather = 2.,
            10 => key.defocus = Some(Default::default()),
            _ => key.target = None,
        }
        for mask in [false, true, false] {
            assert_eq!(
                key.preview(&src, &r, mask, &mut cache).unwrap(),
                key.refined(&src, &r, mask).unwrap(),
                "step {i}, mask {mask}"
            );
        }
    }
}

#[test]
fn curved_fringe_matches_known_alpha_even_for_tiny_coverage() {
    let distance = |x: u32, y: u32| {
        let x = x as f32 - 97.;
        let y = y as f32 - 83.;
        let (d, a) = ((x * x + y * y).sqrt(), y.atan2(x));
        d - 56. - 9. * (a * 9.).cos()
    };
    let alpha = |x, y| (0.5 - (distance(x, y) - 1.) / 3.).clamp(0., 1.);
    let src = RgbaImage::from_fn(194, 166, |x, y| {
        let [r, g, b] = [230., 75., 43.].map(|c| (255. - alpha(x, y) * (255. - c)).round() as u8);
        Rgba([r, g, b, 255])
    });
    let key = Key {
        mode: pico::mask::Match::White(255),
        fringe: 3,
        decontaminate: true,
        target: None,
        ..Default::default()
    };
    let out = key.apply(&src, false);
    let mut failures = vec![];
    let mut total = 0u64;
    for (x, y, p) in out.enumerate_pixels() {
        let expected = (alpha(x, y) * 255.).round() as u8;
        let error = p[3].abs_diff(expected);
        total += u64::from(error);
        if error > 3 {
            failures.push((x, y, src[(x, y)].0, p.0, expected, error))
        }
    }
    failures.sort_by_key(|p| std::cmp::Reverse(p.5));
    assert!(
        failures.is_empty(),
        "{} curved edge errors, sum {total}, worst {:?}",
        failures.len(),
        &failures[..10.min(failures.len())]
    );
}

#[test]
fn edge_alignment_corrects_displaced_mask_and_respects_thin_lines() {
    let truth = |x: u32, y: u32| {
        let edge = 30. + (y as f32 * 0.07).sin() * 9.;
        let main = (edge - x as f32 + 0.5).clamp(0., 1.);
        let strand = if (x as f32 - edge - 3.).abs() < 0.51 {
            1.
        } else {
            0.
        };
        ((main + strand) * 255.).round() as u8
    };
    let image = Arc::new(RgbaImage::from_fn(60, 193, |x, y| {
        let a = u32::from(truth(x, y));
        let v = |c: u32| ((c * (255 - a) + 255 * a + 127) / 255) as u8;
        Rgba([v(29), v(42), v(91), 255])
    }));
    let rough = Refinement {
        seed: Seed::Subject(Arc::new(GrayImage::from_fn(60, 193, |x, y| {
            Luma([if (x as f32) < 32. + (y as f32 * 0.07).sin() * 9. {
                255
            } else {
                0
            }])
        }))),
        strokes: vec![],
    };
    let mut cache = pico::brush::SelectionCache::default();
    let mut baseline = 0;
    for r in [0, 6, 2, 8, 1, 0] {
        let k = Key {
            align: r,
            target: None,
            ..Default::default()
        };
        let cut = k.preview(&image, &rough, false, &mut cache).unwrap();
        let mask = k.preview(&image, &rough, true, &mut cache).unwrap();
        assert!(mask == k.refined(&image, &rough, true).unwrap());
        let mut error = 0;
        for (x, y, p) in cut.enumerate_pixels() {
            assert_eq!(255 - p[3], mask[(x, y)][0]);
            error += u32::from(truth(x, y).abs_diff(255 - p[3]));
        }
        eprintln!("radius {r} total coverage error {error}");
        if r == 0 {
            baseline = error;
        }
        if r > 0 {
            assert!(error < baseline);
        }
        if r >= 6 {
            assert!(error * 4 < baseline);
        }
    }
}

#[test]
fn edge_alignment_ignores_hidden_rgb_low_contrast_and_unrelated_color() {
    let r = Refinement {
        seed: Seed::Subject(Arc::new(GrayImage::from_fn(21, 5, |x, _| {
            Luma([if x < 10 { 255 } else { 0 }])
        }))),
        strokes: vec![],
    };
    let k = Key {
        align: 5,
        ..Default::default()
    };
    let low = RgbaImage::from_fn(21, 5, |x, _| Rgba([93 + x as u8 / 4, 91, 130, 255]));
    assert_eq!(
        k.refined(&low, &r, true).unwrap(),
        Key::default().refined(&low, &r, true).unwrap()
    );
    let mut src = RgbaImage::from_fn(21, 5, |x, _| {
        if x <= 10 {
            Rgba([255; 4])
        } else {
            Rgba([4, 4, 4, 255])
        }
    });
    src[(12, 2)] = Rgba([240, 0, 0, 255]);
    src[(7, 2)] = Rgba([55, 123, 222, 0]);
    let a = k.refined(&src, &r, true).unwrap();
    assert_eq!(a[(12, 2)][0], 0);
    assert_eq!(a[(10, 2)][0], 255);
    src[(7, 2)] = Rgba([0; 4]);
    assert_eq!(a, k.refined(&src, &r, true).unwrap());
}
