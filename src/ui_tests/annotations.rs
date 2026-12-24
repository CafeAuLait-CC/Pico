use super::*;

#[gpui::test]
fn select_and_edit_earlier_arrow(cx: &mut TestAppContext) {
    use gpui::{Modifiers, MouseButton::Left};
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("8");
    let drag = |cx: &mut VisualTestContext, (x, y), (u, v), shift| {
        let a = position(cx, &view, x, y);
        let b = position(cx, &view, u, v);
        let m = Modifiers {
            shift,
            ..Default::default()
        };
        cx.simulate_mouse_down(a, Left, m);
        cx.simulate_mouse_move(b, Left, m);
        cx.simulate_mouse_up(b, Left, m);
    };
    drag(cx, (10., 12.), (42., 16.), true);
    drag(cx, (10., 66.), (88., 65.), false);
    cx.simulate_keystrokes("v");
    drag(cx, (22., 12.), (30., 20.), false);
    invoke(cx, A::Color([19, 56, 59]));
    let marks = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let s = &view.read(cx).settings;
            s.ink.snapshot(&s.mark)
        })
    };
    let moved = marks(cx);
    assert_eq!(moved.len(), 2);
    assert_eq!(moved[0].points, [(18, 20), (50, 20)]);
    assert_eq!(moved[0].color, [19, 56, 59]);
    assert_eq!(moved[1].points, [(10, 66), (88, 65)]);
    cx.simulate_keystrokes("backspace");
    assert_eq!(marks(cx), moved[1..]);
    cx.simulate_keystrokes("cmd-z");
    assert_eq!(marks(cx), moved);
    cx.simulate_keystrokes("cmd-z");
    assert_eq!(marks(cx)[0].points, [(10, 12), (42, 12)]);
    cx.simulate_keystrokes("cmd-shift-z enter");
    settle(cx);
    cx.update(|_, cx| {
        let d = view.read(cx).doc.as_ref().unwrap();
        assert_eq!(d.past.len(), 1);
        assert_eq!(d.current.image.pixels[(25, 20)].0, [19, 56, 59, 255]);
    });
}

#[gpui::test]
fn move_stamp_reuse_logo_and_commit(cx: &mut TestAppContext) {
    use gpui::{Modifiers, MouseButton::Left};
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("0");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let s = &mut app.settings.stamp;
            s.logo = Some(RgbaImage::from_pixel(24, 16, Rgba([140, 70, 35, 255])).into());
            s.opacity = 100;
            s.width = 20;
            s.margin = 0;
            app.changed(cx);
        })
    });
    settle(cx);
    let layer = cx.update(|_, cx| view.read(cx).settings.layer.clone().unwrap());
    let a = position(cx, &view, 100., 72.);
    let b = position(cx, &view, 28., 18.);
    let m = Modifiers::default();
    cx.simulate_mouse_down(a, Left, m);
    cx.simulate_mouse_move(b, Left, m);
    cx.simulate_mouse_up(b, Left, m);
    cx.simulate_keystrokes("shift-right down");
    settle(cx);
    cx.update(|_, cx| {
        let s = &view.read(cx).settings;
        assert!(Arc::ptr_eq(&layer, s.layer.as_ref().unwrap()));
        let r = layer.bounds(&s.stamp);
        assert_eq!((r.x, r.y), (34, 11));
    });
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| {
        let pixels = &view.read(cx).doc.as_ref().unwrap().current.image.pixels;
        assert_eq!(pixels[(34, 11)].0, [140, 70, 35, 255]);
        assert_eq!(pixels[(33, 11)].0, [255; 4]);
        assert_eq!(pixels[(100, 72)].0, [255; 4]);
    });
}

