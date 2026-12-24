use super::*;

#[gpui::test]
fn selecting_text_preserves_the_page_and_uses_reading_order(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Read));
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let line = |y, text: &str| pico::ocr::Line {
                area: crate::Rect {
                    x: 10,
                    y,
                    w: 90,
                    h: 14,
                },
                text: text.into(),
            };
            app.settings.reading.lines =
                Arc::new(vec![line(2, "中文"), line(24, "Pico"), line(48, "34")]);
            cx.notify();
        })
    });
    for (y, text) in [
        (51., "34"),
        (8., "中文\n34"),
        (51., "中文"),
        (8., "中文\nPico\n34"),
    ] {
        let p = position(cx, &view, 30., y);
        cx.simulate_click(p, Default::default());
        cx.simulate_keystrokes("enter");
        cx.update(|_, cx| assert_eq!(cx.read_from_clipboard().unwrap().text().unwrap(), text));
    }
    cx.simulate_keystrokes("escape");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.settings.reading.lines.is_empty());
        assert!(app.doc.as_ref().unwrap().past.is_empty());
        assert!(!app.dirty());
    });
}

#[gpui::test]
fn selected_lines_become_editable_redactions(cx: &mut TestAppContext) {
    use crate::ui::read::ReadCommand as R;
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Read));
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.settings.reading.lines = Arc::new(
                [0, 30, 70]
                    .map(|y| pico::ocr::Line {
                        area: crate::Rect {
                            x: 0,
                            y,
                            w: 117,
                            h: 10,
                        },
                        text: "123".into(),
                    })
                    .to_vec(),
            );
            cx.notify();
        })
    });
    invoke(cx, A::Read(R::Cover));
    cx.update(|_, cx| assert_eq!(view.read(cx).tool, Tool::Read));
    for i in [0, 2] {
        invoke(cx, A::Read(R::Toggle(i)));
    }
    invoke(cx, A::Read(R::Cover));
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Region);
        assert!(app.doc.as_ref().unwrap().past.is_empty());
        assert_eq!(app.settings.regions.others.len(), 1);
    });
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let doc = app.doc.as_ref().unwrap();
        assert_eq!(doc.past.len(), 1);
        let png = pico::files::Export::default()
            .encode(&doc.current.image.pixels)
            .unwrap();
        let pixels = pico::files::decode(png, false).unwrap().pixels;
        for (x, y, p) in pixels.enumerate_pixels() {
            let expected = if x < 119 && !(12..68).contains(&y) {
                Rgba([30, 30, 33, 255])
            } else {
                doc.original.pixels[(x, y)]
            };
            assert_eq!(*p, expected);
        }
    });
    invoke(cx, A::Undo);
    settle(cx);
    cx.update(|_, cx| assert!(!view.read(cx).dirty()));
}

#[gpui::test]
fn region_drag_adds_and_reselects(cx: &mut TestAppContext) {
    use gpui::MouseButton::Left;
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Region));
    invoke(cx, A::Paint(crate::Treatment::Erase));
    for x in [5., 75.] {
        let a = position(cx, &view, x, 4.);
        let b = position(cx, &view, x + 30., 34.);
        let m = gpui::Modifiers::default();
        cx.simulate_mouse_down(a, Left, m);
        cx.simulate_mouse_move(b, Left, m);
        cx.simulate_mouse_up(b, Left, m);
    }
    let p = position(cx, &view, 20., 19.);
    cx.simulate_click(p, Default::default());
    cx.update(|_, cx| assert_eq!(view.read(cx).settings.rect.x, 5));
    invoke(cx, A::Undo);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let pix = &app.preview.as_ref().unwrap().image.pixels;
        assert_eq!(pix[(6, 7)][3], 255);
        assert_eq!(pix[(76, 7)].0, [0; 4]);
    });
    invoke(cx, A::Redo);
    cx.simulate_keystrokes("right enter");
    settle(cx);
    cx.update(|_, cx| {
        let doc = view.read(cx).doc.as_ref().unwrap();
        let pix = &doc.current.image.pixels;
        assert_eq!(pix[(5, 7)][3], 255);
        assert_eq!(pix[(6, 7)].0, [0; 4]);
        assert_eq!(pix[(76, 7)].0, [0; 4]);
        assert_eq!(doc.past.len(), 1);
    });
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn pdf_open_page_select_resolution_and_export_range(cx: &mut TestAppContext) {
    use crate::Format;
    use crate::ui::pages::{Action as D, FieldName as N};
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pages.pdf");
    let first = dir.path().join("one.png");
    let second = dir.path().join("two.png");
    RgbaImage::from_pixel(96, 48, Rgba([0, 0, 0, 255]))
        .save(&first)
        .unwrap();
    RgbaImage::from_pixel(64, 128, Rgba([140, 10, 40, 255]))
        .save(&second)
        .unwrap();
    pico::pdf::Book {
        quality: None,
        ..Default::default()
    }
    .save(&[first, second], &path, false, |_| true)
    .unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.open(path.clone(), cx)));
    settle(cx);
    cx.simulate_keystrokes("right");
    settle(cx);
    invoke(cx, A::Focus(Param::Page(N::Dpi)));
    cx.simulate_keystrokes("1 9 2 enter");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.value_text(Param::Page(N::Current)), "2");
        assert_eq!(app.value_text(Param::Page(N::Dpi)), "192");
        assert_eq!(app.size(), (120, 80));
        assert!(!app.dirty());
    });
    invoke(cx, A::Pages(D::Only(true)));
    invoke(cx, A::Pages(D::As(Format::WebP)));
    cx.update(|_, cx| view.update(cx, |app, cx| app.export_pages(dir.path().into(), cx)));
    settle(cx);
    let out = dir.path().join("pages-页面");
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 1);
    let page = pico::files::open(&out.join("002.webp")).unwrap();
    assert_eq!(page.pixels.dimensions(), (128, 256));
    assert_eq!(page.pixels[(80, 90)].0, [140, 10, 40, 255]);
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.size(), (128, 256));
        assert_eq!(app.export.dpi, Some(192));
        assert!(app.pages.is_none() && app.dirty());
        assert_eq!(
            &*app.doc.as_ref().unwrap().current.image.pixels,
            &*page.pixels
        );
    });
}

