use pico::markup::{Ink, Mark, Shape};

#[test]
fn insert_move_delete_and_branch_without_reordering() {
    let mut m = Mark::new((120, 80));
    let mut session = Ink::default();
    m.shape = Shape::Box;
    m.points = vec![(10, 10), (70, 70)];
    session.start(&mut m);
    m.shape = Shape::Line;
    m.points = vec![(10, 10), (80, 70)];
    let original = session.snapshot(&m);
    assert!(session.select(&mut m, (10, 10), 2.));
    assert_eq!(m.shape, Shape::Line);
    assert!(session.select(&mut m, (70, 14), 1.));
    assert_eq!(m.shape, Shape::Box);
    m.nudge(1, 1, (120, 80));
    m.color = [229, 19, 1];
    let moved = session.snapshot(&m);
    assert_eq!(moved[1], original[1]);
    assert!(session.delete(&mut m));
    assert_eq!(session.snapshot(&m), original[1..]);
    assert!(session.undo(&mut m));
    assert_eq!(session.snapshot(&m), moved);
    assert!(session.undo(&mut m));
    assert_eq!(session.snapshot(&m), original);
    assert!(session.redo(&mut m));
    assert_eq!(session.snapshot(&m), moved);
    assert!(session.select(&mut m, (11, 40), 1.));
    assert!(session.has_redo());
    m.filled = true;
    session.finish(&mut m);
    assert!(!session.has_redo());
    assert!(session.select(&mut m, (25, 60), 1.));
    assert!(m.filled);
}

#[test]
fn snap_and_hit() {
    let mut m = Mark::new((120, 80));
    let dim = (120, 80);
    m.points = vec![(60, 20)];
    assert_eq!(m.constrained((2, 21), dim), (2, 20));
    assert_eq!(m.constrained((62, 73), dim), (60, 73));
    assert_eq!(m.constrained((80, 5), dim), (78, 2));
    m.shape = Shape::Ellipse;
    assert_eq!(m.constrained((0, 19), dim), (40, 0));
    m.points.push((20, 60));
    assert!(m.hit((20, 40), 1.));
    assert!(!m.hit((40, 40), 1.));
    m.filled = true;
    assert!(m.hit((40, 40), 1.));
    assert!(!m.hit((20, 20), 1.));
    m.shape = Shape::Pen;
    assert!(m.hit((33, 47), 1.));
    assert!(!m.hit((33, 54), 1.));
    m.shape = Shape::Marker;
    assert!(m.hit((33, 54), 1.));
}

#[test]
fn hit_mixed_caption_and_edit_content() {
    let mut m = Mark::new((960, 640));
    m.shape = Shape::Text;
    m.label = "1234 测试".into();
    m.points = vec![(150, 150)];
    let b = m.bounds().unwrap();
    assert!(
        b[0] > 130. && b[1] > 130. && b[2] > 200. && b[3] > 160.,
        "{b:?}"
    );
    assert!(m.hit((188, 165), 3.));
    assert!(!m.hit((510, 165), 3.));
}

#[test]
fn multiline_caption_has_measured_backing_and_contrasting_text() {
    let mut m = Mark::new((600, 400));
    m.shape = Shape::Text;
    m.points = vec![(60, 40)];
    m.size = 35;
    m.boxed = true;
    m.label = "Hi <&>\nDay 02".into();
    m.color = [0; 3];
    let [left, top, right, bottom] = m.bounds().unwrap();
    assert!((left - 60.).abs() < 1. && (top - 40.).abs() < 1.);
    assert!(right > 172. && bottom > 120., "{right} {bottom}");
    assert!(m.hit((80, 116), 0.));
    let image = m.apply(&image::RgbaImage::new(600, 400)).unwrap();
    assert_eq!(image[(64, 62)].0, [0, 0, 0, 255]);
    assert!(
        image
            .rows()
            .skip(90)
            .flatten()
            .any(|p| p[0] > 245 && p[3] == 255)
    );
    m.color = [255; 3];
    m.bold = false;
    let image = m.apply(&image::RgbaImage::new(600, 400)).unwrap();
    assert_eq!(image[(64, 62)].0, [255; 4]);
    assert!(
        image
            .rows()
            .skip(90)
            .flatten()
            .any(|p| p[0] < 10 && p[3] == 255)
    );
}

