use image::{Rgba, RgbaImage};
use pico::{
    brush::Brush,
    edit::{Edit, Paint, Rect},
    refine::Stroke,
};
use std::sync::Arc;
fn stroke(add: bool, diameter: u32, points: &[(u32, u32)]) -> Arc<Stroke> {
    Arc::new(Stroke {
        shape: pico::refine::Footprint::Brush,
        limit: None,
        diameter,
        softness: 0,
        add,
        points: points.to_vec(),
    })
}
#[test]
fn drawn_effect_only_changes_painted_area_and_scales_alpha() {
    let src = RgbaImage::from_pixel(160, 120, Rgba([200, 70, 90, 180]));
    let mut b = Brush {
        strokes: vec![
            stroke(true, 12, &[(52, 60), (152, 60)]),
            stroke(false, 5, &[(105, 60)]),
        ],
        effect: Paint::Cover(None),
    };
    let mask = b.apply(&src, true).unwrap();
    let erased = b.apply(&src, false).unwrap();
    assert_eq!(mask[(105, 60)][0], 0);
    assert_eq!(erased[(105, 60)], src[(105, 60)]);
    assert_eq!(erased[(80, 60)], Rgba([0; 4]));
    assert_eq!(erased[(12, 10)], src[(12, 10)]);
    assert_eq!(erased[(80, 66)], Rgba([200, 70, 90, 90]));
    b.effect = Paint::Cover(Some([15; 3]));
    let solid = b.apply(&src, false).unwrap();
    assert_eq!(solid[(80, 60)], Rgba([15, 15, 15, 255]));
    assert_eq!(solid[(105, 60)], src[(105, 60)]);
    assert_eq!(solid[(80, 66)][3], 218);
    b.strokes.push(stroke(true, 40, &[(160, 40)]));
    assert!(b.apply(&src, false).is_err());
}

#[test]
fn blur_uses_neighbors_and_adding_distant_mosaic_stroke_is_stable() {
    let src = RgbaImage::from_fn(280, 160, |x, y| {
        Rgba([(x * y) as u8, x as u8, y as u8, 255])
    });
    let mut b = Brush {
        strokes: vec![stroke(true, 28, &[(188, 63), (245, 124)])],
        effect: Paint::Blur(5),
    };
    let local = b.apply(&src, false).unwrap();
    let full = Edit::Region(Rect::full(src.dimensions()), Paint::Blur(5))
        .apply(&src)
        .unwrap();
    for p in [(188, 63), (192, 66), (245, 124)] {
        assert_eq!(local[p], full[p]);
    }
    assert_eq!(local[(120, 63)], src[(120, 63)]);
    b.effect = Paint::Mosaic(9);
    let single = b.apply(&src, false).unwrap();
    b.strokes.push(stroke(true, 15, &[(0, 0), (18, 0)]));
    let pair = b.apply(&src, false).unwrap();
    for y in 30..160 {
        for x in 0..280 {
            assert_eq!(single[(x, y)], pair[(x, y)])
        }
    }
    assert_ne!(single[(0, 0)], pair[(0, 0)]);
    assert_eq!(pair[(1, 1)], pair[(7, 0)]);
}

#[test]
fn repair_reconstructs_linear_gradients_without_sampling_damaged_neighbors() {
    let expected = RgbaImage::from_fn(160, 96, |x, y| {
        Rgba([x as u8, 2 * y as u8, (x + y) as u8, 128])
    });
    let mut damaged = expected.clone();
    let a = Rect {
        x: 52,
        y: 46,
        w: 39,
        h: 9,
    };
    let b = Rect {
        x: 80,
        y: 50,
        w: 21,
        h: 12,
    };
    for (x, y, p) in damaged.enumerate_pixels_mut() {
        if a.contains(x, y) || b.contains(x, y) {
            *p = Rgba([0, 0, 0, 128])
        }
    }
    let repaired = Edit::Regions(vec![a, b], Paint::Repair)
        .apply(&damaged)
        .unwrap();
    assert!(repaired == expected);
    let brush = Brush {
        effect: Paint::Repair,
        strokes: vec![stroke(true, 32, &[(49, 51), (102, 54)])],
    };
    assert!(brush.apply(&damaged, false).unwrap() == expected);
}

