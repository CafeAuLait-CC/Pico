use image::{Rgba, RgbaImage};
use pico::{
    compare::{Comparison, Mode},
    edit::Rect,
    files::Source,
};
fn source(pixels: RgbaImage) -> Source {
    Source {
        pixels: pixels.into(),
        svg: None,
    }
}
#[test]
fn difference_bounds_decrease_with_tolerance() {
    let src = RgbaImage::from_pixel(121, 81, Rgba([0, 0, 0, 255]));
    let mut other = src.clone();
    other[(13, 5)] = Rgba([12, 4, 0, 255]);
    other[(8, 7)] = Rgba([0, 9, 0, 255]);
    other[(36, 78)] = Rgba([0, 4, 176, 255]);
    let map = Comparison::new(&src, source(other.clone())).unwrap();
    assert_eq!(map.maximum, 176);
    assert_eq!(map.above(0).count, 3);
    assert_eq!(
        map.above(0).bounds,
        Some(Rect {
            x: 8,
            y: 5,
            w: 29,
            h: 74
        })
    );
    assert_eq!(map.above(9).count, 2);
    assert_eq!(map.above(12).count, 1);
    assert_eq!(
        map.above(12).bounds,
        Some(Rect {
            x: 36,
            y: 78,
            w: 1,
            h: 1
        })
    );
    assert_eq!(map.above(176).bounds, None);
    let mask = map.render(&src, Mode::Mask, 12).unwrap();
    assert_eq!(mask[(36, 78)].0, [255; 4]);
    assert_eq!(mask.pixels().filter(|p| p[0] > 0).count(), 1);
    assert_eq!(map.render(&src, Mode::Reference, 255).unwrap(), other);
    let overlay = map.render(&src, Mode::Overlay, 0).unwrap();
    assert_eq!(overlay[(36, 78)].0, [0, 2, 88, 255]);
}
#[test]
fn difference_ignores_invisible_rgb_and_compares_alpha() {
    let mut src = RgbaImage::from_pixel(2, 2, Rgba([248, 248, 248, 0]));
    let mut other = RgbaImage::new(2, 2);
    src[(1, 0)] = Rgba([0, 0, 0, 63]);
    other[(1, 1)] = Rgba([255, 127, 0, 91]);
    src[(0, 1)] = Rgba([0, 255, 0, 11]);
    other[(0, 1)] = Rgba([0, 0, 0, 11]);
    let map = Comparison::new(&src, source(other)).unwrap();
    assert_eq!(map.maximum, 91);
    assert_eq!(map.above(0).count, 3);
    assert_eq!(map.above(11).count, 2);
    assert_eq!(map.above(63).count, 1);
    let overlay = map.render(&src, Mode::Overlay, 0).unwrap();
    assert_eq!(overlay[(1, 1)].0, [255, 127, 0, 46]);
    assert_eq!(overlay[(0, 0)][3], 0);
}
#[test]
fn normalized_reference_retains_native_dimensions() {
    let base = RgbaImage::from_pixel(120, 40, Rgba([255; 4]));
    let reference = RgbaImage::from_pixel(20, 20, Rgba([255; 4]));
    let result = Comparison::new(&base, source(reference)).unwrap();
    assert_eq!(result.native, (20, 20));
    assert_eq!(result.reference.dimensions(), (120, 40));
    assert_eq!(result.maximum, 0);
    assert!(
        result
            .render(&RgbaImage::new(20, 20), Mode::Reference, 0)
            .is_err()
    );
}