#[gpui::test]
fn local_brush_restore_undo_apply_mask(cx: &mut TestAppContext) {
    use gpui::{Modifiers, MouseButton::Left};
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("b ]");
    cx.update(|_, cx| assert!(view.read(cx).settings.diameter > 6));
    invoke(cx, A::Paint(crate::Treatment::Erase));
    let a = position(cx, &view, 15., 40.);
    let b = position(cx, &view, 90., 40.);
    let mid = position(cx, &view, 60., 40.);
    let m = Modifiers::default();
    cx.simulate_mouse_down(a, Left, m);
    cx.simulate_mouse_move(b, Left, m);
    cx.simulate_mouse_up(b, Left, m);
    settle(cx);
    let at = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| view.read(cx).preview.as_ref().unwrap().image.pixels[(60, 40)].0)
    };
    assert_eq!(at(cx), [0; 4]);
    invoke(cx, A::Brush(2));
    cx.simulate_mouse_down(mid, Left, m);
    cx.simulate_mouse_up(mid, Left, m);
    settle(cx);
    assert_eq!(at(cx), [90, 60, 30, 255]);
    invoke(cx, A::Undo);
    settle(cx);
    assert_eq!(at(cx), [0; 4]);
    cx.simulate_keystrokes("m");
    settle(cx);
    assert_eq!(at(cx), [255; 4]);
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| {
        let doc = view.read(cx).doc.as_ref().unwrap();
        assert_eq!(doc.past.len(), 1);
        assert_eq!(doc.current.image.pixels[(60, 40)].0, [0; 4]);
        assert_eq!(doc.current.image.pixels[(70, 0)].0, [255; 4]);
    });
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn frame_picker_preserves_doc_until_open_and_respects_stride(cx: &mut TestAppContext) {
    use crate::ui::pages::FieldName as N;
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("swatch.apng");
    crate::fixtures::swatch_frames(&path).unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.open(path.clone(), cx)));
    settle(cx);
    cx.simulate_keystrokes("right");
    settle(cx);
    cx.simulate_keystrokes("[ right");
    settle(cx);
    cx.simulate_keystrokes("]");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.value_text(Param::Page(N::First)), "2");
        assert_eq!(app.value_text(Param::Page(N::Last)), "3");
    });
    invoke(cx, A::Pages(crate::ui::pages::Action::Only(false)));
    invoke(cx, A::Pages(crate::ui::pages::Action::Jump(2)));
    settle(cx);
    invoke(cx, A::Focus(Param::Page(N::Stride)));
    cx.simulate_keystrokes("2 enter");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.size(), (120, 80));
        assert_eq!(app.value_text(Param::Page(N::Current)), "2");
        assert_eq!(app.value_text(Param::Page(N::Stride)), "2");
        view.update(cx, |app, cx| app.export_pages(dir.path().into(), cx));
    });
    settle(cx);
    let out = dir.path().join("swatch-帧");
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 3);
    for i in [1, 3, 5] {
        assert!(out.join(format!("{i:04}.png")).is_file());
    }
    cx.simulate_keystrokes("escape");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.pages.is_none() && !app.dirty());
        assert_eq!(app.size(), (120, 80));
        view.update(cx, |app, cx| app.open(path.clone(), cx));
    });
    settle(cx);
    cx.simulate_keystrokes("right");
    settle(cx);
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.size(), (256, 192));
        assert!(app.pages.is_none() && app.dirty());
        assert_eq!(
            app.doc.as_ref().unwrap().current.image.pixels[(10, 10)].0,
            [90, 121, 153, 255]
        );
    });
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn detection_appends_edits_cycles_and_undoes(cx: &mut TestAppContext) {
    use pico::{edit::Rect, privacy::Kind};
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Region));
    let found: Vec<_> = [2, 35, 70]
        .map(|x| Rect {
            x,
            y: 5,
            w: 20,
            h: 22,
        })
        .into();
    for _ in 0..2 {
        cx.update(|_, cx| {
            view.update(cx, |app, cx| {
                app.append_detections(found.clone(), Kind::Face, cx)
            })
        });
        settle(cx);
    }
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.rect, found[2]);
        assert_eq!(app.settings.paint, crate::Treatment::Cover);
        assert_eq!(app.settings.regions.others.len(), 2);
        let img = &app.preview.as_ref().unwrap().image.pixels;
        assert_eq!(img[(36, 6)].0, [63, 63, 63, 255]);
        assert_eq!(img[(34, 6)].0, [255; 4]);
    });
    cx.simulate_keystrokes("tab");
    cx.update(|_, cx| assert_eq!(view.read(cx).settings.rect, found[0]));
    cx.simulate_keystrokes("tab tab shift-tab");
    cx.update(|_, cx| assert_eq!(view.read(cx).settings.rect, found[1]));
    invoke(cx, A::Undo);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.regions.others.len(), 1);
        assert_eq!(
            app.preview.as_ref().unwrap().image.pixels[(36, 6)].0,
            [255; 4]
        );
    });
    invoke(cx, A::Apply);
    settle(cx);
    invoke(cx, A::Undo);
    settle(cx);
    cx.update(|_, cx| assert!(!view.read(cx).dirty()));
}

