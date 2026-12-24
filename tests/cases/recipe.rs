use image::{Rgba, RgbaImage};
use pico::{
    batch::{Adjustment, Background, Crop, Naming, Placement, Recipe},
    edit::{Edit, Paint, Rect, Tone, Transform},
    files::Format,
    mask::{Key, Scope},
    stamp::Stamp,
};
fn recipe() -> Recipe {
    let mut map = pico::remap::Palette::default();
    map.change([35, 61, 77], Some([27, 42, 95])).unwrap();
    let mut r = Recipe::default();
    let size = (210, 115);
    for edit in [
        Edit::Remap(map),
        Edit::Transform(Transform::FlipV),
        Edit::Region(Rect::full(size), Paint::Blur(3)),
        Edit::Tone(Tone {
            mixer: pico::tone::Mixer {
                solo: Some(5),
                ..Default::default()
            },
            warmth: 20,
            ev: -2,
            ..Default::default()
        }),
        Edit::Frame(pico::frame::Frame {
            pad: [14, 20, 6, 16],
            gradient: Some(Default::default()),
            ..Default::default()
        }),
    ] {
        r.steps.push(Adjustment::capture(&edit, size).unwrap());
    }
    r.naming = Some(Naming {
        pattern: "{序号}-{原名}-预览".into(),
        first: 20,
        digits: 4,
    });
    r.stamp = Some(Stamp {
        text: "Pico 试样".into(),
        ..Default::default()
    });
    r.plan.background = Background::Custom(Key {
        target: None,
        ..Default::default()
    });
    r.plan.export.format = Format::WebP;
    r.plan.max_side = Some(200);
    r.plan.crop = Some(Crop {
        mode: Placement::Insets,
        template: size,
        rect: Rect {
            x: 9,
            y: 3,
            w: 180,
            h: 104,
        },
    });
    r
}
#[test]
fn round_trip_replays_identical_steps_and_watermark() {
    let r = recipe();
    let data = r.encode().unwrap();
    let parsed = Recipe::decode(&data).unwrap();
    assert_eq!(parsed, r);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.png");
    let mut image = RgbaImage::from_pixel(220, 124, Rgba([35, 61, 77, 255]));
    for x in 40..100 {
        for y in 75..112 {
            image[(x, y)] = Rgba([218, 59, 42, 255]);
        }
    }
    image.save(&path).unwrap();
    let run = |config: &Recipe| {
        config
            .plan
            .process(&path, &config.steps, config.stamp.as_ref())
            .unwrap()
            .pixels
    };
    let result = run(&parsed);
    assert_eq!(*result, *run(&r));
    assert_eq!(result.width(), 200);
    assert!(result.pixels().any(|p| p[3] > 0));
    assert!(!String::from_utf8(data).unwrap().contains("sample.png"));
}

#[test]
fn rejects_incompatible_or_invalid_settings() {
    let data = recipe().encode().unwrap();
    let original: serde_json::Value = serde_json::from_slice(&data).unwrap();
    for (key, value) in [
        ("/pico_batch", serde_json::json!(99)),
        (
            "/settings/plan/background/Custom/fringe",
            serde_json::json!(5),
        ),
        ("/settings/plan/crop/rect/w", serde_json::json!(10000)),
        ("/settings/plan/export/quality", serde_json::json!(0)),
        (
            "/settings/plan/background/Custom/radius",
            serde_json::json!(240),
        ),
        ("/settings/naming/pattern", serde_json::json!("../{原名}")),
        ("/settings/stamp/angle", serde_json::json!(-100)),
        ("/settings/steps/0", serde_json::json!({"Crop":[1,2,90,9]})),
        ("/settings/steps/3/Tone/mixer/solo", serde_json::json!(8)),
        (
            "/settings/steps/3/Tone/mixer/bands/7/hue",
            serde_json::json!(-61),
        ),
        ("/settings/steps/3/Tone/ev", serde_json::json!(123456)),
        (
            "/settings/steps/4/Frame/gradient/center/0",
            serde_json::json!(1.2),
        ),
    ] {
        let mut doc = original.clone();
        *doc.pointer_mut(key).unwrap() = value;
        assert!(
            Recipe::decode(&serde_json::to_vec(&doc).unwrap()).is_err(),
            "{key}"
        );
    }
    let mut doc = original.clone();
    doc["settings"]["output_directory"] = serde_json::json!("folder");
    assert!(Recipe::decode(&serde_json::to_vec(&doc).unwrap()).is_err());
    assert!(Recipe::decode(&[b' '; 262145]).is_err());
    assert!(Recipe::decode(&data[..100]).is_err());
    let mut r = recipe();
    r.stamp.as_mut().unwrap().logo = Some(RgbaImage::new(5, 5).into());
    assert!(r.encode().is_err());
    r.stamp = None;
    r.plan.background = Background::Custom(Key {
        scope: Scope::Point(3, 4),
        ..Default::default()
    });
    assert!(r.encode().is_err());
}