#[gpui::test]
fn paste_overlay_with_pending_edit_invalid_input_and_undo(cx: &mut TestAppContext) {
    use gpui::ClipboardItem;
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("4");
    invoke(cx, A::Negative);
    settle(cx);
    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("ordinary text".into())));
    cx.simulate_keystrokes("cmd-shift-v");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.pending.is_some() && app.error);
        assert_eq!(app.tool, Tool::Tone);
        assert!(app.doc.as_ref().unwrap().past.is_empty());
    });
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="12" height="8"><rect width="6" height="8" fill="red"/></svg>"#;
    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string(svg.into())));
    cx.simulate_keystrokes("cmd-shift-v");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Overlay);
        assert_eq!(app.doc.as_ref().unwrap().current.label(), "色彩调整");
        assert_eq!(
            app.preview.as_ref().unwrap().image.pixels[(54, 36)].0,
            [255, 0, 0, 255]
        );
    });
    invoke(cx, A::FlipOverlay);
    cx.simulate_keystrokes("shift-right");
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| {
        let d = view.read(cx).doc.as_ref().unwrap();
        assert_eq!(d.current.label(), "贴图");
        assert_eq!(d.current.image.pixels[(54, 36)].0, [0, 0, 0, 255]);
        assert_eq!(d.current.image.pixels[(70, 36)].0, [255, 0, 0, 255]);
    });
    invoke(cx, A::Undo);
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).doc.as_ref().unwrap().current.label(),
            "色彩调整"
        )
    });
}

#[gpui::test]
fn multiline_annotation_entry_and_reselect(cx: &mut TestAppContext) {
    use crate::Shape;
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Mark));
    invoke(cx, A::Shape(Shape::Text));
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_input("海岬");
    cx.simulate_keystrokes("shift-enter");
    cx.simulate_input("Pico");
    cx.simulate_keystrokes("up");
    cx.simulate_input(" 02");
    cx.simulate_keystrokes("enter");
    invoke(cx, A::CaptionStyle(2));
    let at = position(cx, &view, 10., 8.);
    cx.simulate_click(at, Default::default());
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.mark.label, "海岬 02\nPico");
        assert!(app.preview.is_some() && app.settings.mark.boxed);
    });
    invoke(cx, A::Shape(Shape::Arrow));
    invoke(cx, A::MoveMark(true));
    let at = position(cx, &view, 14., 35.);
    cx.simulate_click(at, Default::default());
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.mark.shape, Shape::Text);
        assert_eq!(app.entry.text, "海岬 02\nPico");
        assert!(app.entry.multiline);
    });
}

#[gpui::test]
fn custom_number_sequence_and_duplicate(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("8");
    invoke(cx, A::Shape(crate::Shape::Number));
    invoke(cx, A::Focus(Param::StartNumber));
    cx.simulate_keystrokes("1 5 enter");
    for x in [20., 65.] {
        let p = position(cx, &view, x, 35.);
        cx.simulate_click(p, Default::default());
    }
    invoke(cx, A::MoveMark(true));
    invoke(cx, A::DuplicateMark);
    invoke(cx, A::MarkOrder(false));
    settle(cx);
    cx.update(|_, cx| {
        let s = &view.read(cx).settings;
        let marks = s.ink.snapshot(&s.mark);
        assert_eq!(
            marks.iter().map(|m| m.number).collect::<Vec<_>>(),
            [17, 15, 16]
        );
    });
}

#[gpui::test]
fn resizing_an_arrow_is_undoable(cx: &mut TestAppContext) {
    use gpui::{Modifiers, MouseButton::Left};
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("8");
    let drag = |cx: &mut VisualTestContext, (x, y), (u, v)| {
        let a = position(cx, &view, x, y);
        let b = position(cx, &view, u, v);
        let m = Modifiers::default();
        cx.simulate_mouse_down(a, Left, m);
        cx.simulate_mouse_move(b, Left, m);
        cx.simulate_mouse_up(b, Left, m);
    };
    drag(cx, (22., 12.), (60., 30.));
    cx.simulate_keystrokes("v");
    drag(cx, (22., 12.), (18., 47.));
    settle(cx);
    let points = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let s = &view.read(cx).settings;
            s.ink.snapshot(&s.mark)[0].points.clone()
        })
    };
    assert_eq!(points(cx), [(18, 47), (60, 30)]);
    drag(cx, (60., 30.), (71., 42.));
    settle(cx);
    assert_eq!(points(cx), [(18, 47), (71, 42)]);
    invoke(cx, A::Undo);
    assert_eq!(points(cx), [(18, 47), (60, 30)]);
    invoke(cx, A::Undo);
    assert_eq!(points(cx), [(22, 12), (60, 30)]);
    invoke(cx, A::Redo);
    assert_eq!(points(cx), [(18, 47), (60, 30)]);
}

