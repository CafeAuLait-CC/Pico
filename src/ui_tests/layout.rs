use super::*;

#[gpui::test]
fn width_input_keeps_numeric_shortcuts_local(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("3");
    invoke(cx, A::Focus(Param::Width));
    cx.simulate_keystrokes("6 0 tab");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Size);
        assert_eq!(app.settings.sizing.size, (60, 40));
        assert_eq!(app.field.as_ref().unwrap().param, Param::Height);
    });
    cx.simulate_keystrokes("1 2 escape enter");
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).size(), (60, 40)));
}

#[gpui::test]
fn crop_with_mouse_and_nudge(cx: &mut TestAppContext) {
    use gpui::{Modifiers, MouseButton::Left};
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("2");
    let a = position(cx, &view, 10., 12.);
    let b = position(cx, &view, 39., 51.);
    let m = Modifiers::default();
    cx.simulate_mouse_down(a, Left, m);
    cx.simulate_mouse_move(b, Left, m);
    cx.simulate_mouse_up(b, Left, m);
    cx.simulate_keystrokes("shift-right up");
    cx.update(|_, cx| {
        let r = view.read(cx).settings.rect;
        assert_eq!((r.x, r.y, r.w, r.h), (20, 11, 30, 40));
    });
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).size(), (30, 40)));
}

#[gpui::test]
fn drag_avatar_then_apply_immediately(cx: &mut TestAppContext) {
    use gpui::MouseButton::Left;
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("3");
    invoke(cx, A::Preset(80, 80, true));
    settle(cx);
    let a = position(cx, &view, 40., 40.);
    let b = position(cx, &view, 60., 40.);
    let m = gpui::Modifiers::default();
    cx.simulate_mouse_down(a, Left, m);
    cx.simulate_mouse_move(b, Left, m);
    cx.simulate_mouse_up(b, Left, m);
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let doc = app.doc.as_ref().unwrap();
        let pix = &doc.current.image.pixels;
        assert_eq!(pix.dimensions(), (80, 80));
        assert_eq!(pix[(60, 40)], doc.original.pixels[(60, 40)]);
        assert_eq!(pix[(0, 0)][3], 0);
        assert_eq!(doc.past.len(), 1);
    });
}

#[gpui::test]
fn slice_export_leaves_original_and_numbering_alone(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Slices));
    let center = position(cx, &view, 60., 40.);
    cx.simulate_click(center, Default::default());
    let target = tempfile::tempdir().unwrap();
    cx.simulate_keystrokes("enter");
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|opts| {
        assert!(opts.directories && !opts.files);
        Some(vec![target.path().into()])
    });
    settle(cx);
    let folder = target.path().join("page-切片");
    assert!(folder.join("009.png").is_file());
    assert!(!folder.join("005.png").exists());
    assert_eq!(std::fs::read_dir(folder).unwrap().count(), 8);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(!app.dirty());
        assert_eq!(app.size(), (120, 80));
        assert!(app.busy.is_none());
    });
}

#[gpui::test]
fn print_units_rotate_round_and_commit_density(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Size));
    invoke(cx, A::Print(true));
    invoke(cx, A::SheetSize(250, 350));
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.sizing.size, (295, 413));
        assert_eq!(app.export.dpi, None);
    });
    invoke(cx, A::Portrait);
    invoke(cx, A::Resolution(150));
    invoke(cx, A::Focus(Param::MmW));
    cx.simulate_keystrokes("2 5 . 4 tab 1 2 . 7 tab 2 4 0 enter");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.sizing.size, (240, 120));
        assert_eq!(app.value_text(Param::MmW), "25.4");
    });
    invoke(cx, A::Tool(Tool::Export));
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.size(), (240, 120));
        assert_eq!(app.export.dpi, Some(240));
    });
    invoke(cx, A::Focus(Param::ExportDpi));
    cx.simulate_keystrokes("7 2 enter");
    invoke(cx, A::PreviewFile);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.size(), (240, 120));
        let data = &app
            .preview
            .as_ref()
            .unwrap()
            .exported
            .as_ref()
            .unwrap()
            .data;
        let reader = png::Decoder::new(std::io::Cursor::new(data))
            .read_info()
            .unwrap();
        assert_eq!(reader.info().pixel_dims.unwrap().xppu, 2835);
    });
}