#[test]
fn z_order_and_duplicate_each_undo_in_one_step() {
    let mut m = Mark::new((220, 140));
    let mut ink = Ink::default();
    m.shape = Shape::Box;
    m.filled = true;
    for (i, x) in [20, 40, 60].into_iter().enumerate() {
        m.points = vec![(x, 30), (x + 70, 80)];
        m.color = [(i + 1) as u8; 3];
        ink.finish(&mut m);
    }
    let prior = ink.snapshot(&m);
    assert!(ink.select(&mut m, (25, 45), 0.));
    assert!(ink.reorder(&mut m, true));
    assert_eq!(
        ink.snapshot(&m),
        [prior[1].clone(), prior[2].clone(), prior[0].clone()]
    );
    let layered = ink.snapshot(&m);
    assert!(ink.duplicate(&mut m, (220, 140)));
    let cloned = ink.snapshot(&m);
    assert_ne!(cloned[3].points, cloned[2].points);
    assert_eq!(cloned[3].color, cloned[2].color);
    assert!(ink.reorder(&mut m, false));
    assert_eq!(ink.snapshot(&m)[0], cloned[3]);
    for expected in [&cloned, &layered, &prior] {
        assert!(ink.undo(&mut m));
        assert_eq!(&ink.snapshot(&m), expected);
    }
    assert!(ink.redo(&mut m));
    assert_eq!(ink.snapshot(&m), layered);
}
#[test]
fn moving_tail_preserves_tip_and_resize_anchors_opposite_corner() {
    let mut m = Mark::new((220, 140));
    let size = (220, 140);
    m.points = vec![(20, 20), (130, 40)];
    let start = m.grips()[0];
    m.adjust(start, (93, 43), size, true);
    assert_eq!(m.points, [(93, 40), (130, 40)]);
    m.adjust(start, (130, 40), size, false);
    assert_eq!(m.points, [(93, 40), (130, 40)]);
    m.shape = Shape::Ellipse;
    m.points = vec![(20, 20), (130, 40)];
    let corner = m.grips()[1];
    m.adjust(corner, (90, 50), size, true);
    assert_eq!(m.points, [(130, 20), (90, 60)]);
}

#[test]
fn caption_alignment_and_fit_use_visible_ink() {
    use pico::markup::Align;
    let size = (360, 208);
    let mut m = Mark::new(size);
    m.shape = Shape::Text;
    m.size = 42;
    m.label = "O\nOOOOOO".into();
    for align in [Align::Left, Align::Center, Align::Right] {
        m.align = align;
        assert!(m.place_caption(size, false));
        let [l, t, r, b] = m.bounds().unwrap();
        assert!((l + r - 360.).abs() < 1.2 && (t + b - 208.).abs() < 1.2);
        let result = m.apply(&image::RgbaImage::new(360, 208)).unwrap();
        let x = result
            .enumerate_pixels()
            .filter(|(_, y, p)| *y < 104 && p[3] > 120)
            .map(|(x, _, _)| x)
            .min()
            .unwrap();
        match align {
            Align::Left => assert!(x < 125, "{x}"),
            Align::Center => assert!((158..174).contains(&x), "{x}"),
            Align::Right => assert!(x > 224, "{x}"),
        }
    }
    for boxed in [true, false] {
        m.boxed = boxed;
        m.filled = !boxed;
        m.label = "海边 2026\nTitle & <a>".into();
        m.size = 220;
        assert!(m.place_caption(size, true));
        assert!((8..100).contains(&m.size));
        let [l, t, r, b] = m.bounds().unwrap();
        assert!(
            (l + r - 360.).abs() < 1.2 && l >= 7.5 && t >= 7.5 && (199.0..=200.1).contains(&b),
            "{l} {t} {r} {b}"
        );
        let good = m.clone();
        assert!(!m.place_caption((3, 2), false));
        assert_eq!(m, good);
    }
}

