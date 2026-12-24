use image::{Rgba, RgbaImage};
use pico::geometry::{Aspect, BoundsMode, Warp, correction, full};

fn chart() -> RgbaImage {
    RgbaImage::from_fn(160, 90, |x, y| Rgba([x as u8, y as u8, (x * y) as u8, 255]))
}

#[test]
fn identity_and_rectangular_corners() {
    let src = chart();
    let q = full(src.dimensions());
    assert_eq!(Warp::Deskew(q, Aspect::Auto, 0).apply(&src).unwrap(), src);
    let inner = [(10, 10), (80, 10), (80, 60), (10, 60)];
    let cropped = Warp::Deskew(inner, Aspect::Auto, 0).apply(&src).unwrap();
    assert_eq!(
        cropped,
        image::imageops::crop_imm(&src, 10, 10, 70, 50).to_image()
    );
    assert_eq!(
        Warp::Deskew(inner, Aspect::Paper, 0)
            .size(src.dimensions())
            .unwrap(),
        (70, 49)
    );
}

#[test]
fn perspective_and_validation() {
    let src = chart();
    let trapezoid = [(20, 10), (135, 0), (150, 80), (0, 90)];
    let out = Warp::Deskew(trapezoid, Aspect::Square, 0)
        .apply(&src)
        .unwrap();
    let n = out.width() - 1;
    assert_eq!(n, out.height() - 1);
    for ((u, v), (x, y)) in full((n, n)).into_iter().zip(trapezoid) {
        let p = out[(u, v)];
        assert!((p[0] as u32).abs_diff(x) <= 2);
        assert!((p[1] as u32).abs_diff(y) <= 2);
    }
    for invalid in [
        [(0, 0); 4],
        [(0, 0), (80, 80), (80, 0), (0, 80)],
        [(0, 0), (80, 0), (90, 99), (0, 80)],
    ] {
        assert!(Warp::Deskew(invalid, Aspect::Auto, 0).apply(&src).is_err());
    }
}
#[test]
fn level_from_either_direction_and_keep_all_content() {
    assert_eq!(correction((0, 0), (100, 10)), -57);
    assert_eq!(correction((100, 10), (0, 0)), -57);
    assert_eq!(correction((0, 0), (10, 100)), 57);
    let src = chart();
    let expanded = Warp::Straighten(900, BoundsMode::Expand)
        .apply(&src)
        .unwrap();
    assert_eq!(expanded, image::imageops::rotate90(&src));
    let fill = Warp::Straighten(175, BoundsMode::Fill).apply(&src).unwrap();
    assert!(fill.pixels().all(|p| p[3] == 255));
    let keep = Warp::Straighten(175, BoundsMode::Keep).apply(&src).unwrap();
    assert_eq!(keep[(0, 0)][3], 0);
    let expanded = Warp::Straighten(175, BoundsMode::Expand)
        .apply(&src)
        .unwrap();
    assert!(expanded.width() > src.width() && expanded.height() > src.height());
}

#[test]
fn translucent_edges_never_bleed_hidden_color() {
    let src = RgbaImage::from_fn(20, 20, |x, _| {
        if x < 10 {
            Rgba([255, 0, 0, 0])
        } else {
            Rgba([0, 0, 180, 50])
        }
    });
    let out = Warp::Straighten(-210, BoundsMode::Expand)
        .apply(&src)
        .unwrap();
    assert!(out.pixels().all(|p| p[3] == 0 || p[0] == 0 && p[2] == 180));
}

#[test]
fn inset_removes_border_and_keeps_page_size() {
    let src = RgbaImage::from_fn(100, 200, |x, y| {
        let rim = !(3..97).contains(&x) || !(6..194).contains(&y);
        Rgba([if rim { 0 } else { 255 }; 4])
    });
    let out = Warp::Deskew(full(src.dimensions()), Aspect::Auto, 40)
        .apply(&src)
        .unwrap();
    assert_eq!(out.dimensions(), src.dimensions());
    assert!(out.as_raw().iter().all(|v| *v == 255));
}

#[test]
fn right_angles_do_not_change_any_channel_of_transparent_pixels() {
    let img = RgbaImage::from_fn(85, 63, |x, y| {
        Rgba([x as u8, y as u8, 21, (x * y % 7) as u8])
    });
    for (a, exact) in [
        (900, image::imageops::rotate90(&img)),
        (-900, image::imageops::rotate270(&img)),
        (1800, image::imageops::rotate180(&img)),
    ] {
        let out = Warp::Straighten(a, BoundsMode::Expand).apply(&img).unwrap();
        assert_eq!(out, exact);
    }
}

#[test]
fn strip_rotation_matches_reference_with_an_incomplete_last_strip() {
    for (w, h) in [(603, 401), (416, 700), (32, 4241), (5721, 32)] {
        let src = RgbaImage::from_fn(w, h, |x, y| {
            Rgba([x as u8, y as u8, (x * y) as u8, (x + 3 * y) as u8])
        });
        for (a, expected) in [
            (900, image::imageops::rotate90(&src)),
            (-900, image::imageops::rotate270(&src)),
        ] {
            let turn = Warp::Straighten(a, BoundsMode::Expand).apply(&src).unwrap();
            assert!(turn == expected);
        }
    }
}

#[test]
fn skew_rejects_blank_noise_and_single_rule() {
    use pico::scan::skew;
    assert_eq!(skew(&RgbaImage::new(512, 400)), None);
    let line = RgbaImage::from_fn(640, 300, |_, y| {
        if y == 60 {
            Rgba([10, 10, 10, 255])
        } else {
            Rgba([255; 4])
        }
    });
    assert_eq!(skew(&line), None);
    let noise = RgbaImage::from_fn(512, 512, |x, y| {
        let c = ((x * 31 + y * 47 + 17 * x * y) % 251) as u8;
        Rgba([c, c, c, 255])
    });
    assert_eq!(skew(&noise), None);
}

#[test]
fn estimate_text_skew_with_sparse_ink_and_shadow_excludes_out_of_range() {
    use pico::scan::skew;
    let lines = RgbaImage::from_fn(1880, 1260, |x, y| {
        let ink = (130..1690).contains(&x)
            && (140..1110).contains(&y)
            && y % 74 < 24
            && (x / 27 + y / 74 * 11) % 13 < 10
            && x % 27 < 12 + x / 47 % 12;
        let v = if ink { 20 } else { 175 + (x / 25) as u8 };
        Rgba([v, v, v, 255])
    });
    for angle in [-114, -63, -19, 0, 4, 22, 77, 108, 165] {
        let sample = Warp::Straighten(angle, BoundsMode::Expand)
            .apply(&lines)
            .unwrap();
        let found = skew(&sample);
        if angle.abs() > 120 {
            assert_eq!(found, None);
        } else {
            assert!(
                found.is_some_and(|a| (a + angle).abs() <= 2),
                "{angle} vs {found:?}"
            );
        }
    }
}