#[gpui::test]
fn crop_drag_side_locked_custom_ratio_and_unlock(cx: &mut TestAppContext) {
    use gpui::{MouseButton::Left, point, px};
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Crop));
    invoke(cx, A::CustomRatio);
    invoke(cx, A::Focus(Param::RatioW));
    cx.simulate_keystrokes("4 tab 3 enter");
    let (a, b) = cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        let app = view.read(cx);
        let r = app.settings.rect;
        assert_eq!((r.w, r.h, r.x, r.y), (104, 78, 8, 1));
        let l = app.layout.get();
        let at = |x: f32| l.image.origin + point(px(x * l.scale), px(40. * l.scale));
        (at(112.), at(88.))
    });
    cx.simulate_mouse_down(a, Left, Default::default());
    cx.simulate_mouse_move(b, Left, Default::default());
    cx.simulate_mouse_up(b, Left, Default::default());
    cx.update(|_, cx| {
        let r = view.read(cx).settings.rect;
        assert_eq!((r.w, r.h, r.x, r.y), (80, 60, 8, 10));
    });
    invoke(cx, A::Ratio(0, 0));
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).size(), (80, 60)));
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn portrait_ratio_person_and_manual_adjustment(cx: &mut TestAppContext) {
    use pico::{crop::Portrait, edit::Rect};
    let (view, cx) = editor(cx);
    let faces = vec![
        Rect {
            x: 10,
            y: 22,
            w: 28,
            h: 32,
        },
        Rect {
            x: 80,
            y: 23,
            w: 20,
            h: 27,
        },
    ];
    cx.simulate_keystrokes("2");
    let p = Portrait::new((120, 80), faces).unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.frame_portrait(p, cx)));
    settle(cx);
    cx.update(|_, cx| {
        let s = &view.read(cx).settings;
        assert_eq!(s.rect.w, s.rect.h);
        assert!(s.rect.contains(16, 28));
    });
    invoke(cx, A::FrameFaces(1));
    invoke(cx, A::PhotoRatio);
    invoke(cx, A::Focus(Param::HeadSize));
    cx.simulate_keystrokes("6 0 enter");
    settle(cx);
    cx.update(|_, cx| {
        let s = &view.read(cx).settings;
        assert_eq!(s.rect.w * 7, s.rect.h * 5);
        assert!(s.rect.contains(85, 28));
        assert!(!s.rect.contains(16, 28));
    });
    invoke(cx, A::StopFraming);
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let (w, h) = app.size();
        assert_eq!(w * 7, h * 5);
        assert!(app.settings.people.is_none());
    });
}

#[gpui::test]
fn canvas_sides_tab_preview_and_undo(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Frame));
    invoke(cx, A::SplitSides);
    invoke(cx, A::Focus(Param::Side(0)));
    cx.simulate_keystrokes("3 tab 6 tab 1 tab 2 5 enter");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.pad, [3, 6, 1, 25]);
        let output = &app.preview.as_ref().unwrap().image.pixels;
        assert_eq!(output.dimensions(), (129, 106));
        assert_eq!(output[(63, 41)].0, [90, 60, 30, 255]);
    });
    cx.simulate_keystrokes("enter");
    settle(cx);
    invoke(cx, A::Undo);
    cx.update(|_, cx| assert!(!view.read(cx).dirty()));
    invoke(cx, A::CaptionSpace);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.settings.split_sides);
        assert_eq!(app.settings.pad, [4, 4, 4, 16]);
        assert_eq!(
            app.preview.as_ref().unwrap().image.pixels[(0, 0)].0,
            [255; 4]
        );
    });
}

