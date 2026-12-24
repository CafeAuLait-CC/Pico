use image::{Rgba, RgbaImage};
use pico::{
    batch::{Adjustment, Plan},
    edit::{Edit, Paint, Rect, Tone, Transform},
    files,
    mask::{Key, Scope},
};
use std::sync::Arc;

#[test]
fn skip_coordinates_large_assets_and_masks() {
    let size = (100, 100);
    let r = Rect::full(size);
    let key = Key {
        scope: Scope::Point(5, 10),
        ..Default::default()
    };
    let frame = pico::frame::Frame {
        photo: Some(pico::backdrop::Photo::new(Arc::new(RgbaImage::new(1, 1)))),
        ..Default::default()
    };
    for edit in [
        Edit::Crop(r),
        Edit::Key(key),
        Edit::Region(r, Paint::Cover(None)),
        Edit::Region(Rect::full((4, 4)), Paint::Blur(2)),
        Edit::Regions(vec![r], Paint::Blur(2)),
        Edit::Frame(frame),
        Edit::Marks(Vec::new()),
        Edit::Stamp(Default::default()),
    ] {
        assert!(Adjustment::capture(&edit, size).is_none());
    }
}

#[test]
fn recalculate_levels_and_full_image_rectangles_per_input() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.png");
    let size = (600, 400);
    let steps = [
        Edit::Transform(Transform::Right),
        Edit::Tone(Tone {
            levels: Some((90, 199)),
            ..Default::default()
        }),
        Edit::Region(Rect::full(size), Paint::Blur(2)),
    ]
    .map(|e| Adjustment::capture(&e, size).unwrap());
    for (w, h, lo, hi) in [(100, 80, 10, 150), (300, 46, 111, 241)] {
        let src = RgbaImage::from_fn(w, h, |x, _| {
            let v = if x < w / 2 { lo } else { hi };
            Rgba([v, v, v, 255])
        });
        src.save(&path).unwrap();
        let out = Plan::default().process(&path, &steps, None).unwrap();
        assert_eq!(out.pixels.dimensions(), (h, w));
        assert_eq!(out.pixels[(0, 0)].0, [0, 0, 0, 255]);
        assert_eq!(out.pixels[(0, w - 1)].0, [255; 4]);
        assert!((1..255).contains(&out.pixels[(h - 1, w / 2)][0]));
    }
}

#[test]
fn preview_and_saved_raster_agree_with_multiple_steps() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("测试.png");
    let src = RgbaImage::from_fn(152, 76, |x, y| Rgba([x as u8, y as u8, 255, 255]));
    src.save(&path).unwrap();
    let steps = [
        Edit::Duotone(Default::default()),
        Edit::Vignette(Default::default()),
        Edit::Transform(Transform::Left),
    ]
    .map(|e| Adjustment::capture(&e, src.dimensions()).unwrap());
    let plan = Plan {
        max_side: Some(96),
        export: files::Export {
            format: files::Format::Jpeg,
            ..Default::default()
        },
        ..Default::default()
    };
    let adjusted = plan.process(&path, &steps, None).unwrap();
    let (bytes, preview) = plan.export.preview(&adjusted).unwrap();
    assert_eq!(preview.pixels.dimensions(), (48, 96));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    let output = plan.run_with(&path, dir.path(), &steps, None).unwrap();
    assert_eq!(std::fs::read(&output.path).unwrap(), bytes.data);
    assert_eq!(files::open(&output.path).unwrap().pixels, preview.pixels);
    assert_eq!(*files::open(&path).unwrap().pixels, src);
}

#[test]
fn fully_transparent_extraction_never_writes_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("white.png");
    RgbaImage::from_pixel(12, 12, Rgba([255; 4]))
        .save(&path)
        .unwrap();
    let extract = Adjustment::capture(&Edit::LineArt(Default::default()), (40, 20)).unwrap();
    let error = Plan::default()
        .run_with(&path, dir.path(), &[extract], None)
        .unwrap_err();
    assert!(format!("{error:#}").contains("完全透明"));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn projections_follow_rotation_crop_and_exact_scaling() {
    use pico::batch::{Axis, Crop, Placement};
    let dimensions = (70, 110);
    let step = Adjustment::capture(&Edit::Transform(Transform::Left), dimensions).unwrap();
    let mut plan = Plan {
        crop: Some(Crop {
            template: (110, 70),
            rect: Rect {
                x: 5,
                y: 10,
                w: 100,
                h: 50,
            },
            mode: Placement::Fixed,
        }),
        max_side: Some(130),
        axis: Axis::Height,
        enlarge: true,
        ..Default::default()
    };
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("portrait.png");
    RgbaImage::from_pixel(70, 110, Rgba([55, 88, 130, 255]))
        .save(&input)
        .unwrap();
    for (axis, enlarge, size) in [
        (Axis::Long, true, (130, 65)),
        (Axis::Width, false, (100, 50)),
        (Axis::Height, true, (260, 130)),
        (Axis::Short, true, (260, 130)),
    ] {
        plan.axis = axis;
        plan.enlarge = enlarge;
        assert_eq!(
            plan.projected_size(dimensions, [&step]).unwrap(),
            Some(size)
        );
        let result = plan
            .process(&input, std::slice::from_ref(&step), None)
            .unwrap();
        assert_eq!(result.pixels.dimensions(), size);
    }
    plan.trim = true;
    assert_eq!(plan.projected_size(dimensions, [&step]).unwrap(), None);
    plan.trim = false;
    plan.level_text = true;
    assert_eq!(plan.projected_size(dimensions, [&step]).unwrap(), None);
    plan.level_text = false;
    plan.export.format = files::Format::Jpeg;
    plan.export.limit_kib = Some(80);
    plan.export.allow_shrink = true;
    assert_eq!(plan.projected_size(dimensions, [&step]).unwrap(), None);
    assert!(Axis::Short.dimensions((1, 32768), 1024, true).is_err());
    assert!(Axis::Long.dimensions((16, 16), 32000, true).is_err());
}

