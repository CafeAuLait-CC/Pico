use image::{Rgba, RgbaImage};
use pico::mask::{self, Match, Ramp, Scope};

fn sheet(w: u32, h: u32, noise: bool) -> RgbaImage {
    let ramp = Ramp([
        [220, 224, 252],
        [49, 142, 164],
        [205, 177, 141],
        [136, 60, 130],
    ]);
    RgbaImage::from_fn(w, h, |x, y| {
        let [r, g, b] = ramp.color(x as f32 / (w - 1) as f32, y as f32 / (h - 1) as f32);
        let v = if noise {
            ((x * 37 + y * 19) % 5) as u8
        } else {
            2
        };
        Rgba([r + v - 2, g + v - 2, b + v - 2, 255])
    })
}
#[test]
fn ramp_uses_local_color_and_retains_islands_and_edge_subjects() {
    let mut img = sheet(320, 200, true);
    let hole = img[(161, 100)];
    for y in 70..200 {
        for x in 110..210 {
            img[(x, y)] = Rgba([254, 215, 18, 255]);
        }
    }
    img[(161, 100)] = hole;
    let key = mask::background(&img).unwrap();
    assert!(key.ramp.is_some(), "{key:?}");
    assert_eq!(key.scope, Scope::Border);
    let mask = key.mask(&img);
    for (x, y, a) in mask.enumerate_pixels() {
        let background = !(110..210).contains(&x) || y < 70;
        assert_eq!(a[0], if background { 255 } else { 0 }, "{x} {y}");
    }
    let mut all = key;
    all.scope = Scope::All;
    assert_eq!(all.mask(&img)[(161, 100)][0], 255);
    let mut changed = key;
    changed.target = Some([120, 23, 90]);
    let placed = changed.apply(&img, false);
    assert_eq!(placed[(0, 0)].0, [120, 23, 90, 255]);
    assert_eq!(placed[(319, 199)].0, [120, 23, 90, 255]);
    assert_eq!(placed[(161, 100)], hole);
}

#[test]
fn smooth_backing_alone_is_not_a_subject_and_stripes_are_not_a_ramp() {
    for (w, h) in [(25, 125), (300, 30), (200, 201)] {
        assert!(mask::background(&sheet(w, h, false)).is_err());
        assert!(mask::background(&sheet(w, h, true)).is_err());
    }
    let stripes = RgbaImage::from_fn(160, 160, |x, y| {
        if (x / 10 + y / 10) % 2 == 0 {
            Rgba([250, 255, 218, 255])
        } else {
            Rgba([22, 85, 110, 255])
        }
    });
    assert!(mask::background(&stripes).is_err());
}

#[test]
fn local_gradient_tolerance_and_transition_share_the_cached_selection() {
    let mut sheet = sheet(140, 120, false);
    sheet[(50, 60)] = Rgba([239, 235, 89, 255]);
    let mut key = mask::background(&sheet).unwrap();
    let ramp = key.ramp.unwrap();
    key.mode = Match::Sample([0; 3], 0);
    key.scope = Scope::All;
    sheet[(15, 15)][0] += 12;
    sheet[(16, 15)] = Rgba([0, 0, 0, 255]);
    let original = std::sync::Arc::new(sheet);
    let mut cache = Default::default();
    for (fit, falloff) in [(Some(ramp), 0), (Some(ramp), 20), (None, 20)] {
        key.ramp = fit;
        key.falloff = falloff;
        let result = key
            .preview(&original, &Default::default(), true, &mut cache)
            .unwrap();
        assert_eq!(result, key.apply(&original, true));
        if fit.is_some() {
            assert_eq!(result[(16, 15)][0], 0);
            if falloff > 0 {
                assert!((1..255).contains(&result[(15, 15)][0]));
            } else {
                assert_eq!(result[(15, 15)][0], 0);
            }
        } else {
            assert_eq!(result[(16, 15)][0], 255);
        }
    }
}