#[gpui::test]
fn vector_marks_opt_in_and_switch_back(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    let src=pico::files::decode(br#"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="80"><path fill="blue" d="M0 0H120V80H0Z"/></svg>"#.to_vec(),true).unwrap();
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.doc = Some(Document::new(None, "test.svg".into(), src.clone()));
            app.set_base_and_original(tasks::texture(&src.pixels), cx);
        })
    });
    invoke(cx, A::Tool(Tool::Mark));
    let a = position(cx, &view, 28., 38.);
    let b = position(cx, &view, 85., 52.);
    cx.simulate_mouse_down(a, gpui::MouseButton::Left, Default::default());
    cx.simulate_mouse_move(b, Some(gpui::MouseButton::Left), Default::default());
    cx.simulate_mouse_up(b, gpui::MouseButton::Left, Default::default());
    settle(cx);
    cx.update(|_, cx| assert!(view.read(cx).preview.as_ref().unwrap().image.svg.is_none()));
    invoke(cx, A::VectorMarks);
    settle(cx);
    cx.update(|_, cx| assert!(view.read(cx).preview.as_ref().unwrap().image.svg.is_some()));
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.settings.vector_marks);
        assert!(app.doc.as_ref().unwrap().current.image.svg.is_some());
    });
    invoke(cx, A::VectorMarks);
    cx.update(|_, cx| assert!(!view.read(cx).settings.vector_marks));
}

#[gpui::test]
fn captions_fit_bottom_right_and_can_be_centered(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Mark));
    invoke(cx, A::Shape(crate::Shape::Text));
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_input("海岬");
    cx.simulate_keystrokes("shift-enter");
    cx.simulate_input("No.02");
    cx.simulate_keystrokes("enter");
    invoke(cx, A::CaptionStyle(2));
    invoke(cx, A::AlignCaption(pico::markup::Align::Center));
    let at = position(cx, &view, 119., 79.);
    cx.simulate_click(at, Default::default());
    settle(cx);
    cx.update(|_, cx| {
        let mark = &view.read(cx).settings.mark;
        let [_, _, r, b] = mark.bounds().unwrap();
        assert!(r <= 120. && b <= 80., "{r} {b}");
    });
    invoke(cx, A::PlaceCaption(true));
    settle(cx);
    cx.update(|_, cx| {
        let s = &view.read(cx).settings;
        let [l, _, r, b] = s.mark.bounds().unwrap();
        assert!((l + r - 120.).abs() <= 1.1 && (76.0..=77.1).contains(&b));
        assert_eq!(s.ink.snapshot(&s.mark).len(), 1);
    });
}

#[gpui::test]
fn lens_handles_move_independently_then_undo(cx: &mut TestAppContext) {
    use gpui::MouseButton::Left;
    let (view, cx) = editor(cx);
    let drag = |cx: &mut VisualTestContext, x, y, u, v| {
        let a = position(cx, &view, x, y);
        let b = position(cx, &view, u, v);
        cx.simulate_mouse_down(a, Left, Default::default());
        cx.simulate_mouse_move(b, Left, Default::default());
        cx.simulate_mouse_up(b, Left, Default::default());
        settle(cx)
    };
    invoke(cx, A::Tool(Tool::Mark));
    invoke(cx, A::Shape(crate::Shape::Lens));
    drag(cx, 60., 40., 24., 24.);
    invoke(cx, A::MoveMark(true));
    drag(cx, 24., 24., 90., 18.);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.mark.points, [(60, 40), (90, 18)]);
        assert_eq!(
            app.preview.as_ref().unwrap().image.pixels[(90, 18)].0,
            [90, 60, 30, 255]
        );
    });
    drag(cx, 60., 40., 30., 35.);
    cx.update(|_, cx| assert_eq!(view.read(cx).settings.mark.points, [(30, 35), (90, 18)]));
    invoke(cx, A::Undo);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(
            app.preview.as_ref().unwrap().image.pixels[(90, 18)].0,
            [90, 60, 30, 255]
        );
    });
}

