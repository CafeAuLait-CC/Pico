use super::*;

#[gpui::test]
fn collected_colors_shared_but_do_not_change_the_document(cx: &mut TestAppContext) {
    use crate::ui::swatches::Action::*;
    let other = cx.add_window(Pico::new);
    let (view, cx) = editor(cx);
    let page = cx.update(|_, cx| view.read(cx).doc.as_ref().unwrap().current.image.clone());
    other
        .update(cx, |app, _, cx| {
            app.doc = Some(Document::generated("样图.png".into(), page.clone()));
            app.set_base_and_original(tasks::texture(&page.pixels), cx);
        })
        .unwrap();
    invoke(cx, A::Transparent(true));
    settle(cx);
    invoke(cx, A::Inspect);
    for x in [60., 1., 60.] {
        let pos = position(cx, &view, x, 40.);
        cx.simulate_click(
            pos,
            gpui::Modifiers {
                shift: true,
                ..Default::default()
            },
        );
    }
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.inspect && app.pending.is_some());
        assert!(app.doc.as_ref().unwrap().past.is_empty());
    });
    other
        .update(cx, |app, w, cx| {
            app.dispatch(A::Swatches(CopyAll(true)), w, cx);
            assert_eq!(
                cx.read_from_clipboard().unwrap().text().unwrap(),
                ":root {\n  --color-1: #5A3C1E;\n  --color-2: #FFFFFF00;\n}"
            );
            app.dispatch(A::Swatches(Remove([255, 255, 255, 0])), w, cx);
        })
        .unwrap();
    invoke(cx, A::Swatches(CopyAll(false)));
    cx.update(|_, cx| assert_eq!(cx.read_from_clipboard().unwrap().text().unwrap(), "#5A3C1E"));
    cx.simulate_keystrokes("escape");
    invoke(cx, A::Transparent(false));
    invoke(cx, A::Details);
    invoke(cx, A::Swatches(Use([90, 60, 30, 255])));
    settle(cx);
    cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        let app = view.read(cx);
        assert_eq!(app.target(), [90, 60, 30]);
        assert_eq!(app.settings.key.target, Some([90, 60, 30]));
    });
}

#[gpui::test]
fn area_picker_uses_same_average_for_copy_selection_and_target(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    let center = position(cx, &view, 60., 40.);
    cx.simulate_keystrokes("i ]");
    cx.simulate_mouse_move(center, None, Default::default());
    cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        let probe = view.read(cx).probe(center).unwrap();
        assert_eq!(probe.code(), "#EDE9E6");
        assert_eq!((probe.area.x, probe.area.y, probe.area.w), (59, 39, 3));
    });
    cx.simulate_click(center, Default::default());
    cx.update(|_, cx| assert_eq!(cx.read_from_clipboard().unwrap().text().unwrap(), "#EDE9E6"));
    cx.simulate_click(center, Default::default());
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).settings.sample, [237, 233, 230]));
    invoke(cx, A::PickTarget);
    cx.simulate_click(center, Default::default());
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).settings.key.target, Some([237, 233, 230])));
    cx.simulate_keystrokes("[");
    cx.update(|_, cx| assert_eq!(view.read(cx).sample_radius, 0));
}

#[gpui::test]
fn loupe_samples_displayed_side_without_editing(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Transparent(true));
    settle(cx);
    invoke(cx, A::Split);
    cx.simulate_keystrokes("i");
    let left = position(cx, &view, 25., 20.);
    let right = position(cx, &view, 90., 20.);
    cx.simulate_mouse_move(right, None, Default::default());
    cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        let app = view.read(cx);
        assert_eq!(app.probe(left).unwrap().code(), "#FFFFFF");
        assert_eq!(app.probe(right).unwrap().code(), "#FFFFFF00");
    });
    cx.simulate_click(right, Default::default());
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(!app.inspect);
        assert!(app.pending.is_some());
        assert!(app.doc.as_ref().unwrap().past.is_empty());
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().unwrap(),
            "#FFFFFF00"
        );
    });
}

