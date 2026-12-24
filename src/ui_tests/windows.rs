use super::*;

#[gpui::test]
fn quit_rechecks_other_windows_and_close_only_affects_one(cx: &mut TestAppContext) {
    let other = cx.add_window(Pico::new);
    let (view, cx) = editor(cx);
    let page = cx.update(|_, cx| view.read(cx).doc.as_ref().unwrap().current.image.clone());
    other
        .update(cx, |app, _, cx| {
            app.doc = Some(Document::generated("副本.png".into(), page.clone()));
            app.set_base_and_original(tasks::texture(&page.pixels), cx);
        })
        .unwrap();
    cx.simulate_keystrokes("cmd-q");
    settle(cx);
    assert!(cx.pending_prompt().unwrap().1.contains("副本.png"));
    cx.simulate_prompt_answer("取消");
    settle(cx);
    assert_eq!(cx.windows().len(), 2);
    invoke(cx, A::Quit);
    other
        .update(cx, |app, w, cx| app.dispatch(A::Transparent(true), w, cx))
        .unwrap();
    cx.simulate_prompt_answer("放弃修改并退出");
    settle(cx);
    assert_eq!(cx.windows().len(), 2);
    cx.simulate_keystrokes("cmd-w");
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);
    assert!(other.read_with(cx, |app, _| app.dirty()).unwrap());
}

#[gpui::test]
fn quit_all_requires_consent_and_does_not_interrupt_a_job(cx: &mut TestAppContext) {
    let other = cx.add_window(Pico::new);
    let (_, cx) = editor(cx);
    invoke(cx, A::Transparent(true));
    other
        .update(cx, |app, _, _| app.busy = Some("处理中"))
        .unwrap();
    invoke(cx, A::Quit);
    assert!(!cx.has_pending_prompt());
    assert_eq!(cx.windows().len(), 2);
    other.update(cx, |app, _, _| app.busy = None).unwrap();
    invoke(cx, A::Quit);
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("放弃修改并退出");
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 0);
}

#[gpui::test]
fn history_jump_duplicate_and_new_branch(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("3");
    invoke(cx, A::Scale(50));
    invoke(cx, A::Tool(Tool::Tone));
    settle(cx);
    invoke(cx, A::Negative);
    invoke(cx, A::Tool(Tool::History));
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).tool, Tool::History));
    invoke(cx, A::Jump(0));
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.size(), (120, 80));
        assert_eq!(app.doc.as_ref().unwrap().future.len(), 2);
        assert!(!app.dirty());
    });
    invoke(cx, A::Jump(1));
    settle(cx);
    cx.simulate_keystrokes("cmd-d");
    settle(cx);
    assert_eq!(cx.windows().len(), 2);
    let other = cx
        .windows()
        .into_iter()
        .filter_map(|h| h.downcast::<Pico>())
        .find(|h| {
            h.read_with(cx, |app, _| {
                app.doc.as_ref().is_some_and(|d| d.name.contains("副本"))
            })
            .unwrap_or(false)
        })
        .unwrap();
    other
        .read_with(cx, |app, _| {
            assert!(app.dirty());
            assert_eq!(app.size(), (60, 40));
            assert!(app.doc.as_ref().unwrap().past.is_empty());
        })
        .unwrap();
    invoke(cx, A::ReturnToEditor);
    cx.update(|_, cx| assert_eq!(view.read(cx).tool, Tool::Tone));
    invoke(cx, A::Mono);
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| {
        let doc = view.read(cx).doc.as_ref().unwrap();
        assert!(doc.future.is_empty());
        assert_eq!(doc.past.len(), 2);
    });
}

