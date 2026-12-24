use super::*;

#[gpui::test]
fn batch_retry_skips_successful_files(cx: &mut TestAppContext) {
    use crate::ui::batch::BatchCommand as B;
    let (view, cx) = editor(cx);
    let source = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let good = source.path().join("part2.png");
    let bad = source.path().join("part10.png");
    RgbaImage::from_pixel(12, 8, Rgba([0, 0, 0, 255]))
        .save(&good)
        .unwrap();
    std::fs::write(&bad, b"broken").unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![source.path().into()], cx)));
    settle(cx);
    cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        view.update(cx, |app, cx| app.run_batch(out.path().into(), false, cx));
    });
    settle(cx);
    assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 1);
    assert!(out.path().join("part2-Pico.png").exists());
    std::fs::copy(good, bad).unwrap();
    invoke(cx, A::Batch(B::Resume));
    settle(cx);
    assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 2);
    assert!(out.path().join("part10-Pico.png").exists());
}

#[gpui::test]
fn watermark_is_reused_without_applying_to_the_preview_input(cx: &mut TestAppContext) {
    use crate::ui::batch::BatchCommand as B;
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("0");
    invoke(cx, A::UseText);
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_input("Pico 样张");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.stamp.text, "Pico 样张");
        assert!(app.preview.is_some());
    });
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("art.png");
    RgbaImage::new(420, 250).save(&source).unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![source.clone()], cx)));
    settle(cx);
    cx.update(|_, cx| view.update(cx, |app, cx| app.run_batch(dir.path().into(), false, cx)));
    settle(cx);
    invoke(cx, A::Batch(B::Back));
    let read = |p: &std::path::Path| pico::files::open(p).unwrap().pixels;
    assert!(read(&source).pixels().all(|p| p[3] == 0));
    assert!(
        read(&dir.path().join("art-Pico.png"))
            .pixels()
            .any(|p| p[3] > 0)
    );
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Stamp);
        assert!(app.pending.is_some());
        assert!(app.doc.as_ref().unwrap().past.is_empty());
    });
}

#[gpui::test]
fn batch_applies_one_crop_to_different_aspect_ratios(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("3");
    invoke(cx, A::Preset(48, 48, true));
    settle(cx);
    let source = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    for (w, h) in [(120, 80), (80, 120)] {
        RgbaImage::from_pixel(w, h, Rgba([75, 66, 22, 255]))
            .save(source.path().join(format!("{w}.png")))
            .unwrap();
    }
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![source.path().into()], cx)));
    settle(cx);
    cx.update(|_, cx| view.update(cx, |app, cx| app.run_batch(out.path().into(), false, cx)));
    settle(cx);
    for w in [120, 80] {
        let pix = pico::files::open(&out.path().join(format!("{w}-Pico.png")))
            .unwrap()
            .pixels;
        assert_eq!(pix.dimensions(), (48, 48));
        assert_eq!(pix[(0, 0)].0, [0; 4]);
        assert_eq!(pix[(24, 24)].0, [75, 66, 22, 255]);
    }
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.size(), (120, 80));
        assert!(app.pending.is_some());
    });
}

#[gpui::test]
fn reorder_and_export_multi_page_pdf(cx: &mut TestAppContext) {
    use crate::ui::batch::{BatchCommand as B, Mode};
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("图册");
    for i in [1, 2] {
        RgbaImage::from_pixel(120 * i, 80, Rgba([102, 123, 54, 255]))
            .save(dir.path().join(format!("{i}.png")))
            .unwrap();
    }
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![dir.path().into()], cx)));
    settle(cx);
    invoke(cx, A::Batch(B::Mode(Mode::Book)));
    invoke(cx, A::Batch(B::Shift(1, false)));
    invoke(cx, A::Batch(B::Start));
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    settle(cx);
    let data = std::fs::read(path.with_extension("pdf")).unwrap();
    let pdf = String::from_utf8_lossy(&data);
    assert!(pdf.starts_with("%PDF-1.4") && pdf.contains("/Count 2 "));
    assert!(pdf.find("/Width 240 ").unwrap() < pdf.find("/Width 120 ").unwrap());
    invoke(cx, A::Batch(B::Back));
    cx.update(|_, cx| assert!(!view.read(cx).dirty()));
}

#[gpui::test]
fn batch_preview_and_replay_exclude_undone_steps(cx: &mut TestAppContext) {
    use crate::{Transform, ui::batch::BatchCommand as B};
    let (view, cx) = editor(cx);
    invoke(cx, A::Transform(Transform::Right));
    invoke(cx, A::Transform(Transform::FlipH));
    invoke(cx, A::Undo);
    cx.simulate_keystrokes("4");
    invoke(cx, A::Negative);
    settle(cx);
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("input.png");
    let mut img = RgbaImage::from_pixel(12, 7, Rgba([255; 4]));
    img[(0, 0)] = Rgba([0, 50, 0, 255]);
    img.save(&src).unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![src], cx)));
    settle(cx);
    invoke(cx, A::Batch(B::Step(0)));
    // An undone second transformation must not occupy the next slot.
    invoke(cx, A::Batch(B::Step(2)));
    invoke(cx, A::Batch(B::Proof(0)));
    settle(cx);
    cx.update(|w, cx| w.draw(cx).clear(cx));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    cx.simulate_keystrokes("escape");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            assert!(app.batch.is_some());
            app.run_batch(dir.path().to_owned(), false, cx);
        })
    });
    settle(cx);
    let out = pico::files::open(&dir.path().join("input-Pico.png")).unwrap();
    assert_eq!(out.pixels.dimensions(), (7, 12));
    assert_eq!(out.pixels[(6, 0)].0, [255, 205, 255, 255]);
    invoke(cx, A::Batch(B::Back));
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.pending.is_some());
        assert_eq!(app.doc.as_ref().unwrap().future.len(), 1);
    });
}

#[gpui::test]
fn custom_batch_dimensions_and_quality_in_empty_window(cx: &mut TestAppContext) {
    use crate::{
        Format,
        ui::batch::{BatchCommand as B, Number as N},
    };
    cx.update(menu::install);
    let (view, cx) = cx.add_window_view(Pico::new);
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("paper.png");
    RgbaImage::from_pixel(810, 540, Rgba([248, 249, 250, 255]))
        .save(&input)
        .unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![input], cx)));
    settle(cx);
    invoke(cx, A::Batch(B::Format(Format::Jpeg)));
    let type_value = |cx: &mut VisualTestContext, n, keys| {
        invoke(cx, A::Focus(Param::Batch(n)));
        cx.simulate_keystrokes(keys);
    };
    let value = |cx: &mut VisualTestContext, n| {
        cx.update(|_, cx| view.read(cx).value_text(Param::Batch(n)))
    };
    type_value(cx, N::Edge, "5 1 3 enter");
    type_value(cx, N::Quality, "1 0 1 enter");
    cx.update(|_, cx| assert!(view.read(cx).field.is_some()));
    cx.simulate_keystrokes("cmd-a 8 6 up enter");
    type_value(cx, N::Limit, "1 7 3 enter");
    assert_eq!(value(cx, N::Quality), "87");
    assert_eq!(value(cx, N::Limit), "173");
    assert_eq!(value(cx, N::Edge), "513");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.run_batch(dir.path().to_owned(), false, cx)
        })
    });
    settle(cx);
    let result = pico::files::open(&dir.path().join("paper-Pico.jpg")).unwrap();
    assert_eq!(result.pixels.dimensions(), (513, 342));
    invoke(cx, A::Batch(B::Back));
    cx.update(|_, cx| assert!(view.read(cx).doc.is_none()));
}