#[test]
fn repair_borders_missing_and_transparent_reference() {
    let mut src = RgbaImage::from_pixel(100, 60, Rgba([100, 150, 200, 117]));
    src[(0, 0)] = Rgba([0, 0, 0, 117]);
    src[(0, 1)] = Rgba([2, 0, 0, 0]);
    let b = Brush {
        effect: Paint::Repair,
        strokes: vec![stroke(true, 12, &[(0, 0)])],
    };
    let output = b.apply(&src, false).unwrap();
    assert_eq!(output[(0, 1)], src[(0, 1)]);
    assert_eq!(output[(0, 0)], src[(99, 59)]);
    assert!(
        Edit::Region(Rect::full(src.dimensions()), Paint::Repair)
            .apply(&src)
            .is_err()
    );
}

#[test]
fn local_tone_uses_the_same_transform_once_even_in_overlaps() {
    use pico::tone::Tone;
    let pic = RgbaImage::from_pixel(120, 80, Rgba([81, 61, 16, 99]));
    let tone = Tone {
        ev: 7,
        saturation: -20,
        highlights: -10,
        warmth: 18,
        ..Default::default()
    };
    let adjusted = tone.apply(&pic);
    let a = Rect {
        x: 10,
        y: 20,
        w: 45,
        h: 20,
    };
    let b = Rect {
        x: 25,
        y: 21,
        w: 74,
        h: 32,
    };
    let out = Edit::Regions(vec![a, b, a], Paint::Tone(tone))
        .apply(&pic)
        .unwrap();
    for (x, y, p) in out.enumerate_pixels() {
        let expected = if a.contains(x, y) || b.contains(x, y) {
            adjusted[(x, y)]
        } else {
            pic[(x, y)]
        };
        assert_eq!(*p, expected);
    }
    let selection = Brush {
        effect: Paint::Tone(tone),
        strokes: vec![
            stroke(true, 14, &[(14, 30), (70, 30)]),
            stroke(true, 14, &[(33, 30), (90, 30)]),
            stroke(false, 8, &[(62, 30)]),
        ],
    };
    let out = selection.apply(&pic, false).unwrap();
    assert_eq!(out[(62, 30)], pic[(0, 0)]);
    assert_eq!(out[(40, 30)], adjusted[(0, 0)]);
    assert_eq!(out[(40, 37)][3], 99);
    assert_ne!(out[(40, 37)], pic[(0, 0)]);
    assert_ne!(out[(40, 37)], adjusted[(0, 0)]);
}

#[test]
fn incremental_selection_matches_fresh_after_growth_undo_and_branch() {
    use pico::brush::SelectionCache;
    let pic = RgbaImage::from_fn(300, 210, |x, y| Rgba([x as u8, y as u8, 140, 170]));
    let mut b = Brush {
        effect: Paint::Tone(pico::tone::Tone {
            ev: 8,
            ..Default::default()
        }),
        strokes: vec![stroke(true, 16, &[(203, 101)])],
    };
    let mut cache = SelectionCache::default();
    let mut check = |brush: &Brush| {
        for mask in [true, false] {
            let preview = brush.preview(&pic, mask, &mut cache).unwrap();
            let fresh = brush.apply(&pic, mask).unwrap();
            assert!(preview == fresh);
        }
    };
    check(&b);
    for p in [(20, 20), (0, 201), (260, 175), (153, 65)] {
        Arc::make_mut(&mut b.strokes[0]).points.push(p);
        check(&b);
    }
    b.strokes.push(stroke(false, 13, &[(20, 20)]));
    check(&b);
    Arc::make_mut(&mut b.strokes[1]).points.push((160, 90));
    check(&b);
    b.effect = Paint::Blur(4);
    check(&b);
    b.strokes.pop();
    check(&b);
    b.effect = Paint::Cover(None);
    b.strokes.push(stroke(true, 22, &[(283, 14)]));
    check(&b);
    Arc::make_mut(&mut b.strokes[0]).softness = 80;
    check(&b);
    b.strokes[1] = stroke(false, 6, &[(284, 14)]);
    check(&b);
}

