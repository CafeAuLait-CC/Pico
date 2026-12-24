use super::*;

#[gpui::test]
fn escape_and_mask_do_not_commit(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("6 1");
    cx.update(|_, cx| assert_eq!(view.read(cx).settings.key.target, Some([63; 3])));
    invoke(cx, A::Transparent(true));
    cx.simulate_keystrokes("m");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.mask && app.pending.is_some());
        assert_eq!(
            app.preview.as_ref().unwrap().image.pixels[(0, 0)].0,
            [255; 4]
        );
    });
    cx.simulate_keystrokes("escape");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(!app.mask && app.pending.is_none() && app.preview.is_none());
        assert!(!app.dirty());
    });
}

#[gpui::test]
fn brush_undo_and_redo_then_commit_from_mask(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Brush(1));
    let p = position(cx, &view, 60., 40.);
    cx.simulate_click(p, Default::default());
    invoke(cx, A::Undo);
    cx.update(|_, cx| assert!(view.read(cx).pending.is_none()));
    invoke(cx, A::Redo);
    cx.simulate_keystrokes("m");
    settle(cx);
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let src = &app.doc.as_ref().unwrap().current.image.pixels;
        assert_eq!(src[(60, 40)][3], 0);
        assert_eq!(src[(0, 0)][3], 255);
        assert!(!app.mask);
    });
}

#[gpui::test]
fn shift_click_adds_samples_and_single_click_resets_them(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    let a = position(cx, &view, 1., 3.);
    let b = position(cx, &view, 60., 40.);
    cx.simulate_click(a, Default::default());
    cx.simulate_click(
        b,
        gpui::Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let key = app.settings.key;
        assert_eq!(key.extra[0].unwrap().point, (60, 40));
        assert_eq!(key.extra[0].unwrap().color, [90, 60, 30]);
        assert_eq!(
            app.preview.as_ref().unwrap().image.pixels[(60, 40)].0,
            [63, 63, 63, 255]
        )
    });
    cx.simulate_click(b, Default::default());
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.key.extra, [None; 5]);
        assert_eq!(
            app.preview.as_ref().unwrap().image.pixels[(0, 0)].0,
            [255; 4]
        );
    });
}

#[gpui::test]
fn vector_eyedropper_and_export_keep_paths(cx: &mut TestAppContext) {
    use pico::files::Format;
    let (view, cx) = editor(cx);
    let svg=br#"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="80"><path fill="red" d="M0 0H60V80H0Z"/><path fill="blue" d="M60 0H120V80H60Z"/></svg>"#;
    let source = pico::files::decode(svg.to_vec(), true).unwrap();
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.set_base_and_original(tasks::texture(&source.pixels), cx);
            app.doc = Some(Document::new(None, "test.svg".into(), source));
        })
    });
    invoke(cx, A::VectorMode);
    settle(cx);
    let pixel = position(cx, &view, 25., 30.);
    cx.simulate_click(pixel, Default::default());
    cx.update(|_, cx| assert_eq!(view.read(cx).target(), [255, 0, 0]));
    invoke(cx, A::Focus(Param::Target));
    cx.simulate_keystrokes("f f c c 0 0 enter");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let image = &app.preview.as_ref().unwrap().image;
        assert!(image.svg.is_some());
        assert_eq!(image.pixels[(25, 30)].0, [255, 204, 0, 255]);
    });
    invoke(cx, A::Focus(Param::PaintOpacity));
    cx.simulate_keystrokes("5 0 enter");
    settle(cx);
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).preview.as_ref().unwrap().image.pixels[(25, 30)][3],
            128
        )
    });
    invoke(cx, A::RestorePaint);
    cx.update(|_, cx| assert!(view.read(cx).pending.is_none()));
    invoke(cx, A::HidePaint);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let p = &app.preview.as_ref().unwrap().image;
        assert!(p.svg.is_some());
        assert_eq!(p.pixels[(25, 30)][3], 0);
        assert_eq!(p.pixels[(100, 30)].0, [0, 0, 255, 255]);
    });
    invoke(cx, A::HidePaint);
    cx.update(|_, cx| assert!(view.read(cx).pending.is_none()));
    invoke(cx, A::Color([222, 10, 70]));
    invoke(cx, A::Tool(Tool::Export));
    settle(cx);
    invoke(cx, A::Format(Format::Svg));
    invoke(cx, A::PreviewFile);
    settle(cx);
    invoke(cx, A::CopyText(false));
    settle(cx);
    cx.update(|_, cx| {
        let svg = cx.read_from_clipboard().unwrap().text().unwrap();
        assert!(svg.contains("#de0a46") && svg.contains("#0000ff"));
        assert!(!svg.contains("<image"));
    });
    invoke(cx, A::CurrentColor);
    cx.update(|_, cx| assert!(view.read(cx).preview.is_none()));
    invoke(cx, A::PreviewFile);
    settle(cx);
    invoke(cx, A::CopyText(false));
    settle(cx);
    cx.update(|_, cx| {
        let svg = cx.read_from_clipboard().unwrap().text().unwrap();
        assert_eq!(svg.matches("currentColor").count(), 2);
        let app = view.read(cx);
        assert_eq!(
            app.preview.as_ref().unwrap().image.pixels[(25, 30)].0,
            [0, 0, 0, 255]
        );
        assert_eq!(
            app.doc.as_ref().unwrap().current.image.pixels[(25, 30)].0,
            [222, 10, 70, 255]
        );
    });
    invoke(cx, A::RetainVectors);
    cx.update(|_, cx| assert!(view.read(cx).preview.is_none()));
    invoke(cx, A::Undo);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let page = &app.doc.as_ref().unwrap().current.image;
        assert_eq!(page.pixels[(25, 30)].0, [255, 0, 0, 255]);
        assert!(page.svg.is_some());
    });
}

#[gpui::test]
fn line_art_preview_cancel_tint_and_commit(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Extract));
    settle(cx);
    cx.update(|_, cx| {
        assert_eq!(view.read(cx).window_title, "page.png");
        let app = view.read(cx);
        let output = &app.preview.as_ref().unwrap().image.pixels;
        assert_eq!(output[(0, 0)].0, [0; 4]);
        assert_eq!(output[(60, 40)][3], 255);
    });
    cx.simulate_keystrokes("escape");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(!app.dirty());
        assert_eq!(app.tool, Tool::Key);
    });
    invoke(cx, A::Tool(Tool::Extract));
    invoke(cx, A::TintArt(true));
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Key);
        let d = app.doc.as_ref().unwrap();
        assert_eq!(d.current.label(), "提取线稿");
        assert_eq!(d.current.image.pixels[(60, 40)].0, [63, 63, 63, 255]);
        assert_eq!(d.current.image.pixels[(0, 0)].0, [0; 4]);
    });
    invoke(cx, A::Restore);
    invoke(cx, A::Restore);
    cx.update(|_, cx| assert_eq!(view.read(cx).doc.as_ref().unwrap().past.len(), 2));
}

#[gpui::test]
fn click_to_set_gray_then_clear_and_adjust_ev(cx: &mut TestAppContext) {
    use gpui::MouseButton::Left;
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("4");
    invoke(cx, A::ToneTab(crate::ToneTab::Color));
    invoke(cx, A::PickTarget);
    let point = position(cx, &view, 60., 40.);
    cx.simulate_mouse_down(point, Left, Default::default());
    cx.simulate_mouse_up(point, Left, Default::default());
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(!app.pick_target);
        assert_eq!(app.settings.tone.balance, Some([90, 60, 30]));
        let [r, g, b, _] = app.preview.as_ref().unwrap().image.pixels[(60, 40)].0;
        assert_eq!((r, g, b), (g, b, r));
    });
    invoke(cx, A::ClearNeutral);
    cx.update(|_, cx| assert!(!view.read(cx).dirty()));
    invoke(cx, A::ToneTab(crate::ToneTab::Light));
    invoke(cx, A::Focus(Param::Ev));
    cx.simulate_keystrokes("- 0 . 7 enter");
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).settings.tone.ev, -7));
}

#[gpui::test]
fn choose_duotone_then_reposition_vignette(cx: &mut TestAppContext) {
    use crate::Effect;
    use gpui::MouseButton::Left;
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("7");
    invoke(cx, A::Effect(Effect::Duotone));
    invoke(cx, A::DuoEnd(true));
    invoke(cx, A::Color([254, 225, 168]));
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(
            app.preview.as_ref().unwrap().image.pixels[(2, 2)].0,
            [254, 225, 168, 255]
        );
    });
    invoke(cx, A::SwapPair);
    invoke(cx, A::PickTarget);
    invoke(cx, A::Effect(Effect::Vignette));
    let p = position(cx, &view, 0., 0.);
    cx.simulate_mouse_down(p, Left, Default::default());
    cx.simulate_mouse_up(p, Left, Default::default());
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(!app.pick_target);
        assert_eq!(app.settings.vignette.center, (0., 0.));
        let out = &app.preview.as_ref().unwrap().image.pixels;
        assert_eq!(out[(0, 0)].0, [255; 4]);
        assert_eq!(out[(119, 79)].0, [128, 128, 128, 255]);
    });
    invoke(cx, A::Effect(Effect::Denoise));
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| {
        let d = view.read(cx).doc.as_ref().unwrap();
        assert_eq!(d.past.len(), 1);
        assert_eq!(d.current.label(), "降噪");
    });
}

#[gpui::test]
fn sample_palette_is_bound_to_committed_pixels(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Mode(2));
    invoke(cx, A::Dominant(1, false));
    invoke(cx, A::Scope(2));
    invoke(cx, A::Focus(Param::Falloff));
    cx.simulate_keystrokes("1 5 enter");
    settle(cx);
    invoke(cx, A::CopyPalette);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.point, Some((60, 40)));
        assert_eq!(app.settings.key.falloff, 15);
        assert_eq!(app.settings.sample, [90, 60, 30]);
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().unwrap(),
            "#FFFFFF\n#5A3C1E"
        );
    });
    invoke(cx, A::Dominant(0, true));
    settle(cx);
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).dominant().len(), 1));
    invoke(cx, A::Undo);
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).dominant().len(), 2));
}