#[test]
fn lens_uses_source_pixels_even_across_annotations() {
    let src = image::RgbaImage::from_fn(180, 140, |x, y| image::Rgba([x as u8, y as u8, 45, 255]));
    let mut m = Mark::new(src.dimensions());
    m.shape = Shape::Lens;
    m.points = vec![(30, 40), (130, 40)];
    m.lens.diameter = 60;
    m.lens.factor = 3;
    m.width = 4;
    m.color = [235, 68, 28];
    let mut b = Mark::new(src.dimensions());
    b.shape = Shape::Box;
    b.filled = true;
    b.points = vec![(10, 20), (55, 62)];
    let mut c = b.clone();
    c.points = vec![(140, 18), (145, 60)];
    let out = pico::markup::render(&src, [&b, &m, &c]).unwrap();
    assert_eq!(&out[(30, 40)].0[..3], &b.color);
    assert_eq!(out[(130, 40)], src[(30, 40)]);
    assert_eq!(out[(124, 49)], src[(28, 43)]);
    assert_eq!(&out[(142, 40)].0[..3], &c.color);
    assert_eq!(&out[(80, 40)].0[..3], &m.color);
    assert_eq!(&out[(158, 40)].0[..3], &m.color);
    assert_eq!(out[(161, 40)], src[(161, 40)]);
    m.lens.connector = false;
    assert_eq!(m.apply(&src).unwrap()[(80, 40)], src[(80, 40)]);
    m.lens.connector = true;
    for (a, b) in [
        ((0, 0), (179, 139)),
        ((179, 139), (0, 0)),
        ((13, 139), (10, 0)),
        ((1, 0), (1, 139)),
        ((5, 3), (5, 3)),
    ] {
        m.points = vec![a, b];
        let out = m.apply(&src).unwrap();
        assert_eq!(out[b], src[a]);
    }
    m.lens.factor = 0;
    assert!(m.apply(&src).is_err());
}

#[test]
fn lens_fills_missing_samples_with_white() {
    let mut src = image::RgbaImage::from_pixel(60, 60, image::Rgba([255, 22, 78, 0]));
    src[(0, 0)] = image::Rgba([0, 0, 0, 127]);
    let mut m = Mark::new(src.dimensions());
    m.shape = Shape::Lens;
    m.points = vec![(0, 0), (40, 40)];
    let out = m.apply(&src).unwrap();
    assert_eq!(out[(40, 40)].0, [128, 128, 128, 255]);
    assert_eq!(out[(37, 40)].0, [255; 4]);
    assert_eq!(out[(43, 40)].0, [255; 4]);
}

#[test]
fn arrows_can_reverse_or_show_both_heads_and_patterns_survive_svg() {
    use pico::markup::{Ends, Pattern};
    let empty = image::RgbaImage::new(256, 80);
    let src = pico::files::decode(
        br#"<svg xmlns="http://www.w3.org/2000/svg" width="256" height="80"/>"#.to_vec(),
        true,
    )
    .unwrap();
    let mut m = Mark::new((256, 80));
    m.points = vec![(10, 40), (246, 40)];
    m.width = 6;
    for (ends, left, right) in [
        (Ends::End, false, true),
        (Ends::Start, true, false),
        (Ends::Both, true, true),
    ] {
        m.ends = ends;
        for pattern in [Pattern::Solid, Pattern::Dash, Pattern::Dot] {
            m.pattern = pattern;
            let out = m.apply(&empty).unwrap();
            for (x, present) in [(31, left), (224, right)] {
                assert_eq!(out[(x, 47)][3] > 200, present);
                assert_eq!(m.hit((x, 47), 1.), present);
            }
            let gaps = (50..200).filter(|x| out[(*x, 40)][3] == 0).count();
            assert_eq!(gaps == 0, pattern == Pattern::Solid);
            let edited = src
                .edited(pico::edit::Edit::VectorMarks(vec![m.clone().into()]))
                .unwrap();
            assert_eq!(&out, edited.pixels.as_ref());
        }
    }
    for shape in [Shape::Ellipse, Shape::Box, Shape::Line, Shape::Arrow] {
        m.shape = shape;
        m.points[1] = (11, 41);
        assert!(m.apply(&empty).unwrap().pixels().any(|p| p[3] > 0));
    }
}