#[gpui::test]
fn custom_grid_numbers_stay_local_to_batch(cx: &mut TestAppContext) {
    use crate::ui::batch::{BatchCommand as B, Mode, Number as N};
    use pico::collage::Layout;
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("4");
    invoke(cx, A::Negative);
    settle(cx);
    invoke(cx, A::Batch(B::Mode(Mode::Join)));
    invoke(cx, A::Batch(B::Layout(Layout::Grid)));
    for (n, text, set) in [
        (N::Width, "4 0 5", "405"),
        (N::Gap, "1 7", "17"),
        (N::Round, "1 2", "12"),
        (N::Columns, "8", "8"),
    ] {
        invoke(cx, A::Focus(Param::Batch(n)));
        cx.simulate_keystrokes(text);
        invoke(cx, A::Batch(B::Margin));
        cx.update(|_, cx| {
            let app = view.read(cx);
            assert_eq!(app.value_text(Param::Batch(n)), set);
            assert_eq!(app.tool, Tool::Tone);
            assert!(app.settings.tone.invert);
            assert!(app.pending.is_some());
        });
    }
    invoke(cx, A::Focus(Param::BatchCanvas));
    cx.simulate_keystrokes("7 9 b enter");
    cx.update(|_, cx| assert_eq!(view.read(cx).value_text(Param::BatchCanvas), "7799BB"));
    invoke(cx, A::Batch(B::Back));
    cx.update(|_, cx| assert!(view.read(cx).doc.as_ref().unwrap().past.is_empty()));
}

#[gpui::test]
fn screenshot_pairs_manual_override_and_reordering(cx: &mut TestAppContext) {
    use crate::ui::batch::{BatchCommand as B, Mode, Number as N};
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    for i in 0..3 {
        RgbaImage::from_fn(120, 130, |x, y| {
            let y = y + [0, 80, 155][i];
            let c = ((x * y * 43 + y * y * 13 + x * 7) % 197) as u8;
            Rgba([c, c, c, 255])
        })
        .save(dir.path().join(format!("{i}.png")))
        .unwrap();
    }
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![dir.path().into()], cx)));
    settle(cx);
    for cmd in [
        B::Mode(Mode::Join),
        B::Stitch(true),
        B::Detect,
        B::Inspect(true),
    ] {
        invoke(cx, A::Batch(cmd));
    }
    let check = |cx: &mut VisualTestContext, value: &str| {
        cx.update(|_, cx| assert_eq!(view.read(cx).value_text(Param::Batch(N::Overlap)), value))
    };
    check(cx, "50");
    invoke(cx, A::Batch(B::Seam(1)));
    check(cx, "55");
    invoke(cx, A::Focus(Param::Batch(N::Overlap)));
    cx.simulate_keystrokes("3 2");
    invoke(cx, A::Batch(B::Seam(0)));
    check(cx, "50");
    invoke(cx, A::Batch(B::Seam(1)));
    check(cx, "32");
    invoke(cx, A::Batch(B::Across(true)));
    check(cx, "0");
    invoke(cx, A::Focus(Param::Batch(N::Header)));
    cx.simulate_keystrokes("1 4");
    invoke(cx, A::Batch(B::Across(false)));
    invoke(cx, A::Batch(B::Detect));
    check(cx, "50");
    invoke(cx, A::Batch(B::Reverse));
    check(cx, "0");
    invoke(cx, A::Batch(B::Remove(2)));
    invoke(cx, A::Batch(B::Clear));
    invoke(cx, A::Batch(B::Back));
}

#[gpui::test]
fn renaming_retry_and_caption_input_are_independent(cx: &mut TestAppContext) {
    use crate::ui::batch::{BatchCommand as B, Number as N};
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("0");
    invoke(cx, A::UseText);
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_input("水印 123");
    settle(cx);
    let out = tempfile::tempdir().unwrap();
    let source = tempfile::tempdir().unwrap();
    let image = RgbaImage::from_pixel(125, 120, Rgba([255; 4]));
    let second = source.path().join("z.png");
    image.save(source.path().join("a.png")).unwrap();
    std::fs::write(&second, b"not an image").unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![source.path().into()], cx)));
    settle(cx);
    invoke(cx, A::Batch(B::Rename));
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("书稿-");
    invoke(cx, A::Batch(B::Insert("{序号}")));
    invoke(cx, A::Focus(Param::Batch(N::First)));
    cx.simulate_keystrokes("7 enter");
    invoke(cx, A::Focus(Param::Batch(N::Digits)));
    cx.simulate_keystrokes("4 enter");
    cx.update(|_, cx| view.update(cx, |app, cx| app.run_batch(out.path().into(), false, cx)));
    settle(cx);
    assert!(out.path().join("书稿-0007.png").exists());
    assert!(!out.path().join("书稿-0008.png").exists());
    image.save(&second).unwrap();
    invoke(cx, A::Batch(B::Resume));
    settle(cx);
    assert!(out.path().join("书稿-0008.png").exists());
    assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 2);
    invoke(cx, A::Batch(B::Back));
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.entry.text, "水印 123");
        assert_eq!(app.settings.stamp.text, "水印 123");
    });
    invoke(cx, A::Batch(B::Open));
    cx.update(|_, cx| assert_eq!(view.read(cx).entry.text, "书稿-{序号}"));
}

#[gpui::test]
fn dragging_rows_across_modes_keeps_the_export_order(cx: &mut TestAppContext) {
    use crate::ui::batch::{BatchCommand as B, Mode};
    use gpui::{MouseButton::Left, point, px};
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    for i in 0..3 {
        RgbaImage::from_pixel(32, 32, Rgba([i, 0, 0, 255]))
            .save(dir.path().join(format!("{i}.png")))
            .unwrap();
    }
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![dir.path().into()], cx)));
    settle(cx);
    invoke(cx, A::Batch(B::Rename));
    let drag = |cx: &mut VisualTestContext, x: f32, from: f32, to: f32| {
        cx.update(|w, cx| w.draw(cx).clear(cx));
        cx.simulate_mouse_move(point(px(x), px(from)), None, Default::default());
        cx.simulate_mouse_down(point(px(x), px(from)), Left, Default::default());
        for y in [from + 9., (from + to) / 2., to] {
            cx.simulate_mouse_move(point(px(x), px(y)), Left, Default::default());
            cx.run_until_parked();
        }
        cx.simulate_mouse_up(point(px(x), px(to)), Left, Default::default());
        settle(cx);
    };
    drag(cx, 68., 138., 242.);
    invoke(cx, A::Batch(B::Mode(Mode::Join)));
    drag(cx, 28., 136., 200.);
    invoke(cx, A::Batch(B::Mode(Mode::Book)));
    drag(cx, 28., 264., 136.);
    invoke(cx, A::Batch(B::Mode(Mode::Convert)));
    let out = tempfile::tempdir().unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.run_batch(out.path().into(), false, cx)));
    settle(cx);
    let mut names = std::fs::read_dir(out.path())
        .unwrap()
        .map(|p| p.unwrap().file_name().into_string().unwrap())
        .collect::<Vec<_>>();
    names.sort();
    assert_eq!(names, ["001-0.png", "002-2.png", "003-1.png"]);
}

#[gpui::test]
fn batch_crop_is_explicit_and_does_not_consume_template(cx: &mut TestAppContext) {
    use crate::ui::batch::BatchCommand as B;
    use gpui::MouseButton::Left;
    use pico::batch::Placement;
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("2");
    let from = position(cx, &view, 10., 8.);
    let to = position(cx, &view, 99., 61.);
    cx.simulate_mouse_down(from, Left, Default::default());
    cx.simulate_mouse_move(to, Some(Left), Default::default());
    cx.simulate_mouse_up(to, Left, Default::default());
    let source = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    for (w, h) in [(120, 80), (180, 200), (30, 21)] {
        RgbaImage::from_fn(w, h, |x, y| Rgba([x as u8, y as u8, 15, 255]))
            .save(source.path().join(format!("{w}.png")))
            .unwrap()
    }
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![source.path().into()], cx)));
    settle(cx);
    invoke(cx, A::Batch(B::Crop(Some(Placement::Insets))));
    invoke(cx, A::Batch(B::Proof(1)));
    settle(cx);
    invoke(cx, A::Batch(B::Back));
    cx.update(|_, cx| view.update(cx, |app, cx| app.run_batch(out.path().into(), false, cx)));
    settle(cx);
    for (w, h) in [(120, 80), (180, 200)] {
        let pix = pico::files::open(&out.path().join(format!("{w}-Pico.png")))
            .unwrap()
            .pixels;
        assert_eq!(pix.dimensions(), (w - 30, h - 26));
        assert_eq!(pix[(0, 0)].0, [10, 8, 15, 255]);
    }
    assert!(!out.path().join("30-Pico.png").exists());
    invoke(cx, A::Batch(B::Back));
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.size(), (120, 80));
        assert_eq!(
            app.settings.rect,
            crate::Rect {
                x: 10,
                y: 8,
                w: 90,
                h: 54
            }
        );
        assert!(app.pending.is_some());
    });
}

