use image::{Rgba, RgbaImage};
use pico::{
    edit::{Edit, Paint, Rect, Transform, check_size, resize},
    files::{Export, Format, decode, raster, save},
    mask::{Key, Match, Scope},
};

fn patch() -> RgbaImage {
    RgbaImage::from_fn(9, 9, |x, y| {
        if x == 4 && y == 4 || x == 0 || x == 8 || y == 0 || y == 8 {
            Rgba([255, 255, 255, 123])
        } else {
            Rgba([230, 10, 20, 177])
        }
    })
}

#[test]
fn near_white_per_channel() {
    let mut img = patch();
    img[(2, 2)] = Rgba([252, 250, 255, 10]);
    img[(2, 3)] = Rgba([255, 249, 255, 120]);
    let key = Key::default();
    let changed = key.apply(&img, false);
    assert_eq!(changed[(2, 2)].0, [63, 63, 63, 10]);
    assert_eq!(changed[(2, 3)], img[(2, 3)]);
    let exact = Key {
        mode: Match::White(255),
        ..key
    };
    assert_eq!(exact.apply(&img, false)[(2, 2)], img[(2, 2)]);
}

#[test]
fn connectivity_and_soft_alpha() {
    let img = patch();
    let key = Key {
        scope: Scope::Border,
        target: None,
        ..Key::default()
    };
    let cleared = key.apply(&img, false);
    assert_eq!(cleared[(0, 0)][3], 0);
    assert_eq!(cleared[(4, 4)][3], 123);
    let local = Key {
        scope: Scope::Point(4, 4),
        ..key
    }
    .apply(&img, false);
    assert_eq!(local[(0, 0)][3], 123);
    assert_eq!(local[(4, 4)][3], 0);
    let soft = Key {
        feather: 1.2,
        ..key
    }
    .apply(&img, false);
    assert!((1..123).contains(&soft[(0, 4)][3]));
    assert!(soft.pixels().zip(img.pixels()).all(|(a, b)| a[3] <= b[3]));
}

#[test]
fn lab_mask_and_cleanup() {
    let img = patch();
    let key = Key {
        mode: Match::Sample([228, 10, 20], 5),
        ..Key::default()
    };
    let mask = key.mask(&img);
    assert_eq!(mask[(3, 4)][0], 255);
    assert_eq!(mask[(4, 4)][0], 0);
    let m = Key { radius: 1, ..key }.mask(&img);
    assert_eq!(m[(4, 4)][0], 255);
}

#[test]
fn no_transparent_fringe() {
    let src = RgbaImage::from_raw(2, 1, vec![255, 0, 0, 0, 0, 0, 255, 255]).unwrap();
    let tiny = resize(&src, (1, 1), false).unwrap();
    assert_eq!(tiny[(0, 0)].0[..3], [0, 0, 255]);
    assert!((127..=128).contains(&tiny[(0, 0)][3]));
}

#[test]
fn trim_and_fill() {
    let src = Edit::Frame(pico::frame::Frame {
        pad: [2; 4],
        ..Default::default()
    })
    .apply(&patch())
    .unwrap();
    assert_eq!(
        Edit::Transform(Transform::Trim).apply(&src).unwrap(),
        patch()
    );
    let erased = Edit::Region(
        Rect {
            x: 1,
            y: 2,
            w: 3,
            h: 1,
        },
        Paint::Cover(None),
    )
    .apply(&src)
    .unwrap();
    assert_eq!(erased[(3, 2)][3], 0);
    assert_eq!(erased[(4, 2)], src[(4, 2)]);
    assert!(check_size((u32::MAX, 2)).is_err());
    assert!(check_size((0, 1)).is_err());
}

