use pico::{
    crop::{Side::*, reduced},
    edit::Rect,
};

#[test]
fn side_handles_lock_opposing_edge_and_respect_bounds() {
    for (w, h) in [(1, 1), (3, 160), (80, 1), (17, 19), (120, 80), (32768, 307)] {
        let r = Rect {
            x: w / 4,
            y: h / 4,
            w: w - w / 3,
            h: h - h / 3,
        };
        for ratio in [
            (0, 0),
            (1, 1),
            (16, 9),
            (9, 16),
            (247, 289),
            (32768, 1),
            (1, 32768),
        ] {
            for edge in [0, 1, 5, w / 3, w, w + 9, h, 32768] {
                for side in [Left, Right, Top, Bottom] {
                    let f = r.pull(side, edge, (w, h), ratio);
                    assert!(f.w > 0 && f.h > 0 && f.x + f.w <= w && f.y + f.h <= h);
                    match side {
                        Left => assert_eq!(f.x + f.w, r.x + r.w),
                        Right => assert_eq!(f.x, r.x),
                        Top => assert_eq!(f.y + f.h, r.y + r.h),
                        Bottom => assert_eq!(f.y, r.y),
                    }
                    if ratio == (1, 1) {
                        assert_eq!(f.w, f.h);
                    }
                }
            }
        }
    }
    assert_eq!(reduced((4032, 3024)), (4, 3));
    assert_eq!(Rect::between((0, 0), (699, 999), (403, 401)).w, 700);
}

#[test]
fn portrait_orders_faces_and_clamps_near_edges() {
    use pico::crop::Portrait;
    let left = Rect {
        x: 1,
        y: 4,
        w: 100,
        h: 120,
    };
    let right = Rect {
        x: 760,
        y: 250,
        w: 130,
        h: 148,
    };
    let mut p = Portrait::new((900, 400), vec![right, left]).unwrap();
    assert_eq!(p.index, Some(1));
    let crop = p.frame((1, 1));
    assert_eq!(crop.w, crop.h);
    assert!(
        right
            .corners()
            .into_iter()
            .all(|(x, y)| crop.contains(x, y))
    );
    assert!(crop.x + crop.w <= 900 && crop.y + crop.h <= 400);
    p.step(1);
    assert_eq!(p.subject(), left);
    let id = p.frame((5, 7));
    assert_eq!(id.w * 7, id.h * 5);
    assert_eq!((id.x, id.y), (0, 0));
    p.step(0);
    let group = p.frame((0, 0));
    assert!(group.contains(1, 4) && group.contains(889, 397));
    let square = p.frame((1, 1));
    assert_eq!((square.w, square.h), (400, 400));
    assert!(!square.contains(1, 4));
    p.step(-1);
    assert_eq!(p.subject(), right);
    assert!(Portrait::new((200, 100), vec![]).is_err());
    assert!(
        Portrait::new(
            (900, 400),
            vec![Rect {
                x: u32::MAX,
                ..left
            }]
        )
        .is_err()
    );
}

#[test]
fn portrait_custom_ratios_always_stay_inside_image() {
    use pico::crop::Portrait;
    for (w, h) in [
        (1, 1),
        (1, 90),
        (3, 7),
        (620, 270),
        (1200, 1500),
        (15, 32768),
    ] {
        let mut p = Portrait::new(
            (w, h),
            vec![Rect {
                x: w - 1,
                y: 0,
                w: 1,
                h: 1,
            }],
        )
        .unwrap();
        for ratio in [(1, 1), (5, 7), (0, 0), (16, 9), (1921, 1080), (32768, 13)] {
            for percent in [35, 87, 100] {
                p.coverage = percent;
                let r = p.frame(ratio);
                assert!(r.w > 0 && r.h > 0 && r.x + r.w <= w && r.y + r.h <= h);
                assert!(r.contains(w - 1, 0));
            }
        }
    }
}