#[gpui::test]
fn batch_recipe_save_load_revert_keeps_queue_and_caption(cx: &mut TestAppContext) {
    use crate::ui::batch::BatchCommand as B;
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("0");
    invoke(cx, A::UseText);
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_input("Pico Studio 02");
    settle(cx);
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("image.png");
    let output = tempfile::tempdir().unwrap();
    RgbaImage::from_pixel(240, 170, Rgba([128; 4]))
        .save(&input)
        .unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![input], cx)));
    settle(cx);
    invoke(cx, A::Batch(B::Side(Some(180))));
    invoke(cx, A::Batch(B::Rename));
    invoke(cx, A::Batch(B::Document));
    invoke(cx, A::Batch(B::Paper(crate::Paper::Gray)));
    invoke(
        cx,
        A::Focus(Param::Batch(crate::ui::batch::Number::InkDepth)),
    );
    cx.simulate_keystrokes("6 7 enter");
    let path = dir.path().join("样张.json");
    invoke(cx, A::Batch(B::SaveRecipe));
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    settle(cx);
    let plan = pico::batch::Recipe::open(&path).unwrap();
    assert_eq!(plan.plan.max_side, Some(180));
    assert_eq!(plan.plan.scan.mode, crate::Paper::Gray);
    assert_eq!(plan.plan.scan.ink, 67);
    invoke(cx, A::Batch(B::Paper(crate::Paper::Original)));
    assert_eq!(plan.stamp.unwrap().text, "Pico Studio 02");
    assert!(plan.naming.is_some());
    invoke(cx, A::Batch(B::Rename));
    invoke(cx, A::Batch(B::Side(None)));
    let load = |cx: &mut VisualTestContext, path: std::path::PathBuf| {
        invoke(cx, A::Batch(B::LoadRecipe));
        assert!(cx.did_prompt_for_paths());
        cx.simulate_path_prompt_response(|_| Some(vec![path]));
        settle(cx);
    };
    load(cx, path);
    load(cx, dir.path().join("image.png"));
    assert_eq!(output.path().read_dir().unwrap().count(), 0);
    cx.update(|_, cx| view.update(cx, |app, cx| app.run_batch(output.path().into(), false, cx)));
    settle(cx);
    let file = pico::files::open(&output.path().join("001-image.png")).unwrap();
    assert_eq!(file.pixels.width(), 180);
    invoke(cx, A::Batch(B::UnloadRecipe));
    cx.update(|_, cx| view.update(cx, |app, cx| app.run_batch(output.path().into(), false, cx)));
    settle(cx);
    let file = pico::files::open(&output.path().join("image-Pico.png")).unwrap();
    assert_eq!(file.pixels.width(), 240);
    invoke(cx, A::Batch(B::Back));
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.entry.text, "Pico Studio 02");
        assert!(app.pending.is_some());
    });
}

#[gpui::test]
fn batch_silhouette_writes_chosen_hex_color(cx: &mut TestAppContext) {
    use crate::ui::batch::BatchCommand as B;
    use pico::files::{self, Format, MonoSource, TraceMode};
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("white.png");
    files::raster(include_bytes!("../../tests/data/white-icon.svg"), None)
        .unwrap()
        .save(&file)
        .unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![file], cx)));
    settle(cx);
    for op in [
        B::Format(Format::Svg),
        B::Trace(TraceMode::Mono),
        B::Mono(MonoSource::Alpha),
        B::Contour(files::Contour::Pixel),
    ] {
        invoke(cx, A::Batch(op))
    }
    invoke(cx, A::Focus(Param::BatchInk));
    cx.simulate_keystrokes("e 3 1 enter");
    cx.update(|_, cx| view.update(cx, |app, cx| app.run_batch(dir.path().into(), false, cx)));
    settle(cx);
    let vector = files::open(&dir.path().join("white-Pico.svg")).unwrap();
    assert_eq!(vector.pixels[(136, 240)].0, [238, 51, 17, 255]);
    assert_eq!(vector.pixels[(100, 170)][3], 0);
}

#[gpui::test]
fn batch_coverage_preserves_two_opacities_with_one_ink(cx: &mut TestAppContext) {
    use crate::ui::batch::BatchCommand as B;
    use pico::files::{self, Format, MonoSource, TraceMode};
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("shade.png");
    RgbaImage::from_fn(120, 80, |x, _| {
        Rgba(match x {
            0..40 => [101, 54, 12, 51],
            40..80 => [10, 27, 55, 175],
            _ => [255; 4],
        })
    })
    .save(&file)
    .unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![file], cx)));
    settle(cx);
    for op in [
        B::Format(Format::Svg),
        B::Trace(TraceMode::Mono),
        B::Mono(MonoSource::Coverage),
        B::Contour(files::Contour::Pixel),
    ] {
        invoke(cx, A::Batch(op))
    }
    invoke(cx, A::Focus(Param::BatchInk));
    cx.simulate_keystrokes("f 0 0 enter");
    cx.update(|_, cx| view.update(cx, |app, cx| app.run_batch(dir.path().into(), false, cx)));
    settle(cx);
    let vector = files::open(&dir.path().join("shade-Pico.svg")).unwrap();
    for (x, a) in [(20, 51), (60, 175), (100, 255)] {
        let [r, g, b, alpha] = vector.pixels[(x, 40)].0;
        assert_eq!([r, g, b], [255, 0, 0]);
        assert!(alpha.abs_diff(a) <= 2);
    }
}

#[gpui::test]
fn animated_export_uses_page_order_and_ends_playback_on_mode_switch(cx: &mut TestAppContext) {
    use crate::ui::batch::{BatchCommand as B, Mode, Number, motion::Action as M};
    use pico::{
        animation::{Format, Play},
        frames::{Input, open},
    };
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    let path = folder.join("sequence");
    for i in [1, 2, 3] {
        RgbaImage::from_pixel(120, 60, Rgba([i * 50, 70, 22, 255]))
            .save(folder.join(format!("{i}.png")))
            .unwrap();
    }
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![folder.into()], cx)));
    settle(cx);
    let state = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| view.read(cx).batch.as_ref().unwrap().playback())
    };
    invoke(cx, A::Batch(B::Mode(Mode::Motion)));
    invoke(cx, A::Focus(Param::Batch(Number::Delay)));
    cx.simulate_keystrokes("1 0 0 enter");
    invoke(cx, A::Batch(B::Motion(M::Play(Play::Once))));
    cx.simulate_keystrokes("space");
    assert_eq!(state(cx), (0, true));
    settle(cx);
    assert_eq!(state(cx), (1, true));
    settle(cx);
    settle(cx);
    assert_eq!(state(cx), (2, false));
    cx.simulate_keystrokes("space");
    assert_eq!(state(cx), (0, true));
    invoke(cx, A::Batch(B::Mode(Mode::Join)));
    settle(cx);
    assert_eq!(state(cx), (0, false));
    for b in [
        B::Mode(Mode::Motion),
        B::Motion(M::Format(Format::Apng)),
        B::Motion(M::Play(Play::Bounce)),
        B::Reverse,
        B::Start,
    ] {
        invoke(cx, A::Batch(b))
    }
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    settle(cx);
    let Input::Frames(seq) = open(&path.with_extension("apng")).unwrap() else {
        panic!()
    };
    assert_eq!(seq.count(), 4);
    for (i, red) in [150, 100, 50, 100].into_iter().enumerate() {
        let frame = seq.get(i + 1).unwrap();
        assert_eq!(frame.image[(1, 1)][0], red);
        assert_eq!(frame.milliseconds, 100.);
    }
    invoke(cx, A::Batch(B::Back));
    cx.update(|_, cx| assert!(!view.read(cx).dirty()));
}