#[gpui::test]
fn large_source_tiles_are_released_when_fitting(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    cx.update(|window, cx| {
        let pixels = Arc::new(RgbaImage::from_pixel(8000, 80, Rgba([14, 7, 0, 255])));
        let tex = tasks::texture(&pixels);
        view.update(cx, |app, cx| {
            app.doc = Some(Document::new(
                None,
                "long.png".into(),
                Source { pixels, svg: None },
            ));
            app.set_base_and_original(tex, cx);
        });
        window.draw(cx).clear(cx);
        assert_eq!(view.read(cx).tiles.borrow().count(), 0);
    });
    invoke(cx, A::Zoom(100));
    cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        assert!(view.read(cx).tiles.borrow().count() > 0);
    });
    invoke(cx, A::Zoom(0));
    cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        assert_eq!(view.read(cx).tiles.borrow().count(), 0);
    });
}

#[gpui::test]
fn tool_search_routes_queries_without_touching_caption(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("0");
    invoke(cx, A::UseText);
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_input("海岬 Pico 03");
    settle(cx);
    cx.simulate_keystrokes("cmd-k");
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_input("抠图");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.finder.is_some());
        assert_eq!(app.entry.text, "抠图");
        assert_eq!(app.settings.stamp.text, "海岬 Pico 03");
    });
    cx.simulate_keystrokes("escape");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.finder.is_none());
        assert_eq!(app.entry.text, "海岬 Pico 03");
        assert!(app.pending.is_some());
    });
    cx.simulate_keystrokes("cmd-k");
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_input("蒙版");
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Alpha);
        assert_eq!(app.doc.as_ref().unwrap().past.len(), 1);
    });
}

#[gpui::test]
fn tool_search_wraps_selection_and_ignores_unknown_text(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("cmd-k");
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_keystrokes("up down down enter");
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).tool, Tool::Crop));
    cx.simulate_keystrokes("cmd-k");
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_input("nonsense");
    cx.simulate_keystrokes("down enter");
    cx.update(|_, cx| assert!(view.read(cx).finder.is_some()));
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("SVG PNG");
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).tool, Tool::Export));
}

#[gpui::test]
fn variants_preview_and_export_are_not_document_edits(cx: &mut TestAppContext) {
    use crate::ui::variants::Action as V;
    use pico::variants::Kind;
    let (view, cx) = editor(cx);
    let out = tempfile::tempdir().unwrap();
    invoke(cx, A::Tool(Tool::Variants));
    invoke(cx, A::Variants(V::Kind(Kind::Scale)));
    invoke(cx, A::Focus(Param::VariantBase));
    cx.simulate_keystrokes("6 0 enter");
    invoke(cx, A::Variants(V::Preview(2)));
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.display_size(), (180, 120));
        assert_eq!(app.size(), (120, 80));
        assert!(!app.dirty());
    });
    invoke(cx, A::Variants(V::Remove(1)));
    invoke(cx, A::Variants(V::Add));
    cx.update(|_, cx| view.update(cx, |app, cx| app.save_variants(out.path().into(), cx)));
    settle(cx);
    let dir = out.path().join("page-多尺寸");
    assert!(
        dir.join("page.png").exists()
            && dir.join("page@4x.png").exists()
            && !dir.join("page@2x.png").exists()
    );
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.display_size(), (120, 80));
        assert!(!app.dirty());
        assert!(app.preview.is_none());
    });
}

#[gpui::test]
fn magnified_variant_clipboard_has_exact_size(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Variants));
    cx.simulate_keystrokes("down");
    settle(cx);
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        assert_eq!(view.read(cx).display_size(), (16, 16));
        let scale = view.read(cx).layout.get().scale;
        assert!(scale >= 7. && scale.fract() == 0.);
    });
    cx.simulate_keystrokes("down");
    settle(cx);
    invoke(cx, A::Copy);
    settle(cx);
    cx.update(|_, cx| {
        let clip = cx.read_from_clipboard().unwrap();
        let gpui::ClipboardEntry::Image(data) = clip.entries.first().unwrap() else {
            panic!()
        };
        assert_eq!(
            image::load_from_memory(&data.bytes)
                .unwrap()
                .into_rgba8()
                .dimensions(),
            (32, 32)
        );
    });
    cx.simulate_keystrokes("escape");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.display_size(), (120, 80));
        assert!(app.preview.is_none() && !app.dirty());
    });
}