#[gpui::test]
fn picker_samples_outline_and_new_margin(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Outline));
    settle(cx);
    invoke(cx, A::Color([243, 111, 45]));
    settle(cx);
    invoke(cx, A::PickTarget);
    let at = position(cx, &view, 0., 10.);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let p = app.probe(at).unwrap();
        assert_eq!(p.source[(p.x, p.y)].0, [243, 111, 45, 255]);
        assert_eq!(app.display_size(), (124, 84));
    });
    cx.simulate_click(at, Default::default());
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).settings.target, [243, 111, 45]));
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Frame);
        assert_eq!(app.size(), (124, 84));
    });
    invoke(cx, A::CaptionSpace);
    invoke(cx, A::Color([45, 60, 90]));
    settle(cx);
    invoke(cx, A::PickTarget);
    let at = position(cx, &view, 60., 93.);
    cx.simulate_click(at, Default::default());
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).settings.target, [45, 60, 90]));
}

#[gpui::test]
fn radial_gradient_uses_full_output_and_allows_sampling(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Frame));
    invoke(cx, A::CaptionSpace);
    invoke(cx, A::Gradient(true));
    invoke(cx, A::Pair([18, 34, 93], [230, 230, 230]));
    invoke(cx, A::SwapPair);
    invoke(cx, A::DuoEnd(true));
    invoke(cx, A::Color([34, 52, 180]));
    settle(cx);
    let at = position(cx, &view, 124., 93.);
    cx.simulate_click(at, Default::default());
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let g = app.settings.gradient;
        assert_eq!(g.start, [230; 3]);
        assert_eq!(g.end, [34, 52, 180]);
        assert!((g.center.0 - 124. / 127.).abs() < 0.0001);
        assert!((g.center.1 - 93. / 99.).abs() < 0.0001);
    });
    invoke(cx, A::Recenter);
    invoke(cx, A::PickTarget);
    let at = position(cx, &view, 64., 44.);
    cx.simulate_click(at, Default::default());
    settle(cx);
    cx.update(|_, cx| {
        let g = view.read(cx).settings.gradient;
        assert_eq!(g.center, (0.5, 0.5));
        assert_eq!(g.end, [90, 60, 30]);
    });
    invoke(cx, A::Transparent(true));
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(!app.settings.blend_bg);
        assert_eq!(app.preview.as_ref().unwrap().image.pixels[(0, 0)][3], 0);
    });
}

#[gpui::test]
fn crop_to_free_slices_and_copy_move_resize_save(cx: &mut TestAppContext) {
    use crate::ui::slices::SliceCommand as S;
    use gpui::MouseButton::Left;
    let (view, cx) = editor(cx);
    let drag = |cx: &mut gpui::VisualTestContext, (x, y), (u, v), nested| {
        let a = position(cx, &view, x, y);
        let b = position(cx, &view, u, v);
        let m = gpui::Modifiers {
            platform: nested,
            ..Default::default()
        };
        cx.simulate_mouse_down(a, Left, m);
        cx.simulate_mouse_move((a + b) / 2., Left, m);
        cx.simulate_mouse_move(b, Left, m);
        cx.simulate_mouse_up(b, Left, m);
    };
    cx.simulate_keystrokes("2");
    drag(cx, (5., 5.), (38., 36.), false);
    invoke(cx, A::Tool(Tool::Slices));
    settle(cx);
    let layout = |cx: &mut gpui::VisualTestContext| {
        cx.update(|_, cx| view.read(cx).settings.slices.areas.clone())
    };
    let first = crate::Rect {
        x: 5,
        y: 5,
        w: 34,
        h: 32,
    };
    assert_eq!(layout(cx), vec![first]);
    drag(cx, (50., 30.), (80., 60.), false);
    drag(cx, (80., 60.), (89., 65.), false);
    assert_eq!(layout(cx)[1].w, 40);
    cx.simulate_keystrokes("cmd-z");
    assert_eq!(layout(cx)[1].w, 31);
    cx.simulate_keystrokes("cmd-shift-z");
    assert_eq!(layout(cx)[1].h, 36);
    drag(cx, (57., 37.), (67., 47.), true);
    assert_eq!(layout(cx).len(), 3);
    cx.simulate_keystrokes("backspace");
    assert_eq!(layout(cx).len(), 2);
    cx.simulate_keystrokes("tab right");
    assert_eq!(layout(cx)[0].x, 6);
    cx.simulate_keystrokes("shift-tab cmd-c");
    settle(cx);
    cx.update(|_, cx| {
        let item = cx.read_from_clipboard().unwrap();
        let gpui::ClipboardEntry::Image(i) = &item.entries[0] else {
            panic!()
        };
        let out = image::load_from_memory(&i.bytes).unwrap().into_rgba8();
        assert_eq!(out.dimensions(), (40, 36));
        assert_eq!(out[(10, 10)].0, [90, 60, 30, 255]);
    });
    invoke(cx, A::Slices(S::Clone));
    assert_eq!(layout(cx)[2].w, 40);
    cx.simulate_keystrokes("cmd-z");
    invoke(cx, A::Focus(Param::CropW));
    cx.simulate_keystrokes("2 6 enter");
    assert_eq!(layout(cx)[1].w, 26);
    let dir = tempfile::tempdir().unwrap();
    cx.simulate_keystrokes("cmd-s");
    cx.simulate_path_prompt_response(|_| Some(vec![dir.path().into()]));
    settle(cx);
    let folder = dir.path().join("page-切片");
    assert_eq!(
        image::image_dimensions(folder.join("001.png")).unwrap(),
        (34, 32)
    );
    assert_eq!(
        image::image_dimensions(folder.join("002.png")).unwrap(),
        (26, 36)
    );
    assert!(!folder.join("003.png").exists());
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.size(), (120, 80));
        assert!(!app.dirty());
        assert_eq!(app.tool, Tool::Slices);
    });
}