#[gpui::test]
fn alpha_preview_never_applies_mask_instead_of_color(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Alpha));
    invoke(cx, A::Focus(Param::AlphaOpacity));
    cx.simulate_keystrokes("5 0 enter");
    settle(cx);
    cx.simulate_keystrokes("m");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.mask);
        assert_eq!(
            app.preview.as_ref().unwrap().image.pixels[(60, 40)].0,
            [128, 128, 128, 255]
        );
    });
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(!app.mask);
        assert_eq!(
            app.doc.as_ref().unwrap().current.image.pixels[(60, 40)].0,
            [90, 60, 30, 128]
        );
    });
    invoke(cx, A::Matte(Some([0; 3])));
    settle(cx);
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(
            app.doc.as_ref().unwrap().current.image.pixels[(60, 40)].0,
            [179, 120, 60, 128]
        );
    });
    invoke(cx, A::Undo);
    settle(cx);
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).doc.as_ref().unwrap().current.image.pixels[(60, 40)].0,
            [90, 60, 30, 128]
        )
    });
}

#[gpui::test]
fn load_invert_and_remove_stencil(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("mask.png");
    RgbaImage::from_pixel(8, 3, Rgba([255, 255, 255, 70]))
        .save(&file)
        .unwrap();
    invoke(cx, A::Tool(Tool::Alpha));
    cx.update(|_, cx| view.update(cx, |app, cx| app.load_mask(file.clone(), cx)));
    settle(cx);
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).preview.as_ref().unwrap().image.pixels[(60, 40)].0,
            [90, 60, 30, 70]
        )
    });
    invoke(cx, A::MaskInverse);
    settle(cx);
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).preview.as_ref().unwrap().image.pixels[(60, 40)].0,
            [90, 60, 30, 185]
        )
    });
    invoke(cx, A::DropMask);
    settle(cx);
    cx.update(|_, cx| assert!(!view.read(cx).dirty()));
}

#[gpui::test]
fn remap_reselects_source_and_commits_from_mask(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    let brown = [90, 60, 30];
    invoke(cx, A::Tool(Tool::Remap));
    invoke(cx, A::MapSelect([255; 3]));
    invoke(cx, A::Color(brown));
    invoke(cx, A::MapSwap);
    settle(cx);
    let at = position(cx, &view, 60., 40.);
    cx.simulate_click(at, Default::default());
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.sample, brown);
        assert_eq!(app.settings.target, [255; 3]);
        assert_eq!(
            app.preview.as_ref().unwrap().image.pixels[(60, 40)].0,
            [255; 4]
        );
    });
    invoke(cx, A::MapErase);
    cx.simulate_keystrokes("m");
    settle(cx);
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let doc = app.doc.as_ref().unwrap();
        assert_eq!(doc.current.image.pixels[(60, 40)][3], 0);
        assert_eq!(doc.current.image.pixels[(0, 0)].0, [90, 60, 30, 255]);
        assert!(!app.mask);
        assert_eq!(doc.past.len(), 1);
    });
    invoke(cx, A::Undo);
    cx.update(|_, cx| assert!(!view.read(cx).dirty()));
}

#[gpui::test]
fn local_tone_reset_keeps_strokes_and_tab_order(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Local));
    invoke(cx, A::Paint(crate::Treatment::Adjust));
    let at = position(cx, &view, 60., 40.);
    cx.simulate_click(at, Default::default());
    settle(cx);
    cx.update(|_, cx| {
        assert!(view.read(cx).preview.as_ref().unwrap().image.pixels[(60, 40)][0] > 90)
    });
    invoke(cx, A::Focus(Param::Ev));
    cx.simulate_keystrokes("1 tab");
    cx.update(|_, cx| assert_eq!(view.read(cx).field.as_ref().unwrap().param, Param::Contrast));
    cx.simulate_keystrokes("enter");
    invoke(cx, A::LocalPreset(0, 0));
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(!app.dirty());
        assert_eq!(app.settings.refine.strokes.len(), 1);
        assert!(app.preview.is_none());
    });
    invoke(cx, A::LocalPreset(0, -100));
    settle(cx);
    cx.simulate_keystrokes("m");
    settle(cx);
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| {
        let doc = view.read(cx).doc.as_ref().unwrap();
        assert_eq!(doc.past.len(), 1);
        let p = &doc.current.image.pixels;
        assert_eq!(p[(60, 40)][0], p[(60, 40)][2]);
        assert!(p[(60, 40)][0] < 100);
        assert_eq!(p[(10, 40)].0, [255; 4]);
    });
}

#[gpui::test]
fn select_tone_band_from_source_and_reset_one_or_all(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Tone));
    invoke(cx, A::ToneTab(crate::ToneTab::Mixer));
    invoke(cx, A::PickTarget);
    let gray = position(cx, &view, 42., 24.);
    cx.simulate_click(gray, Default::default());
    cx.update(|_, cx| assert!(view.read(cx).pick_target));
    let orange = position(cx, &view, 60., 40.);
    cx.simulate_click(orange, Default::default());
    invoke(cx, A::Focus(Param::BandHue));
    cx.simulate_keystrokes("4 0 tab - 1 0 0 enter");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.band, 1);
        assert_eq!(app.settings.tone.mixer.bands[1].saturation, -100);
        let p = app.preview.as_ref().unwrap().image.pixels[(60, 40)].0;
        assert_eq!(p, [60, 60, 60, 255]);
    });
    invoke(cx, A::Band(4));
    invoke(cx, A::Focus(Param::BandLight));
    cx.simulate_keystrokes("4 0 enter");
    invoke(cx, A::ResetBand(false));
    settle(cx);
    cx.update(|_, cx| {
        let mixer = view.read(cx).settings.tone.mixer;
        assert_eq!(mixer.bands[1].hue, 40);
        assert_eq!(mixer.bands[4].light, 0);
    });
    invoke(cx, A::ResetBand(true));
    settle(cx);
    cx.update(|_, cx| assert!(!view.read(cx).dirty()));
}

#[gpui::test]
fn solo_palette_switch_does_not_clear_previous_adjustments(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Tone));
    invoke(cx, A::ToneTab(crate::ToneTab::Mixer));
    invoke(cx, A::Focus(Param::BandSat));
    cx.simulate_keystrokes("5 0 enter");
    invoke(cx, A::Solo);
    settle(cx);
    let pixel = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| view.read(cx).preview.as_ref().unwrap().image.pixels[(60, 40)])
    };
    let dark = pixel(cx);
    assert_eq!(dark[0], dark[2]);
    invoke(cx, A::PickTarget);
    let at = position(cx, &view, 60., 40.);
    cx.simulate_click(at, Default::default());
    settle(cx);
    assert_eq!(pixel(cx).0, [90, 60, 30, 255]);
    invoke(cx, A::Band(6));
    settle(cx);
    assert_eq!(pixel(cx), dark);
    invoke(cx, A::Solo);
    settle(cx);
    assert_eq!(pixel(cx).0, [90, 60, 30, 255]);
    cx.update(|_, cx| assert_eq!(view.read(cx).settings.tone.mixer.bands[0].saturation, 50));
}

#[gpui::test]
fn background_controls_and_mask_leave_source_unchanged(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Defocus);
    invoke(cx, A::Focus(Param::BgBlur));
    cx.simulate_keystrokes("5 tab 8 0 tab - 1 . 5 enter");
    settle(cx);
    let expected = pico::mask::Defocus {
        blur: 5,
        desaturate: 80,
        ev: -15,
    };
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.key.defocus, Some(expected));
        let pixels = &app.preview.as_ref().unwrap().image.pixels;
        assert!(pixels[(0, 0)][0] < 200);
        assert_eq!(pixels[(60, 40)].0, [90, 60, 30, 255]);
        assert_eq!(
            app.doc.as_ref().unwrap().current.image.pixels[(0, 0)].0,
            [255; 4]
        );
    });
    invoke(cx, A::Transparent(true));
    settle(cx);
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).preview.as_ref().unwrap().image.pixels[(0, 0)][3],
            0
        )
    });
    invoke(cx, A::Defocus);
    cx.simulate_keystrokes("m");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.key.defocus, Some(expected));
        assert_eq!(
            app.preview.as_ref().unwrap().image.pixels[(60, 40)].0,
            [0, 0, 0, 255]
        );
    });
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.update(|_, cx| {
        let doc = view.read(cx).doc.as_ref().unwrap();
        assert_eq!(doc.past.len(), 1);
        assert_eq!(doc.current.image.pixels[(60, 40)].0, [90, 60, 30, 255]);
        assert!(doc.current.image.pixels[(0, 0)][0] < 200);
    });
}

#[gpui::test]
fn zoomed_svg_fine_paint_and_split_follow_current_image(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    let svg=br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><path d="M0 0H16V16H0Z" fill="blue"/><path d="M8 0H8.25V16H8Z" fill="red"/></svg>"#;
    let src = pico::files::decode(svg.to_vec(), true).unwrap();
    let raster = src.pixels[(8, 8)].0;
    assert!(raster[0] < raster[2]);
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.install_file(
                None,
                "tiny.svg".into(),
                src.clone(),
                tasks::texture(&src.pixels),
                cx,
            );
            app.zoom = 20.;
        })
    });
    cx.simulate_keystrokes("1");
    let draw = |cx: &mut VisualTestContext| {
        cx.update(|w, cx| w.draw(cx).clear(cx));
        settle(cx);
        cx.update(|w, cx| w.draw(cx).clear(cx));
    };
    invoke(cx, A::VectorMode);
    settle(cx);
    draw(cx);
    let at = position(cx, &view, 7.625, 8.);
    cx.simulate_click(at, Default::default());
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(
            app.vector_view.active(),
            [app.base.as_ref().unwrap().data.id.0]
        );
        assert_eq!(app.target(), [255, 0, 0]);
    });
    invoke(cx, A::Color([255, 195, 30]));
    settle(cx);
    invoke(cx, A::Split);
    draw(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let ids = app.vector_view.active();
        assert_eq!(ids.len(), 2);
        assert!(ids.contains(&app.preview.as_ref().unwrap().texture.data.id.0));
        assert!(ids.contains(&app.base.as_ref().unwrap().data.id.0));
    });
    invoke(cx, A::VectorView);
    draw(cx);
    cx.update(|_, cx| assert!(view.read(cx).vector_view.active().is_empty()));
    invoke(cx, A::VectorView);
    invoke(cx, A::Split);
    for _ in 0..3 {
        invoke(cx, A::Zoom(10));
        cx.update(|w, cx| w.draw(cx).clear(cx));
    }
    draw(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(
            app.vector_view.active(),
            [app.preview.as_ref().unwrap().texture.data.id.0]
        );
    });
    invoke(cx, A::Inspect);
    draw(cx);
    cx.update(|_, cx| assert!(view.read(cx).vector_view.active().is_empty()));
}