#[gpui::test]
fn compare_history_copy_export_and_return(cx: &mut TestAppContext) {
    use crate::ui::compare::Action as D;
    use pico::compare::Mode;
    let (view, cx) = editor(cx);
    invoke(cx, A::Color([245, 245, 245]));
    invoke(cx, A::Tool(Tool::Tone));
    settle(cx);
    invoke(cx, A::Tool(Tool::History));
    invoke(cx, A::Tool(Tool::Compare));
    invoke(cx, A::Compare(D::Previous));
    settle(cx);
    invoke(cx, A::Compare(D::Show(Mode::Mask)));
    settle(cx);
    invoke(cx, A::Copy);
    settle(cx);
    cx.update(|_, cx| {
        let clip = cx.read_from_clipboard().unwrap();
        let gpui::ClipboardEntry::Image(i) = clip.entries.first().unwrap() else {
            panic!()
        };
        let png = image::load_from_memory(&i.bytes).unwrap().into_rgba8();
        assert_eq!(png[(0, 0)].0, [255; 4]);
        assert_eq!(png[(60, 40)].0, [0, 0, 0, 255]);
    });
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("差异.png");
    invoke(cx, A::Save);
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    settle(cx);
    let png = pico::files::open(&path).unwrap();
    assert_eq!(png.pixels[(60, 40)].0, [0, 0, 0, 255]);
    invoke(cx, A::Compare(D::New));
    settle(cx);
    assert_eq!(cx.windows().len(), 2);
    invoke(cx, A::Focus(Param::DiffThreshold));
    cx.simulate_keystrokes("1 0 enter");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.dirty() && app.pending.is_none());
        assert_eq!(app.settings.compare.threshold, 10);
        assert!(
            app.preview
                .as_ref()
                .unwrap()
                .image
                .pixels
                .pixels()
                .all(|p| p[0] == 0)
        );
    });
    invoke(cx, A::Compare(D::Show(Mode::Reference)));
    settle(cx);
    invoke(cx, A::Split);
    cx.update(|_, cx| assert!(view.read(cx).split.is_some()));
    cx.simulate_keystrokes("escape escape");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Tone);
        assert!(app.dirty() && app.preview.is_none());
        let d = app.doc.as_ref().unwrap();
        assert_eq!(d.past.len(), 1);
        assert_eq!(d.current.image.pixels[(0, 0)].0, [245, 245, 245, 255]);
    });
}

#[gpui::test]
fn compare_paste_and_file_reference(cx: &mut TestAppContext) {
    use crate::ui::compare::Action as D;
    let (view, cx) = editor(cx);
    let svg = r#"<svg width="120" height="80" xmlns="http://www.w3.org/2000/svg"><rect width="120" height="80" fill="white"/></svg>"#;
    cx.update(|_, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string(svg.into())));
    invoke(cx, A::Tool(Tool::Compare));
    invoke(cx, A::Compare(D::Paste));
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(!app.dirty());
        let p = app.preview.as_ref().unwrap().image.pixels[(60, 40)];
        assert!(p[0] > p[1]);
    });
    invoke(cx, A::Compare(D::Choose));
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| Some(vec!["assets/beacon.svg".into()]));
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(!app.error && !app.dirty());
        assert_eq!(
            app.preview.as_ref().unwrap().image.pixels.dimensions(),
            (120, 80)
        );
    });
    invoke(cx, A::ReturnToEditor);
    cx.update(|_, cx| assert_eq!(view.read(cx).tool, Tool::Key));
}