#[gpui::test]
fn slice_layout_follows_unedited_document(cx: &mut TestAppContext) {
    use crate::ui::slices::SliceCommand as S;
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Crop));
    invoke(cx, A::Ratio(1, 1));
    invoke(cx, A::Tool(Tool::Slices));
    invoke(cx, A::Slices(S::Clone));
    let count = |cx: &mut gpui::VisualTestContext| {
        cx.update(|_, cx| view.read(cx).settings.slices.areas.len())
    };
    assert_eq!(count(cx), 2);
    cx.simulate_keystrokes("escape");
    assert_eq!(count(cx), 0);
    cx.simulate_keystrokes("cmd-z");
    assert_eq!(count(cx), 2);
    invoke(cx, A::Tool(Tool::Tone));
    invoke(cx, A::Tool(Tool::Slices));
    assert_eq!(count(cx), 2);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.selected_cut(), Some(app.settings.rect));
    });
    invoke(cx, A::Tool(Tool::Tone));
    invoke(cx, A::Negative);
    invoke(cx, A::Apply);
    settle(cx);
    assert_eq!(count(cx), 0);
}

#[gpui::test]
fn detect_and_regroup_sheet_preserves_manual_history_on_failure(cx: &mut TestAppContext) {
    use crate::ui::slices::SliceCommand as S;
    let (view, cx) = editor(cx);
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let image =
                pico::files::decode(include_bytes!("../../tests/data/sheet.svg").to_vec(), true)
                    .unwrap();
            app.doc = Some(Document::new(None, "图标.svg".into(), image.clone()));
            app.set_base_and_original(tasks::texture(&image.pixels), cx);
        })
    });
    invoke(cx, A::Tool(Tool::Slices));
    let cmd = |cx: &mut gpui::VisualTestContext, s| invoke(cx, A::Slices(s));
    let areas = |cx: &mut gpui::VisualTestContext| {
        cx.update(|_, cx| view.read(cx).settings.slices.areas.clone())
    };
    cmd(cx, S::Method(pico::slices::Method::Free));
    cmd(cx, S::Gaps);
    cmd(cx, S::Solid(true));
    invoke(cx, A::Focus(Param::CutGap));
    cx.simulate_keystrokes("1 8 enter");
    cmd(cx, S::Detect);
    settle(cx);
    let initial = areas(cx);
    assert_eq!(initial.len(), 7);
    cx.simulate_keystrokes("tab");
    cmd(cx, S::Merge);
    let merged = areas(cx);
    assert_eq!(merged.len(), 6);
    assert_eq!(merged[1].h, initial[2].y + initial[2].h - initial[1].y);
    assert_eq!(&merged[2..], &initial[3..]);
    cmd(cx, S::Solid(false));
    cmd(cx, S::Detect);
    settle(cx);
    assert_eq!(areas(cx), merged);
    cx.update(|_, cx| assert!(view.read(cx).error));
    cx.simulate_keystrokes("cmd-z");
    assert_eq!(areas(cx), initial);
    cmd(cx, S::Solid(true));
    invoke(cx, A::Focus(Param::CutGap));
    cx.simulate_keystrokes("2 2 enter");
    cmd(cx, S::Detect);
    settle(cx);
    assert_eq!(areas(cx), merged);
}

