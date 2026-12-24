use image::{Rgba, RgbaImage};
use pico::tone::{Histogram, Tone};

#[test]
fn auto_levels_ignores_transparency_and_outliers() {
    let src = RgbaImage::from_fn(1024, 1, |x, _| match x {
        0 => Rgba([0, 0, 0, 255]),
        1..=300 => Rgba([255, 255, 255, 0]),
        301..=510 => Rgba([60, 60, 60, 255]),
        _ => Rgba([203, 203, 203, 220]),
    });
    let hist = Histogram::measure(&src);
    assert_eq!(hist.levels(), Some((60, 203)));
    let out = Tone {
        levels: hist.levels(),
        ..Default::default()
    }
    .apply(&src);
    assert_eq!(out[(380, 0)].0, [0, 0, 0, 255]);
    assert_eq!(out[(900, 0)].0, [255, 255, 255, 220]);
    assert_eq!(Histogram::measure(&out).levels(), None);
    assert_eq!(Histogram::measure(&RgbaImage::new(1, 1)).levels(), None);
}
#[test]
fn color_controls_and_endpoints() {
    let src = RgbaImage::from_raw(
        4,
        1,
        vec![
            255, 0, 0, 128, 182, 182, 182, 220, 0, 0, 0, 255, 255, 255, 255, 255,
        ],
    )
    .unwrap();
    assert_eq!(Tone::default().apply(&src), src);
    let rgb = Tone {
        hue: 120,
        ..Default::default()
    }
    .apply(&src);
    assert_eq!(rgb[(0, 0)].0, [0, 255, 0, 128]);
    assert_eq!(rgb[(1, 0)], src[(1, 0)]);
    let gray = Tone {
        mono: true,
        tint: 50,
        ..Default::default()
    }
    .apply(&src);
    assert!(gray.pixels().all(|p| p[0] == p[1] && p[1] == p[2]));
    let d = Tone {
        shadows: 45,
        ..Default::default()
    }
    .apply(&src);
    assert_ne!(d[(2, 0)], src[(2, 0)]);
    assert_eq!(d[(3, 0)], src[(3, 0)]);
    let d = Tone {
        highlights: -45,
        ..Default::default()
    }
    .apply(&src);
    assert_eq!(d[(2, 0)], src[(2, 0)]);
    assert_ne!(d[(3, 0)], src[(3, 0)]);
}

#[test]
fn gray_sample_calibrates_without_clipping_black_or_white() {
    use pico::tone::neutral_at;
    let cast = Rgba([210, 175, 143, 255]);
    let mut src = RgbaImage::from_pixel(7, 7, cast);
    src[(0, 0)] = Rgba([0, 0, 0, 199]);
    src[(1, 0)] = Rgba([255; 4]);
    src[(3, 2)] = Rgba([220, 185, 153, 0]);
    src[(3, 4)] = Rgba([110, 40, 3, 255]);
    src[(1, 1)] = Rgba([206, 171, 139, 255]);
    assert_eq!(neutral_at(&src, (3, 3)), Some([210, 175, 143]));
    for at in [(0, 0), (1, 0), (3, 2), (3, 4), (7, 7)] {
        assert!(neutral_at(&src, at).is_none());
    }
    let out = Tone {
        balance: neutral_at(&src, (3, 3)),
        ..Default::default()
    }
    .apply(&src);
    let [r, g, b, a] = out[(3, 3)].0;
    assert_eq!([r, r, r, 255], [r, g, b, a]);
    assert!((175..=185).contains(&r));
    assert_eq!(out[(0, 0)], src[(0, 0)]);
    assert_eq!(out[(1, 0)], src[(1, 0)]);
}