#[gpui::test]
fn pdf_correction_cannot_leak_to_stitch_or_conversion(cx: &mut TestAppContext) {
    use crate::ui::batch::{BatchCommand as B, Mode, Number};
    use pico::scan::{Correction, Paper, Scan};
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("page.png");
    let second = dir.path().join("page2.png");
    for path in [&first, &second] {
        RgbaImage::from_pixel(143, 97, Rgba([88, 22, 155, 255]))
            .save(path)
            .unwrap();
    }
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![first, second], cx)));
    settle(cx);
    let cached = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| view.read(cx).batch.as_ref().unwrap().preview_settings())
    };
    for cmd in [
        B::Mode(Mode::Book),
        B::Document,
        B::LevelText,
        B::Paper(Paper::Mono),
    ] {
        invoke(cx, A::Batch(cmd))
    }
    assert!(!cached(cx).1);
    invoke(cx, A::Batch(B::LevelText));
    invoke(cx, A::Focus(Param::Batch(Number::BookInk)));
    cx.simulate_keystrokes("8 0 enter");
    settle(cx);
    let direction = pico::scan::Direction {
        turn: pico::scan::Turn::Right,
        scope: pico::scan::Aspect::Landscape,
        ..Default::default()
    };
    invoke(cx, A::Batch(B::Orient(direction)));
    settle(cx);
    let opts = Correction {
        direction,
        level_text: false,
        scan: Scan {
            ink: 80,
            mode: Paper::Mono,
        },
    };
    assert_eq!(cached(cx), (opts, true));
    for cmd in [B::Mode(Mode::Join), B::Stitch(true), B::Inspect(true)] {
        invoke(cx, A::Batch(cmd))
    }
    assert_eq!(cached(cx), (Correction::default(), true));
    invoke(cx, A::Batch(B::Mode(Mode::Book)));
    assert_eq!(cached(cx), (opts, true));
    let pdf = dir.path().join("album.pdf");
    let spec = pico::pdf::Book {
        quality: None,
        ..Default::default()
    };
    invoke(cx, A::Batch(B::Book(spec)));
    invoke(cx, A::Batch(B::Start));
    cx.simulate_new_path_selection(|_| Some(pdf.clone()));
    settle(cx);
    let doc = std::fs::read(pdf).unwrap();
    assert!(String::from_utf8_lossy(&doc).contains("/Width 97 /Height 143"));
    let expected = dir.path().join("other.pdf");
    let inputs = ["page.png", "page2.png"].map(|p| dir.path().join(p));
    spec.save_corrected(&inputs, &expected, false, opts, |_| true)
        .unwrap();
    assert_eq!(doc, std::fs::read(&expected).unwrap());
    invoke(cx, A::Batch(B::Mode(Mode::Convert)));
    cx.update(|_, cx| view.update(cx, |app, cx| app.run_batch(dir.path().into(), false, cx)));
    settle(cx);
    assert_eq!(
        pico::files::open(&dir.path().join("page-Pico.png"))
            .unwrap()
            .pixels[(8, 5)]
            .0,
        [88, 22, 155, 255]
    );
}

#[gpui::test]
fn mixed_original_cleanup_and_conversion_resume_independently(cx: &mut TestAppContext) {
    use crate::ui::batch::BatchCommand as B;
    use pico::files::{self, Format};
    let (view, cx) = editor(cx);
    let source = tempfile::tempdir().unwrap();
    let copies = tempfile::tempdir().unwrap();
    let converted = tempfile::tempdir().unwrap();
    let data = RgbaImage::from_fn(180, 90, |x, y| Rgba([x as u8, 22, y as u8, 255]));
    for name in ["a.jpg", "b.png", "c.webp"] {
        pico::edit::flatten(&data, [255; 3])
            .save(source.path().join(name))
            .unwrap();
    }
    let bad = source.path().join("d.png");
    std::fs::write(&bad, b"broken").unwrap();
    invoke(cx, A::Batch(B::Clean(true)));
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![source.path().into()], cx)));
    settle(cx);
    invoke(cx, A::Batch(B::Clean(false)));
    invoke(cx, A::Batch(B::Format(Format::Png)));
    invoke(cx, A::Batch(B::Side(Some(20))));
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.run_batch(converted.path().into(), false, cx)
        })
    });
    settle(cx);
    invoke(cx, A::Batch(B::Clean(true)));
    invoke(cx, A::Batch(B::Proof(0)));
    cx.update(|w, cx| w.draw(cx).clear(cx));
    invoke(cx, A::Batch(B::Back));
    cx.update(|_, cx| view.update(cx, |app, cx| app.run_batch(copies.path().into(), false, cx)));
    settle(cx);
    assert_eq!(std::fs::read_dir(copies.path()).unwrap().count(), 3);
    data.save(&bad).unwrap();
    invoke(cx, A::Batch(B::Reverse));
    for cmd in [B::Resume, B::Clean(false), B::Resume] {
        invoke(cx, A::Batch(cmd))
    }
    for dir in [&converted, &copies] {
        assert_eq!(dir.path().read_dir().unwrap().count(), 4);
    }
    for (n, ext) in [("a", "jpg"), ("b", "png"), ("c", "webp"), ("d", "png")] {
        let read = |path: std::path::PathBuf| files::open(&path).unwrap().pixels;
        assert_eq!(
            read(converted.path().join(format!("{n}-Pico.png"))).dimensions(),
            (20, 10)
        );
        assert!(
            read(copies.path().join(format!("{n}-Pico.{ext}")))
                == read(source.path().join(format!("{n}.{ext}")))
        );
    }
}

#[gpui::test]
fn exact_width_for_mixed_queue_handles_small_portrait_and_wide_landscape(cx: &mut TestAppContext) {
    use crate::ui::batch::BatchCommand as B;
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path();
    for (name, w, h) in [("a", 32, 48), ("b", 192, 96)] {
        RgbaImage::from_pixel(w, h, Rgba([155, 82, 0, 255]))
            .save(src.join(format!("{name}.png")))
            .unwrap();
    }
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![src.to_owned()], cx)));
    settle(cx);
    invoke(cx, A::Batch(B::Axis(pico::batch::Axis::Width)));
    invoke(cx, A::Batch(B::Side(Some(80))));
    invoke(cx, A::Batch(B::Enlarge));
    cx.update(|_, cx| view.update(cx, |app, cx| app.run_batch(src.to_owned(), false, cx)));
    settle(cx);
    assert_eq!(
        image::image_dimensions(src.join("a-Pico.png")).unwrap(),
        (80, 120)
    );
    assert_eq!(
        image::image_dimensions(src.join("b-Pico.png")).unwrap(),
        (80, 40)
    );
}

#[gpui::test]
fn batch_comparison_copies_current_result_and_keeps_queue(cx: &mut TestAppContext) {
    use crate::ui::batch::{BatchCommand as B, View};
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    for (name, w, h) in [("a.png", 100, 50), ("b.png", 60, 120)] {
        RgbaImage::from_pixel(w, h, Rgba([72, 83, 91, 255]))
            .save(dir.path().join(name))
            .unwrap();
    }
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![dir.path().into()], cx)));
    settle(cx);
    invoke(cx, A::Batch(B::Side(Some(40))));
    invoke(cx, A::Batch(B::Proof(0)));
    settle(cx);
    invoke(cx, A::Batch(B::View(View::Pair)));
    cx.simulate_keystrokes("right");
    settle(cx);
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_keystrokes("space cmd-c");
    settle(cx);
    cx.update(|_, cx| {
        let item = cx.read_from_clipboard().unwrap();
        let gpui::ClipboardEntry::Image(data) = &item.entries[0] else {
            panic!()
        };
        assert_eq!(
            image::load_from_memory(&data.bytes)
                .unwrap()
                .into_rgba8()
                .dimensions(),
            (20, 40)
        );
    });
    cx.simulate_keystrokes("cmd-d");
    settle(cx);
    assert_eq!(cx.windows().len(), 2);
    invoke(cx, A::Batch(B::Back));
    assert!(cx.update(|_, cx| view.read(cx).batch.is_some()));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[gpui::test]
fn fixed_batch_canvas_accepts_tab_fields_and_custom_background(cx: &mut TestAppContext) {
    use crate::ui::batch::{BatchCommand as B, Number as N};
    let (view, cx) = editor(cx);
    let src = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    RgbaImage::from_pixel(120, 60, Rgba([90, 50, 10, 255]))
        .save(src.path().join("wide.png"))
        .unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![src.path().into()], cx)));
    settle(cx);
    use pico::sizing::{Mode as SizeMode, Sizing};
    let fixed = Sizing {
        mode: SizeMode::Contain,
        ..Sizing::new((20000, 20000))
    };
    invoke(cx, A::Batch(B::Fit(Some(fixed))));
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.run_batch(out.path().into(), false, cx);
            assert!(!app.batch.as_ref().unwrap().active());
        })
    });
    invoke(cx, A::Focus(Param::Batch(N::FitW)));
    cx.simulate_keystrokes("6 4 tab 8 0 enter");
    invoke(cx, A::Batch(B::Matte(Some([255; 3]))));
    invoke(cx, A::Focus(Param::BatchMatte));
    cx.simulate_keystrokes("e 3 1 enter");
    cx.update(|_, cx| view.update(cx, |app, cx| app.run_batch(out.path().into(), false, cx)));
    settle(cx);
    let result = image::open(out.path().join("wide-Pico.png"))
        .unwrap()
        .into_rgba8();
    assert_eq!(result.dimensions(), (64, 80));
    assert_eq!(result[(2, 2)].0, [238, 51, 17, 255]);
    assert_eq!(result[(32, 38)].0, [90, 50, 10, 255]);
}