#[test]
fn batch_crop_coordinates_and_edge_cases() {
    use pico::batch::{Crop, Placement::*};
    use pico::edit::Rect;
    let mut crop = Crop {
        template: (120, 80),
        rect: Rect {
            x: 12,
            y: 20,
            w: 60,
            h: 40,
        },
        mode: Relative,
    };
    assert_eq!(
        crop.resolve((60, 160)).unwrap(),
        Rect {
            x: 6,
            y: 40,
            w: 30,
            h: 80
        }
    );
    assert_eq!(crop.resolve((1, 1)).unwrap(), Rect::full((1, 1)));
    crop.mode = Fixed;
    assert_eq!(crop.resolve((100, 60)).unwrap(), crop.rect);
    assert!(crop.resolve((70, 60)).is_err());
    crop.mode = Insets;
    assert_eq!(
        crop.resolve((180, 70)).unwrap(),
        Rect {
            x: 12,
            y: 20,
            w: 120,
            h: 30
        }
    );
    assert!(crop.resolve((60, 160)).is_err());
    crop.mode = Relative;
    crop.rect = Rect {
        x: 119,
        y: 79,
        w: 1,
        h: 1,
    };
    assert_eq!(
        crop.resolve((3, 2)).unwrap(),
        Rect {
            x: 2,
            y: 1,
            w: 1,
            h: 1
        }
    );
    crop.rect.x = u32::MAX;
    assert!(crop.resolve((100, 90)).is_err());
}

#[test]
fn fixed_output_scales_only_the_selected_area_and_guards_invalid_sizes() {
    use image::{Rgba, RgbaImage};
    use pico::edit::{Edit, resize};
    let src = RgbaImage::from_fn(61, 43, |x, y| Rgba([x as u8, y as u8, 100, (x * y) as u8]));
    let rect = Rect {
        x: 8,
        y: 5,
        w: 42,
        h: 30,
    };
    let op = |size| Edit::CropTo {
        rect,
        size,
        vector: false,
    };
    for size in [(7, 5), (42, 30), (140, 100)] {
        let expected = resize(&rect.crop(&src).unwrap(), size, false).unwrap();
        assert_eq!(op(size).apply(&src).unwrap(), expected);
    }
    assert!(op((8192, 8192)).apply(&src).is_err());
    assert!(op((0, 1)).apply(&src).is_err());
    assert!(op((11, 11)).apply(&RgbaImage::new(5, 5)).is_err());
}

#[test]
fn fixed_output_vector_crop_scales_translation_and_remains_opt_in() {
    use pico::{
        edit::Edit,
        files::{Export, Format, decode},
    };
    let src=decode(br##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="50"><rect x="10" y="20" width="5" height="10" fill="#a94235"/><rect width="9" height="19" fill="blue"/></svg>"##.to_vec(),true).unwrap();
    let op = |vector| Edit::CropTo {
        rect: Rect {
            x: 10,
            y: 20,
            w: 20,
            h: 10,
        },
        size: (180, 90),
        vector,
    };
    let result = src.edited(op(true)).unwrap();
    assert!(result.svg.is_some());
    assert_eq!(result.pixels.dimensions(), (180, 90));
    assert_eq!(result.pixels[(0, 0)].0, [169, 66, 53, 255]);
    assert_eq!(result.pixels[(44, 89)].0, [169, 66, 53, 255]);
    assert_eq!(result.pixels[(45, 10)][3], 0);
    let bytes = Export {
        format: Format::Svg,
        ..Default::default()
    }
    .encode_source(&result)
    .unwrap()
    .data;
    assert_eq!(decode(bytes, true).unwrap().pixels, result.pixels);
    let raster = src.edited(op(false)).unwrap();
    assert!(raster.svg.is_none());
    assert_eq!(raster.pixels, result.pixels);
    assert!(raster.pixels.pixels().all(|p| p[2] < 60 || p[3] == 0));
}

#[test]
fn direct_crop_resampling_uses_source_stride_but_never_the_surrounding_pixels() {
    use image::{Rgba, RgbaImage};
    let rect = Rect {
        x: 39,
        y: 21,
        w: 200,
        h: 131,
    };
    let img = RgbaImage::from_fn(365, 201, |x, y| {
        if rect.contains(x, y) {
            Rgba([
                (x * 13) as u8,
                0,
                y as u8,
                if x > rect.x && x < rect.x + rect.w - 1 {
                    (x * y) as u8
                } else {
                    0
                },
            ])
        } else {
            Rgba([0, 255, 0, 255])
        }
    });
    let patch = rect.crop(&img).unwrap();
    for output in [
        (200, 131),
        (1, 1),
        (1, 403),
        (100, 233),
        (249, 53),
        (281, 199),
        (11, 6),
    ] {
        for nearest in [false, true] {
            let direct = rect.resampled(&img, output, nearest).unwrap();
            assert_eq!(direct, pico::edit::resize(&patch, output, nearest).unwrap());
            assert!(direct.pixels().all(|p| p[1] == 0));
        }
    }
}