#[gpui::test]
fn proof_colors_never_change_edits_or_export(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Transparent(true));
    settle(cx);
    let revision = cx.update(|_, cx| view.read(cx).revision);
    invoke(cx, A::BackdropMenu);
    invoke(cx, A::Focus(Param::PreviewColor));
    cx.simulate_keystrokes("1 f enter");
    cx.update(|_, cx| assert!(view.read(cx).error && view.read(cx).backdrop_menu));
    cx.simulate_keystrokes("2 enter");
    cx.update(|_, cx| assert_eq!(view.read(cx).backdrop, Some(0x11ff22)));
    invoke(cx, A::BackdropMenu);
    invoke(cx, A::Focus(Param::PreviewColor));
    cx.simulate_keystrokes("f a 9 c 6 5");
    invoke(cx, A::CustomPreview);
    invoke(cx, A::BackdropMenu);
    cx.simulate_keystrokes("escape");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.backdrop, Some(0xfa9c65));
        assert_eq!(app.revision, revision);
        assert!(!app.backdrop_menu && app.pending.is_some() && app.field.is_none());
    });
    invoke(cx, A::Tool(Tool::Export));
    settle(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("transparent.png");
    invoke(cx, A::Save);
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    settle(cx);
    let result = image::open(path).unwrap().to_rgba8();
    assert_eq!(result[(0, 0)][3], 0);
    assert_eq!(result[(60, 40)].0, [90, 60, 30, 255]);
}

#[gpui::test]
fn proof_palette_captures_mouse_without_sampling(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::BackdropMenu);
    let at = position(cx, &view, 60., 40.);
    cx.simulate_click(at, Default::default());
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(!app.backdrop_menu && app.pending.is_none());
    });
    invoke(cx, A::BackdropMenu);
    let swatch = cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        let v = window.viewport_size();
        gpui::point(v.width - gpui::px(43.), v.height - gpui::px(112.))
    });
    cx.simulate_click(swatch, Default::default());
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(!app.backdrop_menu);
        assert_eq!(app.backdrop, Some(0x243352));
        assert!(app.pending.is_none());
    });
}

#[gpui::test]
fn free_rotation_keeps_level_angle_separate_and_snaps_around_center(cx: &mut TestAppContext) {
    use gpui::{Modifiers, MouseButton::Left};
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("9");
    invoke(cx, A::Focus(Param::Angle));
    cx.simulate_keystrokes("2 . 5 enter");
    settle(cx);
    invoke(cx, A::Rotate);
    settle(cx);
    let a = position(cx, &view, 90., 40.);
    let b = position(cx, &view, 45., 64.);
    let m = Modifiers {
        shift: true,
        ..Default::default()
    };
    cx.simulate_mouse_down(a, Left, m);
    cx.simulate_mouse_move(b, Left, m);
    cx.simulate_mouse_up(b, Left, m);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.correct.turn, 1200);
        assert_eq!(
            app.preview.as_ref().unwrap().image.pixels.dimensions(),
            (130, 144)
        );
    });
    cx.simulate_keystrokes("right shift-left");
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).settings.correct.turn, 1191));
    invoke(cx, A::Correct(false));
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).value_text(Param::Angle), "2.5"));
    invoke(cx, A::Rotate);
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).value_text(Param::Angle), "119.1"));
    invoke(cx, A::Focus(Param::Angle));
    cx.simulate_keystrokes("- 9 0 enter");
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.size(), (80, 120));
        assert_eq!(
            app.doc.as_ref().unwrap().current.image.pixels[(40, 59)].0,
            [90, 60, 30, 255]
        );
    });
}

