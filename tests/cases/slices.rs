use image::{Rgba, RgbaImage, imageops};
use pico::{
    files,
    slices::{Method, Slices},
};
#[test]
fn odd_sized_images_are_partitioned_without_gaps_or_duplicates() {
    let src = RgbaImage::from_fn(83, 71, |x, y| Rgba([x as u8, y as u8, 111, (x * y) as u8]));
    let dest = tempfile::tempdir().unwrap();
    for method in [Method::Grid, Method::Width, Method::Height] {
        let plan = Slices {
            method,
            length: 32,
            rows: 4,
            cols: 7,
            ..Default::default()
        };
        let (folder, count) = plan.save(&src, dest.path(), "示例.png").unwrap();
        let tiles = plan.tiles(src.dimensions()).unwrap();
        assert_eq!(tiles.len(), count);
        let mut composed = RgbaImage::new(83, 71);
        let mut pixels = 0;
        for (i, tile) in tiles.iter().enumerate() {
            let out = files::open(&folder.join(format!("{:03}.png", i + 1))).unwrap();
            assert_eq!(out.pixels.dimensions(), (tile.w, tile.h));
            pixels += tile.w * tile.h;
            imageops::replace(&mut composed, &*out.pixels, tile.x as i64, tile.y as i64);
        }
        assert_eq!(composed, src);
        assert_eq!(pixels, 83 * 71);
    }
    assert_eq!(std::fs::read_dir(dest.path()).unwrap().count(), 3);
}
#[test]
fn invalid_or_empty_plans_leave_no_directory() {
    let src = RgbaImage::new(4, 4);
    let dest = tempfile::tempdir().unwrap();
    for plan in [
        Slices {
            cols: 7,
            ..Default::default()
        },
        Slices {
            method: Method::Width,
            length: 0,
            ..Default::default()
        },
        Slices {
            skipped: (0..9).collect(),
            ..Default::default()
        },
    ] {
        assert!(plan.save(&src, dest.path(), "photo.png").is_err());
    }
    assert_eq!(std::fs::read_dir(dest.path()).unwrap().count(), 0);
}

#[test]
fn manual_breaks_cannot_cross_and_automatic_breaks_seek_flat_rows() {
    let page = RgbaImage::from_fn(40, 301, |x, y| {
        if (93..110).contains(&y) && x == 10 {
            Rgba([0, 0, 0, 255])
        } else {
            Rgba([245, 245, 245, 255])
        }
    });
    let mut plan = Slices {
        method: Method::Height,
        length: 100,
        ..Default::default()
    };
    assert_eq!(plan.snap(&page).unwrap(), vec![91, 200, 300]);
    plan.breaks = plan.snap(&page).unwrap();
    plan.move_border(page.dimensions(), 1, 0);
    assert_eq!(plan.breaks[1], 92);
    plan.move_border(page.dimensions(), 1, 301);
    assert_eq!(plan.breaks[1], 299);
    let tiles = plan.tiles(page.dimensions()).unwrap();
    assert_eq!(
        tiles.iter().map(|r| r.h).collect::<Vec<_>>(),
        [91, 208, 1, 1]
    );
    plan.breaks.clear();
    plan.method = Method::Width;
    let rotated = imageops::rotate90(&page);
    assert_ne!(plan.snap(&rotated).unwrap()[1], 200);
}

#[test]
fn validate_all_manual_rectangles_before_creating_output() {
    use pico::edit::Rect;
    let src = RgbaImage::new(6, 9);
    let target = tempfile::tempdir().unwrap();
    let valid = Rect::full(src.dimensions());
    for areas in [
        vec![
            valid,
            Rect {
                x: u32::MAX,
                ..valid
            },
        ],
        vec![valid, Rect { h: 0, ..valid }],
        vec![valid; 401],
        vec![],
    ] {
        let plan = Slices {
            method: Method::Free,
            areas,
            ..Default::default()
        };
        assert!(plan.save(&src, target.path(), "test").is_err());
        assert_eq!(std::fs::read_dir(target.path()).unwrap().count(), 0);
    }
}