#[test]
fn exact_width_preserves_svg_vectors_and_records_final_dimensions() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("logo.svg");
    std::fs::write(&input,br#"<svg xmlns="http://www.w3.org/2000/svg" width="13" height="20"><rect width="13" height="20" fill="black"/></svg>"#).unwrap();
    let mut plan = Plan {
        axis: pico::batch::Axis::Width,
        max_side: Some(128),
        enlarge: true,
        ..Default::default()
    };
    plan.export.format = files::Format::Svg;
    plan.export.retain_vectors = true;
    let result = plan.run(&input, dir.path()).unwrap();
    let decoded = files::open(&result.path).unwrap();
    assert_eq!(decoded.pixels.dimensions(), (128, 197));
    assert_eq!(result.dimensions, Some(decoded.pixels.dimensions()));
    assert!(!String::from_utf8_lossy(decoded.svg.as_ref().unwrap()).contains("<image"));
}

#[test]
fn matte_after_contain_keeps_vector_and_fills_both_inside_and_outside() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("logo.svg");
    std::fs::write(&input,br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="20"><rect width="5" height="20" fill="black"/></svg>"#).unwrap();
    let mut plan = Plan {
        fit: Some(pico::sizing::Sizing {
            mode: pico::sizing::Mode::Contain,
            position: 100,
            ..pico::sizing::Sizing::new((80, 80))
        }),
        matte: Some([135, 80, 40]),
        ..Default::default()
    };
    plan.export.format = files::Format::Svg;
    plan.export.retain_vectors = true;
    let data = plan.convert(&input).unwrap();
    assert!(!String::from_utf8_lossy(&data).contains("<image"));
    let out = files::decode(data, true).unwrap();
    let p = &out.pixels;
    assert_eq!(p.dimensions(), (80, 80));
    assert_eq!(p[(5, 36)].0, [135, 80, 40, 255]);
    assert_eq!(p[(46, 36)].0, [0, 0, 0, 255]);
    assert_eq!(p[(68, 36)].0, [135, 80, 40, 255]);
}