#[gpui::test]
fn pair_drag_and_copy_do_not_change_document(cx: &mut TestAppContext) {
    use crate::ui::compare::Action as D;
    use gpui::MouseButton::Left;
    let (view, cx) = editor(cx);
    invoke(cx, A::Color([111, 122, 133]));
    invoke(cx, A::Tool(Tool::Tone));
    settle(cx);
    invoke(cx, A::Tool(Tool::Compare));
    invoke(cx, A::Compare(D::Original));
    settle(cx);
    invoke(cx, A::Compare(D::Share(true)));
    invoke(cx, A::Focus(Param::PairGap));
    cx.simulate_keystrokes("1 2 enter");
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).display_size(), (252, 80)));
    invoke(cx, A::Compare(D::Cut(true)));
    invoke(cx, A::Compare(D::Stack(true)));
    invoke(cx, A::Compare(D::Reverse));
    settle(cx);
    let a = position(cx, &view, 60., 29.);
    let b = position(cx, &view, 60., 59.);
    let m = gpui::Modifiers::default();
    cx.simulate_mouse_down(a, Left, m);
    cx.simulate_mouse_move(b, Left, m);
    cx.simulate_mouse_up(b, Left, m);
    settle(cx);
    invoke(cx, A::Copy);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.display_size(), (120, 80));
        assert_eq!(app.settings.compare.pair.position, 74);
        let clip = cx.read_from_clipboard().unwrap();
        let gpui::ClipboardEntry::Image(i) = clip.entries.first().unwrap() else {
            panic!()
        };
        let png = image::load_from_memory(&i.bytes).unwrap().into_rgba8();
        assert_eq!(png[(0, 58)].0, [111, 122, 133, 255]);
        assert_eq!(png[(0, 59)].0, [255; 4]);
        assert_eq!(app.doc.as_ref().unwrap().past.len(), 1);
        assert!(app.pending.is_none());
    });
}
#[gpui::test]
fn export_detail_tracks_drag_and_releases_both_tiles(cx: &mut TestAppContext) {
    use gpui::MouseButton::Left;
    let (view, cx) = editor(cx);
    let pixels = Arc::new(RgbaImage::from_pixel(6900, 134, Rgba([124, 35, 54, 255])));
    let tex = tasks::texture(&pixels);
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.install_file(
                None,
                "long.png".into(),
                Source { pixels, svg: None },
                tex,
                cx,
            )
        })
    });
    invoke(cx, A::Tool(Tool::Export));
    invoke(cx, A::PreviewFile);
    settle(cx);
    invoke(cx, A::ProofScale(2));
    let from = position(cx, &view, 3450., 67.);
    let to = position(cx, &view, 1400., 67.);
    let m = gpui::Modifiers::default();
    cx.simulate_mouse_down(from, Left, m);
    cx.simulate_mouse_move(to, Left, m);
    cx.simulate_mouse_up(to, Left, m);
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        let app = view.read(cx);
        assert!(app.proof_active());
        assert!((app.settings.proof.center.0 - 1400.5 / 6900.).abs() < 0.001);
        assert!(app.tiles.borrow().count() >= 2);
        assert!(!app.dirty());
    });
    invoke(cx, A::ProofScale(0));
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        let app = view.read(cx);
        assert_eq!(app.tiles.borrow().count(), 0);
        assert!(app.encoded_preview().is_some());
    });
}

#[gpui::test]
fn offline_guide_preserves_caption_caret_and_tool_search(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Mark));
    invoke(cx, A::Shape(crate::Shape::Text));
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_input("标题");
    cx.simulate_keystrokes("left cmd-/");
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_input("底色");
    cx.simulate_keystrokes("down up cmd-/");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(!app.finder.as_ref().unwrap().guide);
        assert_eq!(app.entry.text, "底色");
        assert_eq!(app.settings.mark.label, "标题");
    });
    cx.simulate_keystrokes("cmd-/");
    cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        assert!(view.read(cx).finder.as_ref().unwrap().guide);
    });
    cx.simulate_keystrokes("escape");
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_input("注");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.finder.is_none());
        assert_eq!(app.entry.text, "标注题");
        assert_eq!(app.settings.mark.label, "标注题");
        assert!(app.entry.active);
        assert!(!app.dirty());
    });
}