#[gpui::test]
fn blank_canvas_exact_size_and_checked_limits(cx: &mut TestAppContext) {
    cx.update(menu::install);
    let (view, cx) = cx.add_window_view(Pico::new);
    cx.simulate_keystrokes("cmd-shift-n");
    invoke(cx, A::BlankSize(9000, 9000));
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.doc.is_none() && app.error && app.blank.is_some());
    });
    invoke(cx, A::Focus(Param::BlankW));
    cx.simulate_keystrokes("1 2 3 tab 9 8 enter");
    invoke(cx, A::SwapCanvas);
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.size(), (98, 123));
        assert_eq!(app.tool, Tool::Mark);
        assert!(app.blank.is_none() && app.dirty());
        let d = app.doc.as_ref().unwrap();
        let bytes = app.export.encode_source(&d.current.image).unwrap();
        let decoded = pico::files::decode(bytes.data, false).unwrap();
        assert!(decoded.pixels.pixels().all(|p| p[3] == 0));
    });
}

#[gpui::test]
fn blank_document_preserves_active_adjustments_and_input(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("4");
    invoke(cx, A::Negative);
    settle(cx);
    invoke(cx, A::Blank);
    invoke(cx, A::Focus(Param::BlankColor));
    cx.simulate_keystrokes("2 a e enter enter");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.settings.tone.invert && app.pending.is_some() && app.blank.is_none());
        assert_eq!(app.size(), (120, 80));
    });
    let windows = cx.windows();
    assert_eq!(windows.len(), 2);
    assert!(
        windows
            .into_iter()
            .filter_map(|h| h.downcast::<Pico>())
            .any(|h| h
                .read_with(cx, |app, _| {
                    let d = app.doc.as_ref().unwrap();
                    app.size() == (120, 80)
                        && app.dirty()
                        && d.current.image.pixels[(0, 0)].0 == [34, 170, 238, 255]
                })
                .unwrap_or(false))
    );
}

#[gpui::test]
fn information_does_not_apply_or_reset_current_work(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    let path = tempfile::NamedTempFile::with_suffix(".png").unwrap();
    let cfg = pico::files::Export {
        dpi: Some(240),
        ..Default::default()
    };
    cx.update(|_, cx| {
        view.update(cx, |app, _| {
            let doc = app.doc.as_mut().unwrap();
            std::fs::write(path.path(), cfg.encode(&doc.original.pixels).unwrap()).unwrap();
            doc.path = Some(path.path().into());
        })
    });
    invoke(cx, A::Transparent(true));
    settle(cx);
    cx.simulate_keystrokes("cmd-i");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let info = app
            .info
            .as_ref()
            .unwrap()
            .disk
            .as_ref()
            .unwrap()
            .as_ref()
            .unwrap();
        assert_eq!(info.format, "PNG");
        #[cfg(target_os = "macos")]
        assert_eq!(info.dpi, Some(240));
    });
    let folder = tempfile::tempdir().unwrap();
    let copy = folder.path().join("cleaned");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.write_clean_copy(copy.clone(), crate::Format::Png, cx)
        })
    });
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let file = copy.with_extension("png");
        assert_eq!(app.info.as_ref().unwrap().cleaned.as_ref(), Some(&file));
        assert_eq!(
            pico::files::open(&file).unwrap().pixels,
            app.doc.as_ref().unwrap().original.pixels
        );
        assert!(app.pending.is_some() && app.dirty());
    });
    cx.simulate_keystrokes("escape");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.info.is_none());
        assert!(app.pending.is_some() && app.preview.is_some());
        assert!(app.doc.as_ref().unwrap().past.is_empty());
    });
    invoke(cx, A::Info);
    settle(cx);
    invoke(cx, A::SourceDpi(240));
    cx.update(|_, cx| assert_eq!(view.read(cx).export.dpi, Some(240)));
}