#[gpui::test]
fn read_text_additive_search_and_return_from_redaction(cx: &mut TestAppContext) {
    use crate::ui::read::ReadCommand as R;
    use pico::ocr::Find;
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Read));
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.settings.rect = crate::Rect {
                x: 5,
                y: 2,
                w: 111,
                h: 76,
            };
            app.settings.reading.lines = Arc::new(
                [
                    "demo@example.com",
                    "日期 2026",
                    "编号 123 456",
                    "P i CO",
                    "www.example.com",
                ]
                .into_iter()
                .enumerate()
                .map(|(i, text)| pico::ocr::Line {
                    area: crate::Rect {
                        x: 10,
                        y: 5 + i as u32 * 14,
                        w: 85,
                        h: 10,
                    },
                    text: text.into(),
                })
                .collect(),
            );
            cx.notify()
        })
    });
    cx.simulate_keystrokes("cmd-f p i c o enter");
    let chosen =
        |cx: &mut gpui::VisualTestContext| cx.update(|_, cx| view.read(cx).settings.reading.text());
    assert_eq!(chosen(cx), "P i CO");
    invoke(cx, A::Read(R::Add(Find::Digits)));
    invoke(cx, A::Read(R::Add(Find::At)));
    cx.simulate_keystrokes("cmd-f cmd-a x y z enter");
    let expected = "demo@example.com\n编号 123 456\nP i CO";
    assert_eq!(chosen(cx), expected);
    invoke(cx, A::Read(R::Cover));
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Region);
        assert_eq!(app.settings.regions.others.len(), 2);
    });
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert_eq!(chosen(cx), expected);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Read);
        assert_eq!(app.settings.rect.x, 5);
        assert_eq!(app.settings.reading.lines.len(), 5);
        assert!(app.pending.is_none() && app.preview.is_none());
        assert_eq!(app.entry.text, "xyz");
        assert!(!app.dirty());
    });
}