#[gpui::test]
fn duplicate_review_preserves_files_order_and_completed_rows(cx: &mut TestAppContext) {
    use crate::ui::batch::{BatchCommand as B, Duplicates as D};
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let files: Vec<_> = (0..6)
        .map(|i| {
            let p = dir.path().join(format!("pic{i}.png"));
            RgbaImage::new([12, 14, 12, 15, 12, 14][i], 9)
                .save(&p)
                .unwrap();
            p
        })
        .collect();
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(files.clone(), cx)));
    settle(cx);
    cx.update(|_, cx| view.update(cx, |app, cx| app.run_batch(out.path().into(), false, cx)));
    settle(cx);
    invoke(cx, A::Batch(B::Page(5)));
    let check = |cx: &mut gpui::VisualTestContext, order: &[usize], page| {
        cx.update(|w, cx| {
            w.draw(cx).clear(cx);
            let state = view.read(cx).batch.as_ref().unwrap();
            assert_eq!(
                state.queue_snapshot(),
                (
                    order.iter().map(|i| files[*i].clone()).collect(),
                    page,
                    order.len()
                )
            )
        });
    };
    let action = |cx: &mut gpui::VisualTestContext, d| {
        invoke(cx, A::Batch(B::Duplicates(d)));
        settle(cx)
    };
    action(cx, D::Scan);
    invoke(cx, A::Batch(B::Clear));
    check(cx, &[0, 1, 2, 3, 4, 5], 5);
    cx.simulate_keystrokes("escape");
    action(cx, D::Apply);
    check(cx, &[0, 1, 2, 3, 4, 5], 5);
    action(cx, D::Scan);
    action(cx, D::Keep(0, 4));
    action(cx, D::Skip(1));
    action(cx, D::Apply);
    check(cx, &[1, 3, 4, 5], 3);
    action(cx, D::Undo);
    check(cx, &[0, 1, 2, 3, 4, 5], 5);
    action(cx, D::Scan);
    action(cx, D::Apply);
    check(cx, &[0, 1, 3], 2);
    invoke(cx, A::Batch(B::Reverse));
    action(cx, D::Undo);
    check(cx, &[3, 1, 0], 0);
    assert!(files.iter().all(|p| p.exists()));
    assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 6);
}

#[gpui::test]
fn batch_watermark_and_names_use_separate_fields_and_export_exact_preview(cx: &mut TestAppContext) {
    use crate::ui::batch::{BatchCommand as B, Number as N, Watermark as W};
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let src = dir.path().join("art.png");
    let pixels = RgbaImage::new(451, 288);
    pixels.save(&src).unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![src.clone()], cx)));
    settle(cx);
    invoke(cx, A::Batch(B::Rename));
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("印刷-{原名}");
    let mark = |cx: &mut VisualTestContext, w| invoke(cx, A::Batch(B::Watermark(w)));
    mark(cx, W::Edit);
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_input("Pico 图库");
    invoke(cx, A::Focus(Param::BatchStamp));
    cx.simulate_keystrokes("e 3 1 enter");
    mark(cx, W::Tile(true));
    invoke(cx, A::Focus(Param::Batch(N::StampAngle)));
    cx.simulate_keystrokes("- 2 5 enter");
    mark(cx, W::Done);
    cx.update(|_, cx| assert_eq!(view.read(cx).entry.text, "印刷-{原名}"));
    invoke(cx, A::Batch(B::Back));
    invoke(cx, A::Batch(B::Open));
    mark(cx, W::Edit);
    cx.update(|_, cx| assert_eq!(view.read(cx).entry.text, "Pico 图库"));
    invoke(cx, A::Batch(B::Proof(0)));
    settle(cx);
    invoke(cx, A::Batch(B::Back));
    let process = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| view.update(cx, |app, cx| app.run_batch(out.path().into(), false, cx)));
        settle(cx);
    };
    process(cx);
    let stamp = pico::stamp::Stamp {
        text: "Pico 图库".into(),
        color: [238, 51, 17],
        tile: true,
        angle: -25,
        ..Default::default()
    };
    let actual = pico::files::open(&out.path().join("印刷-art.png")).unwrap();
    assert_eq!(*actual.pixels, stamp.apply(&pixels).unwrap());
    assert!(actual.pixels.pixels().any(|p| p[3] > 0));
    mark(cx, W::Logo);
    cx.simulate_path_prompt_response(|_| Some(vec!["assets/beacon.svg".into()]));
    settle(cx);
    let out2 = tempfile::tempdir().unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.run_batch(out2.path().into(), false, cx)));
    settle(cx);
    let other = pico::files::open(&out2.path().join("印刷-art.png")).unwrap();
    assert_ne!(actual.pixels, other.pixels);
    assert!(other.pixels.pixels().any(|p| p[3] > 0));
    mark(cx, W::Text);
    cx.update(|_, cx| assert_eq!(view.read(cx).entry.text, "Pico 图库"));
    mark(cx, W::Done);
    cx.update(|_, cx| assert_eq!(view.read(cx).entry.text, "印刷-{原名}"));
    assert_eq!(*pico::files::open(&src).unwrap().pixels, pixels)
}

#[gpui::test]
fn moving_batch_stamp_tracks_last_page_and_actual_export(cx: &mut TestAppContext) {
    use crate::ui::batch::{BatchCommand as B, Watermark as W};
    use gpui::MouseButton::Left;
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    for (name, w, h) in [("a", 600, 300), ("b", 300, 600)] {
        RgbaImage::new(w, h)
            .save(dir.path().join(format!("{name}.png")))
            .unwrap();
    }
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![dir.path().into()], cx)));
    settle(cx);
    invoke(cx, A::Batch(B::Watermark(W::Edit)));
    let draw = |cx: &mut VisualTestContext| cx.update(|w, cx| w.draw(cx).clear(cx));
    draw(cx);
    cx.simulate_input("样图");
    draw(cx);
    invoke(cx, A::Batch(B::Page(1)));
    draw(cx);
    cx.simulate_keystrokes("cmd-a");
    invoke(cx, A::Batch(B::Watermark(W::Color([222, 60, 30]))));
    for _ in 0..3 {
        settle(cx);
        draw(cx)
    }
    let read = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| view.read(cx).batch.as_ref().unwrap().stamp_sample())
    };
    let (r, dim) = read(cx);
    assert_eq!(dim, (300, 600));
    let center = r.center();
    let target = r.origin + gpui::point(r.size.width * 0.19, r.size.height * 0.14);
    cx.simulate_click(center, Default::default());
    settle(cx);
    draw(cx);
    cx.simulate_mouse_down(center, Left, Default::default());
    cx.simulate_mouse_move(target, Some(Left), Default::default());
    cx.simulate_mouse_up(target, Left, Default::default());
    settle(cx);
    draw(cx);
    invoke(cx, A::Batch(B::Page(0)));
    draw(cx);
    settle(cx);
    draw(cx);
    assert_eq!(read(cx).1, (600, 300));
    cx.update(|_, cx| view.update(cx, |app, cx| app.run_batch(out.path().into(), false, cx)));
    settle(cx);
    for name in ["a", "b"] {
        let result = pico::files::open(&out.path().join(format!("{name}-Pico.png"))).unwrap();
        let (w, h) = result.pixels.dimensions();
        let mut n = 0;
        for (x, y, p) in result.pixels.enumerate_pixels() {
            if p[3] > 0 {
                assert!(x < w / 2 && y < h / 2, "{x},{y}");
                n += 1;
            }
        }
        assert!(n > 50);
    }
}