#[gpui::test]
fn recent_files_keep_dirty_work_and_ignore_failed_loads(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("测试图.png");
    RgbaImage::from_pixel(110, 108, Rgba([11, 22, 33, 255]))
        .save(&path)
        .unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.open(path.clone(), cx)));
    settle(cx);
    cx.update(|_, cx| {
        assert_eq!(menu::recent::lookup(1, cx), Some(path.clone()));
        view.update(cx, |app, cx| app.open(dir.path().join("missing.png"), cx));
    });
    settle(cx);
    cx.update(|_, cx| assert!(menu::recent::lookup(2, cx).is_none()));
    invoke(cx, A::Example);
    settle(cx);
    cx.simulate_keystrokes("1");
    invoke(cx, A::Transparent(true));
    settle(cx);
    invoke(cx, A::Recent(1));
    assert!(cx.pending_prompt().is_some());
    cx.simulate_prompt_answer("取消");
    settle(cx);
    cx.update(|_, cx| assert!(view.read(cx).dirty()));
    invoke(cx, A::Recent(1));
    cx.simulate_prompt_answer("放弃修改并替换");
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).size(), (110, 108)));
    invoke(cx, A::ClearRecent);
    cx.update(|_, cx| assert!(menu::recent::lookup(1, cx).is_none()));
}

#[gpui::test]
fn copy_adjustment_moves_parameters_between_windows_without_overwriting_edits(
    cx: &mut TestAppContext,
) {
    use crate::ToneTab;
    let other = cx.add_window(Pico::new);
    let (view, cx) = editor(cx);
    cx.update(|_, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string("untouched".into())));
    cx.simulate_keystrokes("4");
    invoke(cx, A::ToneTab(ToneTab::Mixer));
    invoke(cx, A::Band(1));
    invoke(cx, A::Solo);
    invoke(cx, A::Focus(Param::BandHue));
    cx.simulate_keystrokes("4 2 enter cmd-alt-c");
    settle(cx);
    cx.update(|_, cx| {
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().as_deref(),
            Some("untouched")
        );
        assert!(view.read(cx).pending.is_some());
        assert!(cx.try_global::<crate::actions::Copied>().is_some());
    });
    other
        .update(cx, |app, w, cx| {
            let mut pixels = RgbaImage::from_pixel(82, 96, Rgba([90, 60, 30, 255]));
            pixels[(0, 0)] = Rgba([0, 0, 255, 255]);
            let tex = tasks::texture(&pixels);
            app.install_file(
                None,
                "other.png".into(),
                Source {
                    pixels: Arc::new(pixels),
                    svg: None,
                },
                tex,
                cx,
            );
            app.dispatch(A::Tool(Tool::Key), w, cx);
            app.dispatch(A::Transparent(true), w, cx);
            app.dispatch(A::PasteAdjustment, w, cx);
            assert_eq!(app.tool, Tool::Key);
            assert!(app.pending.is_some());
            app.dispatch(A::Reset, w, cx);
            app.dispatch(A::PasteAdjustment, w, cx);
            assert_eq!(app.tool, Tool::Tone);
            assert_eq!(app.settings.tone_tab, ToneTab::Mixer);
            assert_eq!(app.settings.band, 1);
            assert_eq!(app.settings.tone.mixer.bands[1].hue, 42);
            assert!(app.doc.as_ref().unwrap().past.is_empty());
        })
        .unwrap();
    settle(cx);
    other
        .update(cx, |app, w, cx| {
            let preview = &app.preview.as_ref().unwrap().image.pixels;
            assert_eq!(preview.dimensions(), (82, 96));
            let p = preview[(0, 0)];
            assert_eq!(p[0], p[2]);
            app.dispatch(A::Apply, w, cx);
            assert!(app.doc.as_ref().unwrap().current.adjustment.is_some());
        })
        .unwrap();
}

#[gpui::test]
fn copy_future_history_step_to_editable_frame(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Frame));
    invoke(cx, A::CaptionSpace);
    invoke(cx, A::Gradient(true));
    invoke(cx, A::Color([123, 20, 119]));
    settle(cx);
    invoke(cx, A::Apply);
    invoke(cx, A::Undo);
    invoke(cx, A::Tool(Tool::History));
    invoke(cx, A::CopyAdjustment(Some(1)));
    cx.simulate_keystrokes("cmd-alt-v");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Frame);
        assert_eq!(app.settings.pad, [4, 4, 4, 16]);
        assert!(app.settings.split_sides && app.settings.blend_bg && app.settings.gradient.radial);
        assert_eq!(app.settings.gradient.start, [123, 20, 119]);
        assert_eq!(app.doc.as_ref().unwrap().future.len(), 1);
        assert_eq!(app.display_size(), (128, 100));
    });
    invoke(cx, A::Reset);
    settle(cx);
    cx.update(|_, cx| assert!(!view.read(cx).dirty()));
}

