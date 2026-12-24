use image::{GrayImage, Luma, Rgba, RgbaImage};
use pico::{
    mask::{Defocus, Key},
    refine::{Refinement, Seed},
};
use std::sync::Arc;

#[test]
fn blur_does_not_leak_red_foreground_onto_blue_or_shift_coverage() {
    let image = RgbaImage::from_fn(120, 84, |x, y| {
        let a = if y == 0 {
            0
        } else if x < 40 {
            110
        } else {
            255
        };
        if (40..80).contains(&x) {
            Rgba([255, 0, 0, a])
        } else {
            Rgba([0, 80, 255, a])
        }
    });
    let mask = GrayImage::from_fn(120, 84, |x, _| {
        Luma([if (40..80).contains(&x) { 0 } else { 255 }])
    });
    let r = Refinement {
        seed: Seed::Subject(Arc::new(mask)),
        ..Default::default()
    };
    for blur in [1, 3, 7, 18, 64] {
        let k = Key {
            defocus: Some(Defocus {
                blur,
                ..Default::default()
            }),
            ..Default::default()
        };
        let result = k.refined(&image, &r, false).unwrap();
        for (a, b) in result.pixels().zip(image.pixels()) {
            assert_eq!(a[3], b[3]);
            for c in 0..3 {
                assert!(a[c].abs_diff(b[c]) <= 1, "blur={blur} {a:?} {b:?}");
            }
        }
    }
}

#[test]
fn saturation_respects_partial_selection_and_strength() {
    let image = RgbaImage::from_pixel(3, 1, Rgba([50, 126, 225, 78]));
    let mask = GrayImage::from_raw(3, 1, vec![0, 128, 255]).unwrap();
    let r = Refinement {
        seed: Seed::Subject(Arc::new(mask)),
        ..Default::default()
    };
    let mut k = Key {
        defocus: Some(Defocus {
            blur: 0,
            desaturate: 100,
            ev: 0,
        }),
        ..Default::default()
    };
    let out = k.refined(&image, &r, false).unwrap();
    assert_eq!(out[(0, 0)], image[(0, 0)]);
    let p = out[(2, 0)];
    assert_eq!(p.0, [p[0], p[0], p[0], 78]);
    k.amount = 50;
    let half = k.refined(&image, &r, false).unwrap();
    for c in 0..4 {
        assert!(half[(2, 0)][c].abs_diff(out[(1, 0)][c]) <= 1);
    }
    let mask = k.refined(&image, &r, true).unwrap();
    assert_eq!(mask[(1, 0)].0, [128, 128, 128, 255]);
}

#[cfg(target_os = "macos")]
#[test]
fn subject_recipe_keeps_parameters_never_masks_or_points() {
    use pico::{
        batch::{Background, Recipe},
        edit::Edit,
    };
    let settings = Key {
        target: None,
        defocus: Some(Defocus {
            blur: 8,
            desaturate: 61,
            ev: -5,
        }),
        grow: 2,
        feather: 1.2,
        ..Default::default()
    };
    let r = Refinement {
        seed: Seed::Subject(Arc::new(GrayImage::from_pixel(256, 256, Luma([206])))),
        strokes: vec![Arc::new(pico::refine::Stroke {
            shape: pico::refine::Footprint::Brush,
            limit: None,
            points: vec![(119, 208); 64],
            diameter: 7,
            add: true,
            softness: 2,
        })],
    };
    let mut recipe = Recipe::default();
    recipe.plan.background = Background::capture(&Edit::Refine(settings, r)).unwrap();
    assert_eq!(recipe.plan.background, Background::Detect(settings));
    let json = recipe.encode().unwrap();
    let text = std::str::from_utf8(&json).unwrap();
    assert!(!text.contains("119") && !text.contains("206") && !text.contains("strokes"));
    assert_eq!(Recipe::decode(&json).unwrap(), recipe);
    let mut invalid = settings;
    invalid.defocus.as_mut().unwrap().blur = 100;
    recipe.plan.background = Background::Detect(invalid);
    assert!(recipe.encode().is_err());
}

#[test]
fn plain_color_key_works_with_pre_defocus_recipes() {
    let original = Key::default();
    let data = serde_json::to_string(&original).unwrap();
    assert!(!data.contains("defocus"));
    assert_eq!(serde_json::from_str::<Key>(&data).unwrap(), original);
}