#[gpui::test]
fn vector_paste_batch_export_and_return_to_previous_queue_settings(cx: &mut TestAppContext) {
    use crate::ui::batch::{BatchCommand as B, Number};
    let (view, cx) = editor(cx);
    let src = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let input = src.path().join("icon.svg");
    let previous = src.path().join("old.svg");
    std::fs::write(&input,br#"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="45"><circle cx="25" cy="15" r="8" fill="red"/></svg>"#).unwrap();
    std::fs::write(&previous,br#"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="80"><rect width="120" height="80" fill="red"/></svg>"#).unwrap();
    let open = |cx: &mut VisualTestContext, path: &std::path::Path| {
        let source = pico::files::open(path).unwrap();
        cx.update(|_, cx| {
            view.update(cx, |app, cx| {
                app.doc = Some(Document::new(None, "test.svg".into(), source.clone()));
                app.set_base_and_original(tasks::texture(&source.pixels), cx)
            })
        });
    };
    open(cx, &previous);
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![input.clone()], cx)));
    settle(cx);
    invoke(cx, A::Batch(B::Side(Some(32))));
    invoke(cx, A::Batch(B::Back));
    invoke(cx, A::VectorMode);
    settle(cx);
    invoke(cx, A::Color([61, 73, 85]));
    settle(cx);
    invoke(cx, A::CopyAdjustment(None));
    invoke(cx, A::Reset);
    open(cx, &input);
    invoke(cx, A::PasteAdjustment);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let p = &app.preview.as_ref().unwrap().image;
        assert!(p.svg.is_some());
        assert_eq!(p.pixels[(25, 15)].0, [61, 73, 85, 255]);
        assert_eq!(p.pixels[(0, 0)][3], 0);
        assert_eq!(app.target(), [61, 73, 85]);
    });
    invoke(cx, A::Batch(B::Vector));
    cx.update(|_, cx| view.update(cx, |app, cx| app.run_batch(out.path().into(), false, cx)));
    settle(cx);
    let result = pico::files::open(&out.path().join("icon-Pico.svg")).unwrap();
    assert_eq!(result.pixels.dimensions(), (80, 45));
    assert_eq!(result.pixels[(25, 15)].0, [61, 73, 85, 255]);
    assert!(!String::from_utf8_lossy(result.svg.as_ref().unwrap()).contains("<image"));
    invoke(cx, A::Batch(B::Back));
    invoke(cx, A::Batch(B::Open));
    cx.update(|_, cx| assert_eq!(view.read(cx).value_text(Param::Batch(Number::Edge)), "32"));
}

#[gpui::test]
fn watermark_fields_match_clipboard_and_retry_number(cx: &mut TestAppContext) {
    use crate::ui::batch::{BatchCommand as B, Watermark as W};
    let (view, cx) = editor(cx);
    let root = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let pixels = RgbaImage::new(450, 300);
    for n in ["A", "C"] {
        pixels.save(root.path().join(format!("{n}.png"))).unwrap();
    }
    let broken = root.path().join("B.png");
    std::fs::write(&broken, b"invalid").unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![root.path().into()], cx)));
    settle(cx);
    let draw = |cx: &mut VisualTestContext| cx.update(|w, cx| w.draw(cx).clear(cx));
    for w in [W::Edit, W::Fields, W::Insert("{序号}"), W::Insert("{原名}")] {
        invoke(cx, A::Batch(B::Watermark(w)));
        draw(cx);
    }
    invoke(cx, A::Batch(B::Page(2)));
    for _ in 0..4 {
        draw(cx);
        settle(cx)
    }
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.entry.text, "{序号}{原名}");
        assert_eq!(app.batch.as_ref().unwrap().stamp_sample().1, (450, 300));
    });
    let want = |name: &str| {
        pico::stamp::Stamp {
            text: name.into(),
            ..Default::default()
        }
        .apply(&pixels)
        .unwrap()
    };
    invoke(cx, A::Batch(B::Proof(2)));
    settle(cx);
    cx.simulate_keystrokes("cmd-c");
    settle(cx);
    cx.update(|_, cx| {
        let item = cx.read_from_clipboard().unwrap();
        let gpui::ClipboardEntry::Image(data) = &item.entries[0] else {
            panic!()
        };
        assert!(image::load_from_memory(&data.bytes).unwrap().into_rgba8() == want("003C"));
    });
    invoke(cx, A::Batch(B::Back));
    invoke(cx, A::Batch(B::Watermark(W::Done)));
    cx.update(|_, cx| view.update(cx, |app, cx| app.run_batch(out.path().into(), false, cx)));
    settle(cx);
    assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 2);
    pixels.save(&broken).unwrap();
    invoke(cx, A::Batch(B::Resume));
    settle(cx);
    assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 3);
    for (i, name) in ["A", "B", "C"].into_iter().enumerate() {
        let actual = pico::files::open(&out.path().join(format!("{name}-Pico.png"))).unwrap();
        assert!(*actual.pixels == want(&format!("00{}{name}", i + 1)));
    }
}

#[gpui::test]
fn capped_png_queue_skips_oversize_without_writing_then_resumes(cx: &mut TestAppContext) {
    use crate::ui::batch::{BatchCommand as B, Number as N};
    use pico::{files::Format, indexed::PngMode};
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let source = dir.path().join("noisy.png");
    RgbaImage::from_fn(201, 129, |x, y| {
        Rgba([
            (x * y) as u8,
            (31 * x + y) as u8,
            (199 * x + y * 27) as u8,
            255,
        ])
    })
    .save(&source)
    .unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![source], cx)));
    settle(cx);
    invoke(cx, A::Batch(B::Format(Format::Png)));
    invoke(cx, A::Batch(B::Png(PngMode::Indexed)));
    invoke(cx, A::Focus(Param::Batch(N::Limit)));
    cx.simulate_keystrokes("1 enter");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.run_batch(out.path().to_owned(), false, cx)
        })
    });
    settle(cx);
    assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 0);
    invoke(cx, A::Batch(B::Shrink));
    invoke(cx, A::Batch(B::Resume));
    settle(cx);
    let path = out.path().join("noisy-Pico.png");
    assert!(path.metadata().unwrap().len() <= 1024);
    let output = pico::files::open(&path).unwrap();
    assert!(output.pixels.width() < 201);
}

#[gpui::test]
fn importing_folders_keeps_tree_and_handles_same_name_during_retry(cx: &mut TestAppContext) {
    use crate::ui::batch::BatchCommand as B;
    use std::fs;
    let (view, cx) = editor(cx);
    let source = tempfile::tempdir().unwrap();
    let root = source.path().join("插图");
    let out = tempfile::tempdir().unwrap();
    for dir in ["卷2", "卷10"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    let input = root.join("卷2/1.png");
    let bad = root.join("卷10/1.png");
    let img = RgbaImage::from_pixel(5, 7, Rgba([91, 77, 145, 255]));
    img.save(&input).unwrap();
    fs::write(&bad, b"broken").unwrap();
    invoke(cx, A::Batch(B::Folders));
    cx.simulate_path_prompt_response(|opts| {
        assert!(opts.directories && !opts.files && opts.multiple);
        Some(vec![root.clone()])
    });
    settle(cx);
    cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        assert_eq!(
            view.read(cx).batch.as_ref().unwrap().queue_snapshot().0,
            vec![input.clone(), bad.clone()]
        );
    });
    invoke(cx, A::Batch(B::Start));
    cx.simulate_path_prompt_response(|_| Some(vec![out.path().to_owned()]));
    settle(cx);
    let first = out.path().join("插图/卷2/1-Pico.png");
    let second = out.path().join("插图/卷10/1-Pico.png");
    assert!(first.exists() && !second.exists());
    fs::copy(input, &bad).unwrap();
    invoke(cx, A::Batch(B::Resume));
    settle(cx);
    assert!(second.exists());
    assert_eq!(fs::read_dir(first.parent().unwrap()).unwrap().count(), 1);
    let flat = tempfile::tempdir().unwrap();
    invoke(cx, A::Batch(B::Flatten));
    invoke(cx, A::Batch(B::Start));
    cx.simulate_path_prompt_response(|_| Some(vec![flat.path().to_owned()]));
    settle(cx);
    for name in ["1-Pico.png", "1-Pico-2.png"] {
        assert_eq!(
            *pico::files::open(&flat.path().join(name)).unwrap().pixels,
            img
        );
    }
    invoke(cx, A::Batch(B::Flatten));
    invoke(cx, A::Batch(B::Clean(true)));
    let clean = tempfile::tempdir().unwrap();
    invoke(cx, A::Batch(B::Start));
    cx.simulate_path_prompt_response(|_| Some(vec![clean.path().to_owned()]));
    settle(cx);
    assert!(clean.path().join("插图/卷10/1-Pico.png").exists());
}