#[test]
fn measurement_follows_endpoints_and_selects_the_clamped_badge() {
    let mut mark = Mark::new((200, 120));
    mark.shape = Shape::Line;
    mark.points = vec![(4, 1), (34, 41)];
    assert_eq!(mark.measurement().as_deref(), Some("50 px"));
    mark.measure = Some((200, 120));
    let grip = mark.grips().pop().unwrap();
    mark.adjust(grip, (14, 11), (200, 120), false);
    assert_eq!(mark.measurement().as_deref(), Some("14.1 px"));
    assert!(mark.hit((38, 9), 0.));
    let canvas = image::RgbaImage::new(200, 120);
    let img = mark.apply(&canvas).unwrap();
    assert!(img[(38, 9)][3] > 0);
    mark.nudge(90, 20, (200, 120));
    assert_eq!(mark.measurement().as_deref(), Some("14.1 px"));
    assert!(!mark.hit((38, 9), 0.));
    for kind in [Shape::Ellipse, Shape::Box] {
        mark.shape = kind;
        mark.points = vec![(180, 90), (120, 40)];
        assert_eq!(mark.measurement().as_deref(), Some("60 × 50 px"));
        assert!(mark.hit((150, 46), 0.));
        let mut hidden = mark.clone();
        hidden.measure = None;
        assert!(!hidden.hit((150, 46), 0.));
    }
    mark.shape = Shape::Text;
    mark.label = "内容".into();
    assert_eq!(mark.measurement(), None);
}