#[test]
fn roundtrip_formats() {
    let src = patch();
    for format in [
        Format::Png,
        Format::Jpeg,
        Format::WebP,
        Format::Tiff,
        Format::Bmp,
        Format::Ico,
    ] {
        let bytes = Export {
            icon_set: false,
            format,
            ..Default::default()
        }
        .encode(&src)
        .unwrap();
        let read = decode(bytes, false).unwrap();
        assert_eq!(src.dimensions(), read.pixels.dimensions());
        if !matches!(format, Format::Jpeg | Format::Bmp) {
            assert_eq!(src, *read.pixels, "{format:?}")
        }
    }
}
#[test]
fn svg_pixels_and_paths() {
    let bytes=br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="48"><rect x="10" y="8" width="32" height="32" fill="#cc0033" opacity="0.6"/></svg>"##;
    let src = raster(bytes, Some((128, 96))).unwrap();
    assert_eq!(src.dimensions(), (128, 96));
    let p = src[(32, 32)];
    assert!((203..=205).contains(&p[0]));
    assert_eq!(p[3], 153);
    let mut cfg = Export {
        format: Format::Svg,
        ..Default::default()
    };
    for bw in [false, true] {
        cfg.trace.mode = if bw {
            pico::files::TraceMode::Mono
        } else {
            pico::files::TraceMode::Color
        };
        let svg = cfg.encode(&src).unwrap();
        let xml = std::str::from_utf8(&svg).unwrap();
        assert!(xml.contains("<path") && !xml.contains("<image"));
        let traced = raster(&svg, None).unwrap();
        assert_eq!(traced.dimensions(), src.dimensions());
        assert!(traced[(32, 32)][3] > 0);
        assert_eq!(traced[(0, 0)][3], 0);
    }
}
#[test]
fn no_accidental_overwrite() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("图片.png");
    save(&path, b"abc", false).unwrap();
    assert!(save(&path, b"xyz", false).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"abc");
}

#[test]
fn edge_coverage_removes_white_matte() {
    let src = RgbaImage::from_raw(
        5,
        1,
        vec![
            255, 255, 255, 255, 128, 128, 255, 255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255, 255,
        ],
    )
    .unwrap();
    let key = Key {
        decontaminate: true,
        target: None,
        ..Default::default()
    };
    let edge = key.apply(&src, false);
    assert_eq!(edge[(1, 0)].0, [0, 0, 255, 127]);
    assert_eq!(key.mask(&src)[(1, 0)][0], 128);
    assert_eq!(edge[(2, 0)].0, [0, 0, 255, 255]);
    let replaced = Key {
        target: Some([0, 0, 0]),
        ..key
    }
    .apply(&src, false);
    assert_eq!(replaced[(1, 0)].0, [0, 0, 127, 255]);
}
#[test]
fn shrink_and_expand_mask() {
    let img = patch();
    let m = Key {
        grow: 1,
        ..Default::default()
    }
    .mask(&img);
    assert_eq!(m[(3, 4)][0], 255);
    assert_eq!(m[(2, 4)][0], 0);
    let m = Key {
        grow: -1,
        ..Default::default()
    }
    .mask(&img);
    assert_eq!(m[(4, 4)][0], 0);
}

#[test]
fn jpeg_limit_is_strict() {
    let src = RgbaImage::from_fn(256, 256, |x, y| {
        Rgba([(x * y) as u8, (x + 7 * y) as u8, (y * x * x) as u8, 255])
    });
    let cfg = Export {
        format: Format::Jpeg,
        quality: 95,
        ..Default::default()
    };
    let original = cfg.encode(&src).unwrap();
    assert!(original.len() > 12 * 1024);
    let bytes = Export {
        limit_kib: Some(12),
        ..cfg
    }
    .encode(&src)
    .unwrap();
    assert!(bytes.len() <= 12 * 1024);
    assert_eq!(
        decode(bytes, false).unwrap().pixels.dimensions(),
        src.dimensions()
    );
    assert!(
        Export {
            limit_kib: Some(1),
            ..cfg
        }
        .encode(&src)
        .is_err()
    );
}
#[test]
fn icon_bundle_is_square_and_padded() {
    let src = RgbaImage::from_pixel(400, 200, Rgba([255, 128, 18, 255]));
    let bytes = Export {
        format: Format::Ico,
        ..Default::default()
    }
    .encode(&src)
    .unwrap();
    assert_eq!(bytes[4..6], [7, 0]);
    for (i, side) in [16, 24, 32, 48, 64, 128, 0].into_iter().enumerate() {
        assert_eq!(bytes[6 + i * 16..8 + i * 16], [side, side]);
    }
    let icon = decode(bytes, false).unwrap().pixels;
    assert_eq!(icon.dimensions(), (256, 256));
    assert_eq!(icon[(128, 0)][3], 0);
    assert_eq!(icon[(128, 128)][3], 255);
}

