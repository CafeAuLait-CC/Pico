use super::*;

#[gpui::test]
fn immediate_switch_commits_latest_revision_once(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Color([10, 20, 30]));
    invoke(cx, A::Color([120, 60, 10]));
    cx.simulate_keystrokes("6");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let doc = app.doc.as_ref().unwrap();
        assert_eq!(app.busy, None);
        assert_eq!(app.tool, Tool::Frame);
        assert_eq!(app.settings.key.target, None);
        assert_eq!(doc.past.len(), 1);
        assert_eq!(doc.current.image.pixels[(0, 0)].0, [120, 60, 10, 255]);
    });
    invoke(cx, A::Undo);
    cx.update(|_, cx| assert!(!view.read(cx).dirty()));
    invoke(cx, A::Redo);
    cx.update(|_, cx| assert!(view.read(cx).dirty()));
}

#[gpui::test]
fn cancel_stale_preview_before_next_edit(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Transparent(true));
    cx.simulate_keystrokes("escape 4");
    invoke(cx, A::Negative);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Tone);
        assert_eq!(
            app.preview.as_ref().unwrap().image.pixels[(0, 0)].0,
            [0, 0, 0, 255]
        );
        assert!(app.doc.as_ref().unwrap().past.is_empty());
    });
}

#[gpui::test]
fn all_panels_render_at_minimum_size(cx: &mut TestAppContext) {
    use crate::{Format, Shape, ui::batch::BatchCommand as B};
    let (_, cx) = editor(cx);
    cx.simulate_resize(gpui::size(gpui::px(850.), gpui::px(620.)));
    for key in ["2", "3", "4", "5", "6", "7", "8", "9", "1"] {
        cx.simulate_keystrokes(key);
        cx.update(|w, cx| w.draw(cx).clear(cx));
    }
    for action in [
        A::Details,
        A::Tool(Tool::Mark),
        A::Shape(Shape::Text),
        A::Tool(Tool::Correct),
        A::Correct(true),
        A::Tool(Tool::Export),
        A::Format(Format::WebP),
        A::Format(Format::Jpeg),
        A::ToggleLimit,
        A::Format(Format::Ico),
        A::Format(Format::Icns),
        A::Format(Format::Svg),
        A::Batch(B::Open),
        A::Batch(B::Mode(crate::ui::batch::Mode::Join)),
        A::Batch(B::Mode(crate::ui::batch::Mode::Book)),
        A::Batch(B::Back),
    ] {
        invoke(cx, action);
        cx.update(|w, cx| w.draw(cx).clear(cx));
    }
}

#[gpui::test]
fn live_export_keeps_split_and_does_not_save_stale_preview(cx: &mut TestAppContext) {
    use pico::files::Format;
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Export));
    invoke(cx, A::Format(Format::Jpeg));
    invoke(cx, A::LiveExport);
    for _ in 0..2 {
        settle(cx)
    }
    let old = cx.update(|_, cx| view.read(cx).encoded_preview().unwrap().data.clone());
    invoke(cx, A::Split);
    for keys in ["2 0 enter", "3 5 enter", "4 0 enter"] {
        invoke(cx, A::Focus(Param::Quality));
        cx.simulate_keystrokes(keys);
    }
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.split.is_some() && app.preview.is_some());
        assert!(app.export_running && app.encoded_preview().is_none());
    });
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("snapshot.jpg");
    invoke(cx, A::Save);
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    for _ in 0..5 {
        settle(cx)
    }
    cx.update(|_, cx| {
        let app = view.read(cx);
        let result = app.encoded_preview().unwrap();
        assert!(app.split.is_some());
        assert_eq!(result.compression.unwrap().quality().unwrap(), 40);
        assert_ne!(old, result.data);
        assert_eq!(std::fs::read(&path).unwrap(), result.data);
        assert!(!app.dirty() && !app.export_running);
    });
}
#[gpui::test]
fn live_preview_cancels_on_tool_change_and_skips_tracing(cx: &mut TestAppContext) {
    use pico::files::Format;
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Export));
    invoke(cx, A::LiveExport);
    invoke(cx, A::Format(Format::Svg));
    for _ in 0..3 {
        settle(cx)
    }
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(!app.export_running && app.preview.is_none());
    });
    invoke(cx, A::Format(Format::WebP));
    invoke(cx, A::Tool(Tool::Tone));
    for _ in 0..3 {
        settle(cx)
    }
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Tone);
        assert!(!app.export_running && app.preview.is_none());
    });
}

#[gpui::test]
fn copy_then_move_crop_and_open_selection_without_committing(cx: &mut TestAppContext) {
    use gpui::MouseButton::Left;
    let (view, cx) = editor(cx);
    cx.simulate_keystrokes("2");
    let a = position(cx, &view, 55., 35.);
    let b = position(cx, &view, 69., 49.);
    let m = gpui::Modifiers::default();
    cx.simulate_mouse_down(a, Left, m);
    cx.simulate_mouse_move(b, Left, m);
    cx.simulate_mouse_up(b, Left, m);
    cx.simulate_keystrokes("cmd-c");
    settle(cx);
    let clip = |cx: &mut gpui::VisualTestContext| {
        cx.update(|_, cx| {
            let item = cx.read_from_clipboard().unwrap();
            let gpui::ClipboardEntry::Image(i) = &item.entries[0] else {
                panic!()
            };
            image::load_from_memory(&i.bytes).unwrap().into_rgba8()
        })
    };
    let first = clip(cx);
    assert_eq!(first.dimensions(), (15, 15));
    assert_eq!(first[(5, 5)], Rgba([90, 60, 30, 255]));
    cx.simulate_keystrokes("shift-right cmd-c");
    settle(cx);
    assert!(clip(cx).pixels().all(|p| p.0 == [255; 4]));
    cx.simulate_keystrokes("cmd-d");
    settle(cx);
    assert_eq!(cx.windows().len(), 2);
    let selection = cx
        .windows()
        .into_iter()
        .filter_map(|h| h.downcast::<Pico>())
        .any(|h| {
            h.read_with(cx, |app, _| app.size() == (15, 15) && app.dirty())
                .unwrap_or(false)
        });
    assert!(selection);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.size(), (120, 80));
        assert_eq!(app.settings.rect.x, 65);
        assert!(app.pending.is_some());
        assert!(app.doc.as_ref().unwrap().past.is_empty());
    });
}