#[gpui::test]
fn adjacent_references_do_not_swap_or_commit_the_current_document(cx: &mut TestAppContext) {
    use crate::ui::compare::Action as D;
    use pico::compare::Mode;
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    for n in [1, 2, 10] {
        RgbaImage::from_pixel(48, 36, Rgba([n, 12, 23, 255]))
            .save(dir.path().join(format!("frame{n}.png")))
            .unwrap();
    }
    cx.update(|_, cx| view.update(cx, |app, cx| app.open(dir.path().join("frame2.png"), cx)));
    settle(cx);
    invoke(cx, A::Tool(Tool::Compare));
    for (forward, expected) in [(true, 10), (false, 1)] {
        invoke(cx, A::Compare(D::Adjacent(forward)));
        settle(cx);
        invoke(cx, A::Compare(D::Show(Mode::Reference)));
        settle(cx);
        cx.update(|_, cx| {
            let app = view.read(cx);
            let doc = app.doc.as_ref().unwrap();
            assert_eq!(doc.name, "frame2.png");
            assert_eq!(
                app.preview.as_ref().unwrap().image.pixels[(4, 3)][0],
                expected
            );
            assert_eq!(doc.current.image.pixels[(4, 3)][0], 2);
            assert!(doc.past.is_empty() && !app.dirty());
            assert_eq!(app.folder.as_ref().unwrap().position(), "2 / 3");
        });
    }
}

#[gpui::test]
fn pixel_registration_nudges_reference_and_only_exports_overlap_differences(
    cx: &mut TestAppContext,
) {
    use crate::ui::compare::Action as D;
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Compare));
    let mut reference = RgbaImage::from_pixel(90, 90, Rgba([255; 4]));
    reference[(40, 45)] = Rgba([90, 60, 30, 255]);
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.compare_with(
                "修改前.png".into(),
                move || {
                    Ok(Source {
                        pixels: Arc::new(reference),
                        svg: None,
                    })
                },
                cx,
            )
        })
    });
    settle(cx);
    invoke(cx, A::Compare(D::Show(pico::compare::Mode::Mask)));
    invoke(cx, A::Compare(D::Align(Some((0, 0)))));
    invoke(cx, A::Focus(Param::DiffX));
    cx.simulate_keystrokes("1 0 tab - 4 enter shift-right up");
    settle(cx);
    settle(cx);
    cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        let app = view.read(cx);
        assert_eq!(
            (app.range(Param::DiffX).0, app.range(Param::DiffY).0),
            (20, -5)
        );
        let p = &app.preview.as_ref().unwrap().image.pixels;
        assert!(p.pixels().all(|p| p[0] == 0));
    });
    cx.simulate_keystrokes("left");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let p = &app.preview.as_ref().unwrap().image.pixels;
        assert_eq!(p.pixels().filter(|p| p[0] > 0).count(), 2);
        assert!(app.doc.as_ref().unwrap().past.is_empty());
    });
}

#[gpui::test]
fn tab_tours_changed_regions_and_resets_on_threshold(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Compare));
    let mut pixels = RgbaImage::from_pixel(120, 80, Rgba([255; 4]));
    pixels[(60, 40)] = Rgba([90, 60, 30, 255]);
    pixels[(15, 18)][1] = 245;
    pixels[(91, 65)][2] = 50;
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.compare_with(
                "前.png".into(),
                move || {
                    Ok(Source {
                        pixels: Arc::new(pixels),
                        svg: None,
                    })
                },
                cx,
            )
        })
    });
    settle(cx);
    settle(cx);
    let step = |cx: &mut VisualTestContext, key: &str| {
        cx.simulate_keystrokes(key);
        settle(cx);
        cx.update(|w, cx| {
            w.draw(cx).clear(cx);
            let app = view.read(cx);
            (app.note.clone(), f32::from(app.pan.x))
        })
    };
    let (note, x) = step(cx, "tab");
    assert!(note.contains("1 / 2") && x > 0., "{note} {x}");
    let (note, x) = step(cx, "tab");
    assert!(note.contains("2 / 2") && x < 0.);
    assert!(step(cx, "shift-tab").0.contains("1 / 2"));
    invoke(cx, A::Focus(Param::DiffThreshold));
    cx.simulate_keystrokes("1 0 enter");
    settle(cx);
    let (note, x) = step(cx, "tab");
    assert!(note.contains("1 / 1") && x < 0.);
}

