use image::{Rgba, RgbaImage};
use pico::scan::LineArt;

#[test]
fn clean_paper_preserves_coverage_and_rgb_over_white() {
    let opts = LineArt {
        shadow: false,
        matte: None,
        cutoff: 0,
        solid: 255,
        tint: None,
    };
    let page = RgbaImage::from_fn(256, 256, |x, y| {
        Rgba([x as u8, y as u8, (x ^ y) as u8, 255])
    });
    let out = opts.apply(&page);
    for (p, q) in page.pixels().zip(out.pixels()) {
        let a = q[3] as i32;
        for i in 0..3 {
            let over = 255 - a + (q[i] as i32 * a + 127) / 255;
            assert!((over - p[i] as i32).abs() <= 1);
        }
    }
}

#[test]
fn color_and_tint_remove_white_edges_without_restoring_transparency() {
    let mut page = RgbaImage::from_pixel(5, 1, Rgba([252; 4]));
    page[(1, 0)] = Rgba([255, 127, 127, 128]);
    page[(2, 0)] = Rgba([0, 0, 0, 77]);
    page[(3, 0)] = Rgba([0, 0, 255, 0]);
    page[(4, 0)] = Rgba([130, 130, 130, 255]);
    let opts = LineArt {
        shadow: false,
        matte: None,
        cutoff: 16,
        solid: 240,
        tint: None,
    };
    let out = opts.apply(&page);
    assert_eq!(out[(0, 0)].0, [0; 4]);
    assert_eq!(out[(1, 0)].0, [255, 0, 0, 64]);
    assert_eq!(out[(2, 0)].0, [0, 0, 0, 77]);
    assert_eq!(out[(3, 0)].0, [0; 4]);
    assert_eq!(out[(4, 0)].0, [0, 0, 0, 124]);
    let custom = LineArt {
        tint: Some([36, 27, 135]),
        ..opts
    }
    .apply(&page);
    assert_eq!(custom[(1, 0)].0, [36, 27, 135, 64]);
}

#[test]
fn adapt_to_light_falloff_on_a_page_and_keep_fine_lines() {
    let page = RgbaImage::from_fn(900, 600, |x, y| {
        let v = if y == 77 { 40 } else { (162 + x / 10) as u8 };
        Rgba([v, v, v, 255])
    });
    let out = LineArt::default().apply(&page);
    for (x, y, p) in out.enumerate_pixels() {
        assert_eq!(p[3], if y == 77 { 255 } else { 0 }, "at {x}, {y}");
    }
}

#[test]
fn removing_any_matte_recomposites_on_that_color() {
    let sample = RgbaImage::from_fn(256, 256, |x, y| {
        Rgba([x as u8, y as u8, (x ^ y) as u8, 255])
    });
    for bg in [[0; 3], [255; 3], [0, 127, 255], [110, 52, 201], [254, 1, 9]] {
        let out = LineArt::color_to_alpha(bg).apply(&sample);
        let placed = pico::edit::flatten(&out, bg);
        for (a, b) in sample.pixels().zip(placed.pixels()) {
            for k in 0..3 {
                assert!(a[k].abs_diff(b[k]) <= 1, "{a:?} {b:?} {bg:?}");
            }
        }
        let blank = RgbaImage::from_pixel(1, 1, Rgba([bg[0], bg[1], bg[2], 255]));
        assert_eq!(LineArt::color_to_alpha(bg).apply(&blank)[(0, 0)].0, [0; 4]);
    }
}

#[test]
fn removing_black_preserves_glow_and_partial_opacity() {
    let src =
        RgbaImage::from_raw(3, 1, vec![0, 45, 90, 127, 0, 255, 255, 77, 1, 0, 0, 255]).unwrap();
    let mut opts = LineArt::color_to_alpha([0; 3]);
    let out = opts.apply(&src);
    assert_eq!(out[(0, 0)].0, [0, 128, 255, 45]);
    assert_eq!(out[(1, 0)].0, [0, 255, 255, 77]);
    assert_eq!(out[(2, 0)].0, [255, 0, 0, 1]);
    opts.cutoff = 5;
    opts.solid = 90;
    let out = opts.apply(&src);
    assert_eq!(out[(0, 0)].0, [0, 128, 255, 127]);
    assert_eq!(out[(2, 0)].0, [0; 4]);
}
