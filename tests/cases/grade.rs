use image::{Rgba, RgbaImage};
use pico::grade::{Grade, Profile};

fn ramp() -> RgbaImage {
    RgbaImage::from_fn(256, 1, |x, _| Rgba([x as u8, x as u8, x as u8, 255]))
}
fn warm() -> Profile {
    Profile::measure(&RgbaImage::from_fn(256, 1, |x, _| {
        Rgba([x as u8, (x * 3 / 4) as u8, (x / 2) as u8, 255])
    }))
    .unwrap()
}

#[test]
fn tint_preserves_lightness_and_anchors() {
    let src = ramp();
    let g = Grade {
        reference: warm(),
        color: 100,
        light: 0,
    };
    let out = g.apply(&src).unwrap();
    for x in 0..256 {
        let [r, g, b, a] = out[(x, 0)].0.map(i32::from);
        assert_eq!(a, 255);
        assert!((54 * r + 183 * g + 19 * b - 256 * x as i32).abs() <= 128);
        if x == 0 || x == 255 {
            assert_eq!(src[(x, 0)], out[(x, 0)]);
        } else {
            assert!(r >= g && g >= b);
        }
    }
    assert!(out[(127, 0)][0] > 145);
}

#[test]
fn high_contrast_reference_never_reverses_gradients() {
    let src = ramp();
    for cut in [0, 4, 26, 127, 245, 256] {
        let sample = RgbaImage::from_fn(256, 1, |x, _| {
            let c = if x < cut { 0 } else { 255 };
            Rgba([c, c, c, 255])
        });
        let out = Grade {
            reference: Profile::measure(&sample).unwrap(),
            light: 100,
            color: 0,
        }
        .apply(&src)
        .unwrap();
        assert_eq!(out[(0, 0)], src[(0, 0)]);
        assert_eq!(out[(255, 0)], src[(255, 0)]);
        let mut prev = 0;
        for p in out.pixels() {
            let [r, g, b, _] = p.0;
            assert!(r >= prev && r - prev <= 3 && r == g && g == b);
            prev = r;
        }
        assert_ne!(out, src);
    }
}

#[test]
fn alpha_weights_match_and_hidden_colors_survive() {
    let mut src = RgbaImage::from_pixel(400, 1, Rgba([47, 192, 241, 0]));
    assert!(Profile::measure(&src).is_err());
    src[(1, 0)] = Rgba([255, 0, 0, 16]);
    src[(2, 0)] = Rgba([0, 0, 255, 240]);
    let mut equiv = RgbaImage::from_pixel(16, 1, Rgba([0, 0, 255, 255]));
    equiv[(0, 0)] = Rgba([255, 0, 0, 255]);
    let p = Profile::measure(&src).unwrap();
    assert_eq!(p, Profile::measure(&equiv).unwrap());
    assert_eq!(Grade::new(p).apply(&src).unwrap(), src);
    let out = Grade::new(warm()).apply(&src).unwrap();
    assert_eq!(out[(0, 0)], src[(0, 0)]);
    assert!(src.pixels().zip(out.pixels()).all(|(s, t)| s[3] == t[3]));
}
#[test]
fn malformed_profiles_are_rejected_without_panicking() {
    let mut value = serde_json::to_value(Grade::new(warm())).unwrap();
    value["reference"]["light"] = serde_json::json!([255, 42, 42, 42, 42, 42, 0]);
    let bad: Grade = serde_json::from_value(value).unwrap();
    assert!(!bad.valid());
    assert!(bad.apply(&ramp()).is_err());
}

#[test]
fn saved_recipe_adapts_to_each_source() {
    use pico::{
        batch::{Adjustment, Recipe},
        edit::Edit,
        files::Source,
    };
    let g = Grade::new(warm());
    let op = Adjustment::capture(&Edit::Grade(g), (256, 1)).unwrap();
    let recipe = Recipe {
        steps: vec![op],
        ..Default::default()
    };
    let bytes = recipe.encode().unwrap();
    let saved = Recipe::decode(&bytes).unwrap();
    for img in [
        ramp(),
        RgbaImage::from_pixel(9, 4, Rgba([60, 120, 220, 192])),
    ] {
        let want = g.apply(&img).unwrap();
        let source = Source {
            pixels: img.into(),
            svg: None,
        };
        let out = saved.steps[0].apply(&source).unwrap();
        assert_eq!(*out.pixels, want);
        assert_ne!(out.pixels, source.pixels);
    }
}

#[test]
fn animation_freezes_exposure_for_every_frame_including_empty() {
    use pico::{batch::Adjustment, edit::Edit, frames::Effect};
    let g = Grade::new(warm());
    let op = Adjustment::capture(&Edit::Grade(g), (256, 1)).unwrap();
    let empty = RgbaImage::new(256, 1);
    assert!(Effect::at_frame(op.clone(), &empty).is_err());
    let src = ramp();
    let e = Effect::at_frame(op, &src).unwrap();
    let first = e.apply(&src).unwrap();
    let second = e
        .apply(&RgbaImage::from_pixel(256, 1, src[(100, 0)]))
        .unwrap();
    assert_eq!(first[(100, 0)], second[(100, 0)]);
    assert_eq!(e.apply(&empty).unwrap(), empty);
}