#[gpui::test]
fn quick_search_open_wand_in_place_then_edit_and_export(cx: &mut TestAppContext) {
    use crate::{Shape, StrokeTool};
    let (view, cx) = editor(cx);
    let run = |cx: &mut VisualTestContext, q: &str| {
        invoke(cx, A::Find);
        cx.update(|w, cx| w.draw(cx).clear(cx));
        cx.simulate_input(q);
        cx.simulate_keystrokes("enter");
        settle(cx);
        settle(cx);
    };
    invoke(cx, A::Tool(Tool::Local));
    run(cx, "魔棒");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Local);
        assert_eq!(app.settings.stroke_tool, StrokeTool::Wand);
    });
    invoke(cx, A::Tool(Tool::Tone));
    invoke(cx, A::Negative);
    run(cx, "添加文字");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Mark);
        assert_eq!(app.settings.mark.shape, Shape::Text);
        assert!(app.entry.active);
        let doc = app.doc.as_ref().unwrap();
        assert_eq!(doc.past.len(), 1);
        assert_eq!(doc.current.image.pixels[(0, 0)].0, [0, 0, 0, 255]);
    });
    run(cx, "转为 SVG");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Export);
        assert_eq!(app.export.format, pico::files::Format::Svg);
        assert_eq!(app.doc.as_ref().unwrap().past.len(), 1)
    });
}

#[gpui::test]
fn contrast_samples_swap_and_copy_do_not_commit_edits(cx: &mut TestAppContext) {
    use crate::ui::swatches::Action::*;
    let (view, cx) = editor(cx);
    let call = |cx: &mut gpui::VisualTestContext, a| invoke(cx, A::Swatches(a));
    call(cx, Contrast(true));
    for x in [60., 18.] {
        let at = position(cx, &view, x, 40.);
        cx.simulate_click(at, Default::default());
    }
    let report = |cx: &mut gpui::VisualTestContext| {
        call(cx, Report);
        cx.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap())
    };
    assert!(report(cx).starts_with("文字 #5A3C1E · 背景 #FFFFFF"));
    call(cx, Swap);
    assert!(report(cx).starts_with("文字 #FFFFFF · 背景 #5A3C1E"));
    call(cx, Slot(true));
    call(cx, Sample([0, 0, 0, 0]));
    assert!(report(cx).contains("白底 · 对比度 1.00"));
    call(cx, Matte(true));
    assert!(report(cx).contains("黑底 · 对比度 21.00"));
    call(cx, Keep([15, 35, 90, 255]));
    call(cx, CopyAll(false));
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap()),
        "#0F235A"
    );
    cx.simulate_keystrokes("escape i");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.inspect && !app.contrast.active);
        assert!(!app.dirty());
    });
}

#[gpui::test]
fn palette_paste_revert_and_make_sheet_in_new_window(cx: &mut TestAppContext) {
    use crate::ui::swatches::Action::*;
    let (view, cx) = editor(cx);
    invoke(cx, A::Inspect);
    let run = |cx: &mut gpui::VisualTestContext, a| invoke(cx, A::Swatches(a));
    let paste = |cx: &mut gpui::VisualTestContext, s: &str| {
        cx.update(|_, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string(s.to_string())));
        run(cx, Paste);
    };
    let read = |cx: &mut gpui::VisualTestContext| {
        run(cx, CopyAll(false));
        cx.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap())
    };
    paste(cx, "#F53 #ABC7 #F53");
    assert_eq!(read(cx), "#FF5533\n#AABBCC77");
    paste(cx, "#000 #123 #456 #789 #012 #345 #678");
    assert!(cx.update(|_, cx| view.read(cx).error));
    run(cx, CopyAll(true));
    let css = cx.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap());
    run(cx, Clear);
    run(cx, Undo);
    assert_eq!(read(cx), "#FF5533\n#AABBCC77");
    run(cx, Clear);
    paste(cx, &css);
    assert_eq!(read(cx), "#FF5533\n#AABBCC77");
    run(cx, Sheet);
    settle(cx);
    assert_eq!(cx.windows().len(), 2);
    assert!(cx.update(|_, cx| !view.read(cx).dirty()));
}