#[test]
fn whitespace_subdivides_irregular_columns_and_crosses_word_edges() {
    use pico::{edit::Rect, slices::Gaps};
    for width in [128, 129, 145] {
        let mut src = RgbaImage::from_pixel(width, 40, Rgba([99, 17, 170, 0]));
        let areas = [
            Rect {
                x: 0,
                y: 3,
                w: 55,
                h: 37,
            },
            Rect {
                x: 60,
                y: 0,
                w: 4,
                h: 16,
            },
            Rect {
                x: 68,
                y: 1,
                w: width - 68,
                h: 14,
            },
            Rect {
                x: 61,
                y: 21,
                w: width - 61,
                h: 19,
            },
        ];
        for r in areas {
            for y in r.y..r.y + r.h {
                for x in r.x..r.x + r.w {
                    if x != 12 && y != 5 {
                        src[(x, y)] = Rgba([30, 40, 50, 9]);
                    }
                }
            }
        }
        src[(57, 33)][3] = 8;
        assert_eq!(Gaps::default().detect(&src).unwrap(), areas);
        assert!(
            Gaps {
                gap: 6,
                ..Default::default()
            }
            .detect(&src)
            .is_err()
        );
    }
}

#[test]
fn solid_sheet_ignores_compression_noise_and_does_not_change_source_background() {
    use pico::{edit::Rect, slices::Gaps};
    let src = RgbaImage::from_fn(190, 127, |x, y| {
        if (20..170).contains(&x) && ((10..51).contains(&y) || (80..118).contains(&y)) {
            Rgba([15, 27, 34, 255])
        } else {
            Rgba([251 + ((x + y) % 5) as u8, 252, 255, 255])
        }
    });
    assert!(Gaps::default().detect(&src).is_err());
    let areas = Gaps {
        solid: true,
        ..Default::default()
    }
    .detect(&src)
    .unwrap();
    assert_eq!(
        areas,
        [
            Rect {
                x: 20,
                y: 10,
                w: 150,
                h: 41
            },
            Rect {
                x: 20,
                y: 80,
                w: 150,
                h: 38
            }
        ]
    );
    let noisy = RgbaImage::from_fn(2048, 4, |x, _| {
        Rgba([0, 0, 0, if x % 5 == 0 { 255 } else { 0 }])
    });
    assert!(
        Gaps::default()
            .detect(&noisy)
            .unwrap_err()
            .to_string()
            .contains("400")
    );
}

#[test]
fn grid_skips_margin_and_gutters_safely() {
    use pico::edit::Rect;
    let plan = Slices {
        cols: 3,
        rows: 2,
        gap: 2,
        margin: 5,
        ..Default::default()
    };
    let v = plan.tiles((45, 37)).unwrap();
    assert_eq!(
        v[0],
        Rect {
            x: 5,
            y: 5,
            w: 10,
            h: 12
        }
    );
    assert_eq!(
        v[5],
        Rect {
            x: 29,
            y: 19,
            w: 11,
            h: 13
        }
    );
    for (gap, margin) in [(u32::MAX, 0), (0, u32::MAX), (18, 4), (2, 17)] {
        let invalid = Slices {
            gap,
            margin,
            ..plan.clone()
        };
        assert!(invalid.tiles((45, 37)).is_err());
    }
}

#[test]
fn stopped_folder_exports_leave_only_completed_files() {
    let dir = tempfile::tempdir().unwrap();
    let src = RgbaImage::from_pixel(60, 60, Rgba([40, 80, 70, 220]));
    let plan = Slices {
        skipped: [1, 3].into(),
        ..Default::default()
    };
    // A cancellation received while the first PNG was being encoded.
    let mut checks = 0;
    assert!(
        plan.save_with_progress(&src, dir.path(), "a.png", |i| {
            assert_eq!(i, 0);
            checks += 1;
            checks == 1
        })
        .is_err()
    );
    assert_eq!(checks, 2);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    let (out, count) = plan
        .save_with_progress(&src, dir.path(), "a.png", |i| i < 2)
        .unwrap();
    assert_eq!(count, 2);
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 2);
    assert!(out.join("001.png").is_file());
    assert!(out.join("003.png").is_file());
    let other = plan.save(&src, dir.path(), "a.png").unwrap();
    assert_ne!(other.0, out);
    assert_eq!(other.1, 7);
}

#[test]
fn last_second_strip_cancel_preserves_previous_destination() {
    use pico::animation::{Animation, Format};
    let dir = tempfile::tempdir().unwrap();
    let src = RgbaImage::from_fn(48, 24, |x, y| Rgba([x as u8, y as u8, 0, 255]));
    let plan = Slices {
        rows: 1,
        cols: 2,
        ..Default::default()
    };
    let strip = plan
        .strip(
            src.dimensions(),
            Animation {
                format: Format::Apng,
                ..Default::default()
            },
            false,
        )
        .unwrap();
    let out = dir.path().join("dots.apng");
    std::fs::write(&out, b"previous").unwrap();
    let mut seen = 0;
    assert!(
        strip
            .save(&src, None, &out, true, |i| {
                seen = i;
                i != 2
            })
            .is_err()
    );
    assert_eq!(seen, 2);
    assert_eq!(std::fs::read(&out).unwrap(), b"previous");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}