#[gpui::test]
fn trace_to_new_editable_svg_keeps_raster_and_matte(cx: &mut TestAppContext) {
    use pico::files::{self, Format, MonoSource, TraceMode};
    let (view, cx) = editor(cx);
    let src = Source {
        pixels: Arc::new(
            files::raster(include_bytes!("../../tests/data/white-icon.svg"), None).unwrap(),
        ),
        svg: None,
    };
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.install_file(
                None,
                "sail.png".into(),
                src.clone(),
                tasks::texture(&src.pixels),
                cx,
            )
        })
    });
    for op in [
        A::Tool(Tool::Export),
        A::Format(Format::Svg),
        A::Trace(TraceMode::Mono),
        A::TraceSource(MonoSource::Alpha),
        A::Focus(Param::Target),
    ] {
        invoke(cx, op)
    }
    cx.simulate_keystrokes("1 2 3 4 5 6 enter");
    invoke(cx, A::PreviewFile);
    settle(cx);
    invoke(cx, A::EditOutput);
    settle(cx);
    assert_eq!(cx.windows().len(), 2);
    let converted = cx
        .windows()
        .into_iter()
        .filter_map(|h| h.downcast::<Pico>())
        .any(|h| {
            h.read_with(cx, |app, _| {
                let doc = app.doc.as_ref().unwrap();
                let source = &doc.current.image;
                app.dirty()
                    && doc.path.is_none()
                    && source.svg.is_some()
                    && source.pixels[(136, 240)].0 == [18, 52, 86, 255]
            })
            .unwrap_or(false)
        });
    assert!(converted);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.doc.as_ref().unwrap().current.image.svg.is_none());
        assert_eq!(app.export.matte, [255; 3]);
        assert!(app.encoded_preview().is_some())
    })
}

#[gpui::test]
fn drag_both_level_handles_and_restore_just_the_points(cx: &mut TestAppContext) {
    use gpui::{MouseButton::Left, point, px};
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Tone));
    invoke(cx, A::ManualLevels);
    cx.update(|w, cx| w.draw(cx).clear(cx));
    let start = cx.debug_bounds("tone-histogram").unwrap().origin + point(px(0.), px(15.));
    let m = Default::default();
    for (x, end) in [(3., 30.), (247., 200.)] {
        let a = start + point(px(x), px(0.));
        let b = start + point(px(end), px(0.));
        cx.simulate_mouse_down(a, Left, m);
        cx.simulate_mouse_move(b, Left, m);
        cx.simulate_mouse_up(b, Left, m);
        settle(cx);
    }
    cx.update(|_, cx| {
        let t = view.read(cx).settings.tone;
        assert!(t.fixed_levels);
        let (lo, hi) = t.points();
        assert!(lo.abs_diff(30) < 3 && hi.abs_diff(202) < 3, "{lo} {hi}");
    });
    invoke(cx, A::Focus(Param::BlackPoint));
    cx.simulate_keystrokes("3 0 tab 9 0 enter");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.tone.points(), (30, 90));
        assert_eq!(
            app.preview.as_ref().unwrap().image.pixels[(60, 40)].0,
            [255, 128, 0, 255]
        );
    });
    invoke(cx, A::Focus(Param::WhitePoint));
    cx.simulate_keystrokes("1 5 enter");
    cx.update(|_, cx| assert!(view.read(cx).field.is_some()));
    cx.simulate_keystrokes("escape");
    invoke(cx, A::Negative);
    invoke(cx, A::ResetLevels);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.settings.tone.invert && !app.settings.tone.fixed_levels);
        assert_eq!(
            app.preview.as_ref().unwrap().image.pixels[(60, 40)].0,
            [165, 195, 225, 255]
        );
    });
}

#[gpui::test]
fn brush_restriction_freezes_at_pointer_down_and_follows_undo(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Brush(1));
    invoke(cx, A::LimitBrush);
    let center = position(cx, &view, 60., 40.);
    let edge = position(cx, &view, 74., 40.);
    let left = gpui::MouseButton::Left;
    let mods = Default::default();
    cx.simulate_mouse_down(center, left, mods);
    cx.simulate_mouse_move(edge, left, mods);
    cx.simulate_mouse_up(edge, left, mods);
    settle(cx);
    invoke(cx, A::LimitBrush);
    let check = |cx: &mut VisualTestContext, expected: u8| {
        cx.update(|_, cx| {
            let app = view.read(cx);
            let result = &app.preview.as_ref().unwrap().image.pixels;
            assert_eq!(result[(60, 40)][3], 0);
            assert_eq!(result[(74, 40)][3], expected);
            assert_eq!(
                app.settings.refine.strokes[0].limit,
                Some(([90, 60, 30], 28))
            );
        })
    };
    check(cx, 255);
    cx.simulate_click(edge, mods);
    settle(cx);
    check(cx, 0);
    invoke(cx, A::Undo);
    settle(cx);
    check(cx, 255);
    invoke(cx, A::Redo);
    settle(cx);
    check(cx, 0);
}

#[gpui::test]
fn zoomed_lasso_waits_for_release_and_can_be_cancelled(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Brush(1));
    invoke(cx, A::StrokeTool(crate::StrokeTool::Lasso));
    invoke(cx, A::Zoom(10));
    let path =
        [(50., 32.), (70., 32.), (70., 49.), (50., 49.)].map(|(x, y)| position(cx, &view, x, y));
    let m = Default::default();
    let left = gpui::MouseButton::Left;
    for cancelled in [true, false] {
        cx.simulate_mouse_down(path[0], left, m);
        for p in &path[1..] {
            cx.simulate_mouse_move(*p, left, m);
        }
        cx.update(|w, cx| {
            w.draw(cx).clear(cx);
            let app = view.read(cx);
            assert_eq!(app.settings.loop_points.len(), 4);
            assert!(app.pending.is_none());
        });
        if cancelled {
            cx.simulate_keystrokes("escape");
        }
        cx.simulate_mouse_up(path[3], left, m);
        settle(cx);
        cx.update(|_, cx| {
            let app = view.read(cx);
            assert!(app.settings.loop_points.is_empty());
            assert_eq!(app.preview.is_none(), cancelled);
            if let Some(ref preview) = app.preview {
                assert_eq!(preview.image.pixels[(60, 40)][3], 0);
                assert_eq!(preview.image.pixels[(72, 47)][3], 255);
            }
        });
    }
    invoke(cx, A::Undo);
    settle(cx);
    cx.update(|_, cx| assert!(!view.read(cx).dirty()));
    invoke(cx, A::Redo);
    settle(cx);
    invoke(cx, A::Invert);
    settle(cx);
    cx.update(|_, cx| {
        let preview = &view.read(cx).preview.as_ref().unwrap().image.pixels;
        assert_eq!(preview[(60, 40)][3], 255);
        assert_eq!(preview[(4, 3)][3], 0);
    });
    invoke(cx, A::StrokeTool(crate::StrokeTool::Brush));
    let center = position(cx, &view, 60., 40.);
    cx.simulate_click(center, m);
    settle(cx);
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).preview.as_ref().unwrap().image.pixels[(60, 40)][3],
            0
        )
    });
    invoke(cx, A::Undo);
    invoke(cx, A::Brush(2));
    let corner = position(cx, &view, 7., 4.);
    cx.simulate_click(corner, m);
    settle(cx);
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).preview.as_ref().unwrap().image.pixels[(7, 4)][3],
            255
        )
    });
    invoke(cx, A::Undo);
    invoke(cx, A::Invert);
    settle(cx);
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| {
        let doc = view.read(cx).doc.as_ref().unwrap();
        assert_eq!(doc.past.len(), 1);
        assert_eq!(doc.current.image.pixels[(60, 40)][3], 0)
    });
}

#[gpui::test]
fn sample_backing_of_art_before_the_preview_and_retain_paper_settings(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Extract));
    invoke(cx, A::TintArt(true));
    invoke(cx, A::Color([20, 50, 70]));
    invoke(cx, A::ArtMatte(true));
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.target(), [0; 3]);
        assert_eq!(
            app.preview.as_ref().unwrap().image.pixels[(60, 40)].0,
            [255, 170, 85, 90]
        );
    });
    invoke(cx, A::PickTarget);
    let at = position(cx, &view, 60., 40.);
    cx.simulate_click(at, Default::default());
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.target(), [90, 60, 30]);
        assert_eq!(
            app.preview.as_ref().unwrap().image.pixels[(60, 40)].0,
            [0; 4]
        );
    });
    invoke(cx, A::ArtMatte(false));
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).target(), [20, 50, 70]));
    invoke(cx, A::ArtMatte(true));
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| {
        let current = &view.read(cx).doc.as_ref().unwrap().current;
        assert_eq!(current.label(), "颜色转透明");
        assert_eq!(current.image.pixels[(60, 40)].0, [0; 4]);
    });
}

#[gpui::test]
fn gradient_auto_keeps_the_model_for_adjustments_until_another_sample(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let page = crate::fixtures::ramp_example();
            app.doc = Some(Document::new(None, "gradient.png".into(), page.clone()));
            app.set_base_and_original(tasks::texture(&page.pixels), cx);
        })
    });
    invoke(cx, A::AutoBackground);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.settings.key.ramp.is_some());
        let out = &app.preview.as_ref().unwrap().image.pixels;
        assert_eq!(out[(0, 0)][3], 0);
        assert_eq!(out[(979, 819)][3], 0);
        assert_eq!(out[(450, 390)][3], 255);
    });
    invoke(cx, A::Focus(Param::Tolerance));
    cx.simulate_keystrokes("1 2 enter");
    settle(cx);
    cx.update(|_, cx| assert!(view.read(cx).settings.key.ramp.is_some()));
    let at = position(cx, &view, 2., 2.);
    cx.simulate_click(at, Default::default());
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.settings.key.ramp.is_none());
        let out = &app.preview.as_ref().unwrap().image.pixels;
        assert_eq!(out[(979, 819)][3], 255);
    });
}