#[gpui::test]
fn file_menu_uses_stable_keys_and_edit_menu_uses_adjustment_commands(cx: &mut TestAppContext) {
    use gpui::OwnedMenuItem as Item;
    let (_, cx) = editor(cx);
    cx.update(|_, cx| {
        let list = |cx: &gpui::App, title: &str| {
            cx.get_menus()
                .unwrap()
                .into_iter()
                .find(|m| m.name.as_ref() == title)
                .unwrap()
                .items
        };
        let recent = |cx: &gpui::App| {
            list(cx, "文件")
                .into_iter()
                .find_map(|item| match item {
                    Item::Submenu(m) if m.name.as_ref() == "最近打开" => Some(m),
                    _ => None,
                })
                .unwrap()
        };
        assert!(recent(cx).disabled);
        let commands = |entries: Vec<Item>| {
            entries
                .into_iter()
                .filter_map(|item| {
                    if let Item::Action { name, action, .. } = item {
                        Some((name, action.as_any().downcast_ref::<menu::Invoke>()?.0))
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        };
        let edits = commands(list(cx, "编辑"));
        assert!(edits.contains(&("复制调整".into(), A::CopyAdjustment(None))));
        assert!(edits.contains(&("粘贴调整".into(), A::PasteAdjustment)));
        let first = std::path::Path::new("/A/样张.png");
        let other = std::path::Path::new("/B/样张.png");
        for f in [first, other, first] {
            menu::recent::remember(f, cx);
        }
        let items = recent(cx);
        assert!(!items.disabled);
        assert_eq!(
            commands(items.items),
            vec![
                ("样张.png    —    A".into(), A::Recent(1)),
                ("样张.png    —    B".into(), A::Recent(2)),
                ("清空最近打开记录".into(), A::ClearRecent),
            ]
        );
        menu::recent::clear(cx);
        assert!(recent(cx).disabled);
    });
}

#[gpui::test]
fn browse_folder_skips_failed_files_and_keeps_a_stable_order(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = |n: &str| dir.path().join(n);
    let photo = RgbaImage::from_pixel(15, 25, Rgba([85, 20, 13, 255]));
    for name in [
        ".secret.png",
        "frame2.png",
        "frame10.png",
        "frame1.png",
        "frame5.png",
    ] {
        photo.save(path(name)).unwrap();
    }
    std::fs::write(path("frame3.png"), "invalid").unwrap();
    std::fs::create_dir(path("frame4.png")).unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.open(path("frame1.png"), cx)));
    settle(cx);
    let current = |cx: &mut gpui::VisualTestContext| {
        cx.update(|_, cx| {
            let app = view.read(cx);
            (
                app.doc.as_ref().unwrap().name.clone(),
                app.folder.as_ref().map(|f| f.position()),
                app.error,
            )
        })
    };
    cx.simulate_keystrokes("alt-right");
    settle(cx);
    assert_eq!(
        current(cx),
        ("frame2.png".into(), Some("2 / 5".into()), false)
    );
    photo.save(path("frame6.png")).unwrap();
    std::fs::rename(path("frame5.png"), path("frame5.orig")).unwrap();
    for _ in 0..2 {
        invoke(cx, A::Neighbor(true));
        settle(cx);
        assert_eq!(
            current(cx),
            ("frame2.png".into(), Some("2 / 5".into()), true)
        );
    }
    invoke(cx, A::Neighbor(true));
    settle(cx);
    assert_eq!(
        current(cx),
        ("frame10.png".into(), Some("5 / 5".into()), false)
    );
    invoke(cx, A::RefreshFolder);
    settle(cx);
    cx.simulate_keystrokes("alt-left");
    settle(cx);
    assert_eq!(
        current(cx),
        ("frame6.png".into(), Some("4 / 5".into()), false)
    );
    cx.simulate_keystrokes("1");
    invoke(cx, A::Transparent(true));
    settle(cx);
    invoke(cx, A::Neighbor(true));
    settle(cx);
    cx.simulate_prompt_answer("取消");
    settle(cx);
    assert_eq!(current(cx).0, "frame6.png");
    invoke(cx, A::Neighbor(true));
    settle(cx);
    cx.simulate_prompt_answer("在新窗口打开");
    settle(cx);
    assert_eq!(cx.windows().len(), 2);
    cx.update(|_, cx| assert!(view.read(cx).pending.is_some()));
    invoke(cx, A::Neighbor(true));
    settle(cx);
    cx.simulate_prompt_answer("放弃修改并替换");
    settle(cx);
    assert_eq!(current(cx).0, "frame10.png");
    invoke(cx, A::Neighbor(true));
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).note, "已是最后一张"));
}