#[gpui::test]
fn direct_commands_preview_reconfigure_and_commit_in_order(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    let run = |cx: &mut VisualTestContext, q: &str, keys: &str| {
        invoke(cx, A::Find);
        cx.update(|w, cx| w.draw(cx).clear(cx));
        cx.simulate_input(q);
        cx.simulate_keystrokes(keys);
        for _ in 0..4 {
            settle(cx)
        }
    };
    run(cx, "#fff → #333", "enter");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Key);
        let pixels = &app.preview.as_ref().unwrap().image.pixels;
        assert_eq!(pixels[(0, 0)].0, [51, 51, 51, 255]);
        assert_eq!(pixels[(60, 40)].0, [90, 60, 30, 255]);
        assert!(app.doc.as_ref().unwrap().past.is_empty());
    });
    run(cx, "5a3c1e -> 透明", "enter");
    cx.update(|_, cx| {
        let app = view.read(cx);
        let pixels = &app.preview.as_ref().unwrap().image.pixels;
        assert_eq!(pixels[(60, 40)][3], 0);
        assert_eq!(pixels[(0, 0)].0, [51, 51, 51, 255]);
    });
    run(cx, "１００ × １００", "down enter");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Size);
        assert_eq!(app.settings.sizing.mode, pico::sizing::Mode::Cover);
        assert_eq!(
            app.preview.as_ref().unwrap().image.pixels.dimensions(),
            (100, 100)
        );
        assert_eq!(app.doc.as_ref().unwrap().past.len(), 2);
    });
    run(cx, "５０％", "enter");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(
            app.preview.as_ref().unwrap().image.pixels.dimensions(),
            (60, 40)
        );
        assert_eq!(app.doc.as_ref().unwrap().past.len(), 2);
    });
    for (q, format) in [
        ("webp 30KB", pico::files::Format::WebP),
        ("PNG 30k", pico::files::Format::Png),
        ("JPG≤30k", pico::files::Format::Jpeg),
    ] {
        run(cx, q, "enter");
        cx.update(|_, cx| {
            let app = view.read(cx);
            assert_eq!(app.tool, Tool::Export);
            assert_eq!(app.doc.as_ref().unwrap().past.len(), 3);
            assert_eq!(app.export.format, format);
            assert_eq!(app.export.limit(), Some(30));
            assert!(!app.export.may_shrink());
            let bytes = &app.encoded_preview().unwrap().data;
            assert!(bytes.len() <= 30 * 1024);
            let out = image::load_from_memory(bytes).unwrap();
            assert_eq!((out.width(), out.height()), (60, 40));
        });
    }
}

#[gpui::test]
fn context_on_sample_captures_pixel_and_limits_erasure_to_its_component(cx: &mut TestAppContext) {
    use gpui::MouseButton::Right;
    let (view, cx) = editor(cx);
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            let mut pixels = RgbaImage::from_pixel(120, 80, Rgba([255; 4]));
            for x in 0..120 {
                pixels[(x, 40)] = Rgba([90, 60, 30, 255]);
            }
            app.doc = Some(Document::generated(
                "bands.png".into(),
                Source {
                    pixels: Arc::new(pixels.clone()),
                    svg: None,
                },
            ));
            app.set_base_and_original(tasks::texture(&pixels), cx);
        })
    });
    let open = |cx: &mut VisualTestContext, y: f32| {
        let at = position(cx, &view, 30., y);
        cx.simulate_mouse_down(at, Right, Default::default());
        cx.simulate_mouse_up(at, Right, Default::default());
        cx.update(|w, cx| {
            w.draw(cx).clear(cx);
            assert!(view.read(cx).popup.is_some());
        });
        at
    };
    let at = open(cx, 40.);
    cx.simulate_keystrokes("down enter");
    cx.update(|_, cx| {
        assert_eq!(cx.read_from_clipboard().unwrap().text().unwrap(), "#5A3C1E");
        assert!(view.read(cx).popup.is_none());
    });
    open(cx, 15.);
    cx.simulate_keystrokes("down down down down enter");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.point, Some((30, 15)));
        assert_eq!(app.settings.key.scope, pico::mask::Scope::Point(30, 15));
        let pixels = &app.preview.as_ref().unwrap().image.pixels;
        assert_eq!(pixels[(119, 39)][3], 0);
        assert_eq!(pixels[(0, 40)].0, [90, 60, 30, 255]);
        assert_eq!(pixels[(30, 41)].0, [255; 4]);
    });
    open(cx, 10.);
    cx.simulate_keystrokes("escape");
    cx.update(|_, cx| {
        assert!(view.read(cx).popup.is_none());
        assert!(view.read(cx).pending.is_some());
    });
    open(cx, 15.);
    cx.simulate_click(
        at - gpui::point(gpui::px(20.), gpui::px(3.)),
        Default::default(),
    );
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.popup.is_none());
        assert_eq!(app.settings.point, Some((30, 15)));
        assert!(app.doc.as_ref().unwrap().past.is_empty());
    });
}