#[test]
fn document_plan_rechecks_each_angle_and_preserves_old_recipes() {
    use pico::{
        geometry::{BoundsMode, Warp},
        scan::{Paper, Scan},
    };
    let mut recipe = Recipe::default();
    let mut old: serde_json::Value = serde_json::from_slice(&recipe.encode().unwrap()).unwrap();
    fn remove_fields(json: &mut serde_json::Value) {
        if let Some(object) = json.as_object_mut() {
            object.remove("scan");
            object.remove("level_text");
            object.remove("direction");
            for v in object.values_mut() {
                remove_fields(v);
            }
        }
    }
    remove_fields(&mut old);
    assert_eq!(
        Recipe::decode(&serde_json::to_vec(&old).unwrap()).unwrap(),
        recipe
    );
    recipe.plan.level_text = true;
    recipe.plan.scan = Scan {
        mode: Paper::Mono,
        ink: 56,
    };
    let plan = Recipe::decode(&recipe.encode().unwrap()).unwrap().plan;
    assert_eq!(plan, recipe.plan);
    let temp = tempfile::tempdir().unwrap();
    let input = temp.path().join("page.png");
    let src = RgbaImage::from_fn(428, 301, |x, y| {
        let ink = (35..345).contains(&x) && x % 12 < 8 && (30..257).contains(&y) && y % 28 < 7;
        let v = if ink { 22 } else { 170 + (x / 7) as u8 };
        Rgba([v, v, v + 18, 255])
    });
    for angle in [46, -32] {
        let doc = Warp::Straighten(angle, BoundsMode::Expand)
            .apply(&src)
            .unwrap();
        doc.save(&input).unwrap();
        let out = plan.process(&input, &[], None).unwrap();
        assert!(out.pixels.width() > doc.width());
        assert!(
            out.pixels
                .pixels()
                .all(|p| p[3] == 0 || (p[0] == p[1] && p[1] == p[2] && [0, 255].contains(&p[0])))
        );
        let measured = pico::scan::skew(&out.pixels);
        assert!(
            measured.is_some_and(|a| a.abs() <= 2),
            "{angle} {measured:?}"
        );
    }
    RgbaImage::from_pixel(240, 150, Rgba([255; 4]))
        .save(&input)
        .unwrap();
    assert!(plan.process(&input, &[], None).is_err());
    recipe.plan.level_text = false;
    assert!(recipe.plan.process(&input, &[], None).is_ok());
    recipe.plan.scan.ink = 101;
    assert!(recipe.encode().is_err());
}

#[test]
fn recipes_without_resize_axis_keep_long_edge_and_never_upscale() {
    use pico::batch::Axis;
    let mut r = recipe();
    r.plan.enlarge = true;
    r.plan.matte = Some([16, 27, 38]);
    r.plan.axis = Axis::Short;
    let data = r.encode().unwrap();
    assert_eq!(Recipe::decode(&data).unwrap(), r);
    let mut legacy: serde_json::Value = serde_json::from_slice(&data).unwrap();
    let plan = legacy["settings"]["plan"].as_object_mut().unwrap();
    plan.remove("matte");
    plan.remove("axis");
    plan.remove("enlarge");
    let prev = Recipe::decode(&serde_json::to_vec(&legacy).unwrap()).unwrap();
    assert_eq!(prev.plan.axis, Axis::Long);
    assert!(!prev.plan.enlarge);
    assert!(prev.plan.matte.is_none());
    assert_eq!(
        prev.plan.projected_size((210, 115), []).unwrap(),
        Some((180, 104))
    );
}