#[gpui::test]
fn automatic_level_retains_failed_settings_and_can_be_cancelled(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Correct));
    invoke(cx, A::Focus(Param::Angle));
    cx.simulate_keystrokes("2 enter");
    settle(cx);
    invoke(cx, A::DetectSkew);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.error);
        assert_eq!(app.settings.correct.angle, 20);
    });
    invoke(cx, A::Reset);
    let src = pico::files::decode(
        include_bytes!("../../tests/data/receipt.svg").to_vec(),
        true,
    )
    .unwrap();
    let sample = src
        .edited(pico::edit::Edit::Warp(
            crate::Warp::Straighten(37, crate::BoundsMode::Expand),
            Default::default(),
        ))
        .unwrap();
    let original = sample.pixels.clone();
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.set_base_and_original(tasks::texture(&sample.pixels), cx);
            app.doc = Some(Document::new(None, "斜图.png".into(), sample));
        })
    });
    invoke(cx, A::Tool(Tool::Correct));
    invoke(cx, A::DetectSkew);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.correct.mode, crate::BoundsMode::Expand);
        assert!((app.settings.correct.angle + 37).abs() <= 2);
        assert!(app.pending.is_some());
    });
    invoke(cx, A::Reset);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(!app.dirty());
        assert!(Arc::ptr_eq(
            &app.doc.as_ref().unwrap().current.image.pixels,
            &original
        ));
    });
}

#[gpui::test]
fn selected_slices_preview_once_and_export_in_reverse(cx: &mut TestAppContext) {
    use crate::ui::slices::{Motion as M, SliceCommand as S};
    use pico::{
        animation::{Format, Play},
        frames::{Input, open},
    };
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Slices));
    invoke(cx, A::Slices(S::Grid(3, 1)));
    invoke(cx, A::Focus(Param::SliceGap));
    cx.simulate_keystrokes("3 tab 3 enter");
    let p = position(cx, &view, 10., 20.);
    cx.simulate_click(p, Default::default());
    invoke(cx, A::Slices(S::Output(true)));
    invoke(cx, A::Focus(Param::SliceDelay));
    cx.simulate_keystrokes("1 0 0 enter");
    for action in [
        M::Format(Format::WebP),
        M::Reverse,
        M::Play(Play::Once),
        M::Toggle,
    ] {
        invoke(cx, A::Slices(S::Motion(action)));
    }
    let playing =
        |cx: &mut VisualTestContext| cx.update(|_, cx| view.read(cx).settings.strip.playing());
    assert!(playing(cx));
    settle(cx);
    settle(cx);
    assert!(!playing(cx));
    let out = tempfile::tempdir().unwrap();
    let path = out.path().join("two.webp");
    cx.simulate_keystrokes("cmd-s");
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    settle(cx);
    let Input::Frames(seq) = open(&path).unwrap() else {
        panic!()
    };
    assert_eq!(seq.count(), 2);
    let first = seq.get(1).unwrap();
    assert_eq!(first.image.dimensions(), (36, 74));
    assert_eq!(first.milliseconds, 100.);
    assert_eq!(first.image[(18, 37)].0, [255; 4]);
    assert_eq!(seq.get(2).unwrap().image[(18, 37)].0, [90, 60, 30, 255]);
    cx.update(|_, cx| assert!(!view.read(cx).dirty()));
}