#[test]
fn auto_balance_ignores_speculars_dark_or_saturated_objects() {
    use pico::tone::estimate_neutral;
    let src = RgbaImage::from_fn(100, 100, |x, _| match x {
        0..=20 => Rgba([255, 247, 248, 255]),
        21..=35 => Rgba([245, 233, 245, 0]),
        36..=50 => Rgba([227, 205, 186, 100]),
        51..=80 => Rgba([10, 12, 11, 255]),
        81..=90 => Rgba([239, 76, 60, 255]),
        _ => Rgba([139, 144, 131, 255]),
    });
    assert_eq!(estimate_neutral(&src), Some([227, 205, 186]));
    let mut red = RgbaImage::from_pixel(11, 11, Rgba([217, 12, 35, 255]));
    red[(3, 3)] = Rgba([210, 211, 220, 255]);
    assert_eq!(estimate_neutral(&red), None);
    assert_eq!(estimate_neutral(&RgbaImage::new(2, 2)), None);
}
#[test]
fn one_stop_doubles_linear_light_preserves_alpha() {
    let src = RgbaImage::from_pixel(1, 1, Rgba([0, 128, 255, 172]));
    let out = Tone {
        ev: 10,
        ..Default::default()
    }
    .apply(&src);
    assert_eq!(out[(0, 0)].0, [0, 176, 255, 172]);
    let out = Tone {
        ev: -10,
        ..Default::default()
    }
    .apply(&src);
    assert_eq!(out[(0, 0)].0, [0, 92, 188, 172]);
}

#[test]
fn hsl_converts_once_and_preserves_grays_and_alpha() {
    use pico::tone::{Mixer, Shift};
    let mut tone = Tone::default();
    tone.mixer.bands[0].hue = 60;
    tone.mixer.bands[2].saturation = -100;
    tone.mixer.bands[5] = Shift {
        light: 50,
        ..Default::default()
    };
    let colors = [
        [255, 0, 0, 116],
        [255, 255, 0, 255],
        [0, 0, 255, 245],
        [0, 255, 0, 32],
        [130, 130, 130, 255],
        [0, 0, 255, 0],
        [120, 119, 119, 255],
    ];
    let input = RgbaImage::from_fn(colors.len() as u32, 1, |x, _| Rgba(colors[x as usize]));
    let result = tone.apply(&input);
    assert_eq!(result[(0, 0)].0, [255, 255, 0, 116]);
    assert_eq!(result[(1, 0)].0, [128, 128, 128, 255]);
    for k in 0..2 {
        assert!(result[(2, 0)][k].abs_diff(128) <= 1);
    }
    assert_eq!(result[(2, 0)][2], 255);
    assert_eq!(result[(2, 0)][3], 245);
    for x in 3..7 {
        assert_eq!(result[(x, 0)], input[(x, 0)])
    }
    assert_eq!(Mixer::nearest([90, 60, 30]), Some(1));
    assert_eq!(Mixer::nearest([130; 3]), None);
    assert_eq!(Mixer::nearest([255, 0, 4]), Some(0));
}

#[test]
fn mixer_wrap_is_continuous_and_recipes_are_backward_compatible() {
    let mut tone = Tone::default();
    let json = serde_json::to_string(&tone).unwrap();
    assert!(!json.contains("mixer"));
    assert_eq!(serde_json::from_str::<Tone>(&json).unwrap(), tone);
    tone.mixer.bands[0].hue = -45;
    tone.mixer.bands[0].saturation = -50;
    let input = RgbaImage::from_fn(3, 1, |x, _| {
        Rgba([255, x.saturating_sub(1) as u8, u8::from(x == 0), 255])
    });
    let result = tone.apply(&input);
    for k in 0..3 {
        assert!(result[(0, 0)][k].abs_diff(result[(2, 0)][k]) <= 2);
    }
    assert_eq!(
        serde_json::from_slice::<Tone>(&serde_json::to_vec(&tone).unwrap()).unwrap(),
        tone
    );
}

#[test]
fn solo_mix_follows_input_hue_and_desaturates_after_balance() {
    let input = RgbaImage::from_fn(3, 1, |x, _| {
        Rgba([[225, 10, 10, 189], [0, 0, 255, 111], [85, 85, 85, 255]][x as usize])
    });
    let mut tone = Tone {
        warmth: 30,
        ..Default::default()
    };
    tone.mixer.solo = Some(0);
    tone.mixer.bands[0].hue = 60;
    let result = tone.apply(&input);
    let p = result[(0, 0)];
    assert!(p[0] > 200 && p[1] > 200 && p[2] < 20);
    for x in 1..3 {
        let p = result[(x, 0)];
        assert!(p[0] == p[1] && p[1] == p[2]);
        assert_eq!(p[3], input[(x, 0)][3]);
    }
    tone.mixer.solo = None;
    assert!(tone.apply(&input)[(1, 0)][2] > 200);
}