#[gpui::test]
fn masked_outside_brush_keeps_visible_selection_on_apply(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("b");
    let center = position(cx, &view, 60., 40.);
    invoke(cx, A::Paint(crate::Treatment::Erase));
    cx.simulate_click(center, Default::default());
    invoke(cx, A::Outside);
    cx.simulate_keystrokes("m");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let mask = &app.preview.as_ref().unwrap().image.pixels;
        assert_eq!(mask[(60, 40)].0, [0, 0, 0, 255]);
        assert_eq!(mask[(0, 0)].0, [255; 4]);
    });
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| {
        let doc = view.read(cx).doc.as_ref().unwrap();
        assert_eq!(doc.past.len(), 1);
        assert_eq!(doc.current.image.pixels[(60, 40)].0, [90, 60, 30, 255]);
        assert_eq!(doc.current.image.pixels[(0, 0)].0, [0; 4]);
    });
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn clip_saves_selected_frames_and_leaves_original_editor_alone(cx: &mut TestAppContext) {
    use crate::ui::pages::{Action as D, FieldName, Setting};
    use pico::frames::{self, Input};
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("swatch.apng");
    crate::fixtures::swatch_frames(&path).unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.open(path.clone(), cx)));
    settle(cx);
    invoke(cx, A::Pages(D::Mode(crate::ui::pages::Mode::Motion)));
    invoke(cx, A::Pages(D::Only(true)));
    invoke(cx, A::Save);
    cx.update(|_, cx| assert!(view.read(cx).note.contains("两帧")));
    invoke(cx, A::Pages(D::Only(false)));
    invoke(cx, A::Pages(D::Set(Setting::Speed(50))));
    for (n, keys) in [
        (FieldName::Stride, "2 enter"),
        (FieldName::Edge, "1 2 8 enter"),
    ] {
        invoke(cx, A::Focus(Param::Page(n)));
        cx.simulate_keystrokes(keys);
        settle(cx);
    }
    let dest = dir.path().join("part");
    cx.simulate_keystrokes("cmd-s");
    cx.simulate_new_path_selection(|_| Some(dest.clone()));
    settle(cx);
    let Input::Frames(seq) = frames::open(&dest.with_extension("apng")).unwrap() else {
        panic!()
    };
    assert_eq!(seq.count(), 3);
    let first = seq.get(1).unwrap();
    assert_eq!(first.image.dimensions(), (128, 96));
    assert_eq!(first.milliseconds, 500.);
    assert_eq!(seq.get(3).unwrap().milliseconds, 250.);
    cx.simulate_keystrokes("escape");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.pages.is_none() && !app.dirty());
        assert_eq!(app.size(), (120, 80));
    });
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn play_selected_group_pauses_on_escape_and_stops_at_end(cx: &mut TestAppContext) {
    use crate::ui::pages::{Action as D, FieldName, Setting};
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("swatch.apng");
    crate::fixtures::swatch_frames(&path).unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.open(path.clone(), cx)));
    settle(cx);
    let state = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| view.read(cx).pages.as_ref().unwrap().playback())
    };
    invoke(cx, A::Pages(D::Mode(crate::ui::pages::Mode::Motion)));
    invoke(cx, A::Pages(D::Set(Setting::Speed(200))));
    invoke(cx, A::Pages(D::Set(Setting::Loop)));
    invoke(cx, A::Focus(Param::Page(FieldName::Stride)));
    cx.simulate_keystrokes("2 enter");
    settle(cx);
    cx.simulate_keystrokes("space");
    cx.run_until_parked();
    assert_eq!(state(cx), (1, true));
    settle(cx);
    assert_eq!(state(cx), (1, true));
    cx.executor().advance_clock(Duration::from_millis(26));
    cx.run_until_parked();
    assert_eq!(state(cx), (3, true));
    cx.simulate_keystrokes("escape");
    settle(cx);
    settle(cx);
    assert_eq!(state(cx), (3, false));
    cx.simulate_keystrokes("space");
    cx.run_until_parked();
    settle(cx);
    settle(cx);
    assert_eq!(state(cx), (5, false));
    cx.simulate_keystrokes("space");
    cx.run_until_parked();
    assert_eq!(state(cx), (1, true));
    invoke(cx, A::Pages(D::Jump(4)));
    settle(cx);
    settle(cx);
    assert_eq!(state(cx), (4, false));
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn clip_background_plays_missing_subject_and_round_trips(cx: &mut TestAppContext) {
    use crate::ui::pages::Action as D;
    use pico::frames::{self, Input};
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("beacon.apng");
    crate::fixtures::beacon_frames(&path).unwrap();
    let original = std::fs::read(&path).unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.open(path.clone(), cx)));
    settle(cx);
    let read = |cx: &mut VisualTestContext| {
        cx.simulate_keystrokes("cmd-c");
        settle(cx);
        cx.update(|_, cx| {
            let item = cx.read_from_clipboard().unwrap();
            let gpui::ClipboardEntry::Image(data) = &item.entries[0] else {
                panic!()
            };
            image::load_from_memory(&data.bytes).unwrap().into_rgba8()
        })
    };
    assert_eq!(read(cx)[(0, 0)][3], 255);
    for op in [D::Mode(crate::ui::pages::Mode::Motion), D::Cutout] {
        invoke(cx, A::Pages(op))
    }
    let first = read(cx);
    assert_eq!(first[(0, 0)][3], 0);
    assert!(first.pixels().any(|p| p[3] == 255));
    invoke(cx, A::Pages(D::Mode(crate::ui::pages::Mode::Stills)));
    assert_eq!(read(cx)[(0, 0)][3], 255);
    invoke(cx, A::Pages(D::Mode(crate::ui::pages::Mode::Motion)));
    invoke(cx, A::Pages(D::Jump(4)));
    assert!(read(cx).pixels().all(|p| p[3] == 0));
    invoke(cx, A::Pages(D::Cutout));
    cx.update(|_, cx| assert!(view.read(cx).error));
    cx.simulate_keystrokes("space");
    cx.executor().advance_clock(Duration::from_millis(210));
    cx.run_until_parked();
    cx.update(|_, cx| assert_eq!(view.read(cx).pages.as_ref().unwrap().playback(), (5, true)));
    let last = read(cx);
    assert_eq!(last[(0, 0)][3], 0);
    assert!(first != last);
    let dest = dir.path().join("cutout.apng");
    invoke(cx, A::Save);
    cx.simulate_new_path_selection(|_| Some(dest.clone()));
    settle(cx);
    let Input::Frames(seq) = frames::open(&dest).unwrap() else {
        panic!()
    };
    assert_eq!(seq.count(), 5);
    for (i, img) in [(1, first), (5, last)] {
        let loaded = seq.get(i).unwrap().image;
        assert_eq!(img.dimensions(), loaded.dimensions());
        let diff = loaded
            .pixels()
            .zip(img.pixels())
            .enumerate()
            .find(|(_, (p, q))| p != q);
        assert!(diff.is_none(), "{i} {diff:?}");
    }
    let blank = seq.get(4).unwrap();
    assert_eq!(blank.milliseconds, 200.);
    assert!(blank.image.pixels().all(|p| p[3] == 0));
    invoke(
        cx,
        A::Pages(D::Set(crate::ui::pages::Setting::Format(
            pico::animation::Format::TransparentGif,
        ))),
    );
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let gif = dir.path().join("copy.gif");
    invoke(cx, A::Save);
    cx.simulate_new_path_selection(|_| Some(gif.clone()));
    settle(cx);
    let Input::Frames(transparent) = frames::open(&gif).unwrap() else {
        panic!()
    };
    for i in 1..=5 {
        let png = seq.get(i).unwrap();
        let frame = transparent.get(i).unwrap();
        assert!(
            frame
                .image
                .pixels()
                .zip(png.image.pixels())
                .all(|(g, p)| g[3] == if p[3] < 128 { 0 } else { 255 })
        );
        assert_eq!(png.milliseconds, frame.milliseconds);
    }
    invoke(cx, A::Pages(D::ClearEffect));
    assert_eq!(read(cx)[(0, 0)][3], 255);
    assert_eq!(std::fs::read(&path).unwrap(), original);
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn paste_rotation_into_sequence_applies_once_to_all_frames(cx: &mut TestAppContext) {
    use crate::ui::pages::Action as D;
    use pico::frames::{self, Input};
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("swatch.apng");
    crate::fixtures::swatch_frames(&path).unwrap();
    invoke(cx, A::Transform(crate::Transform::Right));
    invoke(cx, A::CopyAdjustment(None));
    invoke(cx, A::Undo);
    cx.update(|_, cx| view.update(cx, |app, cx| app.open(path.clone(), cx)));
    settle(cx);
    invoke(cx, A::Pages(D::Mode(crate::ui::pages::Mode::Motion)));
    cx.simulate_keystrokes("cmd-alt-v");
    settle(cx);
    let out = dir.path().join("rotated.apng");
    invoke(cx, A::Save);
    cx.simulate_new_path_selection(|_| Some(out.clone()));
    settle(cx);
    let Input::Frames(seq) = frames::open(&out).unwrap() else {
        panic!()
    };
    let Input::Frames(raw) = frames::open(&path).unwrap() else {
        panic!()
    };
    for i in 1..=seq.count() {
        let image = seq.get(i).unwrap().image;
        assert_eq!(image.dimensions(), (192, 256));
        assert!(image == image::imageops::rotate90(&raw.get(i).unwrap().image));
    }
    invoke(cx, A::Pages(D::Jump(3)));
    invoke(cx, A::Apply);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.pages.is_none());
        assert!(
            app.doc.as_ref().unwrap().current.image.pixels.as_ref() == &seq.get(3).unwrap().image
        );
    });
}