#[gpui::test]
fn pasted_svg_opt_in_uses_vector_preview_and_commit(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    let src=pico::files::decode(br#"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="80"><path fill="blue" d="M0 0H120V80H0Z"/></svg>"#.to_vec(),true).unwrap();
    cx.update(|_,cx|{
        view.update(cx,|app,cx|{
            app.doc=Some(Document::new(None,"test.svg".into(),src.clone()));
            app.set_base_and_original(tasks::texture(&src.pixels),cx);
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(r#"<svg xmlns="http://www.w3.org/2000/svg" width="6" height="6"><rect width="6" height="6" fill="red"/></svg>"#.into()));
        });
    });
    invoke(cx, A::PasteOver);
    settle(cx);
    cx.update(|_, cx| {
        let a = view.read(cx);
        assert_eq!(a.tool, Tool::Overlay);
        assert!(a.settings.stamp.svg.is_some());
        assert!(a.preview.as_ref().unwrap().image.svg.is_none());
    });
    invoke(cx, A::VectorMarks);
    invoke(cx, A::OverlaySize(true));
    settle(cx);
    cx.update(|_, cx| {
        let a = view.read(cx);
        let image = &a.preview.as_ref().unwrap().image;
        assert!(image.svg.is_some());
        assert_eq!(image.pixels[(60, 40)].0, [255, 0, 0, 255]);
        assert_eq!(image.pixels[(0, 0)].0, [0, 0, 255, 255]);
    });
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| {
        let a = view.read(cx);
        let d = a.doc.as_ref().unwrap();
        assert!(d.current.image.svg.is_some());
        assert_eq!(d.current.label(), "矢量贴图");
    });
}

#[gpui::test]
fn crop_lift_can_be_cancelled_or_moved_in_one_undo_step(cx: &mut TestAppContext) {
    use gpui::MouseButton::Left;
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("2");
    let a = position(cx, &view, 56., 36.);
    let b = position(cx, &view, 65., 45.);
    cx.simulate_mouse_down(a, Left, Default::default());
    cx.simulate_mouse_move(b, Left, Default::default());
    cx.simulate_mouse_up(b, Left, Default::default());
    let rect = cx.update(|_, cx| view.read(cx).settings.rect);
    invoke(cx, A::TransferMask(Tool::Overlay));
    settle(cx);
    invoke(cx, A::Reset);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Crop);
        assert_eq!(app.settings.rect, rect);
        assert!(!app.mask);
    });
    invoke(cx, A::TransferMask(Tool::Overlay));
    settle(cx);
    invoke(cx, A::LiftCut(true));
    invoke(cx, A::LiftOrigin);
    cx.simulate_keystrokes("shift-right shift-right enter");
    settle(cx);
    settle(cx);
    cx.update(|_, cx| {
        let doc = view.read(cx).doc.as_ref().unwrap();
        assert_eq!(doc.past.len(), 1);
        let p = &doc.current.image.pixels;
        assert_eq!(p.dimensions(), (120, 80));
        assert_eq!(p[(60, 40)][3], 0);
        assert_eq!(p[(80, 40)].0, [90, 60, 30, 255]);
    });
    invoke(cx, A::Undo);
    settle(cx);
    cx.update(|_, cx| {
        let doc = view.read(cx).doc.as_ref().unwrap();
        assert_eq!(doc.current.image.pixels[(60, 40)].0, [90, 60, 30, 255]);
    });
}