#[gpui::test]
fn stopping_directory_import_keeps_preexisting_rows(cx: &mut TestAppContext) {
    use crate::ui::batch::BatchCommand as B;
    let (view, cx) = editor(cx);
    let source = tempfile::tempdir().unwrap();
    let first = source.path().join("1.png");
    RgbaImage::new(8, 9).save(&first).unwrap();
    std::fs::copy(&first, source.path().join("2.png")).unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![first.clone()], cx)));
    settle(cx);
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.add_folders(vec![source.path().into()], cx);
            app.batch_command(B::Stop, cx);
        })
    });
    settle(cx);
    cx.update(|_, cx| {
        let state = view.read(cx).batch.as_ref().unwrap();
        assert!(!state.active());
        assert_eq!(state.queue_snapshot().0, vec![first]);
    });
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn local_font_search_never_overwrites_batch_watermark(cx: &mut TestAppContext) {
    use crate::ui::batch::{BatchCommand as B, Watermark as W};
    let (view, cx) = editor(cx);
    let tmp = tempfile::tempdir().unwrap();
    let photo = tmp.path().join("test.png");
    let art = RgbaImage::from_pixel(512, 256, Rgba([221, 221, 221, 255]));
    art.save(&photo).unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![photo], cx)));
    settle(cx);
    invoke(cx, A::Batch(B::Watermark(W::Edit)));
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_input("Pico 字体");
    invoke(cx, A::Fonts);
    settle(cx);
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_input("Menlo");
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.entry.text, "Pico 字体");
        assert_eq!(app.batch.as_ref().unwrap().watermark_font(), "Menlo");
    });
    invoke(cx, A::Batch(B::Watermark(W::Done)));
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.run_batch(tmp.path().to_owned(), false, cx)
        })
    });
    settle(cx);
    let expected = pico::stamp::Stamp {
        family: "Menlo".into(),
        text: "Pico 字体".into(),
        ..Default::default()
    }
    .apply(&art)
    .unwrap();
    assert!(
        *pico::files::open(&tmp.path().join("test-Pico.png"))
            .unwrap()
            .pixels
            == expected
    );
}

#[gpui::test]
fn cover_template_pastes_as_editable_rectangles_and_batches_without_committing(
    cx: &mut TestAppContext,
) {
    use crate::ui::batch::BatchCommand as B;
    use pico::edit::Rect;
    let (view, cx) = editor(cx);
    let areas = [
        Rect {
            x: 0,
            y: 0,
            w: 12,
            h: 8,
        },
        Rect {
            x: 50,
            y: 38,
            w: 60,
            h: 42,
        },
    ];
    invoke(cx, A::Tool(Tool::Region));
    invoke(cx, A::Paint(crate::Treatment::Cover));
    invoke(cx, A::Color([1, 2, 3]));
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            for area in areas {
                app.settings.new_region(area);
            }
            app.changed(cx);
        })
    });
    settle(cx);
    invoke(cx, A::CopyAdjustment(None));
    cx.simulate_keystrokes("escape");
    invoke(cx, A::PasteAdjustment);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.regions.others, areas[..1]);
        assert_eq!(app.settings.rect, areas[1]);
        assert_eq!(app.settings.target, [1, 2, 3]);
    });
    let source = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    for w in [120, 121] {
        RgbaImage::from_pixel(w, 80, Rgba([11, 22, 33, 0]))
            .save(source.path().join(format!("item{w}.png")))
            .unwrap();
    }
    invoke(cx, A::Batch(B::FixedCover));
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![source.path().into()], cx)));
    settle(cx);
    cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        view.update(cx, |app, cx| app.run_batch(out.path().into(), false, cx))
    });
    settle(cx);
    let saved = pico::files::open(&out.path().join("item120-Pico.png")).unwrap();
    assert_eq!(saved.pixels[(60, 40)].0, [1, 2, 3, 255]);
    assert_eq!(saved.pixels[(0, 0)].0, [1, 2, 3, 255]);
    assert_eq!(saved.pixels[(40, 40)][3], 0);
    assert!(!out.path().join("item121-Pico.png").exists());
    invoke(cx, A::Batch(B::Back));
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.doc.as_ref().unwrap().past.is_empty());
        assert_eq!(app.tool, Tool::Region);
        assert!(app.pending.is_some());
    });
}

#[gpui::test]
fn grid_framing_follows_input_to_new_position_and_is_used_in_output(cx: &mut TestAppContext) {
    use crate::ui::batch::{BatchCommand as B, Mode, Number as N};
    use gpui::{MouseButton::Left, point, px};
    use pico::collage::Layout;
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.png");
    let b = dir.path().join("b.png");
    RgbaImage::from_fn(200, 100, |x, _| Rgba([x as u8, 0, 0, 255]))
        .save(&a)
        .unwrap();
    RgbaImage::from_pixel(100, 200, Rgba([20, 40, 60, 255]))
        .save(&b)
        .unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![a.clone(), b.clone()], cx)));
    settle(cx);
    for cmd in [
        B::Mode(Mode::Join),
        B::Layout(Layout::Grid),
        B::Fill(true),
        B::Edge(Some(100)),
    ] {
        invoke(cx, A::Batch(cmd));
    }
    settle(cx);
    cx.simulate_resize(gpui::size(px(1070.), px(690.)));
    let (start, scale) = cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        let batch = view.read(cx).batch.as_ref().unwrap();
        let (origin, scale) = batch
            .grid_projection()
            .unwrap_or_else(|| panic!("sheet {:?}", batch.sheet()));
        assert_eq!(batch.sheet().unwrap().tiles[0].crop.unwrap().x, 50);
        (origin + point(px(50. * scale), px(50. * scale)), scale)
    });
    let end = start + point(px(35. * scale), px(20. * scale));
    let m = Default::default();
    cx.simulate_mouse_down(start, Left, m);
    cx.simulate_mouse_move(end, Left, m);
    cx.simulate_mouse_up(end, Left, m);
    invoke(cx, A::Batch(B::Move(0, 1)));
    cx.update(|_, cx| {
        let sheet = view.read(cx).batch.as_ref().unwrap().sheet().unwrap();
        assert_eq!(sheet.tiles[1].crop.unwrap().x, 15);
        let pixels = sheet.render(&[b, a], |_| true).unwrap().pixels;
        for (x, y, p) in pixels.enumerate_pixels() {
            let expected = if x < 100 {
                [20, 40, 60, 255]
            } else {
                [(x - 85) as u8, 0, 0, 255]
            };
            assert_eq!(p.0, expected, "({x},{y})");
        }
    });
    for cmd in [
        B::Layout(Layout::Justified),
        B::Edge(Some(1280)),
        B::Layout(Layout::Grid),
        B::CenterTiles,
    ] {
        invoke(cx, A::Batch(cmd));
    }
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.value_text(Param::Batch(N::Width)), "100");
        assert_eq!(
            app.batch.as_ref().unwrap().sheet().unwrap().tiles[1]
                .crop
                .unwrap()
                .x,
            50
        );
    });
}