#[test]
fn cached_distance_follows_source_and_samples_through_threshold_extremes() {
    use pico::mask::{Key, Pin};
    let mut cache = Default::default();
    for (w, h, offset) in [(107, 93, 0), (107, 93, 27), (93, 107, 5), (4, 23, 10)] {
        let img = std::sync::Arc::new(RgbaImage::from_fn(w, h, |x, y| {
            Rgba([
                (x * 17 + y * 41 + offset) as u8,
                (x * y + offset) as u8,
                (x + y * 17) as u8,
                (x * 7 + y) as u8,
            ])
        }));
        let mut key = Key::default();
        for (point, scope) in [
            ((2, 4), Scope::All),
            ((3, 7), Scope::Border),
            ((1, 5), Scope::Point(1, 5)),
            ((1, 5), Scope::All),
        ] {
            let [r, g, b, _] = img[point].0;
            key.scope = scope;
            key.extra[1] = Some(Pin {
                color: [b, g, r],
                point: (1, 7),
            });
            for (tol, falloff) in [
                (1, 0),
                (0, 0),
                (0, 10),
                (5, 17),
                (160, 95),
                (160, 100),
                (255, 0),
                (255, 255),
                (19, 0),
            ] {
                key.mode = Match::Sample([r, g, b], tol);
                key.falloff = falloff;
                let got = key
                    .preview(&img, &Default::default(), true, &mut cache)
                    .unwrap();
                assert!(
                    got == key.apply(&img, true),
                    "{w}x{h} {offset} {tol} {falloff}"
                );
            }
        }
    }
}

#[test]
fn gradient_fill_limits_to_visible_bounds_and_preserves_alpha() {
    use pico::{frame::Gradient, mask::Key};
    let mut input = RgbaImage::from_pixel(40, 20, Rgba([255, 255, 255, 0]));
    for x in 12..=18 {
        input[(x, 8)] = Rgba([255, 255, 255, 120]);
    }
    input[(3, 4)] = Rgba([3, 41, 54, 200]);
    let g = Gradient {
        angle: 0,
        start: [200, 40, 0],
        end: [0, 10, 252],
        ..Default::default()
    };
    let mut key = Key {
        gradient: Some(g),
        ..Default::default()
    };
    let result = key.apply(&input, false);
    assert_eq!(result[(12, 8)].0, [200, 40, 0, 120]);
    assert_eq!(result[(15, 8)].0, [100, 25, 126, 120]);
    assert_eq!(result[(18, 8)].0, [0, 10, 252, 120]);
    assert_eq!(result[(3, 4)], input[(3, 4)]);
    assert_eq!(result[(0, 0)][3], 0);
    key.gradient = Some(Gradient { radial: true, ..g });
    let result = key.apply(&input, false);
    assert_eq!(result[(12, 8)].0, [0, 10, 252, 120]);
    assert_eq!(result[(15, 8)].0, [200, 40, 0, 120]);
    let one = RgbaImage::from_pixel(1, 1, Rgba([255; 4]));
    assert_eq!(key.apply(&one, false)[(0, 0)].0, [200, 40, 0, 255]);
    // White matching includes hidden RGB. Use a dark surrounding matte
    // here to exercise the falloff across an actual mask boundary.
    for pixel in input.pixels_mut() {
        if pixel[3] == 0 {
            *pixel = Rgba([0; 4]);
        }
    }
    key.feather = 1.5;
    let soft = key.apply(&input, false);
    assert!(soft[(15, 8)][1] > 40 && soft[(15, 8)][1] < 255);
    assert_eq!(soft[(15, 8)][3], 120);
    key.target = None;
    let no_fill = Key {
        gradient: None,
        ..key
    };
    assert_eq!(key.apply(&input, false), no_fill.apply(&input, false));
    assert_eq!(key.apply(&input, true), no_fill.apply(&input, true));
}