#[test]
fn comparison_pairs_preserve_aspect_and_split_alpha() {
    use pico::compare::Pair;
    let base = RgbaImage::from_pixel(120, 80, Rgba([11, 22, 33, 80]));
    let reference = RgbaImage::from_pixel(40, 80, Rgba([144, 83, 67, 150]));
    let map = Comparison::new(&base, source(reference.clone())).unwrap();
    let render = |p: Pair| map.render(&base, Mode::Pair(p), 0).unwrap();
    let p = Pair {
        gap: 5,
        ..Default::default()
    };
    let horizontal = render(p);
    assert_eq!(horizontal.dimensions(), (165, 80));
    assert_eq!(horizontal[(39, 0)], reference[(39, 0)]);
    assert_eq!(horizontal[(40, 0)], Rgba([255; 4]));
    assert_eq!(horizontal[(45, 0)], base[(0, 0)]);
    let vertical = render(Pair {
        stacked: true,
        reversed: true,
        ..p
    });
    assert_eq!(vertical.dimensions(), (120, 325));
    assert_eq!(vertical[(0, 79)], base[(0, 79)]);
    assert_eq!(vertical[(0, 84)], Rgba([255; 4]));
    assert_eq!(vertical[(1, 85)][3], 150);
    let p = Pair {
        split: true,
        position: 25,
        ..p
    };
    let split = render(p);
    assert_eq!(split.dimensions(), base.dimensions());
    assert_eq!(split[(29, 0)], map.reference[(29, 0)]);
    assert_eq!(split[(30, 0)], base[(30, 0)]);
    let stack = render(Pair {
        stacked: true,
        reversed: true,
        ..p
    });
    assert_eq!(stack[(43, 19)], base[(43, 19)]);
    assert_eq!(stack[(43, 20)], map.reference[(43, 20)]);
}

#[test]
fn enormous_reference_pair_rejected_before_scaling() {
    use pico::compare::Pair;
    let base = RgbaImage::new(1, 256);
    let map = Comparison::new(&base, source(RgbaImage::new(4000, 1))).unwrap();
    assert!(map.render(&base, Mode::Pair(Pair::default()), 0).is_err());
    let split = Pair {
        split: true,
        ..Default::default()
    };
    assert!(map.render(&base, Mode::Pair(split), 0).is_err());
}

#[test]
fn native_offset_skips_padded_borders_and_uses_intersection_for_stats() {
    use pico::compare::{Pair, Registration};
    let base = RgbaImage::from_fn(20, 16, |x, y| Rgba([x as u8, y as u8, 36, 255]));
    let mut part = image::imageops::crop_imm(&base, 5, 4, 14, 11).to_image();
    part[(3, 2)][2] = 55;
    let initial = Registration::new(source(part.clone()));
    let positioned = initial.positioned(Some((5, 4)));
    assert!(positioned.cached().is_none());
    let map = positioned.resolve(&base).unwrap();
    assert_eq!(
        map.overlap,
        Rect {
            x: 5,
            y: 4,
            w: 14,
            h: 11
        }
    );
    assert_eq!(map.above(0).count, 1);
    assert_eq!(
        map.above(0).bounds,
        Some(Rect {
            x: 8,
            y: 6,
            w: 1,
            h: 1
        })
    );
    assert_eq!(map.above(19).count, 0);
    assert_eq!(map.reference[(0, 0)][3], 0);
    assert!(positioned.cached().is_some());
    assert!(initial.cached().is_none());
    assert_eq!(
        initial
            .render(&base, Mode::Pair(Pair::default()), 0)
            .unwrap(),
        map.render(&base, Mode::Pair(Pair::default()), 0).unwrap()
    );
    let reverse = Comparison::aligned(&part, source(base.clone()), Some((-5, -4))).unwrap();
    assert_eq!(reverse.above(0).count, 1);
    assert_eq!(reverse.above(0).bounds.unwrap().x, 3);
    assert_eq!(reverse.overlap, Rect::full((14, 11)));
    for bad in [(20, 0), (0, 16), (-14, 0), (i32::MIN, i32::MAX)] {
        assert!(initial.positioned(Some(bad)).resolve(&base).is_err());
    }
}