#[gpui::test]
fn qr_copy_and_new_vector_use_the_current_entry(cx: &mut TestAppContext) {
    cx.update(menu::install);
    let (view, cx) = cx.add_window_view(Pico::new);
    invoke(cx, A::MakeQr);
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_input("海岬");
    cx.simulate_keystrokes("shift-enter");
    cx.simulate_input("1234");
    settle(cx);
    invoke(cx, A::QrHigh);
    invoke(cx, A::QrScale(8));
    invoke(cx, A::QrInk([26, 49, 80]));
    invoke(cx, A::Copy);
    settle(cx);
    let expected = pico::qr::Matrix::encode("海岬\n1234", true)
        .unwrap()
        .render(8, [26, 49, 80])
        .unwrap();
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.entry.text, "海岬\n1234");
        assert!(app.doc.is_none() && app.qr.is_some());
        let item = cx.read_from_clipboard().unwrap();
        let gpui::ClipboardEntry::Image(data) = &item.entries[0] else {
            panic!()
        };
        assert_eq!(
            &image::load_from_memory(&data.bytes).unwrap().into_rgba8(),
            expected.pixels.as_ref()
        );
    });
    invoke(cx, A::Apply);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.qr.is_none() && app.blank.is_none() && app.dirty());
        assert_eq!(app.tool, Tool::Size);
        assert_eq!(app.doc.as_ref().unwrap().current.image.svg, expected.svg);
    });
}
#[gpui::test]
fn oversized_paste_blocks_qr_and_cancel_preserves_watermark(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Stamp));
    invoke(cx, A::UseText);
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("Pico");
    settle(cx);
    invoke(cx, A::MakeQr);
    cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("1".repeat(3000)))
    });
    cx.simulate_keystrokes("cmd-v enter");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.qr.is_some() && app.error);
        assert_eq!(app.entry.text.len(), 2401);
    });
    invoke(cx, A::Reset);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Stamp);
        assert_eq!(app.entry.text, "Pico");
        assert!(app.qr.is_none() && app.blank.is_none());
        assert_eq!(app.size(), (120, 80));
    });
}

#[gpui::test]
fn placing_qr_is_separate_from_the_pending_resize(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Size));
    invoke(cx, A::Scale(50));
    invoke(cx, A::MakeQr);
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_input(&"xyz".repeat(100));
    invoke(cx, A::QrOverlay);
    settle(cx);
    cx.update(|_, cx| {
        let a = view.read(cx);
        assert!(a.error && a.qr.is_some() && a.pending.is_some());
        assert_eq!(a.size(), (120, 80));
        assert!(a.doc.as_ref().unwrap().past.is_empty());
        assert_eq!(a.entry.text.len(), 300);
        view.update(cx, |a, cx| {
            a.entry.active = true;
            cx.notify()
        });
    });
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("Pico");
    invoke(cx, A::QrOverlay);
    settle(cx);
    cx.update(|_, cx| {
        let a = view.read(cx);
        assert!(a.qr.is_none() && a.settings.stamp.modules);
        assert_eq!(a.tool, Tool::Overlay);
        assert_eq!(a.size(), (60, 40));
        assert_eq!(a.range(Param::ModulePitch), (1, 1, 1));
        assert_eq!(a.doc.as_ref().unwrap().past.len(), 1);
    });
    invoke(cx, A::Apply);
    settle(cx);
    invoke(cx, A::Undo);
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).size(), (60, 40)));
    invoke(cx, A::Undo);
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).size(), (120, 80)));
}