#[test]
fn vector_rules_rebind_exactly_to_new_svg_without_borrowing_its_geometry() {
    use pico::batch::Recipe;
    use pico::vector::Repaint;
    let svg = |shape: &str| {
        files::decode(
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20">{shape}</svg>"#
            )
            .into_bytes(),
            true,
        )
        .unwrap()
    };
    let first = svg(
        r#"<rect width="20" height="20" fill="red"/><rect x="20" width="20" height="20" fill="blue"/>"#,
    );
    let mut colors = Repaint::new(&first).unwrap();
    let (red, blue) = ([255, 0, 0], [0, 0, 255]);
    colors.assign(red, None, blue, 50);
    colors.change(blue, red);
    let step = Adjustment::capture(&Edit::Repaint(colors.clone()), (40, 20)).unwrap();
    let recipe = Recipe {
        steps: vec![step],
        ..Default::default()
    };
    let bytes = recipe.encode().unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("<path"));
    let step = Recipe::decode(&bytes).unwrap().steps.pop().unwrap();
    assert!(pico::frames::Effect::new(step.clone()).is_err());
    let next = svg(
        r#"<circle cx="10" cy="10" r="6" fill="blue"/><rect x="20" width="20" height="10" fill="red" fill-opacity="0.5"/>"#,
    );
    let output = step.apply(&next).unwrap();
    assert_eq!(output.pixels[(10, 10)].0, [255, 0, 0, 255]);
    assert_eq!(output.pixels[(28, 5)].0, [0, 0, 255, 64]);
    assert_eq!(output.pixels[(1, 1)][3], 0);
    assert!(output.svg.is_some());
    let partial = svg(r#"<path d="M0 5H40" stroke="blue" stroke-width="4"/>"#);
    let (_, count) = step.vector_rules().unwrap().resolve(&partial).unwrap();
    assert_eq!(count, 1);
    assert_eq!(
        step.apply(&partial).unwrap().pixels[(5, 5)].0,
        [255, 0, 0, 255]
    );
    assert!(
        step.apply(&svg(r#"<circle cx="5" cy="5" r="4" fill="yellow"/>"#))
            .is_err()
    );
    let raster = files::Source {
        pixels: first.pixels.clone(),
        svg: None,
    };
    assert!(step.apply(&raster).is_err());
    let (_, id) = colors.pick((0.25, 0.5)).unwrap();
    colors.assign(red, Some(id), [51, 68, 85], 100);
    assert!(Adjustment::capture(&Edit::Repaint(colors), (40, 20)).is_none());
}

#[test]
fn fixed_covers_guard_size_and_leave_no_vector_content_or_hidden_pixels() {
    use pico::{batch::Recipe, frames::Effect};
    let size = (32, 16);
    let src=files::decode(br#"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="16"><rect x="4" y="5" width="3" height="2" fill="red"/></svg>"#.to_vec(),true).unwrap();
    let area1 = Rect {
        x: 3,
        y: 2,
        w: 6,
        h: 8,
    };
    let area2 = Rect {
        x: 16,
        y: 0,
        w: 16,
        h: 16,
    };
    let action = Edit::Regions(vec![area1, area2], Paint::Cover(Some([32, 43, 54])));
    let op = Adjustment::capture(&action, size).unwrap();
    let mut recipe = Recipe::default();
    recipe.steps.push(op.clone());
    let data = recipe.encode().unwrap();
    let restored = Recipe::decode(&data).unwrap();
    assert_eq!(restored, recipe);
    let output = restored.steps[0].apply(&src).unwrap();
    assert!(output.svg.is_none());
    for (x, y, p) in output.pixels.enumerate_pixels() {
        if x >= 16 || (3..9).contains(&x) && (2..10).contains(&y) {
            assert_eq!(p.0, [32, 43, 54, 255]);
        } else {
            assert_eq!(*p, src.pixels[(x, y)]);
        }
    }
    let effect = Effect::new(op).unwrap();
    assert_eq!(effect.apply(&src.pixels).unwrap(), *output.pixels);
    assert!(effect.apply(&RgbaImage::new(32, 17)).is_err());
    let mut value: serde_json::Value = serde_json::from_slice(&data).unwrap();
    value["settings"]["steps"][0]["Cover"]["areas"][0]["x"] = serde_json::json!(u32::MAX);
    assert!(Recipe::decode(&serde_json::to_vec(&value).unwrap()).is_err());
}

#[test]
fn wrong_sized_cover_never_writes_a_file_even_if_coordinates_fit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("page.png");
    RgbaImage::from_pixel(12, 12, Rgba([255; 4]))
        .save(&path)
        .unwrap();
    let op = Edit::Regions(vec![Rect::full((2, 2))], Paint::Cover(Some([0; 3])));
    let step = Adjustment::capture(&op, (11, 12)).unwrap();
    let p = Plan::default();
    assert!(p.projected_size((12, 12), [&step]).is_err());
    let result = p.run_with(&path, dir.path(), &[step], None).unwrap_err();
    assert!(format!("{result:#}").contains("11 × 12"));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    assert!(Adjustment::capture(&op, (1, 1)).is_none());
}

#[test]
fn animation_effect_order_and_step_limit() {
    use image::{Rgba, RgbaImage};
    use pico::{
        batch::Adjustment,
        edit::{Edit, Transform},
        frames::Effect,
        outline::Outline,
    };
    let img = RgbaImage::from_fn(24, 20, |x, y| Rgba([x as u8, y as u8, 20, 30]));
    let step = |op| Effect::new(Adjustment::capture(&op, (24, 20)).unwrap()).unwrap();
    let turn = step(Edit::Transform(Transform::Right));
    let line = step(Edit::Outline(Outline::default()));
    let mut fx = turn.then(&line).unwrap();
    let out = fx.apply(&img).unwrap();
    assert_eq!(out.dimensions(), (36, 40));
    assert_eq!(out[(8, 8)], img[(0, 19)]);
    assert_eq!(out[(0, 0)][3], 0);
    assert_eq!(fx.without(1).unwrap(), Some(turn.clone()));
    assert!(fx.without(2).is_err());
    assert!(turn.without(0).unwrap().is_none());
    for _ in 0..6 {
        fx = fx.then(&turn).unwrap();
    }
    assert_eq!(fx.labels().len(), 8);
    assert!(fx.then(&line).is_err());
}