#[gpui::test]
fn command_click_hides_one_svg_fill_and_can_target_it_again(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="80">
        <rect width="120" height="80" fill="white"/>
        <circle cx="60" cy="40" r="32" fill="red"/>
        <circle cx="60" cy="40" r="15" fill="white"/>
    </svg>"#;
    let source = pico::files::decode(svg.to_vec(), true).unwrap();
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.set_base_and_original(tasks::texture(&source.pixels), cx);
            app.doc = Some(Document::new(None, "ring.svg".into(), source));
        })
    });
    invoke(cx, A::VectorMode);
    settle(cx);
    let pick = |cx: &mut VisualTestContext, x: f32| {
        let p = position(cx, &view, x, 40.);
        cx.simulate_click(
            p,
            gpui::Modifiers {
                platform: true,
                ..Default::default()
            },
        );
        settle(cx);
        cx.update(|_, cx| assert!(view.read(cx).settings.paint_slot.is_some()));
    };
    pick(cx, 4.);
    invoke(cx, A::HidePaint);
    settle(cx);
    pick(cx, 60.);
    invoke(cx, A::Color([65, 105, 185]));
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let page = &app.preview.as_ref().unwrap().image;
        assert_eq!(page.pixels[(4, 40)][3], 0);
        assert_eq!(page.pixels[(60, 40)].0, [65, 105, 185, 255]);
    });
    invoke(cx, A::Undo);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let page = &app.preview.as_ref().unwrap().image;
        assert_eq!(page.pixels[(4, 40)][3], 0);
        assert_eq!(page.pixels[(60, 40)].0, [255; 4]);
    });
    invoke(cx, A::Undo);
    settle(cx);
    cx.update(|_, cx| assert!(view.read(cx).pending.is_none()));
    invoke(cx, A::Redo);
    invoke(cx, A::Redo);
    settle(cx);
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let field = Param::PaintOpacity;
            app.drag = Some(crate::Drag::Slider(field, 0., 100., 0, 100));
            for i in [88, 77, 66, 55, 44] {
                app.set_number(field, i, cx);
            }
            app.drag = None;
            app.settings.paint_history.end_drag();
        })
    });
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).value_text(Param::PaintOpacity), "44"));
    invoke(cx, A::Undo);
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).value_text(Param::PaintOpacity), "100"));
    pick(cx, 4.);
    invoke(cx, A::RestorePaint);
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| {
        let current = &view.read(cx).doc.as_ref().unwrap().current.image;
        assert!(current.svg.is_some());
        assert_eq!(current.pixels[(4, 40)].0, [255; 4]);
        assert_eq!(current.pixels[(60, 40)].0, [65, 105, 185, 255]);
    });
    invoke(cx, A::Undo);
    settle(cx);
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).doc.as_ref().unwrap().current.image.pixels[(60, 40)].0,
            [255; 4]
        )
    });
}

#[gpui::test]
fn wand_adds_subtracts_inverts_and_undoes_as_individual_clicks(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("w");
    let click = |cx: &mut VisualTestContext, x, shift| {
        let p = position(cx, &view, x, 40.);
        cx.simulate_click(
            p,
            gpui::Modifiers {
                shift,
                ..Default::default()
            },
        );
        cx.run_until_parked();
        settle(cx);
    };
    let check = |cx: &mut VisualTestContext, a, b| {
        cx.update(|_, cx| {
            let app = view.read(cx);
            let img = &app.preview.as_ref().unwrap().image.pixels;
            assert_eq!((img[(60, 40)][3], img[(0, 0)][3]), (a, b));
        });
    };
    click(cx, 60., false);
    check(cx, 0, 255);
    click(cx, 10., false);
    check(cx, 0, 0);
    click(cx, 60., true);
    check(cx, 255, 0);
    invoke(cx, A::Undo);
    settle(cx);
    check(cx, 0, 0);
    invoke(cx, A::Redo);
    invoke(cx, A::Invert);
    settle(cx);
    check(cx, 0, 255);
    click(cx, 0., false);
    check(cx, 0, 0);
    invoke(cx, A::Brush(2));
    click(cx, 60., false);
    check(cx, 255, 0);
}

#[gpui::test]
fn pieces_merge_copy_undo_and_save_six_icons(cx: &mut TestAppContext) {
    use crate::ui::pieces::Action;
    let (view, cx) = editor(cx);
    let src = crate::fixtures::transparent_sheet();
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.doc = Some(Document::new(None, "图标.svg".into(), src.clone()));
            app.set_base_and_original(tasks::texture(&src.pixels), cx);
        })
    });
    invoke(cx, A::Tool(Tool::Alpha));
    invoke(cx, A::Pieces(Action::Scan));
    settle(cx);
    let count = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            view.read(cx)
                .settings
                .pieces
                .as_ref()
                .unwrap()
                .selection
                .items
                .bounds()
                .len()
        })
    };
    assert_eq!(count(cx), 11);
    let pick = |cx: &mut VisualTestContext, x, y, shift| {
        let p = position(cx, &view, x, y);
        cx.simulate_click(
            p,
            gpui::Modifiers {
                shift,
                ..Default::default()
            },
        );
        cx.run_until_parked();
    };
    pick(cx, 474., 180., false);
    pick(cx, 520., 163., true);
    pick(cx, 490., 248., true);
    cx.simulate_keystrokes("cmd-c");
    settle(cx);
    let boat = cx.update(|_, cx| {
        let clip = cx.read_from_clipboard().unwrap();
        let gpui::ClipboardEntry::Image(data) = &clip.entries[0] else {
            panic!()
        };
        image::load_from_memory(&data.bytes).unwrap().into_rgba8()
    });
    assert!(boat.width() > 200 && boat.height() > 200);
    invoke(cx, A::Pieces(Action::Merge));
    assert_eq!(count(cx), 9);
    invoke(cx, A::Undo);
    assert_eq!(count(cx), 11);
    invoke(cx, A::Redo);
    assert_eq!(count(cx), 9);
    pick(cx, 780., 376., false);
    pick(cx, 726., 404., true);
    pick(cx, 838., 412., true);
    pick(cx, 780., 464., true);
    invoke(cx, A::Pieces(Action::Merge));
    assert_eq!(count(cx), 6);
    let dir = tempfile::tempdir().unwrap();
    invoke(cx, A::Tool(Tool::Export));
    cx.simulate_path_prompt_response(|_| Some(vec![dir.path().to_owned()]));
    settle(cx);
    let output = std::fs::read_dir(dir.path())
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let files = std::fs::read_dir(&output)
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(files.len(), 6);
    let mut visible = 0;
    let mut copied = false;
    for i in 1..=6 {
        let img = image::open(output.join(format!("{i:03}.png")))
            .unwrap()
            .into_rgba8();
        visible += img.pixels().filter(|p| p[3] > 0).count();
        copied |= img == boat;
        assert!(img.pixels().all(|p| p[3] != 0 || p.0 == [0; 4]));
    }
    assert_eq!(visible, src.pixels.pixels().filter(|p| p[3] > 0).count());
    assert!(copied);
    invoke(cx, A::Reset);
    cx.update(|_, cx| assert!(!view.read(cx).dirty() && view.read(cx).settings.pieces.is_none()));
}

#[gpui::test]
fn wand_tolerance_edits_only_the_latest_click_and_can_be_frozen(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let mut src = RgbaImage::from_pixel(120, 80, Rgba([180, 180, 180, 255]));
            for y in 0..80 {
                for x in 0..40 {
                    src[(x, y)] = Rgba([156, 156, 156, 255])
                }
                for x in 80..120 {
                    src[(x, y)] = Rgba([8, 8, 8, 255])
                }
            }
            let tex = tasks::texture(&src);
            app.doc = Some(Document::new(
                None,
                "灰阶.png".into(),
                Source {
                    pixels: Arc::new(src),
                    svg: None,
                },
            ));
            app.set_base_and_original(tex, cx)
        })
    });
    cx.simulate_keystrokes("w");
    let click = |cx: &mut VisualTestContext, x| {
        let pt = position(cx, &view, x, 40.);
        cx.simulate_click(pt, Default::default());
        settle(cx);
    };
    let tune = |cx: &mut VisualTestContext, n| {
        cx.update(|_, cx| view.update(cx, |app, cx| app.set_number(Param::BrushTolerance, n, cx)))
    };
    let check = |cx: &mut VisualTestContext, want, n| {
        settle(cx);
        cx.update(|_, cx| {
            let app = view.read(cx);
            let p = &app.preview.as_ref().unwrap().image.pixels;
            assert_eq!([10, 60, 100].map(|x| p[(x, 40)][3]), want);
            assert_eq!(app.settings.refine.strokes.len(), n)
        })
    };
    tune(cx, 0);
    click(cx, 100.);
    click(cx, 10.);
    check(cx, [0, 255, 0], 2);
    for n in [2, 50, 0, 10, 45] {
        tune(cx, n);
    }
    invoke(cx, A::Copy);
    check(cx, [0, 0, 0], 2);
    cx.update(|_, cx| {
        let item = cx.read_from_clipboard().unwrap();
        let gpui::ClipboardEntry::Image(data) = &item.entries[0] else {
            panic!()
        };
        assert_eq!(
            image::load_from_memory(&data.bytes).unwrap().into_rgba8()[(60, 40)][3],
            0
        );
    });
    invoke(cx, A::LiveWand);
    tune(cx, 0);
    check(cx, [0, 0, 0], 2);
    invoke(cx, A::LiveWand);
    tune(cx, 1);
    check(cx, [0, 255, 0], 2);
    invoke(cx, A::Undo);
    check(cx, [255, 255, 0], 1);
    invoke(cx, A::Redo);
    check(cx, [0, 255, 0], 2);
    assert_eq!(
        cx.update(|_, cx| view.read(cx).range(Param::BrushTolerance).0),
        1
    );
}

#[gpui::test]
fn transfer_tinted_mask_go_back_then_apply_only_local_edit(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("w");
    let at = position(cx, &view, 60., 40.);
    cx.simulate_click(at, Default::default());
    settle(cx);
    invoke(cx, A::Mask);
    invoke(cx, A::MaskView(crate::MaskView::Red));
    settle(cx);
    invoke(cx, A::TransferMask(Tool::Local));
    settle(cx);
    cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Local);
        assert!(!app.mask);
        assert!(app.doc.as_ref().unwrap().past.is_empty());
        assert_eq!(app.preview.as_ref().unwrap().image.pixels[(60, 40)][3], 255);
    });
    cx.simulate_keystrokes("escape");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.mask);
        assert_eq!(app.tool, Tool::Key);
        assert_eq!(app.settings.mask_view, crate::MaskView::Red);
        assert_eq!(app.settings.stroke_tool, crate::StrokeTool::Wand);
    });
    invoke(cx, A::TransferMask(Tool::Local));
    settle(cx);
    invoke(cx, A::Paint(crate::Treatment::Erase));
    settle(cx);
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.mask_origin.is_none());
        let doc = app.doc.as_ref().unwrap();
        assert_eq!(doc.past.len(), 1);
        let image = &doc.current.image.pixels;
        assert_eq!(image[(60, 40)][3], 0);
        assert_eq!(image[(0, 0)][3], 255);
    });
}