#[gpui::test]
fn switching_appearance_preserves_edit_and_updates_menu(cx: &mut TestAppContext) {
    use crate::ui::theme::{Theme, paper};
    use gpui::OwnedMenuItem as Item;
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Tone));
    invoke(cx, A::Negative);
    settle(cx);
    let image = cx.update(|_, cx| view.read(cx).preview.as_ref().unwrap().image.pixels.clone());
    for (mode, title, bg) in [
        (Theme::Dark, "深色", 0x252527),
        (Theme::Light, "浅色", 0xffffff),
    ] {
        invoke(cx, A::Theme(mode));
        cx.update(|w, cx| {
            w.draw(cx).clear(cx);
            assert_eq!(Theme::current(cx), mode);
            assert_eq!(paper(), bg);
            let items = cx
                .get_menus()
                .unwrap()
                .into_iter()
                .find(|m| m.name.as_ref() == "显示")
                .unwrap()
                .items;
            let sub = items
                .into_iter()
                .find_map(|item| match item {
                    Item::Submenu(m) if m.name.as_ref() == "外观" => Some(m),
                    _ => None,
                })
                .unwrap();
            let checked: Vec<_> = sub
                .items
                .into_iter()
                .filter_map(|item| match item {
                    Item::Action {
                        name,
                        checked: true,
                        ..
                    } => Some(name),
                    _ => None,
                })
                .collect();
            assert_eq!(checked, [title]);
            let app = view.read(cx);
            assert!(Arc::ptr_eq(
                &app.preview.as_ref().unwrap().image.pixels,
                &image
            ));
            assert!(app.doc.as_ref().unwrap().past.is_empty());
        });
    }
}

#[gpui::test]
fn viewer_restores_zoom_and_does_not_edit_or_discard(cx: &mut TestAppContext) {
    use gpui::MouseButton::Left;
    let (view, cx) = editor(cx);
    invoke(cx, A::Mode(0));
    settle(cx);
    let draw = |cx: &mut gpui::VisualTestContext| {
        cx.update(|w, cx| {
            w.draw(cx).clear(cx);
            let app = view.read(cx);
            (
                app.viewing(),
                app.zoom,
                app.pan,
                app.layout.get().viewport.size.width,
            )
        })
    };
    draw(cx);
    invoke(cx, A::Zoom(100));
    invoke(cx, A::Zoom(10));
    let before = draw(cx);
    let revision = cx.update(|_, cx| view.read(cx).revision);
    cx.simulate_keystrokes("f");
    let during = draw(cx);
    assert!(during.0 && during.3 > before.3);
    let a = position(cx, &view, 30., 10.);
    let b = position(cx, &view, 47., 22.);
    cx.simulate_mouse_down(a, Left, Default::default());
    cx.simulate_mouse_move(b, Some(Left), Default::default());
    cx.simulate_mouse_up(b, Left, Default::default());
    assert_ne!(draw(cx).2, during.2);
    cx.simulate_keystrokes("space");
    assert!(cx.update(|_, cx| view.read(cx).before));
    cx.simulate_keystrokes("escape");
    assert_eq!(draw(cx), before);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.revision, revision);
        assert!(app.pending.is_some() && !app.before);
        assert!(app.doc.as_ref().unwrap().past.is_empty());
    });
    cx.simulate_keystrokes("f enter");
    assert_eq!(draw(cx), before);
}