#[test]
fn fixed_points_persist_across_batch_but_auto_measures_each_image() {
    use pico::{batch::Adjustment, edit::Edit, files::Source};
    let pixels = RgbaImage::from_fn(101, 1, |x, _| {
        Rgba([50 + x as u8, 50 + x as u8, 50 + x as u8, 175])
    });
    let src = Source {
        pixels: pixels.into(),
        svg: None,
    };
    let mut tone = Tone {
        levels: Some((25, 225)),
        ..Default::default()
    };
    let run = |t| {
        let op = Adjustment::capture(&Edit::Tone(t), (101, 1)).unwrap();
        let copy: Adjustment = serde_json::from_slice(&serde_json::to_vec(&op).unwrap()).unwrap();
        copy.apply(&src).unwrap().pixels
    };
    let auto = run(tone);
    assert_eq!(auto[(0, 0)].0, [0, 0, 0, 175]);
    assert_eq!(auto[(100, 0)].0, [255, 255, 255, 175]);
    tone.set_points(25, 225);
    let fixed = run(tone);
    assert_eq!(fixed[(0, 0)].0, [32, 32, 32, 175]);
    assert_eq!(fixed[(100, 0)].0, [159, 159, 159, 175]);
    tone.set_points(0, 255);
    assert_eq!(tone, Tone::default());
}

#[test]
fn curves_pass_through_samples_without_overshoot_or_reversal() {
    use pico::tone::{Curve, curve::INPUT};
    assert_eq!(Curve::default().table(), std::array::from_fn(|i| i as u8));
    // Exercise flats, extrema and a large variety of adjacent slope ratios.
    for mut n in 0..6_u32.pow(5) {
        let anchors = std::array::from_fn(|_| {
            let v = [0, 1, 60, 152, 254, 255][(n % 6) as usize];
            n /= 6;
            v
        });
        let table = Curve(anchors).table();
        for (x, y) in INPUT.into_iter().zip(anchors) {
            assert_eq!(table[x as usize], y);
        }
        for (index, pair) in anchors.windows(2).enumerate() {
            let span = &table[INPUT[index] as usize..=INPUT[index + 1] as usize];
            if pair[0] <= pair[1] {
                assert!(span.is_sorted())
            } else {
                assert!(span.iter().rev().is_sorted())
            }
        }
    }
}
#[test]
fn master_then_channel_curves_preserve_alpha_and_compose_with_levels() {
    use pico::tone::{Curve, Curves};
    let ramp = RgbaImage::from_fn(256, 1, |x, _| Rgba([x as u8; 4]));
    let before = Tone {
        levels: Some((12, 241)),
        fixed_levels: true,
        hue: -12,
        gamma: 10,
        ..Default::default()
    };
    let intermediate = before.apply(&ramp);
    let curves = Curves([Curve::LIFT, Curve::CONTRAST, Curve::LINEAR, Curve::SOFT]);
    let after = Tone { curves, ..before }.apply(&ramp);
    let [master, r, _, b] = curves.0.map(Curve::table);
    for i in 0..256 {
        let v = master[intermediate[(i, 0)][0] as usize];
        assert_eq!(after[(i, 0)].0, [r[v as usize], v, b[v as usize], i as u8]);
    }
}
#[test]
fn curves_round_trip_adjustment_and_old_recipes_default_to_linear() {
    use pico::{
        batch::{Adjustment, Recipe},
        edit::Edit,
        tone::Curve,
    };
    let tone = Tone::default();
    let v = serde_json::to_value(tone).unwrap();
    assert!(v.get("curves").is_none());
    let mut t = serde_json::from_value::<Tone>(v).unwrap();
    assert_eq!(t, tone);
    t.curves.0[1] = Curve::LIGHTS;
    let mut cfg = Recipe::default();
    cfg.steps
        .push(Adjustment::capture(&Edit::Tone(t), (111, 79)).unwrap());
    let decoded = Recipe::decode(&cfg.encode().unwrap()).unwrap();
    assert_eq!(decoded.steps[0].edit((1, 1)), Edit::Tone(t));
}