#[gpui::test]
fn barcode_copy_and_cover_use_only_the_selected_box(cx: &mut TestAppContext) {
    use crate::ui::read::ReadCommand as R;
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Read));
    invoke(cx, A::Read(R::Codes(true)));
    let payload = "  https://example.org/\n原文 ";
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let line = |x, text: &str| pico::ocr::Line {
                area: crate::Rect {
                    x,
                    y: 20,
                    w: 24,
                    h: 24,
                },
                text: text.into(),
            };
            app.settings.reading.lines =
                Arc::new(vec![line(10, "0123456789012"), line(50, payload)]);
            cx.notify()
        })
    });
    let p = position(cx, &view, 60., 30.);
    cx.simulate_click(p, Default::default());
    invoke(cx, A::Read(R::Copy));
    cx.update(|_, cx| {
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().as_deref(),
            Some(payload)
        )
    });
    invoke(cx, A::Read(R::Cover));
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Region);
        let img = &app.preview.as_ref().unwrap().image.pixels;
        assert_eq!(img[(10, 30)].0, [255; 4]);
        assert_eq!(img[(48, 18)].0, [30, 30, 33, 255]);
        assert_eq!(img[(60, 40)].0, [30, 30, 33, 255]);
    });
    invoke(cx, A::Read(R::Back));
    invoke(cx, A::Read(R::Codes(false)));
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.settings.reading.lines.is_empty() && !app.dirty());
    });
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn clip_fixed_crop_is_shared_by_preview_copy_and_export(cx: &mut TestAppContext) {
    use crate::ui::pages::{Action as D, CropCmd as C, FieldName as F};
    use gpui::{MouseButton::Left, point, px};
    use pico::frames::{self, Input};
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("source.apng");
    crate::fixtures::swatch_frames(&src).unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.open(src.clone(), cx)));
    settle(cx);
    let state = |cx: &mut VisualTestContext| {
        cx.update(|w, cx| {
            w.draw(cx).clear(cx);
            view.read(cx).pages.as_ref().unwrap().crop_state()
        })
    };
    invoke(cx, A::Pages(D::Mode(crate::ui::pages::Mode::Motion)));
    invoke(cx, A::Pages(D::Crop(C::Edit)));
    let l = state(cx).0;
    let pos =
        |x: f32, y: f32| l.image.origin + point(px((x + 0.5) * l.scale), px((y + 0.5) * l.scale));
    let (start, end) = (pos(51., 28.), pos(178., 123.));
    cx.simulate_mouse_down(start, Left, Default::default());
    cx.simulate_mouse_move(end, Some(Left), Default::default());
    cx.simulate_mouse_up(end, Left, Default::default());
    let mut expected = crate::Rect {
        x: 51,
        y: 28,
        w: 128,
        h: 96,
    };
    assert_eq!(state(cx).1, Some(expected));
    invoke(cx, A::Pages(D::Step(1)));
    settle(cx);
    cx.simulate_keystrokes("right");
    expected.x += 1;
    assert_eq!(state(cx).1, Some(expected));
    invoke(cx, A::Focus(Param::Page(F::CropW)));
    cx.simulate_keystrokes("1 4 0 tab 1 0 0 tab 5 8 tab 3 2 enter");
    expected = crate::Rect {
        x: 58,
        y: 32,
        w: 140,
        h: 100,
    };
    assert_eq!(state(cx).1, Some(expected));
    cx.simulate_keystrokes("enter");
    settle(cx);
    invoke(cx, A::Pages(D::Crop(C::Edit)));
    invoke(cx, A::Pages(D::Crop(C::Center(1, 1))));
    assert_eq!(state(cx).1.unwrap().w, 192);
    cx.simulate_keystrokes("escape");
    assert_eq!(state(cx).1, Some(expected));
    invoke(cx, A::Pages(D::Mode(crate::ui::pages::Mode::Stills)));
    assert_eq!(state(cx).1, None);
    invoke(cx, A::Pages(D::Mode(crate::ui::pages::Mode::Motion)));
    assert_eq!(state(cx).1, Some(expected));
    cx.simulate_keystrokes("cmd-c");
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
            (140, 100)
        )
    });
    invoke(
        cx,
        A::Pages(D::Set(crate::ui::pages::Setting::Format(
            pico::animation::Format::WebP,
        ))),
    );
    let dest = dir.path().join("part.webp");
    invoke(cx, A::Save);
    cx.simulate_new_path_selection(|_| Some(dest.clone()));
    settle(cx);
    let read = |path| match frames::open(path).unwrap() {
        Input::Frames(s) => s,
        _ => panic!(),
    };
    let input = read(&src);
    let output = read(&dest);
    assert_eq!(output.count(), input.count());
    for i in 1..=output.count() {
        let frame = input.get(i).unwrap();
        let actual = output.get(i).unwrap();
        assert_eq!(frame.milliseconds, actual.milliseconds);
        assert_eq!(actual.image.dimensions(), (140, 100));
        assert!(expected.crop(&frame.image).unwrap() == actual.image)
    }
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn pause_on_return_leg_does_not_switch_back_to_forward(cx: &mut TestAppContext) {
    use crate::ui::pages::{Action as D, Setting};
    use pico::frames::Order;
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.apng");
    crate::fixtures::swatch_frames(&path).unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.open(path, cx)));
    settle(cx);
    for action in [
        D::Mode(crate::ui::pages::Mode::Motion),
        D::Set(Setting::Order(Order::Bounce)),
    ] {
        invoke(cx, A::Pages(action))
    }
    let read = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| view.read(cx).pages.as_ref().unwrap().playback())
    };
    let tick = |cx: &mut VisualTestContext| {
        cx.executor().advance_clock(Duration::from_millis(126));
        cx.run_until_parked()
    };
    invoke(cx, A::Before);
    assert_eq!(read(cx), (1, true));
    for i in [2, 3, 4, 5, 4] {
        tick(cx);
        assert_eq!(read(cx), (i, true))
    }
    invoke(cx, A::Reset);
    assert_eq!(read(cx), (4, false));
    invoke(cx, A::Before);
    tick(cx);
    assert_eq!(read(cx), (3, true));
    invoke(cx, A::Pages(D::Jump(1)));
    invoke(cx, A::Pages(D::Set(Setting::Order(Order::Reverse))));
    invoke(cx, A::Pages(D::Set(Setting::Loop)));
    invoke(cx, A::Before);
    assert_eq!(read(cx), (5, true));
    for i in [4, 3, 2, 1] {
        tick(cx);
        assert_eq!(read(cx), (i, i != 1))
    }
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn pdf_selection_survives_dpi_page_turns_and_exports(cx: &mut TestAppContext) {
    use crate::ui::pages::{Action as D, CropCmd as C, FieldName as F};
    use pico::edit::Rect;
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mixed.pdf");
    let paths = [(192, 96), (64, 128), (720, 200)].map(|(w, h)| {
        let src = dir.path().join(format!("{w}.png"));
        RgbaImage::from_fn(w, h, |x, y| Rgba([x as u8, y as u8, 80, 255]))
            .save(&src)
            .unwrap();
        src
    });
    pico::pdf::Book {
        quality: None,
        ..Default::default()
    }
    .save(&paths, &path, false, |_| true)
    .unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.open(path.clone(), cx)));
    settle(cx);
    let go = |cx: &mut VisualTestContext, cmd| {
        invoke(cx, A::Pages(cmd));
        settle(cx);
    };
    let selection = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| view.read(cx).pages.as_ref().unwrap().crop_state().1)
    };
    go(cx, D::Dpi(96));
    go(cx, D::Crop(C::Edit));
    invoke(cx, A::Focus(Param::Page(F::CropW)));
    cx.simulate_keystrokes("6 5 tab 3 1 tab 2 3 tab 1 3 enter");
    let r = Rect {
        x: 23,
        y: 13,
        w: 65,
        h: 31,
    };
    assert_eq!(selection(cx), Some(r));
    go(cx, D::Step(1));
    assert_eq!(
        selection(cx),
        Some(Rect {
            x: 8,
            y: 17,
            w: 21,
            h: 42
        })
    );
    cx.simulate_keystrokes("enter");
    go(cx, D::Step(-1));
    assert_eq!(selection(cx), Some(r));
    go(cx, D::Dpi(600));
    go(cx, D::Jump(3));
    cx.update(|w, cx| w.draw(cx).clear(cx));
    settle(cx);
    cx.update(|_, cx| assert!(view.read(cx).pages.as_ref().unwrap().has_crop_detail()));
    go(cx, D::Jump(1));
    go(cx, D::Dpi(192));
    assert_eq!(
        selection(cx),
        Some(Rect {
            x: 46,
            y: 26,
            w: 130,
            h: 62
        })
    );
    go(cx, D::Dpi(96));
    go(cx, D::Crop(C::Edit));
    go(cx, D::Crop(C::Center(1, 1)));
    cx.simulate_keystrokes("escape");
    assert_eq!(selection(cx), Some(r));
    cx.update(|_, cx| view.update(cx, |app, cx| app.export_pages(dir.path().into(), cx)));
    settle(cx);
    let out = dir.path().join("mixed-页面");
    let first = pico::files::open(&out.join("001.png")).unwrap();
    assert_eq!(first.pixels.dimensions(), (65, 31));
    assert_eq!(first.pixels[(0, 0)].0, [23, 13, 80, 255]);
    assert_eq!(
        pico::files::open(&out.join("002.png"))
            .unwrap()
            .pixels
            .dimensions(),
        (21, 42)
    );
    cx.simulate_keystrokes("cmd-c");
    settle(cx);
    cx.update(|_, cx| {
        let item = cx.read_from_clipboard().unwrap();
        let gpui::ClipboardEntry::Image(data) = &item.entries[0] else {
            panic!()
        };
        assert_eq!(
            &image::load_from_memory(&data.bytes).unwrap().into_rgba8(),
            first.pixels.as_ref()
        );
    });
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.update(|_, cx| {
        assert_eq!(
            &view.read(cx).doc.as_ref().unwrap().current.image.pixels,
            &first.pixels
        )
    });
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn sheet_from_an_animation_opens_in_its_own_editor_and_retains_selection(cx: &mut TestAppContext) {
    use crate::ui::pages::{Action as D, CropCmd as C, FieldName as F, Mode, Setting};
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("waves.apng");
    crate::fixtures::swatch_frames(&src).unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.open(src, cx)));
    settle(cx);
    for op in [
        D::Mode(Mode::Motion),
        D::Crop(C::Edit),
        D::Crop(C::Center(1, 1)),
        D::Crop(C::Done),
        D::Mode(Mode::Sheet),
        D::Set(Setting::Order(pico::frames::Order::Reverse)),
    ] {
        invoke(cx, A::Pages(op));
    }
    invoke(cx, A::Focus(Param::Page(F::Columns)));
    cx.simulate_keystrokes("2 tab 3 enter");
    invoke(cx, A::Focus(Param::Page(F::Stride)));
    cx.simulate_keystrokes("2 enter");
    invoke(cx, A::Focus(Param::Page(F::Edge)));
    cx.simulate_keystrokes("9 6 enter");
    invoke(cx, A::Pages(D::Export));
    settle(cx);
    assert_eq!(cx.windows().len(), 2);
    let found = cx
        .windows()
        .into_iter()
        .filter_map(|h| h.downcast::<Pico>())
        .any(|h| {
            h.read_with(cx, |app, _| {
                let Some(doc) = &app.doc else { return false };
                if doc.name != "waves-帧图.png" {
                    return false;
                }
                assert!(app.dirty());
                let img = &doc.current.image.pixels;
                assert_eq!(img.dimensions(), (195, 195));
                let plan = &app.settings.slices;
                assert_eq!((plan.cols, plan.rows, plan.gap), (2, 2, 3));
                assert!(plan.skipped.contains(&3));
                assert_eq!(
                    app.sheet_layout.as_ref().unwrap().delays,
                    [125., 250., 250.]
                );
                assert_eq!(img[(1, 1)].0, [224, 82, 42, 255]);
                assert_eq!(img[(100, 1)].0, [166, 196, 212, 255]);
                assert_eq!(img[(1, 100)].0, [28, 41, 66, 255]);
                assert_eq!(img[(100, 100)].0, [0; 4]);
                assert_eq!(img[(96, 45)].0, [0; 4]);
                true
            })
            .unwrap_or(false)
        });
    assert!(found);
    cx.update(|_, cx| {
        let pages = view.read(cx).pages.as_ref().unwrap();
        assert_eq!(pages.range(F::Stride).0, 2);
        assert_eq!(pages.crop_state().1.unwrap().w, 192);
    });
}