#[gpui::test]
fn aligned_sample_select_paint_resample_and_undo(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Local));
    invoke(cx, A::Paint(crate::Treatment::Sample));
    let donor = position(cx, &view, 60., 40.);
    let dest = position(cx, &view, 20., 20.);
    let blank = position(cx, &view, 88., 42.);
    cx.simulate_click(donor, Default::default());
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.pending.is_none());
        assert_eq!(app.settings.donor, Some((60, 40)));
        assert!(app.settings.refine.strokes.is_empty())
    });
    cx.simulate_click(dest, Default::default());
    let check = |cx: &mut VisualTestContext, rgb| {
        settle(cx);
        cx.update(|_, cx| {
            let app = view.read(cx);
            assert_eq!(app.settings.refine.strokes.len(), 1);
            let p = &app.preview.as_ref().unwrap().image.pixels;
            assert_eq!(p[(20, 20)].0, rgb);
            assert_eq!(p[(60, 40)].0, [90, 60, 30, 255]);
            assert_eq!(p[(20, 21)].0, [255; 4])
        })
    };
    check(cx, [90, 60, 30, 255]);
    cx.simulate_click(
        blank,
        gpui::Modifiers {
            platform: true,
            ..Default::default()
        },
    );
    check(cx, [255; 4]);
    invoke(cx, A::ClonePick);
    cx.simulate_click(donor, Default::default());
    check(cx, [90, 60, 30, 255]);
    invoke(cx, A::Focus(Param::CloneOpacity));
    cx.simulate_keystrokes("5 0 enter");
    check(cx, [173, 158, 143, 255]);
    cx.simulate_keystrokes("cmd-z");
    settle(cx);
    cx.update(|_, cx| assert!(view.read(cx).pending.is_none()));
    cx.simulate_keystrokes("cmd-shift-z");
    check(cx, [173, 158, 143, 255]);
}

#[gpui::test]
fn clone_source_does_not_move_when_cycling_boxes(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Region));
    invoke(cx, A::Paint(crate::Treatment::Sample));
    let donor = position(cx, &view, 60., 40.);
    cx.simulate_click(donor, Default::default());
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            for x in [15, 35, 70] {
                app.settings.new_region(crate::Rect {
                    x,
                    y: 15,
                    w: 11,
                    h: 11,
                });
                app.changed(cx);
            }
        })
    });
    settle(cx);
    for _ in 0..3 {
        invoke(cx, A::CycleRegion(false));
        cx.update(|_, cx| view.update(cx, |app, cx| app.changed(cx)));
        settle(cx);
        cx.update(|_, cx| {
            let app = view.read(cx);
            let sample = app.settings.clone_sample().unwrap();
            assert_eq!((sample.dx, sample.dy), (40, 20));
            assert_eq!(
                app.preview.as_ref().unwrap().image.pixels[(20, 20)].0,
                [90, 60, 30, 255]
            );
        });
    }
}

#[gpui::test]
fn gradient_fill_colors_remain_editable_after_copy(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    for a in [
        A::Mode(0),
        A::ToggleFill,
        A::DuoEnd(false),
        A::Color([32, 80, 21]),
        A::DuoEnd(true),
        A::Color([16, 64, 172]),
    ] {
        invoke(cx, a)
    }
    settle(cx);
    let check = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let app = view.read(cx);
            let image = &app.preview.as_ref().unwrap().image.pixels;
            assert_eq!(image[(0, 0)].0, [32, 80, 21, 255]);
            assert_eq!(image[(119, 79)].0, [16, 64, 172, 255]);
            assert_eq!(image[(60, 40)].0, [90, 60, 30, 255]);
            assert!(app.settings.blend_bg);
        });
    };
    check(cx);
    invoke(cx, A::CopyAdjustment(None));
    cx.simulate_keystrokes("escape");
    invoke(cx, A::PasteAdjustment);
    settle(cx);
    check(cx);
    invoke(cx, A::Gradient(true));
    invoke(cx, A::Focus(Param::CenterX));
    cx.simulate_keystrokes("0 tab 0 enter");
    settle(cx);
    check(cx);
    invoke(cx, A::Transparent(true));
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.settings.key.gradient.is_none());
        assert_eq!(app.preview.as_ref().unwrap().image.pixels[(0, 0)][3], 0)
    });
}

#[gpui::test]
fn gradient_pick_drag_numeric_input_and_undo_retain_stop(cx: &mut TestAppContext) {
    use gpui::{MouseButton::Left, point, px};
    let (view, cx) = editor(cx);
    let source =
        pico::files::decode(include_bytes!("../../tests/data/tide.svg").to_vec(), true).unwrap();
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.doc = Some(Document::new(None, "tide.svg".into(), source.clone()));
            app.set_base_and_original(tasks::texture(&source.pixels), cx);
        })
    });
    invoke(cx, A::VectorMode);
    settle(cx);
    let at = position(cx, &view, 160., 170.);
    cx.simulate_click(
        at,
        gpui::Modifiers {
            platform: true,
            ..Default::default()
        },
    );
    settle(cx);
    let stop = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let s = &view.read(cx).settings;
            s.vector
                .as_ref()
                .unwrap()
                .stop(s.paint_slot.unwrap())
                .unwrap()
        })
    };
    let origin = stop(cx);
    assert_eq!(origin.offset, 0.48);
    cx.update(|w, cx| w.draw(cx).clear(cx));
    let bar = cx.debug_bounds("gradient-bar").unwrap();
    let padding = px(7.);
    let p = point(
        bar.origin.x + padding + (bar.size.width - padding * 2.) * origin.offset,
        bar.center().y,
    );
    let m = Default::default();
    cx.simulate_mouse_down(p, Left, m);
    for dx in [5., 10., 20., 35.] {
        cx.simulate_mouse_move(p + point(px(dx), px(0.)), Some(Left), m);
        settle(cx);
    }
    cx.simulate_mouse_up(p + point(px(35.), px(0.)), Left, m);
    settle(cx);
    assert!((0.62..0.64).contains(&stop(cx).offset), "{:?}", stop(cx));
    invoke(cx, A::Undo);
    settle(cx);
    assert_eq!(stop(cx).offset, 0.48);
    invoke(cx, A::Redo);
    invoke(cx, A::Focus(Param::PaintOffset));
    cx.simulate_keystrokes("7 8 . 5 enter");
    settle(cx);
    assert_eq!(stop(cx).offset, 0.785);
    invoke(cx, A::Color([245, 129, 96]));
    invoke(cx, A::ResetOffsets);
    settle(cx);
    assert_eq!(stop(cx).id, origin.id);
    assert_eq!(stop(cx).offset, 0.48);
    assert_eq!(stop(cx).rgb, [245, 129, 96]);
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| {
        let doc = view.read(cx).doc.as_ref().unwrap();
        assert!(doc.current.image.svg.is_some());
        assert_eq!(doc.past.len(), 1);
    });
}

#[gpui::test]
fn dragging_svg_never_commits_low_resolution_or_an_old_revision(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="2048" height="1024">
        <path fill="#a22b10" d="M0 0H2048V1024H0Z" />
    </svg>"##;
    let source = pico::files::decode(svg.to_vec(), true).unwrap();
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.doc = Some(Document::new(None, "large.svg".into(), source.clone()));
            app.set_base_and_original(tasks::texture(&source.pixels), cx);
        })
    });
    invoke(cx, A::VectorMode);
    settle(cx);
    let drag = |cx: &mut VisualTestContext, values: &[i32]| {
        cx.update(|_, cx| {
            view.update(cx, |app, cx| {
                let field = Param::PaintOpacity;
                app.drag = Some(crate::Drag::Slider(field, 0., 100., 0, 100));
                for &n in values {
                    app.set_number(field, n, cx)
                }
                app.drag = None;
                app.settings.paint_history.end_drag();
            })
        });
        cx.run_until_parked();
    };
    drag(cx, &[91, 80, 71, 60, 51, 40]);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let draft = &app.draft.data.as_ref().unwrap().data;
        assert!(draft.size(0).width.0 <= 1440);
        assert_eq!(draft.as_bytes(0).unwrap()[3], 102);
        assert!(app.preview.is_none() && app.rendering);
    });
    invoke(cx, A::Undo);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.draft.data.is_none() && app.preview.is_none() && !app.dirty());
    });
    cx.update(|window, cx| {
        view.update(cx, |app, cx| {
            app.zoom = 6.;
            cx.notify()
        });
        window.draw(cx).clear(cx);
    });
    drag(cx, &[90, 80, 70, 60]);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let frame = app.draft.data.as_ref().unwrap();
        let l = app.layout.get();
        assert!(frame.rect.w < 512 && frame.rect.h < 512);
        assert!(frame.bounds(l.viewport, l.image).is_some());
        let mut shifted = l.image;
        shifted.origin.x += gpui::px(740.);
        assert!(frame.bounds(l.viewport, shifted).is_none());
    });
    invoke(cx, A::Copy);
    settle(cx);
    cx.update(|_, cx| {
        let clip = cx.read_from_clipboard().unwrap();
        let gpui::ClipboardEntry::Image(data) = &clip.entries[0] else {
            panic!()
        };
        let image = image::load_from_memory(&data.bytes).unwrap().into_rgba8();
        assert_eq!(image.dimensions(), (2048, 1024));
        assert_eq!(image[(2047, 1023)][3], 153);
    });
    drag(cx, &[70, 90, 30, 20]);
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.draft.data.is_none() && !app.rendering);
        let doc = app.doc.as_ref().unwrap();
        assert_eq!(doc.past.len(), 1);
        assert!(doc.current.image.svg.is_some());
        assert_eq!(doc.current.image.pixels.dimensions(), (2048, 1024));
        assert_eq!(doc.current.image.pixels[(2039, 1000)][3], 51);
    });
}

