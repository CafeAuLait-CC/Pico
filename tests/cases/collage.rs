use image::{Rgba, RgbaImage};
use pico::{
    collage::{Collage, Layout},
    document::Document,
};

#[test]
fn lays_out_strips_and_grid_with_integer_margins() {
    let opts = Collage {
        gap: 4,
        margin: true,
        columns: 2,
        edge: Some(100),
        ..Default::default()
    };
    let dims = [(200, 100), (150, 300), (10, 10)];
    let sheet = opts.arrange(&dims).unwrap();
    assert_eq!(sheet.size, (108, 366));
    assert_eq!(sheet.tiles[1].dest.y, 58);
    let h = Collage {
        layout: Layout::Horizontal,
        ..opts
    }
    .arrange(&dims)
    .unwrap();
    assert_eq!(h.size, (366, 108));
    assert_eq!(h.tiles[2].dest.x, 262);
    let grid = Collage {
        layout: Layout::Grid,
        ..opts
    }
    .arrange(&dims)
    .unwrap();
    assert_eq!(grid.size, (212, 212));
    assert_eq!(grid.tiles[0].dest.y, 29);
    assert_eq!(grid.tiles[1].dest.x, 133);
    assert!(grid.tiles[1].crop.is_none());
}
#[test]
fn svg_raster_center_crop_alpha_and_cancel() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = [tmp.path().join("one.svg"), tmp.path().join("two.png")];
    std::fs::write(&paths[0],r#"<svg width="4" height="2" xmlns="http://www.w3.org/2000/svg"><rect x="1" width="2" height="2" fill="red"/></svg>"#).unwrap();
    RgbaImage::from_pixel(4, 4, Rgba([0, 0, 255, 128]))
        .save(&paths[1])
        .unwrap();
    let opts = Collage {
        layout: Layout::Grid,
        edge: Some(4),
        columns: 2,
        gap: 1,
        margin: true,
        fill: true,
        background: None,
        ..Default::default()
    };
    let sheet = opts.arrange(&[(4, 2), (4, 4)]).unwrap();
    assert!(sheet.render(&paths, |i| i == 0).is_err());
    let src = sheet.render(&paths, |_| true).unwrap();
    assert_eq!(src.pixels.dimensions(), (11, 6));
    assert_eq!(src.pixels[(1, 1)], Rgba([255, 0, 0, 255]));
    assert_eq!(src.pixels[(5, 3)], Rgba([0; 4]));
    assert_eq!(src.pixels[(6, 3)], Rgba([0, 0, 255, 128]));
    let mut doc = Document::generated("拼图".into(), src);
    assert!(doc.modified());
    doc.saved();
    assert!(!doc.modified());
    RgbaImage::new(3, 4).save(&paths[1]).unwrap();
    assert!(sheet.render(&paths, |_| true).is_err());
}
#[test]
fn oversized_layouts_fail_before_decoding() {
    let opts = Collage::default();
    for dims in [
        vec![],
        vec![(1, 2); 129],
        vec![(200, 30000); 2],
        vec![(32768, 1), (1, 32768)],
        vec![(0, 10)],
    ] {
        assert!(opts.arrange(&dims).is_err())
    }
}

#[test]
fn captions_follow_grid_cells_without_occluding_or_leaking_paths() {
    use pico::collage::Legend;
    let dir = tempfile::tempdir().unwrap();
    let paths = [
        "样张-1.png",
        "校对&<图>.png",
        "review photo 020 - abcdefghijklmnopqrstuvwxyz - 42.png",
    ]
    .map(|s| dir.path().join(s));
    let image = RgbaImage::from_pixel(64, 32, Rgba([190, 12, 12, 255]));
    for p in &paths {
        image.save(p).unwrap()
    }
    let grid = Collage {
        layout: Layout::Grid,
        legend: Legend::Both,
        edge: Some(192),
        columns: 2,
        gap: 5,
        margin: true,
        background: Some([0; 3]),
        ..Default::default()
    };
    let dims = [(64, 32); 3];
    let sheet = grid.arrange(&dims).unwrap();
    assert_eq!(sheet.size, (399, 447));
    let strip = sheet.tiles[0].strip.unwrap();
    assert_eq!(strip.text(&paths[0], 0, 3), "01   样张-1");
    let cut = strip.text(&paths[2], 2, 3);
    assert!(
        cut.starts_with("03   review") && cut.contains('…') && cut.ends_with("42"),
        "{cut}"
    );
    let src = sheet.render(&paths, |_| true).unwrap();
    for tile in &sheet.tiles {
        let s = tile.strip.unwrap();
        assert!(s.area.y >= tile.dest.y + tile.dest.h);
        let patch =
            image::imageops::crop_imm(src.pixels.as_ref(), s.area.x, s.area.y, s.area.w, s.area.h)
                .to_image();
        assert!(patch.pixels().any(|p| p[0] > 190));
        assert!((0..s.area.h).all(|y| patch[(0, y)][0] == 0 && patch[(s.area.w - 1, y)][0] == 0));
    }
    let opts = Collage {
        edge: Some(48),
        ..grid
    };
    assert!(opts.arrange(&dims).is_err());
    let strip = Collage {
        layout: Layout::Horizontal,
        ..opts
    }
    .arrange(&dims)
    .unwrap();
    assert!(strip.tiles.iter().all(|t| t.strip.is_none()));
}