#[gpui::test]
fn copying_from_mask_keeps_edit_and_redo_branch(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Color([22, 44, 66]));
    invoke(cx, A::Apply);
    settle(cx);
    invoke(cx, A::Undo);
    invoke(cx, A::Transparent(true));
    invoke(cx, A::Mask);
    settle(cx);
    invoke(cx, A::Copy);
    settle(cx);
    cx.update(|_, cx| {
        let item = cx.read_from_clipboard().unwrap();
        let gpui::ClipboardEntry::Image(i) = &item.entries[0] else {
            panic!()
        };
        let out = image::load_from_memory(&i.bytes).unwrap().into_rgba8();
        assert_eq!(out[(0, 0)][3], 0);
        assert_eq!(out[(60, 40)].0, [90, 60, 30, 255]);
        let app = view.read(cx);
        assert!(app.mask && app.pending.is_some());
        let doc = app.doc.as_ref().unwrap();
        assert!(doc.past.is_empty());
        assert_eq!(doc.future.len(), 1);
    });
    cx.simulate_keystrokes("escape cmd-shift-z");
    settle(cx);
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).doc.as_ref().unwrap().current.image.pixels[(0, 0)].0,
            [22, 44, 66, 255]
        )
    });
}

#[gpui::test]
fn icon_preview_copies_single_entry_but_saves_whole_container(cx: &mut TestAppContext) {
    use pico::files::Format;
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Export));
    let dir = tempfile::tempdir().unwrap();
    for fmt in [Format::Ico, Format::Icns] {
        invoke(cx, A::Format(fmt));
        invoke(cx, A::PreviewFile);
        settle(cx);
        let bytes = cx.update(|_, cx| view.read(cx).encoded_preview().unwrap().clone());
        for n in [16, 64, 32] {
            invoke(cx, A::PreviewIcon(n));
            settle(cx);
            cx.update(|_, cx| {
                let app = view.read(cx);
                assert_eq!(app.display_size(), (n, n));
                assert!(Arc::ptr_eq(app.encoded_preview().unwrap(), &bytes));
            });
        }
        cx.simulate_keystrokes("cmd-c");
        settle(cx);
        cx.update(|_, cx| {
            let data = cx.read_from_clipboard().unwrap();
            let gpui::ClipboardEntry::Image(i) = &data.entries[0] else {
                panic!()
            };
            let png = image::load_from_memory(&i.bytes).unwrap().into_rgba8();
            assert_eq!(png.dimensions(), (32, 32));
            assert_eq!(png[(16, 0)][3], 0);
        });
        let target = dir.path().join(format!("pico.{}", fmt.ext()));
        invoke(cx, A::Save);
        cx.simulate_new_path_selection(|_| Some(target.clone()));
        settle(cx);
        assert_eq!(std::fs::read(target).unwrap(), bytes.data);
    }
}

#[gpui::test]
fn selection_png_tracks_controls_and_round_trips_as_a_stencil(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Transparent(true));
    invoke(cx, A::Mask);
    settle(cx);
    invoke(cx, A::Invert);
    // The visible preview still has the previous revision.
    invoke(cx, A::CopyMask);
    settle(cx);
    let bytes = cx.update(|_, cx| {
        let clip = cx.read_from_clipboard().unwrap();
        let gpui::ClipboardEntry::Image(i) = &clip.entries[0] else {
            panic!()
        };
        i.bytes.clone()
    });
    let mask = image::load_from_memory(&bytes).unwrap();
    assert_eq!(mask.color(), image::ColorType::L8);
    let pixels = mask.into_luma8();
    assert_eq!(pixels.dimensions(), (120, 80));
    assert_eq!(pixels[(60, 40)][0], 255);
    assert_eq!(pixels[(0, 0)][0], 0);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("selection");
    invoke(cx, A::MaskView(crate::MaskView::Blue));
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let tinted = &app.preview.as_ref().unwrap().image.pixels;
        assert_eq!(tinted[(0, 0)].0, [255; 4]);
        assert_eq!(tinted[(60, 40)].0, [49, 91, 165, 255]);
    });
    invoke(cx, A::SaveMask);
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    settle(cx);
    assert_eq!(std::fs::read(path.with_extension("png")).unwrap(), bytes);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.pending.is_some() && app.mask);
        assert!(app.doc.as_ref().unwrap().past.is_empty());
    });
    cx.simulate_keystrokes("escape");
    invoke(cx, A::Tool(Tool::Alpha));
    invoke(cx, A::PasteMask);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(!app.settings.stencil.as_ref().unwrap().alpha);
        let src = &app.preview.as_ref().unwrap().image.pixels;
        assert_eq!(src[(60, 40)].0, [90, 60, 30, 255]);
        assert_eq!(src[(0, 0)][3], 0);
    });
}