#[gpui::test]
fn overlay_drag_corner_and_shift_bypass_center_snap(cx: &mut TestAppContext) {
    use gpui::{Modifiers, MouseButton::Left};
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Overlay));
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.zoom = 2.;
            app.settings.stamp = pico::stamp::Stamp::overlay(
                (120, 80),
                RgbaImage::from_pixel(40, 20, Rgba([255, 0, 0, 255])).into(),
            );
            app.changed(cx)
        })
    });
    settle(cx);
    let drag = |cx: &mut VisualTestContext, start: (f32, f32), end: (f32, f32), shift| {
        let a = position(cx, &view, start.0, start.1);
        let b = position(cx, &view, end.0, end.1);
        let m = Modifiers {
            shift,
            ..Default::default()
        };
        cx.simulate_mouse_down(a, Left, m);
        cx.simulate_mouse_move(b, Left, m);
        cx.simulate_mouse_up(b, Left, m);
        settle(cx);
        cx.update(|_, cx| view.read(cx).stamp_bounds().unwrap())
    };
    let r = drag(cx, (79.5, 49.5), (99.5, 59.5), false);
    assert_eq!((r.x, r.y, r.w, r.h), (40, 30, 60, 30));
    let r = drag(cx, (70., 45.), (61., 41.), false);
    assert_eq!((r.x, r.y), (30, 25));
    let r = drag(cx, (60., 40.), (61., 41.), true);
    assert_eq!((r.x, r.y), (31, 26));
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.zoom = 8.;
            cx.notify()
        })
    });
    let r = drag(cx, (61., 41.), (59., 39.), false);
    assert_eq!((r.x, r.y), (29, 24));
}

#[gpui::test]
fn revise_applied_text_then_cancel_change_and_undo(cx: &mut TestAppContext) {
    use crate::Shape;
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Mark));
    invoke(cx, A::Shape(Shape::Text));
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_input("海岬");
    cx.simulate_keystrokes("enter");
    let at = position(cx, &view, 8., 8.);
    cx.simulate_click(at, Default::default());
    invoke(cx, A::Shape(Shape::Number));
    cx.simulate_click(at, Default::default());
    settle(cx);
    invoke(cx, A::Apply);
    settle(cx);
    let initial = cx.update(|_, cx| {
        view.read(cx)
            .doc
            .as_ref()
            .unwrap()
            .current
            .image
            .pixels
            .clone()
    });
    invoke(cx, A::Tool(Tool::History));
    invoke(cx, A::ReopenMarks);
    settle(cx);
    cx.simulate_keystrokes("tab");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Mark);
        assert!(app.pending.is_none() && app.settings.revising.is_some());
        assert_eq!(app.entry.text, "海岬");
        assert!(app.entry.multiline);
    });
    cx.simulate_keystrokes("shift-tab");
    cx.update(|_, cx| assert_eq!(view.read(cx).settings.mark.shape, Shape::Number));
    invoke(cx, A::DeleteMark);
    settle(cx);
    cx.update(|_, cx| {
        assert_ne!(
            view.read(cx).preview.as_ref().unwrap().image.pixels,
            initial
        )
    });
    cx.simulate_keystrokes("escape");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.pending.is_none() && app.settings.revising.is_none());
        assert_eq!(app.doc.as_ref().unwrap().current.image.pixels, initial);
    });
    invoke(cx, A::ReopenMarks);
    cx.simulate_keystrokes("tab");
    cx.update(|w, cx| {
        view.update(cx, |a, _| a.entry.active = true);
        w.draw(cx).clear(cx);
    });
    cx.simulate_input(" 02");
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).settings.mark.label, "海岬 02"));
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| {
        let d = view.read(cx).doc.as_ref().unwrap();
        assert_ne!(d.current.image.pixels, initial);
        assert_eq!(d.current.label(), "修改标注");
        assert_eq!(d.past.len(), 2);
    });
    invoke(cx, A::Undo);
    settle(cx);
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).doc.as_ref().unwrap().current.image.pixels,
            initial
        )
    });
    invoke(cx, A::Redo);
    settle(cx);
    invoke(cx, A::ReopenMarks);
    cx.simulate_keystrokes("tab");
    cx.update(|_, cx| assert_eq!(view.read(cx).settings.mark.label, "海岬 02"));
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn choosing_and_cancelling_local_fonts_restores_the_caption(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Mark));
    invoke(cx, A::Shape(crate::Shape::Text));
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_input("海岬 01");
    cx.simulate_keystrokes("enter");
    invoke(cx, A::PlaceCaption(false));
    settle(cx);
    invoke(cx, A::Fonts);
    settle(cx);
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_input("宋体");
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.finder.is_none());
        assert_eq!(app.settings.mark.family, "Songti SC");
        assert_eq!(app.entry.text, "海岬 01");
        assert_eq!(app.settings.mark.label, app.entry.text);
        assert!(app.preview.is_some());
    });
    invoke(cx, A::Fonts);
    settle(cx);
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_input("Menlo");
    cx.simulate_keystrokes("escape");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.mark.family, "Songti SC");
        assert_eq!(app.entry.text, "海岬 01");
    });
}

