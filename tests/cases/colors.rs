use image::{Rgba, RgbaImage};
use pico::mask::{Key, Match, Pin, Scope};
#[test]
fn extra_seeds_limit_flood_to_clicked_islands() {
    let src = RgbaImage::from_fn(7, 1, |x, _| {
        Rgba(match x {
            0 | 1 | 4 => [120, 20, 40, 255],
            3 | 6 => [80, 50, 210, 255],
            _ => [1, 1, 1, 255],
        })
    });
    for tol in [0, 10] {
        let mut k = Key {
            mode: Match::Sample([120, 20, 40], tol),
            scope: Scope::Point(0, 0),
            ..Default::default()
        };
        k.extra[0] = Some(Pin {
            point: (3, 0),
            color: [80, 50, 210],
        });
        assert_eq!(k.mask(&src).as_raw(), &[255, 255, 0, 255, 255, 0, 0]);
        k.scope = Scope::All;
        assert_eq!(k.mask(&src).as_raw(), &[255, 255, 0, 255, 255, 0, 255]);
    }
}
#[test]
fn preserving_shading_maps_the_sample_exactly() {
    let src = RgbaImage::from_fn(5, 1, |x, _| {
        let v = (64 * x).min(255) as u8;
        Rgba([v, v, v, 160])
    });
    let k = Key {
        mode: Match::Sample([128; 3], 255),
        target: Some([20, 100, 200]),
        preserve_tones: true,
        ..Default::default()
    };
    let out = k.apply(&src, false);
    assert_eq!(out[(0, 0)].0, [0, 0, 0, 160]);
    assert_eq!(out[(1, 0)].0, [10, 50, 100, 160]);
    assert_eq!(out[(2, 0)].0, [20, 100, 200, 160]);
    assert_eq!(out[(4, 0)].0, [255, 255, 255, 160]);
    let half = Key { amount: 50, ..k }.apply(&src, false);
    assert_eq!(half[(2, 0)].0, [74, 114, 164, 160]);
    let faded = Key {
        amount: 50,
        target: None,
        ..k
    }
    .apply(&src, false);
    assert_eq!(faded[(2, 0)].0, [128, 128, 128, 80]);
}

#[test]
fn soft_matches_preserve_coverage_through_connected_components() {
    let src = RgbaImage::from_fn(7, 1, |x, _| {
        let c = [100, 115, 125, 220, 125, 115, 100][x as usize];
        Rgba([c, c, c, 180])
    });
    let mut k = Key {
        mode: Match::Sample([100; 3], 8),
        scope: Scope::Point(0, 0),
        target: None,
        ..Default::default()
    };
    assert_eq!(k.mask(&src).as_raw(), &[255, 0, 0, 0, 0, 0, 0]);
    k.falloff = 32;
    let m = k.mask(&src);
    assert_eq!(m[(0, 0)][0], 255);
    assert!((1..255).contains(&m[(1, 0)][0]));
    assert!((1..m[(1, 0)][0]).contains(&m[(2, 0)][0]));
    assert_eq!(m.as_raw()[3..], [0, 0, 0, 0]);
    let output = k.apply(&src, false);
    assert_eq!(output[(0, 0)][3], 0);
    assert!((1..180).contains(&output[(1, 0)][3]));
    k.extra[0] = Some(Pin {
        color: [100; 3],
        point: (6, 0),
    });
    let extra = k.mask(&src);
    assert_eq!(extra[(5, 0)], extra[(1, 0)]);
    k.invert = true;
    assert!(
        extra
            .iter()
            .zip(k.mask(&src).iter())
            .all(|(&a, &b)| a == 255 - b)
    );
    k.mode = Match::White(200);
    k.invert = false;
    k.scope = Scope::All;
    assert_eq!(k.mask(&src).as_raw(), &[0, 0, 0, 255, 0, 0, 0]);
}

#[test]
fn palette_picks_are_real_visible_pixels_weighted_by_alpha() {
    use pico::colors::dominant;
    let img = RgbaImage::from_fn(30, 30, |x, y| {
        Rgba(match x {
            0..=13 => [255, 0, 0, 0],
            14..=18 => [0, 0, 255, 240],
            19..=28 => [0, 255, 0, 100],
            _ => [0, 0, y as u8, 255],
        })
    });
    let pins = dominant(&img);
    assert_eq!(pins[0].color, [0, 0, 255]);
    assert_eq!(pins[1].color, [0, 255, 0]);
    assert!(!pins.iter().any(|p| p.color == [255, 0, 0]));
    for pin in pins {
        let p = img[(pin.point.0.into(), pin.point.1.into())];
        assert!(p[3] > 0);
        assert_eq!(p.0[..3], pin.color);
    }
    assert!(dominant(&RgbaImage::new(120, 100)).is_empty());
    let solid = RgbaImage::from_pixel(1440, 1080, Rgba([255; 4]));
    assert_eq!(dominant(&solid).len(), 1);
    assert_eq!(dominant(&solid), dominant(&solid));
}

#[test]
fn pasted_palette_round_trips_alpha_and_stays_bounded() {
    use pico::colors::palette::{append, code, sheet};
    let list = append(
        &[],
        "/* #fff */ #abc { --a: #F576; --b: #35506C; --c: #35506c; --d: #DECAFB00; --e:#abc; }",
    )
    .unwrap();
    assert_eq!(
        list,
        [
            [255, 85, 119, 102],
            [53, 80, 108, 255],
            [222, 202, 251, 0],
            [170, 187, 204, 255]
        ]
    );
    assert_eq!(
        append(
            &[],
            &list
                .iter()
                .copied()
                .map(code)
                .collect::<Vec<_>>()
                .join("\n")
        )
        .unwrap(),
        list
    );
    let svg = sheet(&list).unwrap();
    let img = pico::files::decode(svg, true).unwrap();
    assert_eq!(img.pixels.dimensions(), (1024, 268));
    for (i, v) in list.iter().enumerate() {
        let x = 256 * i as u32;
        let px = img.pixels[(x + 64, 64)].0;
        assert_eq!(px[3], v[3]);
        if v[3] > 0 {
            assert!(px.iter().zip(v.iter()).all(|(&a, &b)| a.abs_diff(b) <= 1));
        }
        assert!((190..245).any(|y| (x + 10..x + 240).any(|u| img.pixels[(u, y)][0] < 90)));
    }
    assert!(sheet(&[]).is_err());
    assert!(append(&list, "#000 #001 #002 #003 #004").is_err());
    for bad in ["#12345", "#1234567", "#123456789", "#abc_name", "错误输入"] {
        assert!(append(&list, bad).is_err())
    }
    assert_eq!(
        append(&[], "abcdef  abcd , 0F0").unwrap()[1],
        [170, 187, 204, 221]
    );
}