#[test]
fn rows_align_outer_edges_and_keep_order_without_clipping() {
    use pico::collage::Legend;
    let items = [
        (345, 201),
        (75, 180),
        (101, 301),
        (400, 157),
        (143, 290),
        (170, 140),
        (144, 90),
    ];
    for width in [877, 1080, 1207] {
        for columns in 1..=5 {
            for gap in [0, 1, 7, 16] {
                for legend in [Legend::Off, Legend::Both] {
                    let design = Collage {
                        layout: Layout::Justified,
                        edge: Some(width),
                        gap,
                        columns,
                        margin: true,
                        legend,
                        fill: true,
                        ..Default::default()
                    };
                    let sheet = design.arrange(&items).unwrap();
                    assert_eq!(sheet.size.0, width);
                    let mut x = gap;
                    let mut y = gap;
                    let mut height = 0;
                    let mut extra = 0;
                    for (t, &(w, h)) in sheet.tiles.iter().zip(&items) {
                        assert_eq!(t.input, (w, h));
                        assert!(t.crop.is_none());
                        let d = t.dest;
                        if x == width {
                            x = gap;
                            y += gap + height + extra;
                        }
                        if x == gap {
                            height = d.h
                        }
                        assert_eq!((d.x, d.y, d.h), (x, y, height));
                        assert!((d.w * h).abs_diff(d.h * w) <= w.div_ceil(2) + h);
                        assert_eq!(t.strip.is_some(), legend != Legend::Off);
                        if let Some(strip) = t.strip {
                            extra = strip.area.h;
                            assert_eq!(
                                (strip.area.x, strip.area.y, strip.area.w),
                                (x, y + height, d.w)
                            );
                        }
                        x += d.w + gap;
                    }
                    assert_eq!((x, y + height + extra + gap), sheet.size);
                }
            }
        }
    }
}

#[test]
fn tile_rounding_multiplies_opacity_and_respects_caption_and_background() {
    use pico::collage::Legend;
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("tile.png");
    RgbaImage::from_pixel(113, 130, Rgba([200, 60, 50, 128]))
        .save(&path)
        .unwrap();
    let paths = [path];
    let opts = Collage {
        layout: Layout::Grid,
        legend: Legend::Number,
        columns: 1,
        fill: true,
        rounding: 50,
        background: None,
        edge: Some(100),
        ..Default::default()
    };
    let render = |opts: Collage| {
        let sheet = opts.arrange(&[(113, 130)]).unwrap();
        sheet.render(&paths, |_| true).unwrap().pixels
    };
    let clear = render(opts);
    assert_eq!(clear.dimensions(), (100, 120));
    for pt in [(0, 0), (99, 99), (0, 99), (99, 0)] {
        assert_eq!(clear[pt].0, [0; 4]);
    }
    assert_eq!(clear[(49, 49)].0, [200, 60, 50, 128]);
    let edge = (0..100)
        .flat_map(|x| (0..100).map(move |y| (x, y)))
        .find(|&p| (1..128).contains(&clear[p][3]))
        .unwrap();
    let solid = render(Collage {
        background: Some([4, 5, 6]),
        ..opts
    });
    assert_eq!(solid[(0, 0)].0, [4, 5, 6, 255]);
    assert_eq!(solid[(50, 50)].0, [102, 33, 28, 255]);
    let weight = u32::from(clear[edge][3]);
    assert_eq!(
        solid[edge][0],
        ((200 * weight + 4 * (255 - weight) + 127) / 255) as u8
    );
    let plain = render(Collage {
        rounding: 0,
        ..opts
    });
    assert_eq!(plain[(0, 0)].0, [200, 60, 50, 128]);
    assert_eq!(&plain.as_raw()[40000..], &clear.as_raw()[40000..]);
    assert!(clear.as_raw()[40000..].iter().any(|&v| v > 0));
    assert!(
        Collage {
            rounding: 51,
            ..opts
        }
        .arrange(&[(113, 130)])
        .is_err()
    );
}