#[test]
fn register_cropped_and_recolored_art_but_decline_ambiguous_content() {
    use pico::compare::estimate;
    let scene =
        pico::files::decode(include_bytes!("../../assets/cape.svg").to_vec(), true).unwrap();
    let src = &scene.pixels;
    let mut part = image::imageops::crop_imm(src.as_ref(), 54, 80, 1290, 940).to_image();
    for p in part.pixels_mut() {
        if p.0 == [237, 87, 53, 255] {
            p.0 = [193, 88, 52, 255]
        }
    }
    assert_eq!(estimate(src, &part).unwrap(), (54, 80));
    assert_eq!(estimate(&part, src).unwrap(), (-54, -80));
    let solid = RgbaImage::from_pixel(300, 300, Rgba([22, 80, 111, 255]));
    assert!(estimate(&solid, &solid).is_err());
    let checker = RgbaImage::from_fn(320, 320, |x, y| {
        if (x / 8 + y / 8) % 2 == 0 {
            Rgba([0; 4])
        } else {
            Rgba([255; 4])
        }
    });
    assert!(estimate(&checker, &checker).is_err());
    assert!(estimate(&checker, &part).is_err());
}
#[test]
fn registration_rejects_unrelated_images_with_a_small_common_header() {
    use pico::compare::estimate;
    let page = RgbaImage::from_fn(480, 320, |x, y| {
        let n = ((x * x + 1149 * y + x * y * 311) % 253) as u8;
        Rgba([n, n, n, 255])
    });
    let mut other = page.clone();
    for (x, y, p) in other.enumerate_pixels_mut() {
        if y > 42 {
            *p = Rgba([32, 64, (x % 216) as u8, 255])
        }
    }
    assert!(estimate(&page, &other).is_err());
}

#[test]
fn change_navigation_preserves_counts_under_grouping_and_noise() {
    let base = RgbaImage::from_pixel(1152, 800, Rgba([255; 4]));
    let mut other = base.clone();
    for (x, y) in [(612, 38), (45, 610), (53, 617)] {
        other[(x, y)][1] = 8
    }
    let map = Comparison::new(&base, source(other.clone())).unwrap();
    let grouped = map.changes(0);
    assert_eq!(grouped.len(), 2);
    assert_eq!(grouped[0].bounds.unwrap().x, 612);
    assert_eq!(
        grouped[1].bounds,
        Some(Rect {
            x: 45,
            y: 610,
            w: 9,
            h: 8
        })
    );
    assert_eq!(grouped[1].count, 2);
    for y in (0..800).step_by(63) {
        for x in (0..1152).step_by(59) {
            other[(x, y)][2] = 245
        }
    }
    let map = Comparison::new(&base, source(other)).unwrap();
    for t in [0, 9, 10, 246, 247, 255] {
        let groups = map.changes(t);
        assert!(groups.len() <= 128);
        assert_eq!(
            groups.iter().map(|g| g.count).sum::<u32>(),
            map.above(t).count
        );
    }
    assert_eq!(map.changes(10), grouped);
}

#[test]
fn loss_finds_dense_changes_before_outliers_with_exact_visible_counts() {
    use pico::compare::Loss;
    let mut src = RgbaImage::from_pixel(640, 480, Rgba([0, 0, 0, 255]));
    src[(0, 0)] = Rgba([255, 0, 0, 0]);
    let mut other = src.clone();
    other[(0, 0)] = Rgba([0, 0, 255, 0]);
    let equal = Loss::measure(&src, &other, 5).unwrap();
    assert!(equal.centers.is_empty() && equal.changed == 0);
    other[(50, 50)] = Rgba([255; 4]);
    other[(200, 201)] = Rgba([0, 0, 0, 249]);
    other[(250, 200)] = Rgba([0, 0, 0, 250]);
    for y in 360..376 {
        for x in 502..520 {
            other[(x, y)] = Rgba([11, 12, 16, 255]);
        }
    }
    let report = Loss::measure(&src, &other, 5).unwrap();
    assert_eq!(report.changed, 16 * 18 + 2);
    let (x, y) = report.centers[0];
    assert!((502..520).contains(&x) && (360..376).contains(&y));
    assert_eq!(report.centers.len(), 3);
    assert_eq!(report.centers[1], (50, 50));
    assert_eq!(report.centers[2], (200, 201));
    assert!(Loss::measure(&src, &RgbaImage::new(1, 1), 0).is_err());
}