#[test]
fn outside_boxes_preserves_union_and_untouched_rgba() {
    use pico::brush::Outside;
    let src = RgbaImage::from_fn(75, 54, |x, y| {
        Rgba([x as u8, y as u8, 99, ((x + y) % 8 * 32) as u8])
    });
    let a = Rect {
        x: 0,
        y: 13,
        w: 33,
        h: 20,
    };
    let b = Rect {
        x: 21,
        y: 3,
        w: 41,
        h: 18,
    };
    for effect in [
        Paint::Tone(pico::tone::Tone {
            ev: -15,
            saturation: -30,
            ..Default::default()
        }),
        Paint::Mosaic(6),
        Paint::Blur(4),
        Paint::Cover(Some([18; 3])),
        Paint::Cover(None),
    ] {
        let applied = Edit::Region(Rect::full(src.dimensions()), effect)
            .apply(&src)
            .unwrap();
        let out = Edit::Outside(Outside::Boxes(vec![a, b, a], effect))
            .apply(&src)
            .unwrap();
        for (x, y, p) in out.enumerate_pixels() {
            assert_eq!(
                *p,
                if a.contains(x, y) || b.contains(x, y) {
                    src[(x, y)]
                } else {
                    applied[(x, y)]
                }
            );
        }
    }
}
#[test]
fn outside_strokes_soft_inverse_and_restored_empty_selection() {
    use pico::brush::{Outside, SelectionCache};
    let src = RgbaImage::from_pixel(80, 64, Rgba([182, 21, 41, 129]));
    let effect = Paint::Cover(None);
    let brush = Brush {
        effect,
        strokes: vec![Arc::new(Stroke {
            shape: pico::refine::Footprint::Brush,
            limit: None,
            diameter: 19,
            softness: 84,
            points: vec![(4, 14), (65, 41)],
            add: true,
        })],
    };
    let mut cache = SelectionCache::default();
    let mask = brush.preview(&src, true, &mut cache).unwrap();
    let edit = Outside::Strokes(brush);
    let inverse = edit.preview(&src, true, &mut cache).unwrap();
    let kept = edit.preview(&src, false, &mut cache).unwrap();
    for (x, y, p) in mask.enumerate_pixels() {
        let a = p[0];
        let v = 255 - a;
        assert_eq!(inverse[(x, y)], Rgba([v, v, v, 255]));
        assert_eq!(kept[(x, y)][3], ((u16::from(a) * 129 + 127) / 255) as u8);
        if kept[(x, y)][3] != 0 {
            assert_eq!(kept[(x, y)].0[..3], [182, 21, 41]);
        }
    }
    let empty = Outside::Strokes(Brush {
        effect,
        strokes: vec![stroke(true, 7, &[(12, 12)]), stroke(false, 32, &[(12, 12)])],
    });
    assert_eq!(empty.preview(&src, false, &mut cache).unwrap(), src);
    assert!(
        empty
            .preview(&src, true, &mut cache)
            .unwrap()
            .pixels()
            .all(|p| p.0 == [0, 0, 0, 255])
    );
}

#[test]
fn limited_local_paint_uses_original_coordinates_and_rechecks_different_sources() {
    use pico::brush::{Outside, SelectionCache};
    let mut src = RgbaImage::from_pixel(140, 110, Rgba([25, 50, 75, 180]));
    src[(90, 83)] = Rgba([0, 0, 0, 255]);
    let mut path = stroke(true, 14, &[(76, 83), (102, 83)]);
    Arc::make_mut(&mut path).limit = Some(([25, 50, 75], 0));
    let paint = Brush {
        effect: Paint::Cover(None),
        strokes: vec![path],
    };
    let mut cache = SelectionCache::default();
    let normal = paint.preview(&src, false, &mut cache).unwrap();
    assert_eq!(normal[(90, 83)][3], 255);
    assert_eq!(normal[(89, 83)][3], 0);
    let inverse = Outside::Strokes(paint.clone())
        .preview(&src, false, &mut cache)
        .unwrap();
    assert_eq!(inverse[(90, 83)][3], 0);
    assert_eq!(inverse[(89, 83)][3], 180);
    src[(90, 83)] = src[(89, 83)];
    let fresh = paint.preview(&src, false, &mut cache).unwrap();
    assert_eq!(fresh[(90, 83)][3], 0);
}

fn lasso(add: bool, points: &[(u32, u32)]) -> Arc<Stroke> {
    let mut path = stroke(add, 1, points);
    Arc::make_mut(&mut path).shape = pico::refine::Footprint::Lasso;
    path
}