#[gpui::test]
fn table_separators_have_independent_history_and_copy_only_selected_cells(cx: &mut TestAppContext) {
    use crate::ui::read::ReadCommand as R;
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Read));
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let cell = |x, y, text: &str| pico::ocr::Line {
                area: crate::Rect { x, y, w: 20, h: 10 },
                text: text.into(),
            };
            app.settings.reading.lines = Arc::new(vec![
                cell(5, 10, "甲"),
                cell(5, 30, "乙"),
                cell(75, 10, "8"),
                cell(75, 30, "9"),
                cell(1, 60, "附注"),
            ]);
            cx.notify();
        })
    });
    for i in 0..4 {
        invoke(cx, A::Read(R::Toggle(i)));
    }
    invoke(cx, A::Read(R::Table(true)));
    let at = position(cx, &view, 50., 17.);
    cx.simulate_click(at, Default::default());
    for (keys, text) in [
        ("cmd-c", "甲 8\n乙 9"),
        ("cmd-z enter", "甲\t8\n乙\t9"),
        ("cmd-shift-z enter", "甲 8\n乙 9"),
    ] {
        cx.simulate_keystrokes(keys);
        cx.update(|_, cx| assert_eq!(cx.read_from_clipboard().unwrap().text().unwrap(), text));
    }
    cx.simulate_keystrokes("escape");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.settings.reading.table.is_none());
        assert_eq!(app.settings.reading.selected.len(), 4);
        assert!(!app.dirty());
    });
}