#[gpui::test]
fn wider_edge_cleanup_recolors_then_cuts_the_same_blend(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    let pixels = Arc::new(RgbaImage::from_fn(120, 80, |x, _| {
        let v = match x {
            0..=50 => 255,
            51 => 192,
            52 => 128,
            53 => 64,
            _ => 0,
        };
        Rgba([v, v, 255, 255])
    }));
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.install_file(
                None,
                "edge.png".into(),
                Source {
                    pixels: pixels.clone(),
                    svg: None,
                },
                tasks::texture(&pixels),
                cx,
            )
        })
    });
    for action in [
        A::Tool(Tool::Key),
        A::Mode(0),
        A::ToggleSection(crate::Section::Edges),
        A::Defringe,
        A::Focus(Param::Fringe),
    ] {
        invoke(cx, action)
    }
    cx.simulate_keystrokes("3 enter");
    invoke(cx, A::Color([255, 0, 0]));
    settle(cx);
    let pixel = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| view.read(cx).preview.as_ref().unwrap().image.pixels[(52, 40)].0)
    };
    assert_eq!(pixel(cx), [128, 0, 127, 255]);
    invoke(cx, A::Transparent(true));
    settle(cx);
    assert_eq!(pixel(cx), [0, 0, 255, 127]);
    cx.simulate_keystrokes("m");
    settle(cx);
    assert_eq!(pixel(cx), [128, 128, 128, 255]);
}

#[gpui::test]
fn curve_drag_exact_value_channel_reset_and_restore_all(cx: &mut TestAppContext) {
    use gpui::{MouseButton::Left, point, px};
    use pico::tone::Curve;
    let (view, cx) = editor(cx);
    invoke(cx, A::Quick(Tool::Tone, &A::ToneTab(crate::ToneTab::Curve)));
    invoke(cx, A::CurveChannel(1));
    let graph = cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        view.read(cx).settings.curve_bounds.get()
    });
    assert!(graph.size.height > px(100.));
    let at = |v: f32| {
        point(
            graph.left() + graph.size.width * (64. / 255.),
            graph.bottom() - graph.size.height * (v / 255.),
        )
    };
    let start = at(64.) + point(px(1.), px(3.));
    cx.simulate_mouse_down(start, Left, Default::default());
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.curve_point, 1);
        assert!(app.settings.tone.curves.blank());
    });
    let end = at(99.) + point(px(1.), px(3.));
    cx.simulate_mouse_move(end, Left, Default::default());
    cx.simulate_mouse_up(end, Left, Default::default());
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.tone.curves.0[1].0[1], 99);
        let p = app.preview.as_ref().unwrap().image.pixels[(60, 40)].0;
        assert_eq!(&p[1..], &[60, 30, 255]);
        assert!(p[0] > 90);
    });
    invoke(cx, A::Focus(Param::CurveValue));
    cx.simulate_keystrokes("1 2 3 enter");
    invoke(cx, A::CurveChannel(0));
    invoke(cx, A::CurveShape(Curve::LIGHTS));
    invoke(cx, A::CurveShape(Curve::LINEAR));
    cx.update(|_, cx| assert_eq!(view.read(cx).settings.tone.curves.0[1].0[1], 123));
    invoke(cx, A::ResetCurves);
    settle(cx);
    cx.update(|_, cx| assert!(!view.read(cx).dirty()));
}

#[gpui::test]
fn curve_drafts_use_visible_bounds_and_never_replace_exact_pixels(cx: &mut TestAppContext) {
    use gpui::{MouseButton::Left, point};
    let (view, cx) = editor(cx);
    let rect = pico::edit::Rect::full((2048, 1024));
    let mut img = RgbaImage::from_pixel(rect.w, rect.h, Rgba([64, 128, 214, 255]));
    img[(2018, 999)] = Rgba([64, 230, 10, 129]);
    let src = Source {
        pixels: Arc::new(img),
        svg: None,
    };
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.doc = Some(Document::new(None, "photo.png".into(), src.clone()));
            app.set_base_and_original(tasks::texture(&src.pixels), cx);
        })
    });
    invoke(cx, A::Quick(Tool::Tone, &A::ToneTab(crate::ToneTab::Curve)));
    invoke(cx, A::CurveChannel(1));
    let graph = cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        view.read(cx).settings.curve_bounds.get()
    });
    let at = |v: f32| {
        point(
            graph.left() + graph.size.width * (64. / 255.),
            graph.bottom() - graph.size.height * (v / 255.),
        )
    };
    let drag = |cx: &mut VisualTestContext, from: f32, to: f32| {
        cx.simulate_mouse_down(at(from), Left, Default::default());
        cx.simulate_mouse_move(at(to), Left, Default::default());
        cx.simulate_mouse_up(at(to), Left, Default::default());
        cx.run_until_parked();
    };
    drag(cx, 64., 108.);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let frame = app.draft.data.as_ref().unwrap();
        assert_eq!(frame.rect, rect);
        assert!(frame.data.size(0).width.0 <= 1440);
        assert_eq!(&frame.data.as_bytes(0).unwrap()[..4], &[214, 128, 108, 255]);
        assert!(app.preview.is_none());
    });
    settle(cx);
    cx.update(|w, cx| {
        view.update(cx, |app, cx| {
            assert!(app.draft.data.is_none());
            app.zoom = 6.;
            cx.notify();
        });
        w.draw(cx).clear(cx);
    });
    drag(cx, 108., 32.);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let frame = app.draft.data.as_ref().unwrap();
        assert!(frame.rect.w < 500);
        assert_eq!(frame.data.size(0).width.0 as u32, frame.rect.w);
        assert_eq!(frame.data.as_bytes(0).unwrap()[2], 32);
    });
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let img = &app.doc.as_ref().unwrap().current.image.pixels;
        assert!(app.draft.data.is_none());
        assert_eq!(app.size(), (2048, 1024));
        assert_eq!(img[(2018, 999)].0, [32, 230, 10, 129]);
        assert_eq!(img[(0, 1)].0, [32, 128, 214, 255]);
    });
    invoke(cx, A::Undo);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(
            app.doc.as_ref().unwrap().current.image.pixels[(2018, 999)],
            src.pixels[(2018, 999)]
        );
        assert_eq!(app.settings.tone, pico::tone::Tone::default());
    });
}

#[gpui::test]
fn polygon_shift_drag_history_close_and_protect(cx: &mut TestAppContext) {
    use gpui::MouseButton::Left;
    let (view, cx) = editor(cx);
    invoke(
        cx,
        A::Quick(Tool::Key, &A::StrokeTool(crate::StrokeTool::Polygon)),
    );
    invoke(cx, A::Zoom(10));
    let [a, b, c, d, e] = [(43., 22.), (71., 25.), (71., 54.), (43., 54.), (80., 56.)]
        .map(|(x, y)| position(cx, &view, x, y));
    let m = Default::default();
    let vertices = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| view.read(cx).settings.polygon.points.clone())
    };
    cx.simulate_click(a, m);
    cx.simulate_click(
        b,
        gpui::Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    assert_eq!(vertices(cx), vec![(43, 22), (71, 22)]);
    cx.simulate_keystrokes("enter");
    cx.update(|_, cx| {
        assert!(view.read(cx).pending.is_none());
        assert!(view.read(cx).drawing_polygon());
    });
    for p in [c, d] {
        cx.simulate_click(p, m)
    }
    let base = vertices(cx);
    cx.simulate_mouse_down(c, Left, m);
    cx.simulate_mouse_move(e, Left, m);
    cx.simulate_mouse_up(e, Left, m);
    assert_eq!(vertices(cx)[2], (80, 56));
    cx.simulate_keystrokes("cmd-z");
    assert_eq!(vertices(cx), base);
    cx.simulate_keystrokes("cmd-shift-z");
    assert_eq!(vertices(cx)[2], (80, 56));
    cx.simulate_keystrokes("cmd-z backspace");
    assert_eq!(vertices(cx).len(), 3);
    cx.simulate_keystrokes("cmd-shift-z");
    assert_eq!(vertices(cx), base);
    cx.simulate_click(a, m);
    settle(cx);
    assert!(vertices(cx).is_empty());
    let pixel = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| view.read(cx).preview.as_ref().unwrap().image.pixels[(60, 40)][3])
    };
    assert_eq!(pixel(cx), 0);
    invoke(cx, A::Brush(2));
    for p in [a, b, c, d] {
        cx.simulate_click(p, m)
    }
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(vertices(cx).is_empty());
    assert_eq!(pixel(cx), 0);
    for p in [a, b, c, d] {
        cx.simulate_click(p, m)
    }
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(pixel(cx), 255);
    invoke(cx, A::Undo);
    settle(cx);
    assert_eq!(pixel(cx), 0);
    invoke(cx, A::Undo);
    settle(cx);
    cx.update(|_, cx| assert!(!view.read(cx).dirty()));
}

#[gpui::test]
fn local_polygon_copy_closes_without_applying(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Local));
    invoke(
        cx,
        A::Quick(Tool::Key, &A::StrokeTool(crate::StrokeTool::Polygon)),
    );
    for (x, y) in [(45., 25.), (75., 25.), (75., 55.), (45., 55.)] {
        let p = position(cx, &view, x, y);
        cx.simulate_click(p, Default::default());
    }
    cx.simulate_keystrokes("left shift-up");
    cx.update(|_, cx| assert_eq!(view.read(cx).settings.polygon.points[3], (44, 45)));
    invoke(cx, A::Copy);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Local);
        assert!(app.settings.polygon.points.is_empty());
        assert_eq!(app.settings.refine.strokes.len(), 1);
        assert!(app.doc.as_ref().unwrap().past.is_empty());
        let clip = cx.read_from_clipboard().unwrap();
        let gpui::ClipboardEntry::Image(data) = &clip.entries[0] else {
            panic!()
        };
        let copied = image::load_from_memory(&data.bytes).unwrap().into_rgba8();
        assert_ne!(copied[(60, 40)].0, [90, 60, 30, 255]);
        assert_eq!(copied[(0, 0)].0, [255; 4]);
    });
}

