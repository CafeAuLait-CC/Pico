use image::{Rgba, RgbaImage};
use pico::filters::{Duotone, Vignette, denoise};

#[test]
fn bilateral_preserves_edges_and_never_bleeds_transparent_rgb() {
    let img = RgbaImage::from_fn(81, 57, |x, y| {
        if x == 40 {
            return Rgba([255, 0, 255, 0]);
        }
        let d = ((x * 43 + y * 47) % 19) as u8;
        let v = if x <= 40 { 30 + d } else { 220 + d };
        Rgba([v, v, v, (16 + x * 2) as u8])
    });
    assert_eq!(denoise(&img, 0), img);
    let out = denoise(&img, 70);
    let mut dev = 0;
    for (x, y, p) in out.enumerate_pixels() {
        assert_eq!(p[3], img[(x, y)][3]);
        if x == 40 {
            assert_eq!(p, &img[(x, y)]);
            continue;
        }
        assert_eq!(p[0], p[1]);
        assert_eq!(p[0], p[2]);
        let d = p[0].abs_diff(if x < 40 { 39 } else { 229 });
        assert!(d < 9);
        dev += d as u32;
    }
    assert!(dev < 2 * 80 * 57);
}

#[test]
fn max_white_pixel_and_small_dimensions() {
    for (w, h) in [(1, 1), (1, 9), (10, 1), (10, 10), (0, 0)] {
        let src = RgbaImage::from_pixel(w, h, Rgba([255; 4]));
        assert_eq!(denoise(&src, 100), src);
    }
}

#[test]
fn vignette_center_edge_and_alpha() {
    let src = RgbaImage::from_pixel(201, 91, Rgba([64, 85, 229, 133]));
    let mut f = Vignette {
        strength: 100,
        ..Default::default()
    };
    let out = f.apply(&src);
    assert_eq!(out[(100, 45)], src[(100, 45)]);
    assert_eq!(out[(5, 9)], out[(195, 81)]);
    assert_eq!(out[(0, 0)].0, [0, 0, 0, 133]);
    f.center = (0., 0.);
    f.brighten = true;
    let out = f.apply(&src);
    assert_eq!(out[(0, 0)], src[(0, 0)]);
    assert_eq!(out[(100, 45)].0, [255, 255, 255, 133]);
}
#[test]
fn two_color_ramp_with_mix() {
    let src = RgbaImage::from_fn(256, 1, |x, _| Rgba([x as u8; 4]));
    let mut f = Duotone {
        dark: [255, 0, 0],
        light: [0, 0, 255],
        mix: 100,
    };
    let out = f.apply(&src);
    for x in 0..=255 {
        assert_eq!(out[(x, 0)].0, [255 - x as u8, 0, x as u8, x as u8]);
    }
    f.mix = 50;
    assert_eq!(f.apply(&src)[(20, 0)].0, [128, 10, 20, 20]);
}

#[test]
fn clone_does_not_smear_overlap_or_punch_transparent_holes() {
    use pico::{
        edit::{Edit, Paint, Rect},
        repair::Sample,
    };
    let src = RgbaImage::from_fn(7, 2, |x, y| {
        Rgba([
            x as u8 * 20,
            0,
            y as u8,
            [255, 255, 255, 128, 255, 0, 255][x as usize],
        ])
    });
    let rect = Rect::full(src.dimensions());
    let sample = |dx| {
        Paint::Clone(Sample {
            dx,
            dy: 0,
            opacity: 100,
        })
    };
    let out = Edit::Regions(vec![rect, rect], sample(-1))
        .apply(&src)
        .unwrap();
    for y in 0..2 {
        for (x, c) in [0, 0, 20, 40, 70, 100, 120].into_iter().enumerate() {
            assert_eq!(out[(x as u32, y)].0, [c, 0, y as u8, src[(x as u32, y)][3]]);
        }
    }
    for dx in [i32::MIN, i32::MAX] {
        assert_eq!(Edit::Region(rect, sample(dx)).apply(&src).unwrap(), src)
    }
}