#[gpui::test]
fn erase_hidden_in_export_preview_copy_and_save(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Transparent(true));
    invoke(cx, A::Tool(Tool::Export));
    settle(cx);
    invoke(cx, A::PreviewFile);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(
            app.preview.as_ref().unwrap().texture.histogram.hidden_rgb(),
            9599
        );
    });
    invoke(cx, A::ClearHidden);
    cx.update(|_, cx| assert!(view.read(cx).encoded_preview().is_none()));
    invoke(cx, A::Copy);
    settle(cx);
    cx.update(|_, cx| {
        let clip = cx.read_from_clipboard().unwrap();
        let gpui::ClipboardEntry::Image(i) = &clip.entries[0] else {
            panic!()
        };
        let pixels = image::load_from_memory(&i.bytes).unwrap().into_rgba8();
        assert_eq!(pixels[(0, 0)].0, [0; 4]);
    });
    invoke(cx, A::PreviewFile);
    settle(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("clean.png");
    invoke(cx, A::Save);
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(
            app.preview.as_ref().unwrap().texture.histogram.hidden_rgb(),
            0
        );
        assert_eq!(app.base.as_ref().unwrap().histogram.hidden_rgb(), 9599);
        assert_eq!(
            std::fs::read(path).unwrap(),
            app.encoded_preview().unwrap().data
        );
    });
}

#[gpui::test]
fn live_tracing_is_opt_in_and_updates_export_after_switching_contours(cx: &mut TestAppContext) {
    use pico::files::{Contour, Format, MonoSource, TraceMode};
    let (view, cx) = editor(cx);
    for op in [
        A::Tool(Tool::Export),
        A::Format(Format::Svg),
        A::LiveExport,
        A::Contour(Contour::Compact),
    ] {
        invoke(cx, op)
    }
    for _ in 0..5 {
        settle(cx)
    }
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.live_export());
        assert!(app.preview.as_ref().unwrap().image.svg.is_some());
    });
    invoke(cx, A::Split);
    for op in [
        A::Trace(TraceMode::Mono),
        A::TraceSource(MonoSource::Alpha),
        A::Color([55, 99, 77]),
        A::Contour(Contour::Polygon),
    ] {
        invoke(cx, op)
    }
    cx.update(|_, cx| assert!(view.read(cx).encoded_preview().is_none()));
    for _ in 0..5 {
        settle(cx)
    }
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.split.is_some());
        let src = &app.doc.as_ref().unwrap().current.image;
        assert_eq!(
            app.encoded_preview().unwrap().data,
            app.export.encode_source(src).unwrap().data
        );
        assert_eq!(
            app.preview.as_ref().unwrap().image.pixels[(50, 36)].0,
            [55, 99, 77, 255]
        );
    });
    invoke(cx, A::Format(Format::Png));
    cx.update(|_, cx| assert!(!view.read(cx).live_export()));
}

#[gpui::test]
fn cutout_copies_the_unedited_side_even_with_a_tinted_or_stale_mask(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Color([71, 83, 132]));
    invoke(cx, A::Mask);
    invoke(cx, A::MaskView(crate::MaskView::Red));
    settle(cx);
    let copy = |cx: &mut VisualTestContext, outside| {
        invoke(cx, A::CopyCutout(outside));
        settle(cx);
        cx.update(|_, cx| {
            let clip = cx.read_from_clipboard().unwrap();
            let gpui::ClipboardEntry::Image(image) = &clip.entries[0] else {
                panic!()
            };
            image::load_from_memory(&image.bytes).unwrap().to_rgba8()
        })
    };
    let canvas = copy(cx, false);
    assert_eq!(canvas[(0, 0)].0, [255; 4]);
    assert_eq!(canvas[(60, 40)].0, [0; 4]);
    let dot = copy(cx, true);
    assert_eq!(dot.dimensions(), (1, 1));
    assert_eq!(dot[(0, 0)].0, [90, 60, 30, 255]);
    invoke(cx, A::Invert);
    assert_eq!(copy(cx, false), dot);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.pending.is_some() && app.mask);
        assert!(app.doc.as_ref().unwrap().past.is_empty());
    });
    cx.simulate_keystrokes("escape cmd-shift-v");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Overlay);
        assert_eq!(
            app.settings.stamp.logo.as_ref().unwrap().dimensions(),
            (1, 1)
        );
        assert!(app.doc.as_ref().unwrap().past.is_empty());
    });
}

#[gpui::test]
fn zoom_mask_follows_current_untinted_bounds_and_rejects_stale_pixels(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Transparent(true));
    invoke(cx, A::Mask);
    settle(cx);
    invoke(cx, A::ZoomMask(true));
    cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        let app = view.read(cx);
        let stats = app.mask_stats().unwrap();
        assert_eq!(
            stats.outside.unwrap(),
            crate::Rect {
                x: 60,
                y: 40,
                w: 1,
                h: 1
            }
        );
        assert!(app.zoom > 4.);
        let layout = app.layout.get();
        let offset = layout.viewport.center() - layout.image.origin;
        assert!((f32::from(offset.x) / layout.scale - 60.5).abs() < 0.01);
        assert!((f32::from(offset.y) / layout.scale - 40.5).abs() < 0.01);
    });
    invoke(cx, A::Zoom(0));
    invoke(cx, A::Invert);
    invoke(cx, A::ZoomMask(false));
    cx.update(|_, cx| assert_eq!(view.read(cx).zoom, 0.));
    invoke(cx, A::MaskView(crate::MaskView::Red));
    settle(cx);
    invoke(cx, A::ZoomMask(false));
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.mask_stats().unwrap().fraction, 1. / 9600.);
        assert!(app.zoom > 4.);
        assert!(app.doc.as_ref().unwrap().past.is_empty());
    });
}