#[test]
fn bounded_rectangles() {
    let r = Rect::between((29, 39), (0, 0), (4, 3));
    assert_eq!(
        r,
        Rect {
            x: 2,
            y: 19,
            w: 28,
            h: 21
        }
    );
    assert!(r.contains(29, 39));
    assert!(!r.contains(30, 39));
    assert_eq!(r.moved(-100, -100, (30, 40)).corners()[0], (0, 0));
    assert_eq!(r.moved(100, 100, (30, 40)), r);
    let tiny = Rect::between((0, 0), (0, 4), (16, 9));
    assert_eq!(tiny, Rect::full((1, 1)));
}

#[test]
fn flat_border_detection_ignores_small_variations() {
    let mut src = RgbaImage::from_fn(100, 80, |x, y| {
        if (20..80).contains(&x) && (10..70).contains(&y) {
            Rgba([16, 20, 100, 255])
        } else {
            Rgba([220 + (x % 3) as u8, 170, 155, 255])
        }
    });
    src[(45, 35)] = Rgba([220, 170, 155, 255]);
    let key = pico::mask::background(&src).unwrap();
    let result = key.apply(&src, false);
    assert_eq!(result[(0, 0)][3], 0);
    assert_eq!(result[(30, 40)], src[(30, 40)]);
    assert_eq!(result[(45, 35)], src[(45, 35)]);
    assert!(pico::mask::background(&RgbaImage::from_pixel(9, 9, Rgba([255; 4]))).is_err());
    assert!(pico::mask::background(&RgbaImage::new(9, 9)).is_err());
}

#[test]
fn batch_preserves_existing_files_and_never_upscales() {
    use pico::batch::{Background, Plan};
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("商品.png");
    patch().save(&input).unwrap();
    let original = std::fs::read(&input).unwrap();
    let plan = Plan {
        max_side: Some(20),
        background: Background::Custom(Key {
            target: None,
            scope: Scope::Border,
            ..Default::default()
        }),
        trim: true,
        ..Default::default()
    };
    let a = plan.run(&input, dir.path()).unwrap();
    let b = plan.run(&input, dir.path()).unwrap();
    assert_ne!(a.path, b.path);
    assert_eq!(std::fs::read(input).unwrap(), original);
    assert_eq!(
        pico::files::open(&a.path).unwrap().pixels.dimensions(),
        (7, 7)
    );
    let small = Plan {
        max_side: Some(4),
        ..Default::default()
    }
    .convert(&a.path)
    .unwrap();
    assert_eq!(decode(small, false).unwrap().pixels.dimensions(), (4, 4));
}

#[cfg(target_os = "macos")]
#[test]
fn heic_has_correct_orientation_and_color() {
    let decoded = decode(include_bytes!("data/pico.heic").to_vec(), false).unwrap();
    let pixels = decoded.pixels;
    assert_eq!(pixels.dimensions(), (128, 128));
    let sun = pixels[(54, 50)];
    assert!(sun[0] > 180 && sun[1] < 150 && sun[2] < 120, "{sun:?}");
    assert!(pixels[(54, 91)][0] < 150);
}

#[test]
fn annotation_geometry_and_transparency() {
    use pico::markup::{Mark, Shape};
    let src = RgbaImage::new(160, 120);
    let mut m = Mark::new(src.dimensions());
    m.points = vec![(10, 10), (100, 90)];
    for shape in [
        Shape::Arrow,
        Shape::Line,
        Shape::Box,
        Shape::Ellipse,
        Shape::Marker,
        Shape::Pen,
    ] {
        m.shape = shape;
        let out = m.apply(&src).unwrap();
        assert_eq!(out[(3, 115)][3], 0);
        let max = out.pixels().map(|p| p[3]).max().unwrap();
        if shape == Shape::Marker {
            assert!((95..=99).contains(&max))
        } else {
            assert_eq!(max, 255)
        }
    }
    m.shape = Shape::Box;
    m.filled = true;
    let out = m.apply(&src).unwrap();
    assert_eq!(out[(50, 50)].0[..3], m.color);
    m.points.reverse();
    assert_eq!(out, m.apply(&src).unwrap());
}

#[cfg(target_os = "macos")]
#[test]
fn text_is_drawn_and_escaped() {
    use pico::markup::{Mark, Shape};
    let mut mark = Mark::new((512, 128));
    mark.shape = Shape::Text;
    mark.size = 30;
    mark.points = vec![(18, 10)];
    let src = RgbaImage::new(512, 128);
    for text in ["hello", "标注", "<g>&\""] {
        mark.label = text.into();
        let out = mark.apply(&src).unwrap();
        assert!(out.pixels().filter(|p| p[3] != 0).count() > 70);
        assert_eq!(out[(0, 0)][3], 0);
    }
}