#[test]
fn rotate_uses_cropped_orientation_before_scaling_and_mirroring() {
    use pico::{
        files::Source,
        scan::{Aspect, Direction, Mirror, Turn},
    };
    let mut recipe = Recipe::default();
    let dim = (7, 5);
    recipe.plan.crop = Some(Crop {
        template: dim,
        mode: Placement::Fixed,
        rect: Rect {
            x: 2,
            y: 0,
            w: 3,
            h: 5,
        },
    });
    recipe.plan.direction = Direction {
        turn: Turn::Right,
        mirror: Mirror::Horizontal,
        scope: Aspect::Portrait,
    };
    let plan = Recipe::decode(&recipe.encode().unwrap()).unwrap().plan;
    assert_eq!(plan, recipe.plan);
    let src = Source {
        pixels: std::sync::Arc::new(RgbaImage::from_fn(7, 5, |x, y| {
            Rgba([x as u8, y as u8, 10, 255])
        })),
        svg: None,
    };
    let output = plan.process_source(src, &[], None).unwrap();
    assert_eq!(plan.projected_size(dim, []).unwrap(), Some((5, 3)));
    assert_eq!(output.pixels.dimensions(), (5, 3));
    for (x, y, p) in output.pixels.enumerate_pixels() {
        assert_eq!(p.0, [y as u8 + 2, x as u8, 10, 255])
    }
    let mut scaled = plan;
    scaled.axis = pico::batch::Axis::Width;
    scaled.max_side = Some(4);
    assert_eq!(scaled.projected_size(dim, []).unwrap(), Some((4, 2)));
    for size in [(9, 3), (9, 9)] {
        assert_eq!(plan.direction.dimensions(size), size);
    }
}