#[gpui::test]
fn export_loss_ranks_visible_regions_and_keeps_the_preview_bytes(cx: &mut TestAppContext) {
    use pico::files::Format;
    let (view, cx) = editor(cx);
    let pixels = Arc::new(RgbaImage::from_fn(640, 500, |x, y| {
        if (x / 7 + y / 8) % 2 == 0 {
            Rgba([44, 63, 91, 255])
        } else {
            Rgba([241, 87, 56, 255])
        }
    }));
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.install_file(
                None,
                "stripes.png".into(),
                Source {
                    pixels: pixels.clone(),
                    svg: None,
                },
                tasks::texture(&pixels),
                cx,
            )
        })
    });
    for a in [
        A::Tool(Tool::Export),
        A::Format(Format::Jpeg),
        A::PreviewFile,
    ] {
        invoke(cx, a);
    }
    settle(cx);
    let bytes = cx.update(|_, cx| view.read(cx).encoded_preview().unwrap().clone());
    invoke(cx, A::CheckLoss(false));
    settle(cx);
    let first = cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.proof_active());
        assert_eq!(app.settings.loss.as_ref().unwrap().centers.len(), 8);
        assert_eq!(app.settings.proof.spot, Some(0));
        app.settings.proof.center
    });
    invoke(cx, A::CheckLoss(true));
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.proof.spot, Some(7));
        assert_ne!(first, app.settings.proof.center);
        assert!(Arc::ptr_eq(&bytes, app.encoded_preview().unwrap()));
    });
    invoke(cx, A::CheckLoss(false));
    cx.update(|_, cx| assert_eq!(first, view.read(cx).settings.proof.center));
    invoke(cx, A::Format(Format::Png));
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.settings.loss.is_none() && app.settings.proof.spot.is_none());
    });
    invoke(cx, A::PreviewFile);
    settle(cx);
    invoke(cx, A::CheckLoss(false));
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.settings.loss.as_ref().unwrap().centers.is_empty());
        assert!(!app.dirty());
    });
}

#[gpui::test]
fn search_pin_works_on_other_rows_when_hovered(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("cmd-k");
    cx.update(|w, cx| w.draw(cx).clear(cx));
    let first = cx.debug_bounds("pin-tool").unwrap().center();
    let second = gpui::point(first.x, first.y + gpui::px(52.));
    cx.simulate_mouse_move(second, None, Default::default());
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_click(second, Default::default());
    settle(cx);
    cx.update(|_, cx| assert!(view.read(cx).finder.is_some()));
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).tool, Tool::Crop));
}
#[gpui::test]
fn search_pin_makes_a_tool_first_without_running_it_or_touching_caption(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("cmd-k");
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_input("轮廓描边");
    cx.simulate_keystrokes("cmd-p");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Key);
        assert!(app.finder.is_some() && !app.dirty());
    });
    cx.simulate_keystrokes("escape cmd-k enter");
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).tool, Tool::Outline));
    cx.simulate_keystrokes("cmd-k");
    cx.update(|w, cx| w.draw(cx).clear(cx));
    let at = cx.debug_bounds("pin-tool").unwrap().center();
    cx.simulate_click(at, Default::default());
    settle(cx);
    cx.update(|_, cx| assert!(view.read(cx).finder.is_some()));
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).tool, Tool::Key));
}