#[gpui::test]
fn table_correct_tab_cancel_copy_and_undo(cx: &mut TestAppContext) {
    use crate::ui::read::ReadCommand as R;
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Read));
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let cell = |x, text: &str| pico::ocr::Line {
                area: crate::Rect {
                    x,
                    y: 10,
                    w: 20,
                    h: 10,
                },
                text: text.into(),
            };
            app.settings.reading.lines = Arc::new(vec![cell(5, "甲"), cell(75, "8")]);
            cx.notify();
        })
    });
    invoke(cx, A::Read(R::Table(true)));
    invoke(cx, A::Read(R::Cell(0, 0)));
    cx.simulate_keystrokes("cmd-a");
    cx.update(|_, cx| view.update(cx, |app, _| app.entry.insert("测试")));
    cx.simulate_keystrokes("tab cmd-a 3 escape enter");
    cx.update(|_, cx| assert_eq!(cx.read_from_clipboard().unwrap().text().unwrap(), "测试\t8"));
    invoke(cx, A::Read(R::Cell(0, 0)));
    cx.simulate_keystrokes("shift-tab cmd-a 9 enter enter");
    cx.update(|_, cx| assert_eq!(cx.read_from_clipboard().unwrap().text().unwrap(), "测试\t9"));
    cx.simulate_keystrokes("cmd-z cmd-z cmd-c");
    cx.update(|_, cx| assert_eq!(cx.read_from_clipboard().unwrap().text().unwrap(), "甲\t8"));
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn multiple_effects_keep_empty_frames_and_undo_restores_crop(cx: &mut TestAppContext) {
    use crate::ui::pages::{Action as D, CropCmd, Mode};
    use pico::{
        batch::Adjustment,
        edit::Edit,
        frames::{self, Input},
        outline::Outline,
    };
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("input.apng");
    crate::fixtures::beacon_frames(&path).unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.open(path.clone(), cx)));
    settle(cx);
    let read = |cx: &mut VisualTestContext| {
        invoke(cx, A::Copy);
        settle(cx);
        cx.update(|_, cx| {
            crate::overlay::single_image(cx.read_from_clipboard().unwrap())
                .unwrap()
                .pixels
        })
    };
    invoke(cx, A::Pages(D::Mode(Mode::Motion)));
    invoke(cx, A::Pages(D::Cutout));
    settle(cx);
    invoke(cx, A::Pages(D::Crop(CropCmd::Center(1, 1))));
    invoke(cx, A::Pages(D::Crop(CropCmd::Done)));
    let square = read(cx);
    assert_eq!(square.dimensions(), (320, 320));
    let outline = Outline {
        width: 8,
        ..Default::default()
    };
    let step = Adjustment::capture(&Edit::Outline(outline), (400, 320)).unwrap();
    cx.update(|_, cx| cx.set_global(crate::actions::Copied(step)));
    cx.simulate_keystrokes("cmd-alt-v");
    settle(cx);
    let first = read(cx);
    assert_eq!(first.dimensions(), (416, 336));
    assert_eq!(first[(0, 0)][3], 0);
    cx.simulate_keystrokes("cmd-z");
    settle(cx);
    assert_eq!(read(cx), square);
    cx.simulate_keystrokes("cmd-shift-z");
    settle(cx);
    assert_eq!(read(cx), first);
    invoke(cx, A::Pages(D::RemoveEffect(0)));
    settle(cx);
    assert_eq!(read(cx)[(20, 20)][3], 255);
    cx.simulate_keystrokes("cmd-z");
    settle(cx);
    let out = dir.path().join("output.apng");
    invoke(cx, A::Save);
    cx.simulate_new_path_selection(|_| Some(out.clone()));
    settle(cx);
    let Input::Frames(result) = frames::open(&out).unwrap() else {
        panic!()
    };
    assert_eq!(result.count(), 5);
    for i in 1..=5 {
        invoke(cx, A::Pages(D::Jump(i)));
        settle(cx);
        let preview = read(cx);
        let frame = result.get(i).unwrap();
        assert!(preview.as_ref() == &frame.image, "frame {i}");
        assert_eq!(preview.dimensions(), (416, 336));
        assert_eq!(preview.pixels().all(|p| p[3] == 0), i == 4);
    }
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn motion_size_budget_updates_screen_after_real_resize(cx: &mut TestAppContext) {
    use crate::ui::pages::{Action as D, FieldName, Mode};
    use pico::frames::{self, Input};
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("input.apng");
    crate::fixtures::beacon_frames(&path).unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.open(path.clone(), cx)));
    settle(cx);
    invoke(cx, A::Pages(D::Mode(Mode::Motion)));
    invoke(cx, A::Focus(Param::Page(FieldName::Limit)));
    cx.simulate_keystrokes("4 enter");
    let dest = dir.path().join("small.apng");
    invoke(cx, A::Save);
    cx.simulate_new_path_selection(|_| Some(dest.clone()));
    settle(cx);
    assert!(dest.metadata().unwrap().len() <= 4096);
    let Input::Frames(seq) = frames::open(&dest).unwrap() else {
        panic!()
    };
    let (w, h) = seq.get(1).unwrap().image.dimensions();
    assert!(w < 400 && h < 320);
    assert_eq!(seq.count(), 5);
    cx.update(|_, cx| assert!(view.read(cx).note.contains(&format!("{w} × {h} px"))));
}