#[gpui::test]
fn viewer_arrows_browse_without_nudging_editor(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    for n in [1, 2] {
        RgbaImage::new(50 * n, 30)
            .save(dir.path().join(format!("sample{n}.png")))
            .unwrap();
    }
    cx.update(|_, cx| view.update(cx, |app, cx| app.open(dir.path().join("sample1.png"), cx)));
    settle(cx);
    cx.simulate_keystrokes("f right");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.viewing() && !app.dirty());
        assert_eq!(app.size(), (100, 30));
    });
    cx.simulate_keystrokes("f");
    assert!(!cx.update(|_, cx| view.read(cx).viewing()));
}

#[gpui::test]
fn viewer_filmstrip_tracks_page_and_protects_dirty_work(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    for n in 0..15 {
        RgbaImage::from_pixel(80 + n, 70, Rgba([255; 4]))
            .save(dir.path().join(format!("{n}.png")))
            .unwrap();
    }
    std::fs::write(dir.path().join("10.png"), b"broken").unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.open(dir.path().join("0.png"), cx)));
    settle(cx);
    let draw = |cx: &mut gpui::VisualTestContext| {
        cx.update(|w, cx| {
            w.draw(cx).clear(cx);
            view.read(cx).strip_state()
        })
    };
    invoke(cx, A::Viewer);
    assert!(draw(cx).is_none());
    cx.simulate_keystrokes("tab");
    settle(cx);
    draw(cx);
    for dir in [true, false, true] {
        invoke(cx, A::FilmStep(dir));
        draw(cx);
    }
    for _ in 0..12 {
        settle(cx);
        draw(cx);
    }
    assert_eq!(draw(cx), Some((9..15, 6, 1)));
    invoke(cx, A::FilmSelect(13));
    settle(cx);
    assert_eq!(cx.update(|_, cx| view.read(cx).size()), (93, 70));
    cx.simulate_keystrokes("tab");
    assert_eq!(draw(cx), None);
    invoke(cx, A::Viewer);
    cx.simulate_keystrokes("1");
    invoke(cx, A::Mode(0));
    settle(cx);
    invoke(cx, A::Viewer);
    cx.simulate_keystrokes("tab");
    draw(cx);
    invoke(cx, A::FilmSelect(14));
    assert!(cx.pending_prompt().is_some());
    cx.simulate_prompt_answer("取消");
    settle(cx);
    cx.simulate_keystrokes("escape");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.size(), (93, 70));
        assert!(app.pending.is_some() && !app.viewing());
        assert!(app.strip_state().is_none());
    })
}

#[gpui::test]
fn reduced_copy_import_can_cancel_and_keeps_the_open_document(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("风景.svg");
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40000" height="2000"><rect width="2000" height="2000" fill="red"/></svg>"#;
    std::fs::write(&path, svg).unwrap();
    cx.update(menu::install);
    let (view, cx) = cx.add_window_view(Pico::new);
    let choose = |cx: &mut VisualTestContext, choice| {
        invoke(cx, A::OpenReduced);
        cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
        settle(cx);
        cx.simulate_prompt_answer(choice);
        settle(cx);
    };
    choose(cx, "取消");
    cx.update(|_, cx| assert!(view.read(cx).doc.is_none()));
    choose(cx, "2048 像素");
    cx.update(|_, cx| {
        let app = view.read(cx);
        let d = app.doc.as_ref().unwrap();
        assert!(d.path.is_none() && d.modified() && d.current.image.svg.is_none());
        assert_eq!(d.name, "风景 · 2048×102.png");
        assert_eq!(d.original.pixels.dimensions(), (2048, 102));
    });
    cx.simulate_keystrokes("1");
    invoke(cx, A::Transparent(true));
    settle(cx);
    choose(cx, "取消");
    assert_eq!(cx.windows().len(), 1);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.pending.is_some());
        assert_eq!(app.doc.as_ref().unwrap().name, "风景 · 2048×102.png");
    });
    choose(cx, "4096 像素");
    assert_eq!(cx.windows().len(), 2);
    cx.update(|_, cx| assert!(view.read(cx).pending.is_some()));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), svg);
}