#[gpui::test]
fn escape_or_stop_during_folder_export_never_resets_the_selection(cx: &mut TestAppContext) {
    for a in [A::Reset, A::StopExport] {
        let (view, cx) = editor(cx);
        invoke(cx, A::Tool(Tool::Slices));
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().to_path_buf();
        cx.update(|window, cx| {
            view.update(cx, |app, cx| {
                app.settings.slices.skipped.insert(1);
                let plan = app.settings.slices.clone();
                let image = app.doc.as_ref().unwrap().current.image.pixels.clone();
                app.export_series(
                    8,
                    move |progress| plan.save_with_progress(&image, &folder, "photo.png", progress),
                    |_, _| panic!("unexpected success"),
                    cx,
                );
                assert!(app.progress.is_some());
                app.dispatch(a, window, cx);
            })
        });
        settle(cx);
        cx.update(|_, cx| {
            let app = view.read(cx);
            assert!(app.progress.is_none() && app.busy.is_none());
            assert_eq!(app.note, "已停止导出");
            assert!(!app.error && !app.dirty());
            assert!(app.settings.slices.skipped.contains(&1));
        });
        assert_eq!(root.path().read_dir().unwrap().count(), 0);
    }
}

#[gpui::test]
fn fixed_output_preserves_manual_framing_across_fields_copy_and_undo(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Crop));
    invoke(cx, A::Ratio(1, 1));
    invoke(cx, A::Focus(Param::CropW));
    cx.simulate_keystrokes("5 6 enter");
    invoke(cx, A::CropMode(true));
    let area = cx.update(|_, cx| view.read(cx).settings.rect);
    assert_eq!((area.w, area.h), (56, 56));
    invoke(cx, A::Focus(Param::RatioW));
    cx.simulate_keystrokes("1 1 2 tab 1 1 2 enter");
    cx.update(|_, cx| {
        assert_eq!(view.read(cx).settings.rect, area);
        assert_eq!(view.read(cx).size(), (120, 80));
    });
    invoke(cx, A::Copy);
    settle(cx);
    let copy = cx.update(|_, cx| {
        let clip = cx.read_from_clipboard().unwrap();
        let gpui::ClipboardEntry::Image(data) = clip.entries.first().unwrap() else {
            panic!()
        };
        image::load_from_memory(&data.bytes).unwrap().into_rgba8()
    });
    assert_eq!(copy.dimensions(), (112, 112));
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| {
        let doc = view.read(cx).doc.as_ref().unwrap();
        assert_eq!(doc.past.len(), 1);
        assert_eq!(*doc.current.image.pixels, copy);
    });
    invoke(cx, A::Undo);
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).size(), (120, 80)));
}

#[gpui::test]
fn fixed_output_flip_and_return_to_free_crop(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Quick(Tool::Crop, &A::CropPixels(1280, 720)));
    invoke(cx, A::FlipRatio);
    let r = cx.update(|_, cx| {
        let s = &view.read(cx).settings;
        assert_eq!(s.ratio, (720, 1280));
        assert_eq!(s.rect.w * 16, s.rect.h * 9);
        s.rect
    });
    invoke(cx, A::CropMode(false));
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).size(), (r.w, r.h)));
}

#[gpui::test]
fn paginated_pdf_manual_and_automatic_preserve_source_and_skip_tiles(cx: &mut TestAppContext) {
    use crate::ui::slices::{PageAction as D, SliceCommand as S};
    let (view, cx) = editor(cx);
    let src = RgbaImage::from_pixel(200, 750, Rgba([70, 120, 170, 255]));
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let tex = tasks::texture(&src);
            app.doc = Some(Document::new(
                None,
                "tall.png".into(),
                Source {
                    pixels: Arc::new(src),
                    svg: None,
                },
            ));
            app.set_base_and_original(tex, cx);
        })
    });
    invoke(cx, A::Tool(Tool::Slices));
    invoke(cx, A::Slices(S::Grid(2, 2)));
    let at = position(cx, &view, 45., 50.);
    cx.simulate_click(at, Default::default());
    let original = cx.update(|_, cx| view.read(cx).settings.slices.clone());
    assert!(original.skipped.contains(&0));
    invoke(cx, A::Find);
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_input("长图转多页 PDF");
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Slices);
        assert!(app.settings.slice_pdf.active);
        assert_eq!(app.settings.slices.breaks, [250, 500]);
        assert!(app.settings.slices.skipped.is_empty());
    });
    let dir = tempfile::tempdir().unwrap();
    for (i, name) in ["auto", "manual"].into_iter().enumerate() {
        if i == 1 {
            invoke(cx, A::Slices(S::Pages(D::Restore)));
            cx.update(|_, cx| assert_eq!(view.read(cx).settings.slices, original));
        }
        invoke(cx, A::Slices(S::Pages(D::Step(2))));
        invoke(cx, A::Save);
        let path = dir.path().join(name);
        cx.simulate_new_path_selection(|_| Some(path.clone()));
        settle(cx);
        let data = std::fs::read(path.with_extension("pdf")).unwrap();
        assert!(data.windows(8).any(|w| w == b"/Count 3"));
        cx.update(|_, cx| {
            let app = view.read(cx);
            assert!(!app.dirty());
            assert_eq!(app.size(), (200, 750));
        });
    }
}