#[test]
fn direction_preserves_svg_and_respects_restricted_scope() {
    use pico::{
        files,
        scan::{Aspect, Direction, Mirror, Turn},
    };
    let src=files::decode(br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="12"><rect width="6" height="4" fill="red"/></svg>"#.to_vec(),true).unwrap();
    for turn in [Turn::Half, Turn::Left, Turn::Right] {
        for mirror in [Mirror::None, Mirror::Vertical, Mirror::Horizontal] {
            let mut cfg = Direction {
                scope: Aspect::Portrait,
                turn,
                mirror,
            };
            assert_eq!(cfg.apply(src.clone()).unwrap().svg, src.svg);
            cfg.scope = Aspect::Landscape;
            let output = cfg.apply(src.clone()).unwrap();
            assert!(output.svg.is_some());
            let op = image::imageops::rotate90;
            let rotated = match turn {
                Turn::Left => image::imageops::rotate270(src.pixels.as_ref()),
                Turn::Right => op(src.pixels.as_ref()),
                _ => image::imageops::rotate180(src.pixels.as_ref()),
            };
            let expected = match mirror {
                Mirror::Vertical => image::imageops::flip_vertical(&rotated),
                Mirror::Horizontal => image::imageops::flip_horizontal(&rotated),
                _ => rotated,
            };
            assert_eq!(*output.pixels, expected)
        }
    }
}

#[test]
fn dynamic_watermarks_use_queue_numbers_and_expand_only_once() {
    use std::path::Path;
    let mut r = recipe();
    let path = Path::new("组 A/图{序号}.jpeg");
    let text = "样张 {目录} / {序号}: {原名}";
    let s = r.stamp.as_mut().unwrap();
    s.text = text.into();
    let names = r.naming.as_ref().unwrap();
    assert_eq!(names.watermark(s, path, 5).unwrap().text, text);
    s.fields = true;
    assert!(s.clone().prepared().unwrap().logo.is_none());
    let expanded = names.watermark(s, path, 5).unwrap();
    assert_eq!(expanded.text, "样张 组 A / 0025: 图{序号}");
    assert!(!expanded.fields);
    assert_eq!(Recipe::decode(&r.encode().unwrap()).unwrap(), r);
    let s = r.stamp.as_mut().unwrap();
    s.text = "{原名}".repeat(20);
    assert!(
        names
            .watermark(s, Path::new("a/123456789abcdef.jpg"), 0)
            .is_err()
    );
    s.text = "{错误}".into();
    assert!(r.encode().is_err());
}

#[test]
fn margins_per_image_before_scaling_keep_legacy_alpha_and_safeguards() {
    use pico::{batch::Margins, files::Source};
    let mut recipe = Recipe::default();
    let plan = &mut recipe.plan;
    plan.trim = true;
    plan.margins = Margins {
        solid: true,
        margin: 2,
        ..Default::default()
    };
    for (offset, back) in [(4u32, 255u8), (12, 0)] {
        let paper = Source {
            pixels: RgbaImage::from_fn(32, 25, |x, y| {
                if (offset..offset + 7).contains(&x) && (3..12).contains(&y) {
                    Rgba([161, 23, 66, 255])
                } else if (x, y) == (1, 20) {
                    Rgba([back ^ 8, back, back, 255])
                } else {
                    Rgba([back, back, back, 255])
                }
            })
            .into(),
            svg: None,
        };
        let output = plan.process_source(paper.clone(), &[], None).unwrap();
        assert_eq!(output.pixels.dimensions(), (11, 13));
        assert_eq!(output.pixels[(2, 2)].0, [161, 23, 66, 255]);
        plan.max_side = Some(7);
        assert_eq!(
            plan.process_source(paper, &[], None)
                .unwrap()
                .pixels
                .dimensions(),
            (6, 7)
        );
        plan.max_side = None;
    }
    assert_eq!(Recipe::decode(&recipe.encode().unwrap()).unwrap(), recipe);
    let mut legacy: serde_json::Value = serde_json::from_slice(&recipe.encode().unwrap()).unwrap();
    legacy["settings"]["plan"]
        .as_object_mut()
        .unwrap()
        .remove("margins");
    let mut previous = Recipe::decode(&serde_json::to_vec(&legacy).unwrap())
        .unwrap()
        .plan;
    assert_eq!(previous.margins, Margins::default());
    let tiny = Source {
        pixels: RgbaImage::from_fn(9, 1, |x, _| {
            Rgba([
                80,
                40,
                55,
                if x == 4 {
                    255
                } else if x == 1 {
                    2
                } else {
                    0
                },
            ])
        })
        .into(),
        svg: None,
    };
    assert_eq!(
        previous
            .process_source(tiny.clone(), &[], None)
            .unwrap()
            .pixels
            .dimensions(),
        (4, 1)
    );
    previous.margins.alpha = 2;
    assert_eq!(
        previous
            .process_source(tiny, &[], None)
            .unwrap()
            .pixels
            .dimensions(),
        (1, 1)
    );
    let uniform = Source {
        pixels: RgbaImage::from_pixel(18, 18, Rgba([255; 4])).into(),
        svg: None,
    };
    assert!(recipe.plan.process_source(uniform, &[], None).is_err());
    recipe.plan.margins.alpha = 255;
    assert!(recipe.encode().is_err());
    recipe.plan.margins.alpha = 0;
    recipe.plan.margins.margin = 4097;
    assert!(recipe.encode().is_err());
}

#[test]
fn margins_vector_crop_requires_explicit_opt_in_and_svg_output() {
    let raw=br##"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="60"><rect x="7" y="4" width="21" height="32" fill="#f24a38"/></svg>"##;
    let source = pico::files::decode(raw.to_vec(), true).unwrap();
    let mut plan = pico::batch::Plan {
        trim: true,
        ..Default::default()
    };
    for (enabled, format, expected) in [
        (false, Format::Svg, false),
        (true, Format::Png, false),
        (true, Format::Svg, true),
        (true, Format::Svgz, true),
    ] {
        plan.export.format = format;
        plan.export.retain_vectors = true;
        plan.margins.vector_clip = enabled;
        let out = plan.process_source(source.clone(), &[], None).unwrap();
        assert_eq!(out.pixels.dimensions(), (21, 32));
        assert_eq!(out.svg.is_some(), expected);
        assert_eq!(out.pixels[(0, 0)].0, [242, 74, 56, 255]);
    }
}