#[test]
fn lasso_hits_edges_and_handles_concavity_and_crossing() {
    use pico::refine::valid_lasso;
    assert!(!valid_lasso(&[(5, 2), (5, 2), (5, 4), (5, 10)]));
    let src = RgbaImage::from_pixel(32, 32, Rgba([24, 32, 38, 255]));
    let mut b = Brush {
        effect: Paint::Cover(None),
        strokes: vec![lasso(true, &[(0, 0), (31, 0), (31, 31), (0, 31)])],
    };
    assert!(b.apply(&src, true).unwrap().pixels().all(|p| p[0] == 255));
    b.strokes.push(lasso(
        false,
        &[(2, 2), (15, 2), (15, 9), (8, 9), (8, 19), (2, 19)],
    ));
    let result = b.apply(&src, false).unwrap();
    assert_eq!(result[(4, 13)], src[(4, 13)]);
    assert_eq!(result[(13, 6)], src[(13, 6)]);
    assert_eq!(result[(13, 13)][3], 0);
    assert_eq!(result[(1, 12)][3], 0);
    let shape = [(5, 6), (25, 26), (5, 26), (25, 6)];
    assert!(valid_lasso(&shape));
    b.strokes = vec![lasso(true, &shape)];
    let out = b.apply(&src, true).unwrap();
    for pt in [(15, 10), (15, 23)] {
        assert_eq!(out[pt][0], 255)
    }
    for pt in [(9, 16), (22, 16)] {
        assert_eq!(out[pt][0], 0)
    }
    assert!(out.pixels().any(|p| p[0] > 0 && p[0] < 255));
}

#[test]
fn lasso_local_and_full_mask_match_and_redrawing_invalidates_cache() {
    use pico::{
        mask::Key,
        refine::{Refinement, Seed},
    };
    let src = Arc::new(RgbaImage::from_fn(170, 130, |x, _| {
        Rgba(if x > 104 {
            [189, 2, 20, 255]
        } else {
            [16, 42, 67, 255]
        })
    }));
    let mut cut = lasso(
        true,
        &[(67, 49), (119, 66), (124, 103), (103, 95), (80, 112)],
    );
    Arc::make_mut(&mut cut).limit = Some(([16, 42, 67], 0));
    let mut b = Brush {
        strokes: vec![cut],
        effect: Paint::Cover(None),
    };
    let mut cache = Default::default();
    for pass in 0..4 {
        match pass {
            1 => Arc::make_mut(&mut b.strokes[0]).points.push((41, 61)),
            2 => b
                .strokes
                .push(lasso(false, &[(62, 50), (120, 60), (91, 76)])),
            3 => b.strokes.push(stroke(true, 8, &[(140, 88), (143, 103)])),
            _ => {}
        }
        let masked = Key::default()
            .refined(
                &src,
                &Refinement {
                    seed: Seed::Blank,
                    strokes: b.strokes.clone(),
                },
                true,
            )
            .unwrap();
        let local = b.preview(&src, true, &mut cache).unwrap();
        assert!(masked == local, "pass {pass}");
        assert_eq!(local[(90, 85)][0], 255);
        assert_eq!(local[(110, 85)][0], 0);
    }
}

#[test]
fn wand_follows_original_color_without_crossing_gaps_diagonals_or_gradients() {
    use pico::refine::Footprint;
    let src = RgbaImage::from_fn(100, 60, |x, y| {
        if x == 50 {
            Rgba([130, 130, 130, 0])
        } else if x < 50 && x > 4 && y < 20 || x > 50 || x == 4 && y == 20 {
            Rgba([130, 130, 130, 190])
        } else {
            Rgba([0, 0, 0, 255])
        }
    });
    assert!(Stroke::wand(&src, (50, 0), 0, true).is_err());
    assert!(Stroke::wand(&src, (0, 60), 0, true).is_err());
    let wand = Stroke::wand(&src, (49, 10), 0, true).unwrap();
    let Footprint::Wand(region) = &wand.shape else {
        panic!()
    };
    assert_eq!(region.count(), 45 * 20);
    assert_eq!(
        region.bounds(),
        Rect {
            x: 5,
            y: 0,
            w: 45,
            h: 20
        }
    );
    let mut edit = Brush {
        effect: Paint::Cover(None),
        strokes: vec![Arc::new(wand)],
    };
    let mut cache = pico::brush::SelectionCache::default();
    let out = edit.preview(&src, false, &mut cache).unwrap();
    assert_eq!(out[(51, 0)], src[(51, 0)]);
    assert_eq!(out[(49, 0)][3], 0);
    assert_eq!(out[(4, 20)], src[(4, 20)]);
    edit.strokes
        .push(Arc::new(Stroke::wand(&src, (70, 5), 0, true).unwrap()));
    edit.strokes
        .push(Arc::new(Stroke::wand(&src, (15, 15), 0, false).unwrap()));
    let out = edit.preview(&src, false, &mut cache).unwrap();
    assert_eq!(out[(49, 0)], src[(49, 0)]);
    assert_eq!(out[(70, 50)][3], 0);
    assert_eq!(edit.apply(&src, false).unwrap(), out);
    let ramp = RgbaImage::from_fn(256, 1, |x, _| Rgba([x as u8, x as u8, x as u8, 255]));
    let Footprint::Wand(region) = Stroke::wand(&ramp, (40, 0), 20, true).unwrap().shape else {
        panic!()
    };
    assert!((15..70).contains(&region.count()));
}