#[gpui::test]
fn reviewed_searchable_pdf_uses_selected_lines_and_keeps_document_intact(cx: &mut TestAppContext) {
    use crate::ui::read::ReadCommand as R;
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    invoke(cx, A::Tool(Tool::Read));
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.settings.reading.lines = Arc::new(
                ["候选", "省略此行"]
                    .into_iter()
                    .enumerate()
                    .map(|(i, t)| pico::ocr::Line {
                        area: crate::Rect {
                            x: 3,
                            y: 2 + i as u32 * 30,
                            w: 60,
                            h: 15,
                        },
                        text: t.to_owned(),
                    })
                    .collect(),
            );
            cx.notify()
        })
    });
    invoke(cx, A::Read(R::Toggle(0)));
    invoke(cx, A::Read(R::EditLine(0)));
    cx.simulate_keystrokes("cmd-a backspace enter");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.error && app.entry.active);
        assert_eq!(app.settings.reading.line_edit(), Some(0));
        view.update(cx, |app, _| app.entry.insert("Pico"));
    });
    cx.simulate_keystrokes("tab cmd-a 7 escape enter");
    cx.update(|_, cx| {
        assert_eq!(cx.read_from_clipboard().unwrap().text().unwrap(), "Pico");
        let scan = &view.read(cx).settings.reading;
        assert_eq!(scan.lines[1].text, "省略此行");
        assert_eq!(scan.lines[0].area.x, 3);
    });
    cx.simulate_keystrokes("cmd-z");
    cx.update(|_, cx| assert_eq!(view.read(cx).settings.reading.text(), "候选"));
    invoke(cx, A::Redo);
    invoke(cx, A::Read(R::Searchable));
    let path = dir.path().join("selected.pdf");
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    settle(cx);
    let data = std::fs::read(path).unwrap();
    assert!(data.windows(6).any(|w| w == b"<0050>"));
    assert!(!data.windows(6).any(|w| w == b"<7701>"));
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Read);
        assert_eq!(app.settings.reading.text(), "Pico");
        assert!(!app.dirty());
        assert!(app.note.contains("1 行"));
    });
}