#[test]
fn annotation_session_keeps_strokes_and_branches() {
    use pico::markup::{Ink, Mark, Shape};
    let mut ink = Ink::default();
    let src = RgbaImage::new(120, 100);
    let mut m = Mark::new(src.dimensions());
    m.shape = Shape::Pen;
    m.width = 8;
    m.points = vec![(10, 10), (45, 10)];
    ink.start(&mut m);
    m.color = [24, 30, 56];
    m.points = vec![(40, 30), (80, 30)];
    m.nudge(49, 1, src.dimensions());
    assert_eq!(m.points, vec![(79, 31), (119, 31)]);
    let image = Edit::Marks(ink.snapshot(&m)).apply(&src).unwrap();
    assert_eq!(image[(20, 10)].0, [229, 65, 38, 255]);
    assert_eq!(image[(100, 31)].0, [24, 30, 56, 255]);
    assert!(ink.undo(&mut m));
    assert_eq!(ink.snapshot(&m).len(), 1);
    assert!(ink.redo(&mut m));
    assert_eq!(Edit::Marks(ink.snapshot(&m)).apply(&src).unwrap(), image);
    assert!(ink.undo(&mut m));
    ink.start(&mut m);
    assert!(!ink.has_redo());
    m.shape = Shape::Number;
    m.points = vec![(40, 45)];
    ink.start(&mut m);
    assert_eq!(m.number, 2);
    m.points = vec![(40, 75)];
    assert!(ink.undo(&mut m));
    assert_eq!(m.number, 2);
    assert!(ink.undo(&mut m));
    assert_eq!(m.number, 1);
    assert!(ink.redo(&mut m));
    assert_eq!(m.number, 2);
}

#[test]
fn resize_preserves_low_alpha_colors_and_handles_extreme_aspects() {
    let color = Rgba([50, 102, 209, 2]);
    for (a, b) in [
        ((5, 7), (23, 4)),
        ((21, 2), (7, 90)),
        ((7, 5), (3, 2)),
        ((1, 1), (5, 6)),
        ((32768, 1), (1, 32768)),
    ] {
        let src = RgbaImage::from_pixel(a.0, a.1, color);
        for pixel in [true, false] {
            let result = resize(&src, b, pixel).unwrap();
            assert_eq!(result.dimensions(), b);
            assert!(result.pixels().all(|p| *p == color));
        }
    }
}

#[test]
fn resize_matches_reference_on_opaque_input() {
    let img = RgbaImage::from_fn(29, 19, |x, y| {
        Rgba([(x * y) as u8, (x * 15) as u8, (y * 17) as u8, 255])
    });
    for (w, h) in [(15, 11), (13, 63), (64, 7), (46, 30)] {
        let out = resize(&img, (w, h), false).unwrap();
        let reference = image::imageops::resize(&img, w, h, image::imageops::FilterType::Lanczos3);
        assert!(
            out.iter()
                .zip(reference.iter())
                .all(|(a, b)| a.abs_diff(*b) <= 1)
        );
    }
}

#[test]
fn white_threshold_sweep_preserves_existing_opacity_and_rgb_order() {
    let src = RgbaImage::from_fn(256, 4, |x, y| {
        let mut rgba = [255, 255, 255, (x * 31 + y * 7) as u8];
        if y < 3 {
            rgba[y as usize] = x as u8
        }
        rgba.into()
    });
    for threshold in [0, 1, 125, 245, 249, 250, 251, 254, 255] {
        let key = Key {
            mode: Match::White(threshold),
            target: Some([51, 72, 123]),
            ..Default::default()
        };
        let recolored = key.apply(&src, false);
        let transparent = Key {
            target: None,
            ..key
        }
        .apply(&src, false);
        for (x, y, p) in src.enumerate_pixels() {
            let select = y == 3 || x >= threshold as u32;
            assert_eq!(
                recolored[(x, y)].0,
                if select { [51, 72, 123, p[3]] } else { p.0 }
            );
            assert_eq!(transparent[(x, y)][3], if select { 0 } else { p[3] });
            assert_eq!(&transparent[(x, y)].0[..3], &p.0[..3]);
        }
    }
}
