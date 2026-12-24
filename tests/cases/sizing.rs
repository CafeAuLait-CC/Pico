use image::{Rgba, RgbaImage};
use pico::{
    edit::Edit,
    files::decode,
    sizing::{Mode, Sizing},
};
fn ribbon() -> RgbaImage {
    RgbaImage::from_fn(8, 4, |x, y| Rgba([x as u8, y as u8, 17, 255]))
}
#[test]
fn cover_and_contain_move_in_opposite_directions() {
    let src = ribbon();
    for p in [0, 50, 100] {
        let mut cfg = Sizing {
            mode: Mode::Cover,
            position: p,
            ..Sizing::new((4, 4))
        };
        assert_eq!(cfg.travel((8, 4)), Some((true, -4.)));
        let result = cfg.render(&src, None).unwrap();
        assert_eq!(result[(0, 0)][0], p / 25);
        cfg.mode = Mode::Contain;
        cfg.size = (8, 8);
        assert_eq!(cfg.travel((8, 4)), Some((false, 4.)));
        let out = cfg.render(&src, None).unwrap();
        for y in 0..8 {
            if (p / 25..p / 25 + 4).contains(&y) {
                assert_eq!(out[(5, y as u32)], src[(5, (y - p / 25) as u32)]);
            } else {
                assert_eq!(out[(5, y as u32)].0, [0; 4]);
            }
        }
    }
}
#[test]
fn circle_has_symmetric_edges_and_preserves_interior_transparency() {
    let src = RgbaImage::from_pixel(40, 40, Rgba([55, 20, 99, 115]));
    for side in [4, 37, 66] {
        let cfg = Sizing {
            mode: Mode::Cover,
            circle: true,
            ..Sizing::new((side, side))
        };
        let out = cfg.render(&src, None).unwrap();
        assert_eq!(out[(side / 2, side / 2)], src[(1, 1)]);
        assert!(out.pixels().any(|p| (1..115).contains(&p[3])));
        for (x, y, p) in out.enumerate_pixels() {
            assert_eq!(*p, out[(side - 1 - y, x)]);
            if p[3] == 0 {
                assert_eq!(p.0, [0; 4]);
            }
        }
    }
}
#[test]
fn vector_crop_is_rendered_directly_from_paths() {
    let svg=br#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="4"><path fill="red" d="M4.5 1H5V3H4.5Z"/></svg>"#;
    let src = decode(svg.to_vec(), true).unwrap();
    let cfg = Sizing {
        mode: Mode::Cover,
        position: 100,
        ..Sizing::new((80, 80))
    };
    let out = src.edited(Edit::Fit(cfg)).unwrap();
    assert_eq!(out.pixels[(13, 40)].0, [255, 0, 0, 255]);
    assert_eq!(out.pixels[(8, 40)][3], 0);
    assert_eq!(out.pixels[(20, 40)][3], 0);
    assert!(out.svg.is_none());
    assert!(
        src.edited(Edit::Resize((16, 8), false))
            .unwrap()
            .svg
            .is_some()
    );
}
#[test]
fn reject_oversize_and_impossible_masks() {
    let src = ribbon();
    for size in [(0, 0), (10000, 10000), (32769, 1), (9999, 13)] {
        let cfg = Sizing {
            mode: Mode::Cover,
            circle: size == (9999, 13),
            ..Sizing::new(size)
        };
        assert!(cfg.render(&src, None).is_err());
    }
}

#[test]
fn mirror_handles_repeated_edges_and_one_pixel_wide_layers() {
    use pico::sizing::Padding;
    let cfg = Sizing {
        mode: Mode::Contain,
        padding: Padding::Mirror,
        position: 0,
        ..Sizing::new((8, 19))
    };
    let src = ribbon();
    let out = cfg.render(&src, None).unwrap();
    for (y, source) in [0, 1, 2, 3, 3, 2, 1, 0, 0, 1, 2, 3, 3, 2, 1, 0, 0, 1, 2]
        .into_iter()
        .enumerate()
    {
        assert_eq!(out[(2, y as u32)], src[(2, source)]);
    }
    let strip = RgbaImage::from_pixel(1, 19, Rgba([40, 70, 100, 32]));
    assert!(
        cfg.render(&strip, None)
            .unwrap()
            .pixels()
            .all(|p| *p == strip[(0, 0)])
    );
}

#[test]
fn blur_keeps_alpha_and_detail_on_the_photo_and_only_darkens_margins() {
    use pico::sizing::Padding;
    let cfg = Sizing {
        mode: Mode::Contain,
        padding: Padding::Blur {
            amount: 50,
            shade: 100,
        },
        position: 100,
        ..Sizing::new((8, 7))
    };
    let mut src = ribbon();
    src[(2, 1)] = Rgba([0, 72, 180, 110]);
    let out = cfg.render(&src, None).unwrap();
    for (x, y, p) in src.enumerate_pixels() {
        assert_eq!(*p, out[(x, y + 3)])
    }
    let bright = Sizing {
        padding: Padding::Blur {
            amount: 50,
            shade: 0,
        },
        ..cfg
    }
    .render(&src, None)
    .unwrap();
    for y in 0..3 {
        for x in 0..8 {
            assert_eq!(out[(x, y)].0, [0, 0, 0, bright[(x, y)][3]]);
        }
    }
    assert!(out.pixels().take(24).any(|p| p[3] < 255));
}

#[test]
fn solid_padding_preserves_svg_and_old_recipes_default_to_transparency() {
    use pico::{batch::Recipe, sizing::Padding};
    let src=decode(br#"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="24"><rect width="32" height="24" fill="red"/></svg>"#.to_vec(),true).unwrap();
    let mut cfg = Sizing {
        mode: Mode::Contain,
        ..Sizing::new((48, 48))
    };
    let mut recipe = Recipe::default();
    recipe.plan.fit = Some(cfg);
    let old = recipe.encode().unwrap();
    assert!(!String::from_utf8_lossy(&old).contains("padding"));
    assert_eq!(
        Recipe::decode(&old).unwrap().plan.fit.unwrap().padding,
        Padding::Clear
    );
    for pad in [
        Padding::White,
        Padding::Black,
        Padding::SOFT,
        Padding::Mirror,
    ] {
        cfg.padding = pad;
        recipe.plan.fit = Some(cfg);
        let loaded = Recipe::decode(&recipe.encode().unwrap()).unwrap();
        assert_eq!(loaded.plan.fit, Some(cfg));
        let out = loaded.plan.process_source(src.clone(), &[], None).unwrap();
        assert_eq!(out.svg.is_some(), !pad.raster());
        assert_eq!(*out.pixels, *src.edited(Edit::Fit(cfg)).unwrap().pixels);
        assert_eq!(out.pixels[(3, 16)].0, [255, 0, 0, 255]);
        if let Some(c) = pad.solid() {
            assert_eq!(&out.pixels[(1, 1)].0[..3], &c);
            assert_eq!(out.pixels[(40, 16)][3], 255);
        }
    }
    cfg.padding = Padding::Blur {
        amount: 0,
        shade: 20,
    };
    recipe.plan.fit = Some(cfg);
    assert!(recipe.encode().is_err());
}