#[gpui::test]
fn switching_tools_keeps_incomplete_polygon_and_commits_valid_polygon_once(
    cx: &mut TestAppContext,
) {
    let (view, cx) = editor(cx);
    invoke(cx, A::StrokeTool(crate::StrokeTool::Polygon));
    let [a, b, c, d] =
        [(33., 20.), (78., 20.), (78., 61.), (33., 61.)].map(|(x, y)| position(cx, &view, x, y));
    for p in [a, b] {
        cx.simulate_click(p, Default::default())
    }
    invoke(cx, A::Tool(Tool::Export));
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Key);
        assert_eq!(app.settings.polygon.points.len(), 2);
        assert!(app.settings.refine.strokes.is_empty());
    });
    for p in [c, d] {
        cx.simulate_click(p, Default::default())
    }
    invoke(cx, A::StrokeTool(crate::StrokeTool::Polygon));
    cx.update(|_, cx| assert_eq!(view.read(cx).settings.polygon.points.len(), 4));
    invoke(cx, A::Tool(Tool::Export));
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Export);
        let doc = app.doc.as_ref().unwrap();
        assert_eq!(doc.past.len(), 1);
        assert_eq!(doc.current.image.pixels[(60, 40)][3], 0);
        assert_eq!(doc.current.image.pixels[(18, 40)][3], 255);
    });
}

#[gpui::test]
fn marquee_shift_reverse_rect_and_ellipse_protection(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::StrokeTool(crate::StrokeTool::Marquee(false)));
    let big = position(cx, &view, 86., 64.);
    let small = position(cx, &view, 25., 18.);
    let shift = gpui::Modifiers {
        shift: true,
        ..Default::default()
    };
    let left = gpui::MouseButton::Left;
    cx.simulate_mouse_down(big, left, shift);
    cx.simulate_mouse_move(small, left, shift);
    cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        assert!(view.read(cx).pending.is_none());
    });
    cx.simulate_mouse_up(small, left, shift);
    settle(cx);
    let alpha = |cx: &mut VisualTestContext, x: u32, y: u32| {
        cx.update(|_, cx| view.read(cx).preview.as_ref().unwrap().image.pixels[(x, y)][3])
    };
    assert_eq!(alpha(cx, 40, 18), 0);
    assert_eq!(alpha(cx, 39, 18), 255);
    assert_eq!(alpha(cx, 86, 64), 0);
    invoke(cx, A::Brush(2));
    invoke(cx, A::StrokeTool(crate::StrokeTool::Marquee(true)));
    cx.simulate_mouse_down(big, left, shift);
    cx.simulate_mouse_move(small, left, shift);
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_up(small, left, shift);
    settle(cx);
    assert_eq!(alpha(cx, 60, 40), 0);
    cx.simulate_mouse_down(big, left, shift);
    cx.simulate_mouse_move(small, left, shift);
    cx.simulate_mouse_up(small, left, shift);
    settle(cx);
    assert_eq!(alpha(cx, 60, 40), 255);
    assert_eq!(alpha(cx, 40, 18), 0);
    invoke(cx, A::Undo);
    settle(cx);
    assert_eq!(alpha(cx, 60, 40), 0);
}

#[gpui::test]
fn marquee_softness_can_update_last_or_next_only_and_undo_recalls_it(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::StrokeTool(crate::StrokeTool::Marquee(false)));
    let field = |cx: &mut VisualTestContext, keys: &str| {
        invoke(cx, A::Focus(Param::ShapeSoftness));
        cx.simulate_keystrokes(keys);
        settle(cx);
    };
    let draw = |cx: &mut VisualTestContext, x: f32| {
        let a = position(cx, &view, x, 5.);
        let b = position(cx, &view, x + 30., 54.);
        let left = gpui::MouseButton::Left;
        cx.simulate_mouse_down(a, left, Default::default());
        cx.simulate_mouse_move(b, left, Default::default());
        cx.simulate_mouse_up(b, left, Default::default());
        settle(cx);
    };
    let alpha = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| view.read(cx).preview.as_ref().unwrap().image.pixels[(11, 30)][3])
    };
    draw(cx, 10.);
    assert_eq!(alpha(cx), 0);
    field(cx, "8 0 enter");
    assert!(alpha(cx) > 180);
    invoke(cx, A::LiveShape);
    field(cx, "0 enter");
    assert!(alpha(cx) > 180);
    draw(cx, 67.);
    invoke(cx, A::LiveShape);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.refine.strokes.len(), 2);
        assert_eq!(app.settings.refine.strokes[1].softness, 0);
    });
    invoke(cx, A::Undo);
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).settings.shape_softness, 80));
    invoke(cx, A::Redo);
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).settings.shape_softness, 0));
}

#[gpui::test]
fn grade_rejects_empty_input_and_reuses_without_the_reference(cx: &mut TestAppContext) {
    use crate::Effect;
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("7");
    invoke(cx, A::Effect(Effect::Grade));
    cx.update(|_, cx| {
        assert!(view.read(cx).pending.is_none());
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(
            include_str!("../../tests/data/tide.svg").into(),
        ))
    });
    invoke(cx, A::GradeRef(true));
    settle(cx);
    invoke(cx, A::GradeMix(0, 100));
    invoke(cx, A::Focus(Param::GradeColor));
    cx.simulate_keystrokes("7 2 enter");
    settle(cx);
    let result = cx.update(|_, cx| {
        let app = view.read(cx);
        let s = &app.settings;
        assert!(s.grade_thumb.is_some());
        let g = s.grade.unwrap();
        assert_eq!((g.light, g.color), (0, 72));
        let out = app.preview.as_ref().unwrap().image.pixels.clone();
        assert_ne!(out[(60, 40)].0, [90, 60, 30, 255]);
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"/>"#.into(),
        ));
        out
    });
    invoke(cx, A::GradeRef(true));
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.error);
        assert_eq!(app.preview.as_ref().unwrap().image.pixels, result);
    });
    invoke(cx, A::CopyAdjustment(None));
    cx.simulate_keystrokes("escape");
    invoke(cx, A::PasteAdjustment);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.effect, Effect::Grade);
        assert!(app.settings.grade_thumb.is_none());
        assert_eq!(app.preview.as_ref().unwrap().image.pixels, result);
    });
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).doc.as_ref().unwrap().current.image.pixels,
            result
        )
    });
}

#[gpui::test]
fn poster_uses_copied_or_shared_inks_without_overwriting_the_shared_palette(
    cx: &mut TestAppContext,
) {
    use crate::{
        Effect,
        ui::{filters::Inks, swatches::Action as Swatch},
    };
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("7");
    invoke(cx, A::Effect(Effect::Poster));
    invoke(cx, A::InkSet(Inks::Mono));
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(
            app.preview.as_ref().unwrap().image.pixels[(60, 40)].0,
            [0, 0, 0, 255]
        );
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("#FF0055 #fff #0000".into()));
    });
    invoke(cx, A::InkSet(Inks::Paste));
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.poster.colors, [[255, 0, 85], [255; 3]]);
        assert_eq!(
            app.preview.as_ref().unwrap().image.pixels[(60, 40)].0,
            [255, 0, 85, 255]
        );
    });
    invoke(cx, A::Swatches(Swatch::Save));
    invoke(cx, A::InkSet(Inks::Select(1)));
    invoke(cx, A::Swatches(Swatch::Save));
    invoke(cx, A::InkSet(Inks::Add));
    invoke(cx, A::Color([1, 2, 3]));
    invoke(cx, A::Focus(Param::Dither));
    cx.simulate_keystrokes("8 0 tab 4 enter");
    settle(cx);
    cx.update(|_, cx| {
        let s = &view.read(cx).settings;
        assert_eq!(s.poster.colors, [[255, 0, 85], [255; 3], [1, 2, 3]]);
        assert_eq!((s.poster.dither, s.poster.grain), (80, 4));
    });
    invoke(cx, A::InkSet(Inks::Remove));
    invoke(cx, A::InkSet(Inks::Start));
    invoke(cx, A::InkSet(Inks::Saved));
    invoke(cx, A::CopyAdjustment(None));
    cx.simulate_keystrokes("escape");
    invoke(cx, A::PasteAdjustment);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.poster.colors, [[255, 0, 85], [255; 3]]);
        assert_eq!(app.settings.effect, Effect::Poster);
        assert_eq!(app.settings.poster.grain, 4);
    });
}

#[gpui::test]
fn popup_vector_hit_retargets_without_flattening_previous_paints(cx: &mut TestAppContext) {
    use gpui::MouseButton::Right;
    let (view, cx) = editor(cx);
    let svg=br#"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="80">
    <rect width="50" height="80" fill="red"/><rect x="70" width="50" height="80" fill="red"/></svg>"#;
    let image = pico::files::decode(svg.to_vec(), true).unwrap();
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.doc = Some(Document::new(None, "twins.svg".into(), image.clone()));
            app.set_base_and_original(tasks::texture(&image.pixels), cx);
        })
    });
    invoke(cx, A::Tool(Tool::Tone));
    for (x, color) in [(96., [23, 61, 200]), (18., [207, 106, 12])] {
        let p = position(cx, &view, x, 30.);
        cx.simulate_mouse_down(p, Right, Default::default());
        cx.simulate_mouse_up(p, Right, Default::default());
        cx.simulate_keystrokes("down down down enter");
        settle(cx);
        cx.update(|_, cx| {
            let app = view.read(cx);
            assert_eq!(app.tool, Tool::Key);
            assert!(app.settings.paint_slot.is_some());
            assert!(app.doc.as_ref().unwrap().past.is_empty());
            assert_eq!(app.target(), [255, 0, 0]);
        });
        invoke(cx, A::Color(color));
        settle(cx);
    }
    cx.update(|_, cx| {
        let app = view.read(cx);
        let src = &app.preview.as_ref().unwrap().image;
        assert!(src.svg.is_some());
        assert_eq!(src.pixels[(96, 30)].0, [23, 61, 200, 255]);
        assert_eq!(src.pixels[(18, 30)].0, [207, 106, 12, 255]);
    });
    invoke(cx, A::Undo);
    settle(cx);
    cx.update(|_, cx| {
        let src = &view.read(cx).preview.as_ref().unwrap().image;
        assert_eq!(src.pixels[(96, 30)].0, [23, 61, 200, 255]);
        assert_eq!(src.pixels[(18, 30)].0, [255, 0, 0, 255]);
    });
}