#[test]
fn fragmented_wand_selection_matches_reference_and_cropped_local_canvas() {
    use pico::refine::{Footprint, Refinement, Seed};
    let src = RgbaImage::from_fn(201, 103, |x, y| {
        if (11..176).contains(&x) && (7..99).contains(&y) && (x % 2 == 0 || y % 5 == 0) {
            Rgba([30, 60, 90, 255])
        } else {
            Rgba([255; 4])
        }
    });
    let pick = Arc::new(Stroke::wand(&src, (12, 9), 0, true).unwrap());
    let Footprint::Wand(region) = &pick.shape else {
        panic!()
    };
    let local = Brush {
        effect: Paint::Cover(None),
        strokes: vec![pick.clone()],
    };
    let mask = local.apply(&src, true).unwrap();
    let full = pico::mask::Key::default()
        .refined(
            &src,
            &Refinement {
                seed: Seed::Blank,
                strokes: vec![pick.clone()],
            },
            true,
        )
        .unwrap();
    assert_eq!(full, mask);
    let mut n = 0;
    for (x, y, p) in src.enumerate_pixels() {
        assert_eq!(mask[(x, y)][0] == 255, p[0] == 30);
        n += usize::from(p[0] == 30);
    }
    assert_eq!(n, region.count());
}

#[test]
fn large_wand_matches_threshold_flood_across_parallel_cutover() {
    use pico::mask::{Key, Match, Scope};
    let src = RgbaImage::from_fn(640, 320, |x, y| {
        let k = ((x * 27 + y * 7) % 22) as u8;
        if x > 532 || (x % 3 == 0 && y % 5 == 0) {
            Rgba([220; 4])
        } else {
            Rgba([k + 20, 43, 105, 144])
        }
    });
    for &(point, tol) in &[((50, 20), 34), ((500, 280), 12), ((1, 1), 8)] {
        let key = Key {
            mode: Match::Sample(src[point].0[..3].try_into().unwrap(), tol),
            scope: Scope::Point(point.0, point.1),
            ..Default::default()
        };
        let wand = Stroke::wand(&src, point, tol, true).unwrap();
        let mut mask = image::GrayImage::new(640, 320);
        wand.paint(&mut mask);
        assert!(mask == key.mask(&src));
    }
}

#[test]
fn lazy_magic_wand_builds_once_on_demand_for_preview_and_copy() {
    use pico::refine::Footprint;
    let src = Arc::new(RgbaImage::from_fn(31, 17, |x, _| {
        if x == 18 {
            Rgba([0; 4])
        } else {
            Rgba([20, 20, 20, 255])
        }
    }));
    assert!(Stroke::deferred_wand(src.clone(), (18, 9), 30, true).is_err());
    assert!(Stroke::deferred_wand(src.clone(), (32, 9), 30, true).is_err());
    let stroke = Stroke::deferred_wand(src.clone(), (11, 4), 12, true).unwrap();
    let Footprint::Wand(r) = &stroke.shape else {
        panic!()
    };
    assert_eq!(r.tolerance(), 12);
    assert_eq!(r.ready_count(), None);
    let (rect, mask) = rayon::join(
        || r.bounds(),
        || {
            let mut mask = image::GrayImage::new(31, 17);
            stroke.paint(&mut mask);
            mask
        },
    );
    assert_eq!(r.ready_count(), Some(18 * 17));
    assert_eq!((rect.x, rect.w), (0, 18));
    assert_eq!(mask[(17, 0)][0], 255);
    assert_eq!(mask[(19, 6)][0], 0);
}