#[gpui::test]
fn layered_svgz_live_copy_and_save_use_identical_paths(cx: &mut TestAppContext) {
    use pico::files::{self, Format};
    let (view, cx) = editor(cx);
    let src = Source {
        pixels: Arc::new(RgbaImage::from_fn(150, 105, |x, y| {
            Rgba([
                177,
                43,
                98,
                if x < 64 {
                    81
                } else if y < 50 {
                    149
                } else {
                    255
                },
            ])
        })),
        svg: None,
    };
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            app.install_file(
                None,
                "test.png".into(),
                src.clone(),
                tasks::texture(&src.pixels),
                cx,
            )
        })
    });
    for op in [
        A::Tool(Tool::Export),
        A::Format(Format::Svgz),
        A::LayerAlpha,
        A::LiveExport,
    ] {
        invoke(cx, op)
    }
    for _ in 0..5 {
        settle(cx)
    }
    let file = cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        let app = view.read(cx);
        let preview = &app.preview.as_ref().unwrap().image.pixels;
        assert!(preview[(20, 20)][3].abs_diff(81) < 3);
        assert!(preview[(110, 30)][3].abs_diff(149) < 3);
        app.encoded_preview().unwrap().clone()
    });
    invoke(cx, A::CopyText(false));
    cx.update(|_, cx| {
        let xml = cx.read_from_clipboard().unwrap().text().unwrap();
        assert_eq!(xml, Format::Svgz.text(&file.data, false).unwrap());
        assert!(xml.contains("<mask"));
    });
    let temp = tempfile::tempdir().unwrap();
    let dest = temp.path().join("new");
    invoke(cx, A::Save);
    cx.simulate_new_path_selection(|_| Some(dest.clone()));
    settle(cx);
    let path = dest.with_extension("svgz");
    assert_eq!(std::fs::read(&path).unwrap(), file.data);
    assert!(files::open(&path).unwrap().svg.is_some());
}

#[gpui::test]
fn png_preview_recalls_only_indexed_limits_and_clears_stale_bytes(cx: &mut TestAppContext) {
    use pico::{files::Format, indexed::PngMode};
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Export));
    invoke(cx, A::Format(Format::Jpeg));
    invoke(cx, A::ToggleLimit);
    invoke(cx, A::Shrink);
    invoke(cx, A::Format(Format::Png));
    invoke(cx, A::Png(PngMode::Indexed));
    cx.update(|_, cx| assert_eq!(view.read(cx).export.limit(), None));
    invoke(cx, A::ToggleLimit);
    invoke(cx, A::Focus(Param::Limit));
    cx.simulate_keystrokes("1 enter");
    invoke(cx, A::PreviewFile);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.export.limit(), Some(1));
        assert!(!app.export.may_shrink());
        let bytes = app.encoded_preview().unwrap();
        assert!(bytes.summary().contains("2 色"));
        assert_eq!(
            bytes.data,
            app.export
                .encode(&app.doc.as_ref().unwrap().current.image.pixels)
                .unwrap()
        );
    });
    invoke(cx, A::Png(PngMode::Optimize));
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.encoded_preview().is_none());
        assert!(app.export.limit().is_none());
    });
    invoke(cx, A::Format(Format::Jpeg));
    cx.update(|_, cx| {
        let cfg = view.read(cx).export;
        assert_eq!(cfg.limit(), Some(200));
        assert!(cfg.may_shrink());
    });
}

#[gpui::test]
fn quick_save_waits_for_current_edit_and_repeated_shortcut_never_overwrites(
    cx: &mut TestAppContext,
) {
    use pico::{files::Format, indexed::PngMode};
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("海景.v1.png");
    cx.update(|_, cx| {
        view.update(cx, |app, _| {
            let doc = app.doc.as_mut().unwrap();
            doc.current.image.pixels.save(&input).unwrap();
            doc.path = Some(input.clone());
        })
    });
    let source = std::fs::read(&input).unwrap();
    invoke(cx, A::Color([125, 12, 91]));
    cx.simulate_keystrokes("cmd-alt-s");
    settle(cx);
    let first = dir.path().join("海景.v1-Pico.png");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.saved.as_ref(), Some(&first));
        assert!(!app.dirty());
        assert_eq!(app.doc.as_ref().unwrap().path.as_ref(), Some(&input));
    });
    assert_eq!(
        pico::files::open(&first).unwrap().pixels[(0, 0)].0,
        [125, 12, 91, 255]
    );
    let keep = std::fs::read(&first).unwrap();
    invoke(cx, A::Tool(Tool::Export));
    invoke(cx, A::Format(Format::Png));
    invoke(cx, A::Png(PngMode::Indexed));
    invoke(cx, A::PreviewFile);
    settle(cx);
    cx.simulate_keystrokes("cmd-alt-s");
    settle(cx);
    let second = dir.path().join("海景.v1-Pico-2.png");
    assert_eq!(std::fs::read(input).unwrap(), source);
    assert_eq!(std::fs::read(first).unwrap(), keep);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.saved.as_ref(), Some(&second));
        assert_eq!(
            app.encoded_preview().unwrap().data,
            std::fs::read(second).unwrap()
        );
    });
    assert_eq!(dir.path().read_dir().unwrap().count(), 3);
}

#[gpui::test]
fn quick_save_failure_leaves_document_dirty_and_pathless_falls_back(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    invoke(cx, A::Transparent(true));
    invoke(cx, A::QuickSave);
    settle(cx);
    let first = dir.path().join("saved.png");
    cx.simulate_new_path_selection(|_| Some(first.clone()));
    settle(cx);
    assert!(first.exists());
    cx.update(|_, cx| {
        view.update(cx, |app, _| {
            let doc = app.doc.as_mut().unwrap();
            assert!(doc.path.is_none());
            doc.path = Some(first.clone());
            app.export.png = pico::indexed::PngMode::Indexed;
            app.export.palette_size = 0;
        })
    });
    invoke(cx, A::Tool(Tool::Tone));
    invoke(cx, A::Negative);
    invoke(cx, A::QuickSave);
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.error && app.dirty());
        assert_eq!(app.saved.as_ref(), Some(&first));
        assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    });
}

