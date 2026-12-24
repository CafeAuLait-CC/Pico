use image::{Rgba, RgbaImage};
use pico::{
    alpha::{Alpha, Output},
    batch::Adjustment,
    edit::Edit,
    files::Source,
};

fn ramp() -> RgbaImage {
    RgbaImage::from_fn(256, 1, |x, _| Rgba([35, 57, 230, x as u8]))
}

#[test]
fn levels_preserve_straight_color_and_trim_only_when_requested() {
    let src = ramp();
    assert_eq!(Alpha::default().apply(&src).unwrap(), src);
    let mut a = Alpha {
        low: 32,
        high: 224,
        opacity: 50,
        ..Default::default()
    };
    let p = a.apply(&src).unwrap();
    assert_eq!(p[(31, 0)].0, [35, 57, 230, 0]);
    assert_eq!(p[(128, 0)].0, [35, 57, 230, 64]);
    assert_eq!(p[(225, 0)].0, [35, 57, 230, 128]);
    a.clean = true;
    let p = a.apply(&src).unwrap();
    assert_eq!(p[(32, 0)].0, [0; 4]);
    assert_eq!(p[(34, 0)].0, [35, 57, 230, 1]);
    a.high = a.low;
    assert!(a.apply(&src).is_err());
}

#[test]
fn unmatte_uses_original_coverage_before_levels() {
    let mut src = ramp();
    src[(128, 0)] = Rgba([255, 127, 127, 128]);
    let white = Alpha {
        high: 128,
        matte: Some([255; 3]),
        ..Default::default()
    };
    let p = white.apply(&src).unwrap();
    assert_eq!(p[(128, 0)].0, [255, 0, 0, 255]);
    for x in [0, 255] {
        assert_eq!(src[(x, 0)], p[(x, 0)])
    }
    let dark = Alpha {
        matte: Some([0; 3]),
        amount: 50,
        ..Default::default()
    };
    src[(128, 0)] = Rgba([128, 64, 0, 128]);
    assert_eq!(dark.apply(&src).unwrap()[(128, 0)].0, [192, 96, 0, 128]);
}

#[test]
fn mask_is_opaque_neutral_and_batchable() {
    let src = ramp();
    let a = Alpha {
        output: Output::Mask,
        ..Default::default()
    };
    let m = a.apply(&src).unwrap();
    let inv = Alpha {
        output: Output::Inverted,
        ..a
    }
    .apply(&src)
    .unwrap();
    for x in 0..256 {
        let v = x as u8;
        assert_eq!(m[(x, 0)].0, [v, v, v, 255]);
        assert_eq!(inv[(x, 0)].0, [255 - v, 255 - v, 255 - v, 255]);
    }
    let step = Adjustment::capture(&Edit::Alpha(a), src.dimensions()).unwrap();
    let input = Source {
        pixels: src.into(),
        svg: None,
    };
    assert_eq!(*step.apply(&input).unwrap().pixels, m);
    let clear = Adjustment::capture(
        &Edit::Alpha(Alpha {
            opacity: 0,
            ..Default::default()
        }),
        (1, 1),
    )
    .unwrap();
    assert!(clear.apply(&input).is_err());
}

#[test]
fn external_mask_multiplies_alpha_across_blocks_and_never_resurrects() {
    use pico::alpha::Stencil;
    let src = RgbaImage::from_fn(201, 207, |x, y| {
        Rgba([
            10,
            90,
            30,
            if x == 0 {
                0
            } else if y == 0 {
                128
            } else {
                255
            },
        ])
    });
    let map = RgbaImage::from_fn(201, 207, |x, y| Rgba([0, 0, 0, ((x + y) % 256) as u8]));
    let layer = Source {
        pixels: map.into(),
        svg: None,
    };
    let mut st = Stencil::new(&layer, "mask.png".into(), src.dimensions()).unwrap();
    assert!(st.alpha);
    let a = Alpha::default();
    let img = a.with_mask(&src, Some(&st)).unwrap();
    for ((x, y, p), m) in img.enumerate_pixels().zip(layer.pixels.pixels()) {
        assert_eq!(
            p[3],
            ((src[(x, y)][3] as u32 * m[3] as u32 + 127) / 255) as u8
        );
    }
    st.invert = true;
    let inv = a.with_mask(&src, Some(&st)).unwrap();
    assert_eq!(inv[(180, 187)][3], 255 - img[(180, 187)][3]);
    assert_eq!(inv[(0, 0)][3], 0);
    st.alpha = false;
    assert_eq!(a.with_mask(&src, Some(&st)).unwrap(), src);
    assert!(a.with_mask(&ramp(), Some(&st)).is_err());
    assert!(Adjustment::capture(&Edit::Stencil(a, st), src.dimensions()).is_none());
}
#[test]
fn resizing_opaque_grayscale_mask_uses_lightness() {
    let src = Source {
        pixels: RgbaImage::from_pixel(2, 3, Rgba([100, 100, 100, 255])).into(),
        svg: None,
    };
    let m = pico::alpha::Stencil::new(&src, "mask".into(), (4, 5)).unwrap();
    assert!(!m.alpha);
    let target = RgbaImage::from_pixel(4, 5, Rgba([45, 36, 72, 255]));
    let out = Alpha::default().with_mask(&target, Some(&m)).unwrap();
    assert!(out.pixels().all(|p| p.0 == [45, 36, 72, 100]));
}