#[gpui::test]
fn protect_source_colors_without_replacing_the_sample_or_losing_click_coordinates(
    cx: &mut TestAppContext,
) {
    let (view, cx) = editor(cx);
    let a = position(cx, &view, 2., 3.);
    let b = position(cx, &view, 60., 40.);
    cx.simulate_click(a, Default::default());
    cx.simulate_click(
        b,
        gpui::Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    invoke(cx, A::Transparent(true));
    settle(cx);
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).preview.as_ref().unwrap().image.pixels[(60, 40)][3],
            0
        )
    });
    let cmd = gpui::Modifiers {
        platform: true,
        ..Default::default()
    };
    cx.simulate_click(b, cmd);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let s = &app.settings;
        assert_eq!(s.sample, [255; 3]);
        assert_eq!(s.key.protection.unwrap().colors[0], Some([90, 60, 30]));
        assert!(s.key.extra[0].is_some());
        let p = &app.preview.as_ref().unwrap().image.pixels;
        assert_eq!(p[(0, 0)][3], 0);
        assert_eq!(p[(60, 40)].0, [90, 60, 30, 255]);
    });
    cx.simulate_click(b, cmd);
    settle(cx);
    cx.update(|_, cx| assert!(view.read(cx).settings.key.protection.is_none()));
    cx.simulate_mouse_down(b, gpui::MouseButton::Right, Default::default());
    cx.simulate_mouse_up(b, gpui::MouseButton::Right, Default::default());
    cx.simulate_keystrokes("down down down enter");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(
            app.settings.key.protection.unwrap().colors[0],
            Some([90, 60, 30])
        );
        assert_eq!(
            app.preview.as_ref().unwrap().image.pixels[(60, 40)].0,
            [90, 60, 30, 255]
        );
    });
}

#[gpui::test]
fn drag_tolerance_from_sample_tap_jitter_clamp_release_and_wand_undo(cx: &mut TestAppContext) {
    use gpui::{MouseButton::Left, point, px};
    let (view, cx) = editor(cx);
    let start = position(cx, &view, 60., 40.);
    let at = |x| start + point(px(x), px(0.));
    let m = Default::default();
    let tol = |cx: &mut VisualTestContext, p| cx.update(|_, cx| view.read(cx).range(p).0);
    cx.simulate_mouse_down(start, Left, m);
    cx.simulate_mouse_move(at(4.), Left, m);
    assert_eq!(tol(cx, Param::Tolerance), 20);
    cx.simulate_mouse_move(at(24.), Left, m);
    assert_eq!(tol(cx, Param::Tolerance), 30);
    cx.simulate_mouse_move(at(340.), Left, m);
    assert_eq!(tol(cx, Param::Tolerance), 160);
    cx.simulate_mouse_move(at(-60.), Left, m);
    assert_eq!(tol(cx, Param::Tolerance), 0);
    cx.simulate_mouse_up(at(-14.), Left, m);
    settle(cx);
    assert_eq!(tol(cx, Param::Tolerance), 15);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.sample, [90, 60, 30]);
        assert!(app.drag.is_none());
    });
    cx.simulate_keystrokes("escape w");
    cx.simulate_mouse_down(start, Left, m);
    cx.simulate_mouse_move(at(64.), Left, m);
    cx.simulate_mouse_up(at(64.), Left, m);
    settle(cx);
    assert_eq!(tol(cx, Param::BrushTolerance), 58);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let strokes = &app.settings.refine.strokes;
        assert_eq!(strokes.len(), 1);
        let crate::Footprint::Wand(wand) = &strokes[0].shape else {
            panic!()
        };
        assert_eq!(wand.tolerance(), 58);
        assert_eq!(strokes[0].points[0], (60, 40));
    });
    invoke(cx, A::Undo);
    cx.update(|_, cx| assert!(view.read(cx).settings.refine.strokes.is_empty()));
}

#[gpui::test]
fn exact_drag_on_two_megapixel_stripes_never_matches_interpolated_colors(cx: &mut TestAppContext) {
    use crate::{Drag, MaskView};
    let (view, cx) = editor(cx);
    let src = Arc::new(RgbaImage::from_fn(2048, 1024, |x, _| {
        Rgba(if x % 2 == 0 { [255; 4] } else { [0, 0, 0, 255] })
    }));
    cx.update(|w, cx| {
        view.update(cx, |app, cx| {
            app.doc = Some(Document::new(
                None,
                "stripes.png".into(),
                Source {
                    pixels: src.clone(),
                    svg: None,
                },
            ));
            app.set_base_and_original(tasks::texture(&src), cx);
        });
        w.draw(cx).clear(cx);
    });
    let drag = |cx: &mut VisualTestContext, mask| {
        cx.update(|_, cx| {
            view.update(cx, |app, cx| {
                app.drag = Some(Drag::Tolerance(Param::Tolerance, Default::default(), 20));
                app.mask = mask;
                app.settings.mask_view = MaskView::Red;
                app.settings.sample = [255; 3];
                app.settings.key.target = None;
                app.set_number(Param::Tolerance, 0, cx);
            })
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            let app = view.read(cx);
            let frame = &app.draft.data.as_ref().unwrap().data;
            assert!(frame.size(0).width.0 <= 1440);
            let bytes = frame.as_bytes(0).unwrap();
            let expected = if mask {
                [140, 128, 255, 255]
            } else {
                [255, 255, 255, 0]
            };
            assert!(
                bytes
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|&p| p == [0, 0, 0, 255] || p == expected)
            );
            assert!(bytes.as_chunks::<4>().0.contains(&expected));
            assert!(app.mask_stats().is_none());
        });
    };
    drag(cx, false);
    drag(cx, true);
    cx.update(|_, cx| view.update(cx, |app, _| app.drag = None));
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let image = &app.doc.as_ref().unwrap().current.image.pixels;
        assert_eq!(image.dimensions(), src.dimensions());
        assert!(
            image
                .pixels()
                .enumerate()
                .all(|(i, p)| p[3] == if i % 2 == 0 { 0 } else { 255 })
        );
        assert!(app.draft.data.is_none());
    });
}

#[gpui::test]
fn contour_align_output_and_mask_follow_user_radius(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    let pixels = Arc::new(RgbaImage::from_fn(120, 80, |x, _| {
        if x < 60 {
            Rgba([255; 4])
        } else {
            Rgba([31, 47, 70, 255])
        }
    }));
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.install_file(
                None,
                "shadow.png".into(),
                Source {
                    pixels: pixels.clone(),
                    svg: None,
                },
                tasks::texture(&pixels),
                cx,
            )
        })
    });
    for cmd in [
        A::Tool(Tool::Key),
        A::Transparent(true),
        A::ToggleSection(crate::Section::Edges),
        A::Focus(Param::Grow),
    ] {
        invoke(cx, cmd)
    }
    cx.simulate_keystrokes("2 enter");
    settle(cx);
    let px = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| view.read(cx).preview.as_ref().unwrap().image.pixels[(60, 40)].0)
    };
    assert_eq!(px(cx)[3], 0);
    for (keys, expected) in [("3 enter", 255), ("1 enter", 0), ("4 enter", 255)] {
        invoke(cx, A::Focus(Param::EdgeAlign));
        cx.simulate_keystrokes(keys);
        settle(cx);
        assert_eq!(px(cx)[3], expected);
    }
    cx.simulate_keystrokes("m");
    settle(cx);
    assert_eq!(px(cx), [0, 0, 0, 255]);
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let current = &app.doc.as_ref().unwrap().current.image.pixels;
        assert_eq!(current[(59, 40)][3], 0);
        assert_eq!(current[(60, 40)].0, [31, 47, 70, 255]);
    });
}

#[gpui::test]
fn live_backdrop_paste_mask_remove_and_commit(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Mode(0));
    invoke(cx, A::Transparent(true));
    let raw = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="30"><rect width="20" height="30" fill="#142638"/></svg>"##;
    cx.update(|_, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string(raw.into())));
    invoke(cx, A::PastePhoto);
    settle(cx);
    let result = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| view.read(cx).preview.as_ref().unwrap().image.pixels.clone())
    };
    let live = result(cx);
    assert_eq!(live[(11, 5)].0, [20, 38, 56, 255]);
    assert_eq!(live[(60, 40)].0, [90, 60, 30, 255]);
    invoke(cx, A::Place(pico::backdrop::Fit::Contain));
    settle(cx);
    assert_eq!(result(cx)[(0, 0)][3], 0);
    invoke(cx, A::RemovePhoto);
    settle(cx);
    assert_eq!(result(cx)[(60, 3)][3], 0);
    invoke(cx, A::PastePhoto);
    settle(cx);
    cx.simulate_keystrokes("m");
    settle(cx);
    assert_eq!(result(cx)[(60, 40)].0, [0, 0, 0, 255]);
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| {
        let d = view.read(cx).doc.as_ref().unwrap();
        assert_eq!(d.current.image.pixels, live);
        assert_eq!(d.current.label(), "替换背景");
    });
    invoke(cx, A::Undo);
    settle(cx);
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).doc.as_ref().unwrap().current.image.pixels[(11, 5)].0,
            [255; 4]
        )
    });
}

#[gpui::test]
fn backplate_reuses_vector_selection_and_preserves_previous_edits(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    let svg=br#"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="80"><rect fill="white" width="120" height="80"/><circle cx="60" cy="40" r="30" fill="red"/><circle cx="60" cy="40" r="8" fill="white"/></svg>"#;
    let source = pico::files::decode(svg.to_vec(), true).unwrap();
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.set_base_and_original(tasks::texture(&source.pixels), cx);
            app.doc = Some(Document::new(None, "plate.svg".into(), source));
        })
    });
    invoke(cx, A::VectorMode);
    settle(cx);
    let pixel = position(cx, &view, 40., 40.);
    cx.simulate_click(pixel, Default::default());
    invoke(cx, A::Color([55, 90, 123]));
    invoke(cx, A::VectorBackground);
    settle(cx);
    let check = |cx: &mut VisualTestContext, a| {
        cx.update(|_, cx| {
            let app = view.read(cx);
            let preview = &app.preview.as_ref().unwrap().image;
            assert!(preview.svg.is_some());
            assert_eq!(preview.pixels[(1, 1)][3], a);
            assert_eq!(preview.pixels[(60, 40)].0, [255; 4]);
            assert_eq!(preview.pixels[(40, 40)].0, [55, 90, 123, 255]);
        })
    };
    check(cx, 0);
    cx.simulate_keystrokes("cmd-z");
    settle(cx);
    check(cx, 255);
    cx.simulate_keystrokes("cmd-shift-z");
    settle(cx);
    check(cx, 0);
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| {
        let page = &view.read(cx).doc.as_ref().unwrap().current.image;
        assert!(page.svg.is_some());
        assert_eq!(page.pixels[(0, 0)][3], 0);
    });
}