#[gpui::test]
fn contain_presets_keep_blur_settings_and_transfer_to_batch(cx: &mut TestAppContext) {
    use crate::ui::batch::{BatchCommand as B, Number as N};
    use pico::sizing::{Mode, Padding};
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Size));
    invoke(cx, A::SizeMode(Mode::Contain));
    invoke(cx, A::Padding(Padding::SOFT));
    invoke(cx, A::Preset(100, 180, false));
    invoke(cx, A::Focus(Param::PaddingShade));
    cx.simulate_keystrokes("6 0 enter");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.sizing.mode, Mode::Contain);
        let image = &app.preview.as_ref().unwrap().image.pixels;
        assert_eq!(image.dimensions(), (100, 180));
        assert_eq!(image[(0, 0)].0, [102, 102, 102, 255]);
        assert_eq!(image[(0, 90)].0, [255; 4]);
    });
    invoke(cx, A::Batch(B::Open));
    settle(cx);
    cx.update(|_, cx| {
        assert_eq!(
            view.read(cx).value_text(Param::Batch(N::PaddingShade)),
            "60"
        )
    });
    invoke(cx, A::Batch(B::Back));
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.update(|_, cx| assert_eq!(view.read(cx).size(), (100, 180)));
    cx.simulate_keystrokes("cmd-z");
    cx.update(|_, cx| assert_eq!(view.read(cx).size(), (120, 80)));
}

#[gpui::test]
fn compare_sizes_preview_reuses_selected_bytes_and_expires_on_change(cx: &mut TestAppContext) {
    use pico::files::Format;
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Export));
    invoke(cx, A::LiveExport);
    invoke(cx, A::CompareSizes);
    settle(cx);
    cx.update(|_, cx| {
        let t = view.read(cx).settings.sizes.as_ref().unwrap();
        assert_eq!(t.rows.len(), 5);
        assert!(t.selected.is_none());
        for r in &t.rows[..3] {
            assert_eq!(r.result.as_ref().unwrap().as_ref().unwrap().changed, 0.);
        }
    });
    invoke(cx, A::UseEncoding(3));
    for _ in 0..3 {
        settle(cx)
    }
    let bytes = cx.update(|_, cx| {
        let app = view.read(cx);
        let t = app.settings.sizes.as_ref().unwrap();
        assert_eq!(t.selected, Some(3));
        assert_eq!(app.export.format, Format::Jpeg);
        let file = app.encoded_preview().unwrap();
        let row = t.rows[3].result.as_ref().unwrap().as_ref().unwrap();
        assert_eq!(row.size, file.data.len());
        assert!(row.changed > 0.);
        assert!(!app.dirty() && !app.export_running);
        file.data.clone()
    });
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("measured.jpg");
    invoke(cx, A::Save);
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    settle(cx);
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    invoke(cx, A::Focus(Param::Quality));
    cx.simulate_keystrokes("5 3 enter");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.settings.sizes.is_none() && app.encoded_preview().is_none());
    });
}
#[gpui::test]
fn compare_sizes_respects_alpha_and_active_cap(cx: &mut TestAppContext) {
    use pico::files::Format;
    let (view, cx) = editor(cx);
    invoke(cx, A::Transparent(true));
    settle(cx);
    invoke(cx, A::Tool(Tool::Export));
    settle(cx);
    invoke(cx, A::CompareSizes);
    settle(cx);
    cx.update(|_, cx| {
        let t = view.read(cx).settings.sizes.as_ref().unwrap();
        assert!(t.transparent);
        assert!(!t.rows.iter().any(|r| r.label == "JPEG"));
    });
    invoke(cx, A::CompareSizes);
    cx.update(|_, cx| assert!(view.read(cx).settings.sizes.is_none()));
    invoke(cx, A::Format(Format::Jpeg));
    invoke(cx, A::ToggleLimit);
    invoke(cx, A::Shrink);
    invoke(cx, A::CompareSizes);
    settle(cx);
    invoke(cx, A::UseEncoding(0));
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        let t = app.settings.sizes.as_ref().unwrap();
        assert_eq!(t.rows.len(), 2);
        assert_eq!(app.export.format, Format::Png);
        assert_eq!(app.export.limit(), Some(200));
        assert!(!app.export.may_shrink());
        assert_eq!(app.preview.as_ref().unwrap().image.pixels[(0, 0)][3], 0);
    });
}

fn click_control(cx: &mut VisualTestContext, selector: &'static str) {
    cx.update(|w, cx| w.draw(cx).clear(cx));
    let at = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"))
        .center();
    cx.simulate_click(at, Default::default());
    cx.run_until_parked();
}

#[gpui::test]
fn format_picker_previews_focus_and_commits_only_on_selection(cx: &mut TestAppContext) {
    use pico::files::Format;
    let (view, cx) = editor(cx);
    cx.simulate_resize(gpui::size(gpui::px(850.), gpui::px(620.)));
    invoke(cx, A::Tool(Tool::Export));
    click_control(cx, "format-picker");
    cx.update(|_, cx| assert!(view.read(cx).popup.is_some()));
    cx.simulate_keystrokes("down escape");
    cx.update(|_, cx| {
        assert!(view.read(cx).popup.is_none());
        assert_eq!(view.read(cx).export.format, Format::Png);
    });
    click_control(cx, "format-picker");
    cx.simulate_keystrokes("down enter");
    cx.update(|_, cx| assert_eq!(view.read(cx).export.format, Format::Jpeg));
    click_control(cx, "format-picker");
    click_control(cx, "popup-item-2");
    cx.update(|_, cx| assert_eq!(view.read(cx).export.format, Format::WebP));
    click_control(cx, "format-picker");
    cx.simulate_click(
        gpui::point(gpui::px(24.), gpui::px(80.)),
        Default::default(),
    );
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.popup.is_none());
        assert_eq!(app.tool, Tool::Export);
        assert_eq!(app.export.format, Format::WebP);
    });
}