#[test]
fn export_cleanup_only_removes_color_under_zero_alpha() {
    use pico::{
        files::{Export, Format},
        indexed::PngMode,
        tone::Histogram,
    };
    let mut pixels = RgbaImage::from_pixel(16, 16, Rgba([7, 11, 242, 0]));
    pixels[(0, 1)] = Rgba([31, 97, 24, 1]);
    pixels[(8, 2)] = Rgba([42, 72, 131, 255]);
    pixels[(0, 0)] = Rgba([0; 4]);
    let src = Source {
        pixels: pixels.clone().into(),
        svg: None,
    };
    assert_eq!(Histogram::measure(&pixels).hidden_rgb(), 253);
    assert_eq!(
        Export::default().preview(&src).unwrap().1.pixels.as_ref(),
        &pixels
    );
    let mut expected = RgbaImage::new(16, 16);
    expected[(0, 1)] = pixels[(0, 1)];
    expected[(8, 2)] = pixels[(8, 2)];
    for format in [
        Format::Png,
        Format::Tiff,
        Format::WebP,
        Format::Ico,
        Format::Icns,
    ] {
        let cfg = Export {
            format,
            clear_hidden: true,
            ..Default::default()
        };
        let encoded = cfg.encode_source(&src).unwrap();
        let copy = if matches!(format, Format::Ico | Format::Icns) {
            encoded.icon(16).unwrap()
        } else {
            pico::files::decode(encoded.data, false).unwrap()
        };
        assert_eq!(copy.pixels.as_ref(), &expected, "{format:?}");
        assert_eq!(Histogram::measure(&copy.pixels).hidden_rgb(), 0);
    }
    for png in [PngMode::Optimize, PngMode::Indexed] {
        let cfg = Export {
            png,
            clear_hidden: true,
            ..Default::default()
        };
        assert_eq!(cfg.preview(&src).unwrap().1.pixels.as_ref(), &expected);
    }
    assert_eq!(src.pixels.as_ref(), &pixels);
    let mut legacy = serde_json::to_value(Export::default()).unwrap();
    legacy.as_object_mut().unwrap().remove("clear_hidden");
    assert_eq!(
        serde_json::from_value::<Export>(legacy).unwrap(),
        Export::default()
    );
}

#[test]
fn alpha_area_filter_agrees_with_masks_and_preserves_faint_connected_edges() {
    let src = RgbaImage::from_fn(20, 10, |x, y| {
        Rgba([
            148,
            15,
            80,
            match (x, y) {
                (2..=4, 3..=5) => 160,
                (5, 3) => 1,
                (13, 0..=4) => 192,
                _ => 0,
            },
        ])
    });
    let mut a = Alpha {
        specks: 9,
        clean: true,
        ..Default::default()
    };
    let pixels = a.apply(&src).unwrap();
    assert_eq!(pixels[(5, 3)][3], 1);
    assert_eq!(pixels[(13, 1)].0, [0; 4]);
    for output in [Output::Mask, Output::Inverted] {
        a.output = output;
        let m = a.apply(&src).unwrap();
        for (x, y, p) in pixels.enumerate_pixels() {
            let k = if output == Output::Inverted {
                255 - p[3]
            } else {
                p[3]
            };
            assert_eq!(m[(x, y)].0, [k, k, k, 255]);
        }
    }
    a.low = 1;
    a.output = Output::Image;
    assert!(a.apply(&src).unwrap().pixels().all(|p| p.0 == [0; 4]));
}
#[test]
fn isolated_graphics_scrub_nested_pixels_and_keep_identifiers_across_merges() {
    use pico::alpha::Pieces;
    let src = RgbaImage::from_fn(21, 19, |x, y| {
        Rgba(if x == 0 || y == 0 || x == 20 || y == 18 {
            [7, 9, 11, 88]
        } else if [(4, 5), (9, 6), (14, 6)].contains(&(x, y)) {
            [90, 110, 140, 195]
        } else {
            [36, 255, 78, 0]
        })
    });
    let pieces = Pieces::scan(src.into()).unwrap();
    assert_eq!(pieces.bounds().len(), 4);
    assert_eq!(pieces.hit(20, 18), Some(0));
    assert_eq!(pieces.hit(9, 6), Some(2));
    assert_eq!(pieces.hit(10, 4), None);
    let ring = pieces.extract(0).unwrap();
    assert_eq!(ring.pixels[(9, 6)].0, [0; 4]);
    assert_eq!(ring.pixels[(1, 1)].0, [0; 4]);
    assert!(pieces.grouped(&[4, 3]).is_err());
    let (pair, index) = pieces.grouped(&[3, 1]).unwrap();
    assert_eq!(index, 1);
    assert_eq!(pair.hit(14, 6), Some(1));
    assert_eq!(pair.hit(9, 6), Some(2));
    let cropped = pair.extract(index).unwrap().pixels;
    assert_eq!(cropped.dimensions(), (11, 2));
    assert_eq!(cropped[(5, 1)].0, [0; 4]);
    let (outer, _) = pair.grouped(&[0, 2]).unwrap();
    assert_eq!(outer.hit(9, 6), Some(0));
    assert_eq!(outer.hit(4, 5), Some(1));
    assert_eq!(outer.extract(1).unwrap().pixels, cropped);
    assert!(Pieces::scan(RgbaImage::new(10, 10).into()).is_err());
    assert!(
        Pieces::scan(
            RgbaImage::from_fn(30, 30, |x, y| Rgba([0, 0, 0, ((x + y) % 2) as u8])).into()
        )
        .is_err()
    );
}