#[gpui::test]
fn pasted_ink_can_return_to_original_svg_without_losing_placement(cx: &mut TestAppContext) {
    use gpui::ClipboardItem;
    use pico::stamp::Cutout;
    let (view, cx) = editor(cx);
    cx.update(|_, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(
            include_str!("../../tests/data/ink.svg").into(),
        ))
    });
    cx.simulate_keystrokes("cmd-shift-v");
    settle(cx);
    cx.simulate_keystrokes("shift-right");
    invoke(cx, A::FlipOverlay);
    settle(cx);
    let (image, anchor) = cx.update(|_, cx| {
        let s = &view.read(cx).settings.stamp;
        assert!(s.svg.is_some());
        (s.logo.clone().unwrap(), s.anchor)
    });
    invoke(cx, A::PrepareOverlay(Cutout::Ink, true));
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let s = &app.settings.stamp;
        assert_eq!(s.anchor, anchor);
        assert!(s.flip && s.svg.is_none());
        assert!(s.logo.as_ref().unwrap().height() < 160);
        assert!(app.doc.as_ref().unwrap().past.is_empty());
    });
    invoke(cx, A::CopyOverlay);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let stamp = &app.settings.stamp;
        let layer = stamp.layer(app.size()).unwrap();
        let img = crate::overlay::single_image(cx.read_from_clipboard().unwrap()).unwrap();
        assert_eq!(img.pixels.dimensions(), layer.pixels().dimensions());
        assert!(img.pixels.pixels().any(|p| p[3] == 0));
        for (p, q) in img.pixels.pixels().zip(layer.pixels().pixels()) {
            if p[3] == 0 {
                assert_eq!(p.0, [0; 4]);
                assert_eq!(q[3], 0)
            } else {
                assert_eq!(p, q)
            }
        }
        assert!(app.doc.as_ref().unwrap().past.is_empty());
    });
    invoke(cx, A::PrepareOverlay(Cutout::Keep, false));
    settle(cx);
    cx.update(|_, cx| {
        let s = &view.read(cx).settings.stamp;
        assert!(s.flip && s.svg.is_some());
        assert_eq!(s.anchor, anchor);
        assert!(Arc::ptr_eq(s.logo.as_ref().unwrap(), &image));
    });
    invoke(cx, A::PrepareOverlay(Cutout::Ink, true));
    settle(cx);
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).doc.as_ref().unwrap().past.len(), 1));
}

#[gpui::test]
fn empty_signature_leaves_visible_overlay_intact(cx: &mut TestAppContext) {
    use pico::stamp::Cutout;
    let (view, cx) = editor(cx);
    cx.update(|_, cx| {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(
            include_str!("../../tests/data/white-icon.svg").into(),
        ))
    });
    cx.simulate_keystrokes("cmd-shift-v");
    settle(cx);
    invoke(cx, A::PrepareOverlay(Cutout::Ink, true));
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.error);
        assert!(app.settings.stamp.svg.is_some());
        assert!(app.settings.overlay_input.is_none());
        assert!(app.preview.is_some());
    });
}