#[gpui::test]
fn ratio_picker_preserves_draft_across_compact_layout(cx: &mut TestAppContext) {
    use gpui::{px, size};
    let (view, cx) = editor(cx);
    cx.simulate_resize(size(px(1140.), px(800.)));
    invoke(cx, A::Tool(Tool::Crop));
    click_control(cx, "ratio-picker");
    assert_eq!(cx.debug_bounds("sidebar").unwrap().size.width, px(104.));
    cx.simulate_keystrokes("down down down enter");
    settle(cx);
    cx.simulate_resize(size(px(850.), px(620.)));
    click_control(cx, "ratio-picker");
    assert_eq!(cx.debug_bounds("sidebar").unwrap().size.width, px(52.));
    cx.simulate_keystrokes("down escape");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.ratio, (16, 9));
        assert!(app.pending.is_some());
        assert!(app.doc.as_ref().unwrap().past.is_empty());
    });
}

#[gpui::test]
fn batch_format_picker_sets_queue_format_only(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("source.png");
    RgbaImage::from_pixel(20, 20, Rgba([255; 4]))
        .save(&path)
        .unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![path], cx)));
    settle(cx);
    click_control(cx, "format-picker");
    click_control(cx, "popup-item-1");
    cx.update(|_, cx| {
        view.update(cx, |app, cx| {
            assert!(app.popup.is_none());
            assert_eq!(app.export.format, pico::files::Format::Png);
            app.run_batch(dir.path().into(), false, cx);
        })
    });
    settle(cx);
    assert!(dir.path().join("source-Pico.jpg").is_file());
}

#[gpui::test]
fn caption_picker_keeps_unplaced_text(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Mark));
    click_control(cx, "mark-text");
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.simulate_input("海岬");
    click_control(cx, "caption-picker");
    cx.simulate_keystrokes("down down enter");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.settings.mark.label, "海岬");
        assert!(app.settings.mark.boxed);
        assert_eq!(app.entry.text, "海岬");
        assert!(app.doc.as_ref().unwrap().past.is_empty());
    });
}

#[gpui::test]
fn unchanged_scope_does_not_start_an_edit(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    click_control(cx, "section-Selection");
    click_control(cx, "scope-picker");
    cx.simulate_keystrokes("enter");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.popup.is_none());
        assert!(app.pending.is_none());
    });
}

#[gpui::test]
#[cfg(debug_assertions)]
fn keyboard_controls_and_accessible_editor(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        assert!(w.is_a11y_active());
        let json = w.debug_a11y_tree_json().unwrap();
        assert!(json.contains("DisclosureTriangle"));
        assert!(json.contains("ComboBox"));
        assert!(json.contains("Slider"));
        for title in ["选取区域", "白色阈值", "选区选项", "填充选项", "导出设置"]
        {
            assert!(json.contains(title), "missing {title}");
        }
        assert!(view.read(cx).focus.is_focused(w));
    });
    cx.simulate_keystrokes("tab");
    cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        assert!(!view.read(cx).focus.is_focused(w));
    });
    cx.simulate_keystrokes("escape");
    cx.update(|w, cx| assert!(view.read(cx).focus.is_focused(w)));
}

#[gpui::test]
#[cfg(debug_assertions)]
fn inspect_accessible_panels(cx: &mut TestAppContext) {
    let (_, cx) = editor(cx);
    cx.simulate_resize(gpui::size(gpui::px(850.), gpui::px(620.)));
    use Tool::*;
    for tool in [
        Browse, Key, Remap, Alpha, Extract, Crop, Size, Tone, Local, Region, Outline, Frame,
        Filter, Read, History, Compare, Variants, Slices, Correct, Mark, Stamp, Overlay, Export,
    ] {
        invoke(cx, A::Reset);
        invoke(cx, A::Tool(tool));
        settle(cx);
        cx.update(|w, cx| {
            w.draw(cx).clear(cx);
            let tree: serde_json::Value =
                serde_json::from_str(&w.debug_a11y_tree_json().unwrap()).unwrap();
            for node in tree["nodes"].as_object().unwrap().values() {
                let aria = &node["aria"];
                if aria["on_action"].is_array() {
                    assert!(
                        aria["label"].as_str().is_some_and(|s| !s.is_empty()),
                        "{tool:?}: {node}"
                    );
                }
            }
        });
    }
}

#[gpui::test]
fn tab_reveals_lower_controls_and_escape_keeps_the_edit(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    cx.simulate_resize(gpui::size(gpui::px(850.), gpui::px(620.)));
    invoke(cx, A::Color([11, 22, 33]));
    invoke(cx, A::ToggleSection(crate::Section::Edges));
    settle(cx);
    for _ in 0..65 {
        cx.update(|w, cx| w.draw(cx).clear(cx));
        if cx.update(|_, cx| view.read(cx).inspector_scroll.offset().y < gpui::px(-20.)) {
            break;
        }
        cx.simulate_keystrokes("tab");
    }
    cx.simulate_keystrokes("escape");
    cx.update(|w, cx| {
        let app = view.read(cx);
        assert!(app.inspector_scroll.offset().y < gpui::px(0.));
        assert!(app.focus.is_focused(w));
        assert!(app.pending.is_some());
        assert!(app.doc.as_ref().unwrap().past.is_empty());
    });
}