#[gpui::test]
fn svg_avatar_and_frame_require_explicit_clipping_and_undo_separately(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    let src =
        pico::files::decode(include_bytes!("../../assets/beacon.svg").to_vec(), true).unwrap();
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.set_base_and_original(tasks::texture(&src.pixels), cx);
            app.doc = Some(Document::new(None, "beacon.svg".into(), src));
        })
    });
    invoke(cx, A::Tool(Tool::Size));
    invoke(cx, A::Preset(96, 96, true));
    let vector = |cx: &mut VisualTestContext| {
        settle(cx);
        cx.update(|_, cx| view.read(cx).preview.as_ref().unwrap().image.svg.is_some())
    };
    assert!(!vector(cx));
    invoke(cx, A::VectorCrop);
    assert!(vector(cx));
    invoke(cx, A::Apply);
    settle(cx);
    invoke(cx, A::Tool(Tool::Frame));
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.set_number(Param::Pad, 8, cx);
            app.set_number(Param::Round, 12, cx);
        })
    });
    assert!(!vector(cx));
    invoke(cx, A::VectorCrop);
    assert!(vector(cx));
    invoke(cx, A::Apply);
    settle(cx);
    for side in [112, 96, 800] {
        cx.update(|_, cx| {
            let image = &view.read(cx).doc.as_ref().unwrap().current.image;
            assert!(image.svg.is_some());
            assert_eq!(image.pixels.width(), side);
        });
        if side != 800 {
            invoke(cx, A::Undo);
            settle(cx);
        }
    }
}

#[gpui::test]
fn open_long_png_can_paginate_in_an_empty_or_occupied_window(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pages.png");
    RgbaImage::from_pixel(120, 1300, Rgba([230, 87, 53, 255]))
        .save(&path)
        .unwrap();
    cx.update(menu::install);
    let (view, cx) = cx.add_window_view(Pico::new);
    let open = |cx: &mut VisualTestContext| {
        invoke(cx, A::OpenLongPng);
        cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
        settle(cx);
    };
    open(cx);
    cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Slices);
        assert!(app.settings.slice_pdf.active);
        assert_eq!(app.settings.slices.breaks.len(), 7);
    });
    invoke(cx, A::Save);
    let pdf = dir.path().join("output.pdf");
    cx.simulate_new_path_selection(|_| Some(pdf.clone()));
    settle(cx);
    let data = std::fs::read(&pdf).unwrap();
    assert!(data.windows(8).any(|w| w == b"/Count 8"));
    use crate::ui::slices::{PageAction as D, SliceCommand as S};
    invoke(cx, A::Slices(S::Pages(D::Step(5))));
    cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        let l = view.read(cx).layout.get();
        assert!(l.image.top() < l.viewport.top());
    });
    invoke(cx, A::Slices(S::Pages(D::OpenPage)));
    settle(cx);
    assert_eq!(cx.windows().len(), 2);
    open(cx);
    assert_eq!(cx.windows().len(), 3);
    cx.update(|_, cx| assert_eq!(view.read(cx).tool, Tool::Slices));
}