#[gpui::test]
fn opening_a_large_svg_or_screenshot_offers_resize_in_place(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("海报.svg");
    std::fs::write(&path,r#"<svg xmlns="http://www.w3.org/2000/svg" width="37500" height="1000"><rect width="1500" height="1000" fill="red"/></svg>"#).unwrap();
    cx.update(menu::install);
    let (view, cx) = cx.add_window_view(Pico::new);
    cx.update(|_, cx| view.update(cx, |app, cx| app.open(path, cx)));
    settle(cx);
    cx.simulate_prompt_answer("取消");
    settle(cx);
    cx.update(|_, cx| assert!(view.read(cx).doc.is_none()));
    let path = dir.path().join("截图.png");
    RgbaImage::from_pixel(10, 40000, Rgba([80, 40, 20, 255]))
        .save(&path)
        .unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.open(path, cx)));
    settle(cx);
    cx.simulate_prompt_answer("4096 像素");
    settle(cx);
    cx.update(|_, cx| {
        let doc = view.read(cx).doc.as_ref().unwrap();
        assert!(doc.path.is_none() && doc.modified());
        assert_eq!(doc.original.pixels.dimensions(), (1, 4096));
        assert_eq!(doc.original.pixels[(0, 3000)].0, [80, 40, 20, 255]);
    });
}

#[gpui::test]
fn fit_width_tracks_scroll_thumb_resize_and_viewer_without_editing(cx: &mut TestAppContext) {
    use gpui::{MouseButton::Left, ScrollDelta, ScrollEvent, point, px, size};
    let (view, cx) = editor(cx);
    let pixels = RgbaImage::from_pixel(200, 1700, Rgba([200, 90, 40, 255]));
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let tex = tasks::texture(&pixels);
            app.doc = Some(Document::new(
                None,
                "test.png".into(),
                Source {
                    pixels: Arc::new(pixels),
                    svg: None,
                },
            ));
            app.set_base_and_original(tex, cx);
        })
    });
    let draw = |cx: &mut VisualTestContext| {
        cx.update(|w, cx| {
            w.draw(cx).clear(cx);
            view.read(cx).layout.get()
        })
    };
    draw(cx);
    cx.simulate_keystrokes("cmd-2");
    let top = draw(cx);
    assert_eq!(top.image.top(), top.viewport.top() + px(24.));
    assert_eq!(top.image.size.width, top.viewport.size.width - px(48.));
    cx.simulate_event(ScrollEvent {
        position: top.viewport.center(),
        delta: ScrollDelta::Pixels(point(px(0.), px(-110.))),
        ..Default::default()
    });
    let second = draw(cx);
    assert_eq!(second.scale, top.scale);
    assert!((second.image.top() - top.image.top() + px(110.)).abs() < px(0.5));
    cx.simulate_keystrokes("pagedown");
    assert!(draw(cx).image.top() < second.image.top());
    cx.simulate_keystrokes("end");
    cx.simulate_resize(size(px(945.), px(715.)));
    let last = draw(cx);
    assert!((last.image.bottom() - last.viewport.bottom() + px(24.)).abs() < px(0.5));
    cx.simulate_keystrokes("f cmd-3");
    let viewing = draw(cx);
    assert!((viewing.image.size.height - viewing.viewport.size.height + px(48.)).abs() < px(0.5));
    cx.simulate_keystrokes("escape");
    assert_eq!(draw(cx).image, last.image);
    cx.simulate_keystrokes("home");
    let first = draw(cx);
    let a = point(
        first.viewport.right() - px(7.),
        first.viewport.top() + px(12.),
    );
    let b = point(a.x, first.viewport.bottom() - px(12.));
    cx.simulate_mouse_down(a, Left, Default::default());
    cx.simulate_mouse_move(b, Some(Left), Default::default());
    cx.simulate_mouse_up(b, Left, Default::default());
    assert_eq!(draw(cx).image, last.image);
    cx.simulate_keystrokes("cmd-0");
    cx.update(|_, cx| assert!(!view.read(cx).dirty() && view.read(cx).read_view.is_none()));
}