#[gpui::test]
fn keyboard_press_activates_only_the_selected_control(cx: &mut TestAppContext) {
    use gpui::{InputEvent, KeyUpEvent, Keystroke};
    let (view, cx) = editor(cx);
    cx.update(|w, cx| w.draw(cx).clear(cx));
    for _ in 0..3 {
        cx.simulate_keystrokes("tab");
        cx.update(|w, cx| w.draw(cx).clear(cx));
    }
    cx.simulate_keystrokes("enter");
    cx.update(|w, cx| {
        w.dispatch_event(
            KeyUpEvent {
                keystroke: Keystroke::parse("enter").unwrap(),
            }
            .to_platform_input(),
            cx,
        );
    });
    settle(cx);
    cx.update(|_, cx| assert!(view.read(cx).finder.is_some()));
}

#[gpui::test]
fn browse_clicks_and_dismissing_edit_menu_leave_the_image_untouched(cx: &mut TestAppContext) {
    let (view, cx) = opened_image(cx);
    cx.simulate_resize(gpui::size(gpui::px(850.), gpui::px(620.)));
    let original = cx.update(|_, cx| {
        view.read(cx)
            .doc
            .as_ref()
            .unwrap()
            .current
            .image
            .pixels
            .clone()
    });
    let at = position(cx, &view, 2., 2.);
    assert!(cx.debug_bounds("sidebar").is_none());
    assert!(cx.debug_bounds("section-Selection").is_none());
    assert!(cx.debug_bounds("toolbar-export").unwrap().right() <= gpui::px(850.));
    for modifiers in [
        gpui::Modifiers::default(),
        gpui::Modifiers {
            shift: true,
            ..Default::default()
        },
        gpui::Modifiers {
            platform: true,
            ..Default::default()
        },
    ] {
        cx.simulate_click(at, modifiers);
        settle(cx);
    }
    click_control(cx, "edit-menu");
    cx.simulate_keystrokes("down escape");
    click_control(cx, "edit-menu");
    cx.simulate_click(at, Default::default());
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Browse);
        assert!(!app.dirty() && app.popup.is_none() && app.pending.is_none());
        assert!(app.settings.point.is_none() && app.preview.is_none() && !app.mask);
        let doc = app.doc.as_ref().unwrap();
        assert!(doc.past.is_empty() && doc.future.is_empty());
        assert!(Arc::ptr_eq(&original, &doc.current.image.pixels));
        assert_eq!(doc.current.image.pixels[(2, 2)].0, [255; 4]);
    });
}

#[gpui::test]
fn edit_menu_arms_only_the_chosen_tool_and_done_returns_to_browsing(cx: &mut TestAppContext) {
    let (view, cx) = opened_image(cx);
    click_control(cx, "edit-menu");
    cx.update(|_, cx| assert_eq!(view.read(cx).tool, Tool::Browse));
    click_control(cx, "popup-item-3");
    let at = position(cx, &view, 2., 2.);
    assert!(cx.debug_bounds("sidebar").is_some());
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Key);
        assert!(app.preview.is_none() && !app.dirty());
    });
    cx.simulate_click(at, Default::default());
    settle(cx);
    cx.update(|_, cx| assert!(view.read(cx).pending.is_some()));
    click_control(cx, "finish-editing");
    settle(cx);
    let at = position(cx, &view, 3., 4.);
    cx.simulate_click(at, Default::default());
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.tool, Tool::Browse);
        assert_eq!(app.doc.as_ref().unwrap().past.len(), 1);
        assert!(app.pending.is_none() && app.settings.point.is_none());
    });
    invoke(cx, A::Undo);
    cx.update(|_, cx| assert!(!view.read(cx).dirty()));
    click_control(cx, "edit-menu");
    cx.simulate_keystrokes("down enter");
    cx.update(|_, cx| assert_eq!(view.read(cx).tool, Tool::Crop));
    click_control(cx, "finish-editing");
    cx.update(|_, cx| assert_eq!(view.read(cx).tool, Tool::Browse));
}

#[gpui::test]
fn folding_options_preserves_the_selection_and_preview(cx: &mut TestAppContext) {
    use pico::mask::Metric;
    let (view, cx) = editor(cx);
    invoke(cx, A::Mode(2));
    click_control(cx, "section-Selection");
    invoke(cx, A::MatchBy(Metric::Hue));
    settle(cx);
    let before = cx.update(|_, cx| view.read(cx).preview.as_ref().unwrap().image.pixels.clone());
    click_control(cx, "section-Selection");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(!app.settings.expanded.contains(&crate::Section::Selection));
        assert_eq!(app.settings.key.metric, Metric::Hue);
        assert!(app.doc.as_ref().unwrap().past.is_empty());
        assert!(Arc::ptr_eq(
            &before,
            &app.preview.as_ref().unwrap().image.pixels
        ));
    });
}