#[gpui::test]
fn drag_a_callout_and_adjust_the_endpoint_then_undo(cx: &mut TestAppContext) {
    use gpui::MouseButton::Left;
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Mark));
    invoke(cx, A::Shape(crate::Shape::Text));
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_input("入口");
    cx.simulate_keystrokes("enter");
    invoke(cx, A::CaptionStyle(3));
    let end = position(cx, &view, 96., 63.);
    let start = position(cx, &view, 10., 8.);
    let other = position(cx, &view, 89., 17.);
    let drag = |cx: &mut VisualTestContext, a, b| {
        cx.simulate_mouse_down(a, Left, Default::default());
        cx.simulate_mouse_move(b, Left, Default::default());
        cx.simulate_mouse_up(b, Left, Default::default());
        settle(cx);
    };
    drag(cx, end, start);
    invoke(cx, A::MoveMark(true));
    let check = |cx: &mut VisualTestContext, tip| {
        cx.update(|_, cx| {
            let m = &view.read(cx).settings.mark;
            assert_eq!(m.label, "入口");
            assert!(m.leader);
            assert_eq!(m.points, [(10, 8), tip]);
        });
    };
    check(cx, (96, 63));
    drag(cx, end, other);
    check(cx, (89, 17));
    invoke(cx, A::Undo);
    settle(cx);
    check(cx, (96, 63));
    invoke(cx, A::Redo);
    settle(cx);
    check(cx, (89, 17));
    invoke(cx, A::DeleteMark);
    invoke(cx, A::Undo);
    settle(cx);
    check(cx, (89, 17));
    invoke(cx, A::CaptionStyle(0));
    invoke(cx, A::Undo);
    settle(cx);
    check(cx, (89, 17));
}

#[gpui::test]
fn perspective_overlay_keeps_preview_and_committed_pixels_identical(cx: &mut TestAppContext) {
    use gpui::{Modifiers, MouseButton::Left};
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Overlay));
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.zoom = 3.;
            app.settings.stamp = pico::stamp::Stamp::overlay(
                (120, 80),
                RgbaImage::from_pixel(40, 20, Rgba([233, 73, 11, 255])).into(),
            );
            app.changed(cx)
        })
    });
    settle(cx);
    let base = cx.update(|_, cx| view.read(cx).preview.as_ref().unwrap().image.pixels.clone());
    invoke(cx, A::ProjectOverlay(true));
    settle(cx);
    let drag = |cx: &mut VisualTestContext, start: (f32, f32), end: (f32, f32)| {
        let (a, b) = (
            position(cx, &view, start.0 - 0.5, start.1 - 0.5),
            position(cx, &view, end.0 - 0.5, end.1 - 0.5),
        );
        let mods = Modifiers::default();
        cx.simulate_mouse_down(a, Left, mods);
        cx.simulate_mouse_move(a + (b - a) * 0.5, Left, mods);
        cx.simulate_mouse_move(b, Left, mods);
        cx.simulate_mouse_up(b, Left, mods);
        settle(cx);
    };
    drag(cx, (40., 30.), (20., 15.));
    drag(cx, (60., 40.), (72., 51.));
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).settings.stamp.quad,
            Some([(32, 26), (92, 41), (92, 61), (52, 61)])
        );
    });
    cx.simulate_keystrokes("cmd-z");
    settle(cx);
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).settings.stamp.quad,
            Some([(20, 15), (80, 30), (80, 50), (40, 50)])
        )
    });
    cx.simulate_keystrokes("cmd-z");
    settle(cx);
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).settings.stamp.quad,
            Some([(40, 30), (80, 30), (80, 50), (40, 50)])
        )
    });
    cx.simulate_keystrokes("cmd-shift-z cmd-shift-z");
    settle(cx);
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).settings.stamp.quad,
            Some([(32, 26), (92, 41), (92, 61), (52, 61)])
        )
    });
    invoke(cx, A::ProjectOverlay(false));
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).preview.as_ref().unwrap().image.pixels, base));
    invoke(cx, A::ProjectOverlay(true));
    settle(cx);
    drag(cx, (80., 50.), (110., 65.));
    let preview = cx.update(|_, cx| view.read(cx).preview.as_ref().unwrap().image.pixels.clone());
    assert_ne!(preview, base);
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).doc.as_ref().unwrap().current.image.pixels,
            preview
        )
    });
    invoke(cx, A::Undo);
    settle(cx);
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).doc.as_ref().unwrap().current.image.pixels[(60, 40)].0,
            [90, 60, 30, 255]
        )
    });
}