#[test]
fn revisions_redraw_from_the_same_base_and_removing_every_mark_restores_svg() {
    use pico::{document::Document, edit::Edit, files};
    let base=files::decode(br#"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="80"><rect width="120" height="80" fill="white"/></svg>"#.to_vec(),true).unwrap();
    let mut doc = Document::new(None, "a.svg".into(), base.clone());
    let mut mark = Mark::new((120, 80));
    mark.shape = Shape::Box;
    mark.filled = true;
    mark.opacity = 40;
    mark.points = vec![(10, 10), (30, 30)];
    let op = Edit::Marks(vec![mark.clone().into()]);
    doc.apply_edit(doc.current.image.edited(op.clone()).unwrap(), &op);
    for dx in [10, 20, 30] {
        let group = doc.current.annotations().unwrap();
        assert!(group.has_svg());
        let ink = group.reopen(&mut mark);
        assert!(group.changed(ink.snapshot(&mark), group.vector()).is_none());
        mark.nudge(dx, 0, (120, 80));
        let vector = dx != 20;
        let op = group.changed(ink.snapshot(&mark), vector).unwrap();
        let result = doc.current.image.edited(op.clone()).unwrap();
        let expected = base
            .edited(if vector {
                Edit::VectorMarks(vec![mark.clone().into()])
            } else {
                Edit::Marks(vec![mark.clone().into()])
            })
            .unwrap();
        assert_eq!(result.svg, expected.svg);
        assert_eq!(result.pixels, expected.pixels);
        doc.apply_edit(result, &op);
    }
    let clear = doc
        .current
        .annotations()
        .unwrap()
        .changed(vec![], false)
        .unwrap();
    doc.apply_edit(doc.current.image.edited(clear.clone()).unwrap(), &clear);
    assert!(doc.current.annotations().is_none());
    assert!(std::sync::Arc::ptr_eq(
        &base.pixels,
        &doc.current.image.pixels
    ));
    assert_eq!(base.svg, doc.current.image.svg);
    assert!(doc.undo() && doc.current.annotations().is_some());
}

#[test]
fn marks_do_not_pin_full_size_images_past_undo_limit() {
    use pico::{document::Document, edit::Edit, files::Source};
    let blank = || Source {
        pixels: image::RgbaImage::new(120, 80).into(),
        svg: None,
    };
    let mut d = Document::new(None, "a.png".into(), blank());
    d.apply(blank(), "base");
    let weak = std::sync::Arc::downgrade(&d.current.image.pixels);
    let mut mark = Mark::new((120, 80));
    mark.points = vec![(5, 5), (28, 39)];
    d.apply_edit(blank(), &Edit::Marks(vec![mark.into()]));
    assert!(d.current.annotations().is_some());
    for _ in 0..30 {
        d.apply(blank(), "fill");
    }
    assert!(weak.upgrade().is_none());
    assert!(d.jump(0));
    assert_eq!(d.current.label(), "标注");
    assert!(d.current.annotations().is_none());
}

#[cfg(target_os = "macos")]
#[test]
fn local_font_influences_mixed_text_and_watermark_measurement() {
    use pico::{markup::fonts, stamp::Stamp};
    let song = fonts::catalog()
        .iter()
        .find(|f| f.name == "Songti SC")
        .unwrap();
    assert!(song.matches("宋体") && song.matches("songtisc"));
    let mut m = Mark::new((1200, 360));
    m.shape = Shape::Text;
    m.label = "海岬 Pico 1 / 11".into();
    m.size = 72;
    m.bold = false;
    m.points.push((20, 20));
    let canvas = image::RgbaImage::new(1200, 360);
    let a = m.apply(&canvas).unwrap();
    m.family = song.name.clone();
    let b = m.apply(&canvas).unwrap();
    assert!(a != b && b.pixels().any(|p| p[3] > 0));
    let mut stamp = Stamp {
        text: m.label.clone(),
        ..Default::default()
    };
    let layer = stamp.layer(canvas.dimensions()).unwrap();
    let before = stamp.apply(&canvas).unwrap();
    stamp.family = "Menlo".into();
    assert!(!layer.matches(canvas.dimensions(), &stamp));
    assert!(stamp.placement(canvas.dimensions(), Some(&layer)).is_none());
    assert!(before != stamp.apply(&canvas).unwrap());
    stamp.family = "\" onload=missing".into();
    assert!(stamp.apply(&canvas).is_err());
}

#[test]
fn callout_end_stays_pinned_when_label_is_clamped_or_resized() {
    let size = (380, 210);
    let mut m = Mark::new(size);
    m.shape = Shape::Text;
    m.size = 24;
    m.label = "说明\nHarbor".into();
    m.caption_style(3, size);
    for tip in [(0, 0), (379, 209), (0, 209), (379, 0), (172, 98)] {
        m.points = vec![tip];
        m.start_callout(size);
        let [x, y, r, b] = m.bounds().unwrap();
        assert!(x >= 0. && y >= 0. && r <= 380. && b <= 210.);
        assert_eq!(m.points[1], tip);
        assert!(m.hit(tip, 1.));
        assert!(m.hit((x as u32 + 4, y as u32 + 4), 0.));
        m.points[0] = (379, 209);
        m.finish_caption(size);
        assert_eq!(m.points[1], tip);
        let [l, t, r, b] = m.bounds().unwrap();
        assert!(l >= 0. && t >= 0. && r <= 380. && b <= 210.);
        assert!(!(l..r).contains(&(tip.0 as f32)) || !(t..b).contains(&(tip.1 as f32)));
    }
    let first = m.points[0];
    m.adjust(m.grips()[1], (343, 175), size, false);
    assert_eq!(m.points, [first, (343, 175)]);
    m.adjust(m.grips()[0], (20, 10), size, false);
    assert_eq!(m.points, [(20, 10), (343, 175)]);
    let out = m.apply(&image::RgbaImage::new(380, 210)).unwrap();
    assert!(out[(343, 175)][3] > 220);
    assert!(m.hit((343, 175), 0.));
    assert!(!m.hit((300, 50), 1.));
    m.caption_style(2, size);
    assert_eq!(m.points, [(20, 10)]);
    assert!(!m.hit((343, 175), 0.));
    m.caption_style(3, size);
    assert_eq!(m.grips().len(), 2);
}