#[cfg(debug_assertions)]
#[gpui::test]
fn auxiliary_controls_have_accessible_names(cx: &mut TestAppContext) {
    use crate::Section::*;
    let (view, cx) = opened_image(cx);
    let mut missing = std::collections::BTreeSet::new();
    let mut check = |cx: &mut VisualTestContext, label: &str| {
        settle(cx);
        cx.update(|w, cx| {
            w.draw(cx).clear(cx);
            let tree: serde_json::Value =
                serde_json::from_str(&w.debug_a11y_tree_json().unwrap()).unwrap();
            for node in tree["nodes"].as_object().unwrap().values() {
                let aria = &node["aria"];
                if aria["on_action"].is_array() && aria["label"].as_str().is_none_or(str::is_empty)
                {
                    missing.insert(format!("{label} {node}"));
                }
            }
        });
    };
    click_control(cx, "edit-menu");
    check(cx, "edit menu");
    invoke(cx, A::Reset);
    for action in [A::Info, A::Viewer, A::Find, A::Guide, A::Inspect] {
        invoke(cx, action);
        check(cx, &format!("{action:?}"));
        invoke(cx, A::Reset);
    }
    invoke(cx, A::Tool(Tool::Key));
    for section in [Selection, Fill, Edges, KeyTools] {
        invoke(cx, A::ToggleSection(section));
    }
    check(cx, "key");
    invoke(cx, A::Tool(Tool::Size));
    invoke(cx, A::ToggleSection(Resize));
    check(cx, "size");
    invoke(cx, A::Tool(Tool::Export));
    invoke(cx, A::ToggleSection(Export));
    check(cx, "export");
    invoke(cx, A::Format(pico::files::Format::Svg));
    check(cx, "svg");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("source.png");
    RgbaImage::from_pixel(20, 20, Rgba([255; 4]))
        .save(&path)
        .unwrap();
    cx.update(|_, cx| view.update(cx, |app, cx| app.add_batch(vec![path], cx)));
    check(cx, "batch");
    assert!(
        missing.is_empty(),
        "{}",
        missing.into_iter().collect::<Vec<_>>().join("\n")
    );
}

#[gpui::test]
fn disabled_history_actions_leave_uncommitted_fields_alone(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Focus(Param::Threshold));
    cx.simulate_keystrokes("2 2 0");
    for id in ["toolbar-undo", "toolbar-redo"] {
        click_control(cx, id);
        cx.update(|_, cx| {
            let app = view.read(cx);
            assert_eq!(app.field.as_ref().unwrap().text, "220");
            assert!(app.pending.is_none());
        });
    }
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.update(|_, cx| assert!(view.read(cx).pending.is_some()));
    click_control(cx, "toolbar-undo");
    cx.update(|_, cx| assert!(view.read(cx).pending.is_none()));
}

#[gpui::test]
fn preview_mask_and_disclosures_do_not_modify_pixels(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    click_control(cx, "preview-mask");
    settle(cx);
    click_control(cx, "section-MaskActions");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.mask && app.settings.expanded.contains(&crate::Section::MaskActions));
        assert!(app.mask_stats().is_some());
    });
    click_control(cx, "section-MaskActions");
    cx.simulate_keystrokes("m");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(!app.mask && !app.dirty());
        assert!(app.doc.as_ref().unwrap().past.is_empty());
    });
}

#[gpui::test]
fn slider_arrows_and_option_click_change_only_the_focused_parameter(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    invoke(cx, A::Tool(Tool::Tone));
    for _ in 0..55 {
        cx.update(|w, cx| w.draw(cx).clear(cx));
        cx.simulate_keystrokes("tab right");
        if cx.update(|_, cx| view.read(cx).range(Param::Ev).0 != 0) {
            break;
        }
    }
    cx.update(|_, cx| assert_eq!(view.read(cx).range(Param::Ev).0, 1));
    cx.simulate_keystrokes("shift-up left");
    cx.update(|w, cx| {
        w.draw(cx).clear(cx);
        assert_eq!(view.read(cx).range(Param::Ev).0, 10);
    });
    let track = cx.debug_bounds("track-Ev").unwrap();
    cx.simulate_click(
        track.origin + gpui::point(gpui::px(15.), gpui::px(10.)),
        gpui::Modifiers {
            alt: true,
            ..Default::default()
        },
    );
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert_eq!(app.range(Param::Ev).0, 0);
        assert!(app.doc.as_ref().unwrap().past.is_empty());
    });
}

#[gpui::test]
fn dismissing_a_long_error_preserves_current_preview(cx: &mut TestAppContext) {
    let (view, cx) = editor(cx);
    cx.simulate_resize(gpui::size(gpui::px(850.), gpui::px(620.)));
    invoke(cx, A::Color([1, 2, 3]));
    settle(cx);
    view.update(cx, |app, cx| {
        app.message("Unable to export this document. ".repeat(10), true, cx)
    });
    click_control(cx, "dismiss-error");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(!app.error && app.note.is_empty());
        assert!(app.pending.is_some());
        assert!(app.doc.as_ref().unwrap().past.is_empty());
    });
}

#[gpui::test]
fn welcome_guide_search_and_recent_file_need_no_open_document(cx: &mut TestAppContext) {
    cx.update(menu::install);
    let (view, cx) = cx.add_window_view(Pico::new);
    cx.simulate_resize(gpui::size(gpui::px(850.), gpui::px(620.)));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.png");
    RgbaImage::from_pixel(32, 28, Rgba([11, 22, 33, 255]))
        .save(&path)
        .unwrap();
    cx.update(|_, cx| menu::recent::remember(&path, cx));
    click_control(cx, "welcome-guide");
    cx.simulate_input("图片");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.doc.is_none() && app.finder.as_ref().unwrap().guide);
        assert_eq!(app.entry.text, "图片");
    });
    cx.simulate_keystrokes("escape");
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.finder.is_none() && app.entry.text.is_empty());
    });
    invoke(cx, A::Guide);
    click_control(cx, "welcome-recent-1");
    settle(cx);
    cx.update(|_, cx| {
        let app = view.read(cx);
        assert!(app.finder.is_none() && !app.dirty());
        assert_eq!(app.tool, Tool::Browse);
        assert_eq!(app.size(), (32, 28));
    });
}