#[gpui::test]
fn custom_frame_delay_follows_reorder_and_bounce_resumes_backwards(cx: &mut TestAppContext) {
    use crate::ui::batch::{BatchCommand as B, Mode, Number as N, motion::Action as M};
    use pico::{
        animation::Play,
        frames::{Input, open},
    };
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    for i in 1..=4 {
        RgbaImage::from_pixel(64, 32, Rgba([i * 50, 10, 20, 255]))
            .save(dir.path().join(format!("{i}.png")))
            .unwrap();
    }
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![dir.path().into()], cx)));
    settle(cx);
    let cmd = |cx: &mut VisualTestContext, b| invoke(cx, A::Batch(b));
    let state = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| view.read(cx).batch.as_ref().unwrap().playback())
    };
    let field = |cx: &mut VisualTestContext, n| invoke(cx, A::Focus(Param::Batch(n)));
    cmd(cx, B::Mode(Mode::Motion));
    cmd(cx, B::Motion(M::Play(Play::Bounce)));
    field(cx, N::Delay);
    cx.simulate_keystrokes("1 0 0 enter space");
    settle(cx);
    assert_eq!(state(cx), (1, true));
    field(cx, N::FrameDelay);
    settle(cx);
    assert_eq!(state(cx), (1, false));
    cx.simulate_keystrokes("3 0 0 enter");
    cmd(cx, B::Move(1, 2));
    assert_eq!(state(cx), (2, false));
    cmd(cx, B::Page(0));
    cx.simulate_keystrokes("space");
    for i in [1, 2, 2, 2, 3, 2] {
        settle(cx);
        assert_eq!(state(cx), (i, true));
    }
    cx.simulate_keystrokes("space");
    settle(cx);
    assert_eq!(state(cx), (2, false));
    cx.simulate_keystrokes("space");
    for i in [2, 2, 1, 0] {
        settle(cx);
        assert_eq!(state(cx), (i, true));
    }
    field(cx, N::Delay);
    cx.simulate_keystrokes("8 0 enter");
    field(cx, N::FrameDelay);
    cx.simulate_keystrokes("9 0 0 enter");
    cmd(cx, B::Motion(M::Inherit));
    cmd(cx, B::Start);
    let path = dir.path().join("frames.gif");
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    settle(cx);
    let Input::Frames(seq) = open(&path).unwrap() else {
        panic!()
    };
    assert_eq!(seq.count(), 6);
    for (i, r) in [50, 150, 100, 200, 100, 150].into_iter().enumerate() {
        let frame = seq.get(i + 1).unwrap();
        assert_eq!(frame.image[(0, 0)][0], r);
        assert_eq!(frame.milliseconds, if r == 100 { 300. } else { 80. });
    }
    cmd(cx, B::Motion(M::ResetTiming));
    cmd(cx, B::Page(2));
    cx.update(|_, cx| assert_eq!(view.read(cx).value_text(Param::Batch(N::FrameDelay)), "80"));
}

#[gpui::test]
fn paused_motion_prefers_detail_and_never_shows_another_frame(cx: &mut TestAppContext) {
    use crate::ui::batch::{BatchCommand as B, Mode};
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    for w in [512, 800] {
        RgbaImage::from_pixel(w, 80, Rgba([70, 80, 90, 130]))
            .save(dir.path().join(format!("{w}.png")))
            .unwrap();
    }
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![dir.path().into()], cx)));
    settle(cx);
    invoke(cx, A::Batch(B::Mode(Mode::Motion)));
    settle(cx);
    let detail = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| view.read(cx).batch.as_ref().unwrap().paused_detail())
    };
    assert_eq!(detail(cx), Some((512, 80)));
    cx.simulate_keystrokes("space");
    assert_eq!(detail(cx), None);
    for _ in 0..3 {
        settle(cx);
    }
    cx.simulate_keystrokes("space");
    settle(cx);
    assert_eq!(detail(cx), Some((800, 80)));
    invoke(cx, A::Batch(B::Clear));
    assert_eq!(detail(cx), None);
}

#[gpui::test]
fn similar_review_is_opt_in_and_preserves_one_per_group(cx: &mut TestAppContext) {
    use crate::ui::batch::{BatchCommand as B, Duplicates as D};
    let (view, cx) = editor(cx);
    let folder = tempfile::tempdir().unwrap();
    let paths = [(200, 100), (128, 200), (160, 100), (64, 100), (64, 200)]
        .into_iter()
        .enumerate()
        .map(|(i, (w, c))| {
            let p = folder.path().join(format!("file-{i}.png"));
            RgbaImage::from_fn(w, w, |x, _| {
                Rgba([c, if x < w / 2 { 110 } else { 65 }, 210, 255])
            })
            .save(&p)
            .unwrap();
            p
        })
        .collect::<Vec<_>>();
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(paths.clone(), cx)));
    settle(cx);
    let go = |cx: &mut VisualTestContext, a| {
        invoke(cx, A::Batch(B::Duplicates(a)));
        settle(cx);
        cx.update(|w, cx| {
            w.draw(cx).clear(cx);
            view.read(cx).batch.as_ref().unwrap().pair_review()
        })
    };
    let queue = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| view.read(cx).batch.as_ref().unwrap().queue_snapshot().0)
    };
    assert_eq!(go(cx, D::Similar), Some(([0, 2], 0)));
    let area = |cx: &mut VisualTestContext, slot| {
        cx.update(|w, cx| {
            w.draw(cx).clear(cx);
            view.read(cx).batch.as_ref().unwrap().comparison_area(slot)
        })
    };
    let left = area(cx, 0).0;
    let right = area(cx, 1).0;
    cx.simulate_click(left.center(), Default::default());
    let (zoomed, on) = area(cx, 1);
    assert!(on);
    assert_eq!(zoomed.size.width, right.size.width * 4.);
    cx.simulate_click(right.center(), Default::default());
    assert!(!area(cx, 0).1);
    cx.simulate_keystrokes("right");
    settle(cx);
    assert_eq!(go(cx, D::Apply), Some(([0, 3], 0)));
    cx.simulate_keystrokes("left");
    settle(cx);
    assert_eq!(go(cx, D::Apply), Some(([0, 2], 0)));
    assert_eq!(go(cx, D::Mark(4)), Some(([0, 2], 0)));
    assert_eq!(go(cx, D::Mark(2)), Some(([0, 2], 1)));
    assert_eq!(go(cx, D::Pair(1)), Some(([0, 3], 1)));
    assert_eq!(go(cx, D::Mark(3)), Some(([0, 3], 2)));
    assert_eq!(go(cx, D::Mark(0)), Some(([0, 3], 2)));
    assert_eq!(go(cx, D::Pair(2)), Some(([1, 4], 2)));
    assert_eq!(go(cx, D::Mark(1)), Some(([1, 4], 3)));
    assert_eq!(go(cx, D::Mark(4)), Some(([1, 4], 3)));
    assert_eq!(go(cx, D::Mark(1)), Some(([1, 4], 2)));
    assert_eq!(go(cx, D::Apply), None);
    assert_eq!(
        queue(cx),
        [paths[0].clone(), paths[1].clone(), paths[4].clone()]
    );
    assert!(paths.iter().all(|p| p.exists()));
    go(cx, D::Undo);
    assert_eq!(queue(cx), paths);
    go(cx, D::Similar);
    go(cx, D::Mark(0));
    cx.simulate_keystrokes("escape");
    assert_eq!(go(cx, D::Apply), None);
    assert_eq!(queue(cx), paths);
}

#[gpui::test]
fn batch_auto_margins_reuses_threshold_and_not_sample_bounds(cx: &mut TestAppContext) {
    use crate::ui::batch::{BatchCommand as B, Number as N};
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Crop));
    invoke(cx, A::AutoTrim(true));
    settle(cx);
    invoke(cx, A::Focus(Param::TrimThreshold));
    cx.simulate_keystrokes("1 4 enter");
    invoke(cx, A::Focus(Param::TrimMargin));
    cx.simulate_keystrokes("3 enter");
    invoke(cx, A::Batch(B::TrimSample));
    settle(cx);
    cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        let app = view.read(cx);
        assert_eq!(app.value_text(Param::Batch(N::TrimColor)), "14");
        assert_eq!(app.value_text(Param::Batch(N::TrimMargin)), "3");
    });
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("sample.png");
    RgbaImage::from_fn(200, 80, |x, y| {
        if (11..31).contains(&x) && (32..52).contains(&y) {
            Rgba([240, 45, 39, 255])
        } else if (x, y) == (1, 1) {
            Rgba([11, 11, 11, 255])
        } else {
            Rgba([0, 0, 0, 255])
        }
    })
    .save(&file)
    .unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![file], cx)));
    settle(cx);
    cx.update(|_, cx| view.update(cx, |app, cx| app.run_batch(dir.path().into(), false, cx)));
    settle(cx);
    let result = pico::files::open(&dir.path().join("sample-Pico.png")).unwrap();
    assert_eq!(result.pixels.dimensions(), (26, 26));
    invoke(cx, A::Batch(B::Back));
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.size(), (120, 80));
        assert_eq!(app.settings.rect.w, 7);
    });
}