#[test]
fn transferred_selection_keeps_fractional_coverage_and_offset() {
    use pico::refine::Footprint;
    let mut mask = RgbaImage::from_pixel(30, 24, Rgba([0, 0, 0, 255]));
    assert!(Stroke::from_mask(&mask).is_err());
    for (x, v) in [1, 38, 127, 222, 255].into_iter().enumerate() {
        mask[(8 + x as u32, 19)] = Rgba([v, v, v, 255]);
    }
    let captured = Stroke::from_mask(&mask).unwrap();
    let Footprint::Mask(patch) = &captured.shape else {
        panic!()
    };
    assert_eq!(
        patch.bounds(),
        Rect {
            x: 8,
            y: 19,
            w: 5,
            h: 1
        }
    );
    let src = RgbaImage::from_pixel(30, 24, Rgba([90, 80, 70, 255]));
    let mut brush = Brush {
        effect: Paint::Cover(None),
        strokes: vec![Arc::new(captured)],
    };
    assert_eq!(brush.apply(&src, true).unwrap(), mask);
    let erased = brush.apply(&src, false).unwrap();
    assert_eq!(erased[(10, 19)][3], 128);
    assert_eq!(erased[(8, 18)][3], 255);
    brush.strokes.push(stroke(true, 5, &[(25, 10)]));
    let out = brush.apply(&src, true).unwrap();
    assert_eq!(out[(10, 19)][0], 127);
    assert_eq!(out[(25, 10)][0], 255);
    assert!(brush.apply(&RgbaImage::new(4, 4), true).is_err());
}

fn marquee(oval: bool, softness: u8, add: bool, a: (u32, u32), b: (u32, u32)) -> Stroke {
    Stroke {
        shape: pico::refine::Footprint::Marquee { oval },
        limit: None,
        diameter: 1,
        softness,
        add,
        points: vec![a, b],
    }
}
#[test]
fn marquee_reverse_inclusive_and_soft_subtraction_at_source_edges() {
    for oval in [false, true] {
        for fade in [0, 15, 50, 100] {
            let mut m = image::GrayImage::new(97, 67);
            let span = marquee(oval, fade, true, (0, 0), (96, 66));
            span.paint(&mut m);
            let mut n = image::GrayImage::new(97, 67);
            marquee(oval, fade, true, (96, 66), (0, 0)).paint(&mut n);
            assert_eq!(m, n);
            assert_eq!(m[(48, 33)][0], 255);
            assert_eq!(m, image::imageops::flip_horizontal(&m));
            assert_eq!(m, image::imageops::flip_vertical(&m));
            if oval {
                assert_eq!(m[(0, 0)][0], 0);
            } else if fade == 0 {
                assert!(m.iter().all(|&a| a == 255));
            }
            if fade > 0 || oval {
                assert!(m.iter().any(|&a| a > 0 && a < 255));
            }
            marquee(true, 0, false, (34, 24), (62, 42)).paint(&mut n);
            assert_eq!(n[(48, 33)][0], 0);
            assert_eq!(n[(13, 33)][0], m[(13, 33)][0]);
        }
    }
}
#[test]
fn marquee_local_bounds_match_full_mask_with_sample_restriction() {
    let src = RgbaImage::from_fn(135, 100, |x, _| {
        if x < 95 {
            Rgba([17, 23, 29, 127])
        } else {
            Rgba([255; 4])
        }
    });
    for oval in [false, true] {
        let mut selection = marquee(oval, 42, true, (109, 70), (63, 8));
        let mut full = image::GrayImage::new(135, 100);
        selection.paint(&mut full);
        selection.limit = Some(([17, 23, 29], 0));
        let brush = Brush {
            effect: Paint::Cover(None),
            strokes: vec![Arc::new(selection)],
        };
        let mask = brush.apply(&src, true).unwrap();
        for (x, y, p) in mask.enumerate_pixels() {
            assert_eq!(p[0], if x < 95 { full[(x, y)][0] } else { 0 });
        }
    }
}

#[test]
fn slight_softness_keeps_small_oval_antialiasing() {
    for (w, h) in [(7, 7), (5, 26), (37, 3), (21, 17)] {
        let raster = |fade| {
            let mut m = image::GrayImage::new(w, h);
            marquee(true, fade, true, (0, 0), (w - 1, h - 1)).paint(&mut m);
            m
        };
        let hard = raster(0);
        let soft = raster(1);
        assert!(soft.iter().any(|&v| v > 0 && v < 255));
        assert!(soft.iter().zip(hard.iter()).all(|(v, refv)| v <= refv));
    }
}
