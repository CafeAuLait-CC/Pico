use pico::{
    edit::{Edit, Paint, Rect},
    files::{Export, Format, Trace, TraceMode, decode},
};

fn settings() -> Export {
    Export {
        format: Format::Svg,
        trace: Trace {
            mode: TraceMode::Exact,
            ..Default::default()
        },
        ..Default::default()
    }
}
const GRADIENT:&[u8]=br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="8" viewBox="0 0 32 16">
<defs><linearGradient id="a"><stop stop-color="red"/><stop offset="1" stop-color="blue"/></linearGradient></defs>
<path d="M0 0H32V16H0Z" fill="url(#a)" opacity=".4"/>
</svg>"##;

#[test]
fn untouched_vector_output_retains_gradient_and_resized_viewport() {
    let page = decode(GRADIENT.to_vec(), true)
        .unwrap()
        .edited(Edit::Resize((160, 40), false))
        .unwrap();
    let data = settings().encode_source(&page).unwrap().data;
    let svg = std::str::from_utf8(&data).unwrap();
    assert!(svg.contains("linearGradient"));
    assert!(!svg.contains("<image"));
    let back = decode(data, true).unwrap();
    assert_eq!(back.pixels.dimensions(), (160, 40));
    assert_eq!(page.pixels, back.pixels);
}
#[test]
fn explicit_trace_or_pixel_edits_disable_vector_reuse() {
    let page = decode(GRADIENT.to_vec(), true).unwrap();
    let cfg = Export {
        retain_vectors: false,
        ..settings()
    };
    let traced = cfg.encode_source(&page).unwrap().data;
    assert!(
        !String::from_utf8(traced)
            .unwrap()
            .contains("linearGradient")
    );
    let key = Edit::Region(Rect::full((16, 8)), Paint::Cover(Some([0, 0, 0])));
    let changed = page.edited(key).unwrap();
    let redacted = settings().encode_source(&changed).unwrap().data;
    assert!(
        !std::str::from_utf8(&redacted)
            .unwrap()
            .contains("linearGradient")
    );
    let after = decode(redacted, true).unwrap();
    assert!(after.pixels.pixels().all(|p| p.0 == [0, 0, 0, 255]));
}
#[test]
fn repaint_swaps_colors_simultaneously_leaving_masks_and_gradients_intact() {
    use pico::vector::Repaint;
    let page=decode(br##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="40">
    <defs>
      <mask id="m"><path d="M0 0H100V40H0Z" fill="white"/></mask>
      <linearGradient id="g"><stop stop-color="red"/><stop offset="1" stop-color="blue"/></linearGradient>
    </defs>
    <g mask="url(#m)">
      <rect width="30" height="40" fill="red" opacity=".5"/>
      <path d="M30 0H60V40H30Z" fill="blue" stroke="red"/>
      <rect x="60" width="40" height="40" fill="url(#g)"/>
    </g>
    </svg>"##.to_vec(),true).unwrap();
    let mut palette = Repaint::new(&page).unwrap();
    let red = [255, 0, 0];
    let blue = [0, 0, 255];
    assert_eq!(palette.colors(), &[(red, 3), (blue, 2)]);
    palette.change(red, blue);
    palette.change(blue, red);
    let recolored = page.edited(Edit::Repaint(palette)).unwrap();
    let larger = recolored.edited(Edit::Resize((200, 80), false)).unwrap();
    assert!(larger.svg.is_some());
    assert_eq!(larger.pixels[(25, 40)].0, [0, 0, 255, 128]);
    assert_eq!(larger.pixels[(90, 40)].0, [255, 0, 0, 255]);
    assert!(larger.pixels[(126, 40)][2] > 210);
    assert!(larger.pixels[(190, 40)][0] > 210);
    let exported = settings().encode_source(&larger).unwrap();
    assert!(
        String::from_utf8(exported.data)
            .unwrap()
            .contains("linearGradient")
    );
}

const PANELS: &[u8] =
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="12" viewBox="0 0 48 24">
<rect width="24" height="24" fill="red"/>
<rect x="24" width="24" height="24" fill="blue"/>
</svg>"#;

#[test]
fn lossless_orthogonal_transforms_retain_paths_and_coordinates() {
    use pico::edit::Transform::*;
    let page = decode(PANELS.to_vec(), true)
        .unwrap()
        .edited(Edit::Resize((36, 24), false))
        .unwrap();
    for transform in [Left, Right, FlipH, FlipV] {
        let op = Edit::Transform(transform);
        let expected = op.clone().apply(&page.pixels).unwrap();
        let result = page.edited(op).unwrap();
        assert!(result.svg.is_some());
        assert_eq!(result.pixels.dimensions(), expected.dimensions());
        assert_eq!(result.pixels.as_raw(), expected.as_raw());
        let svg = settings().encode_source(&result).unwrap().data;
        assert!(!String::from_utf8_lossy(&svg).contains("<image"));
        assert_eq!(decode(svg, true).unwrap().pixels, result.pixels);
    }
}
#[test]
fn explicit_viewport_crop_is_clipped_after_padding_and_repaint() {
    use pico::{frame::Frame, vector::Repaint};
    let page = decode(PANELS.to_vec(), true).unwrap();
    let r = Rect {
        x: 14,
        y: 1,
        w: 8,
        h: 10,
    };
    let cropped = page.edited(Edit::VectorCrop(r)).unwrap();
    assert!(page.edited(Edit::Crop(r)).unwrap().svg.is_none());
    assert!(cropped.pixels.pixels().all(|p| p.0 == [0, 0, 255, 255]));
    let padded = cropped
        .edited(Edit::Frame(Frame {
            pad: [8; 4],
            ..Default::default()
        }))
        .unwrap();
    let mut palette = Repaint::new(&padded).unwrap();
    palette.change([0, 0, 255], [254, 180, 0]);
    let updated = padded.edited(Edit::Repaint(palette)).unwrap();
    let encoded = settings().encode_source(&updated).unwrap().data;
    for (x, y, p) in decode(encoded, true).unwrap().pixels.enumerate_pixels() {
        let expected = if (8..16).contains(&x) && (8..18).contains(&y) {
            [254, 180, 0, 255]
        } else {
            [0; 4]
        };
        assert_eq!(p.0, expected, "at {x},{y}");
    }
}

#[test]
fn fit_contain_then_scale_gradient_is_still_a_gradient() {
    use pico::sizing::{Mode, Sizing};
    let page = decode(GRADIENT.to_vec(), true).unwrap();
    let fitted = page
        .edited(Edit::Fit(Sizing {
            mode: Mode::Contain,
            position: 100,
            ..Sizing::new((48, 48))
        }))
        .unwrap();
    let enlarged = fitted.edited(Edit::Resize((96, 96), false)).unwrap();
    assert_eq!(enlarged.pixels[(0, 47)][3], 0);
    assert_eq!(enlarged.pixels[(0, 48)][3], 102);
    assert!(enlarged.pixels[(90, 80)][2] > 225);
    let svg = settings().encode_source(&enlarged).unwrap().data;
    assert!(String::from_utf8_lossy(&svg).contains("linearGradient"));
    assert_eq!(decode(svg, true).unwrap().pixels, enlarged.pixels);
}

#[test]
fn asymmetric_padding_keeps_gradients_and_correct_origin() {
    let page = decode(GRADIENT.to_vec(), true).unwrap();
    let padded = page
        .edited(Edit::Frame(pico::frame::Frame {
            pad: [8, 4, 0, 17],
            ..Default::default()
        }))
        .unwrap();
    assert!(padded.svg.is_some());
    let data = settings().encode_source(&padded).unwrap().data;
    assert!(
        std::str::from_utf8(&data)
            .unwrap()
            .contains("linearGradient")
    );
    let pixels = decode(data, true).unwrap().pixels;
    assert_eq!(pixels.dimensions(), (28, 25));
    for (x, y, p) in pixels.enumerate_pixels() {
        if (8..24).contains(&x) && y < 8 {
            assert_eq!(*p, page.pixels[(x - 8, y)]);
        } else {
            assert_eq!(p[3], 0);
        }
    }
}

#[test]
fn vector_annotations_preserve_paths_size_and_encoded_text() {
    use pico::{
        markup::{Mark, Shape},
        vector::Repaint,
    };
    use std::sync::Arc;
    let page = decode(GRADIENT.to_vec(), true)
        .unwrap()
        .edited(Edit::Resize((480, 260), false))
        .unwrap();
    let mut text = Mark::new(page.pixels.dimensions());
    text.shape = Shape::Text;
    text.points = vec![(25, 45)];
    text.label = "中文 & <test>\nPico 02".into();
    text.boxed = true;
    text.color = [1, 2, 3];
    text.size = 39;
    let mut shape = Mark::new(page.pixels.dimensions());
    shape.shape = Shape::Box;
    shape.points = vec![(290, 81), (455, 245)];
    shape.filled = true;
    shape.color = [200, 40, 80];
    let marks = vec![Arc::new(text), Arc::new(shape)];
    assert!(
        page.edited(Edit::Marks(marks.clone()))
            .unwrap()
            .svg
            .is_none()
    );
    let annotated = page.edited(Edit::VectorMarks(marks)).unwrap();
    let exported = settings().encode_source(&annotated).unwrap().data;
    let xml = std::str::from_utf8(&exported).unwrap();
    assert!(xml.contains("<linearGradient"));
    assert!(!xml.contains("<image") && !xml.contains("<text") && !xml.contains("<test>"));
    let decoded = decode(exported, true).unwrap();
    assert_eq!(decoded.pixels.dimensions(), (480, 260));
    assert_eq!(decoded.pixels[(300, 190)].0, [200, 40, 80, 255]);
    assert!(
        decoded
            .pixels
            .enumerate_pixels()
            .any(|(x, y, p)| x < 180 && y > 45 && *p == image::Rgba([255; 4]))
    );
    let mut colors = Repaint::new(&decoded).unwrap();
    colors.change([200, 40, 80], [202, 62, 29]);
    let scaled = decoded
        .edited(Edit::Repaint(colors))
        .unwrap()
        .edited(Edit::Resize((1440, 780), false))
        .unwrap();
    assert_eq!(scaled.pixels[(900, 570)].0, [202, 62, 29, 255]);
    assert!(scaled.svg.is_some());
}
#[test]
fn repeated_gradient_frame_preserves_paints_and_matches_raster() {
    use pico::frame::{Frame, Gradient};
    let mut image = decode(PANELS.to_vec(), true).unwrap();
    for radial in [false, true] {
        let frame = Frame {
            pad: [19, 7, 3, 11],
            gradient: Some(Gradient {
                start: [255, 0, 0],
                end: [0, 0, 255],
                center: (0., 0.),
                angle: 0,
                radial,
            }),
            ..Default::default()
        };
        let bitmap = frame.apply(&image.pixels).unwrap();
        let vector = image.edited(Edit::Frame(frame)).unwrap();
        let page = settings().encode_source(&vector).unwrap().data;
        let svg = std::str::from_utf8(&page).unwrap();
        assert!(svg.contains("linearGradient"));
        assert_eq!(svg.contains("radialGradient"), radial);
        assert!(!svg.contains("<image"));
        image = decode(page, true).unwrap();
        assert_eq!(*image.pixels, bitmap);
        assert!(bitmap[(0, 0)][0] > 248);
        assert!(bitmap[(bitmap.width() - 1, bitmap.height() - 1)][2] > 248);
        assert_eq!(bitmap[(0, 0)] == bitmap[(0, bitmap.height() - 1)], !radial);
    }
}

#[test]
fn vector_lenses_survive_reopen_resize_and_repeated_edits() {
    use pico::markup::{Mark, Shape};
    use std::sync::Arc;
    let svg=br##"<svg xmlns="http://www.w3.org/2000/svg" width="300" height="200">
    <defs><linearGradient id="pico_lens_base"><stop stop-color="#edd"/><stop offset="1" stop-color="#99f"/></linearGradient></defs>
    <rect width="300" height="200" fill="url(#pico_lens_base)"/>
    <path d="M24 19h12v12H24z" fill="#102040"/>
    <rect x="44" y="25" width="12" height="12" fill="#dd5533"/></svg>"##;
    let page = decode(svg.to_vec(), true)
        .unwrap()
        .edited(Edit::Resize((600, 400), false))
        .unwrap();
    let mut lens = Mark::new((600, 400));
    lens.shape = Shape::Lens;
    lens.points = vec![(59, 49), (180, 280)];
    lens.lens.diameter = 160;
    let mut other = lens.clone();
    other.points = vec![(100, 60), (440, 280)];
    let mut caption = Mark::new((600, 400));
    caption.shape = Shape::Text;
    caption.label = "原图\n01".into();
    caption.points = vec![(317, 45)];
    let edit = Edit::VectorMarks(vec![Arc::new(lens), Arc::new(caption), Arc::new(other)]);
    let mut result = page.edited(edit.clone()).unwrap();
    for _ in 0..2 {
        let exported = settings().encode_source(&result).unwrap().data;
        let xml = std::str::from_utf8(&exported).unwrap();
        assert!(xml.contains("<linearGradient") && xml.contains("<clipPath"));
        assert!(!xml.contains("<image") && !xml.contains("<text"));
        let decoded = decode(exported, true).unwrap();
        let large = decoded.edited(Edit::Resize((1200, 800), false)).unwrap();
        for (img, scale) in [(&result, 1), (&decoded, 1), (&large, 2)] {
            let at = |x: u32, y: u32| img.pixels[(x * scale, y * scale)].0;
            assert_eq!(at(180, 280), [16, 32, 64, 255]);
            assert_eq!(at(440, 280), [221, 85, 51, 255]);
            assert!(at(320, 380)[0] > 140);
            assert!(at(25, 241)[0] > 200);
        }
        result = decoded.edited(edit.clone()).unwrap();
    }
}

#[test]
fn replacing_paint_opacity_multiplies_existing_values_and_preserves_other_attributes() {
    use pico::vector::Repaint;
    let page=decode(br##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="40">
    <defs>
      <mask id="m"><path d="M0 0H100V40H0Z" fill="white"/></mask>
      <linearGradient id="g"><stop stop-opacity=".5" stop-color="red"/><stop offset="1" stop-color="blue"/></linearGradient>
    </defs>
    <g mask="url(#m)">
      <rect x="4" y="4" width="20" height="30" fill="red" fill-opacity=".5" stroke="blue" stroke-width="4"/>
      <path d="M32 4H56V34H32Z" fill="blue" stroke="red" stroke-opacity=".5" stroke-width="4"/>
      <rect x="60" width="40" height="40" fill="url(#g)"/>
    </g>
    </svg>"##.to_vec(),true).unwrap();
    let mut map = Repaint::new(&page).unwrap();
    let red = [255, 0, 0];
    let blue = [0, 0, 255];
    map.set_opacity(red, 50);
    map.change(red, [255, 255, 0]);
    map.set_opacity(blue, 0);
    let changed = map.render().unwrap();
    assert_eq!(changed.pixels[(10, 10)].0, [255, 255, 0, 64]);
    assert_eq!(changed.pixels[(3, 10)][3], 0);
    assert_eq!(changed.pixels[(31, 10)].0, [255, 255, 0, 64]);
    assert_eq!(changed.pixels[(41, 10)][3], 0);
    assert!((60..=65).contains(&changed.pixels[(60, 10)][3]));
    assert!(changed.pixels[(99, 10)][3] < 3);
    let bytes = settings().encode_source(&changed).unwrap().data;
    let xml = std::str::from_utf8(&bytes).unwrap();
    assert!(xml.contains("linearGradient") && !xml.contains("<image"));
    assert_eq!(decode(bytes, true).unwrap().pixels, changed.pixels);
    map.set_opacity(red, 100);
    map.set_opacity(blue, 100);
    assert!(map.adjusted());
    map.change(red, red);
    assert!(!map.adjusted());
    assert_eq!(map.render().unwrap().pixels, page.pixels);
}

#[test]
fn pick_one_of_two_matching_paints_including_a_transformed_stroke() {
    use pico::vector::Repaint;
    let source = decode(
        br##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50" viewBox="0 0 200 100">
    <rect width="200" height="100" fill="white"/>
    <g transform="translate(50 10)">
    <rect width="100" height="80" fill="red"/>
    <circle cx="50" cy="40" r="30" fill="white" stroke="white" stroke-width="8"/>
    </g>
    </svg>"##
            .to_vec(),
        true,
    )
    .unwrap();
    let mut p = Repaint::new(&source).unwrap();
    let (idx, bg) = p.pick((0.1, 0.2)).unwrap();
    let (middle, center) = p.pick((0.5, 0.5)).unwrap();
    let (outline, stroke) = p.pick((0.65, 0.5)).unwrap();
    assert_eq!((idx, idx), (middle, outline));
    assert_ne!(bg, center);
    assert_ne!(center, stroke);
    let white = [255; 3];
    p.assign(white, Some(bg), white, 0);
    p.assign(white, Some(stroke), [0; 3], 100);
    assert_eq!(p.individual(white), 2);
    let out = p.render().unwrap();
    assert_eq!(out.pixels[(10, 10)][3], 0);
    assert_eq!(out.pixels[(50, 25)].0, [255; 4]);
    assert_eq!(out.pixels[(65, 25)].0, [0, 0, 0, 255]);
    p.assign(white, None, [0, 0, 255], 100);
    assert_eq!(p.individual(white), 0);
    let out = p.render().unwrap();
    assert_eq!(out.pixels[(10, 10)].0, [0, 0, 255, 255]);
    assert_eq!(out.pixels[(50, 25)].0, [0, 0, 255, 255]);
    assert_eq!(out.pixels[(65, 25)].0, [0, 0, 255, 255]);
    assert!(out.svg.is_some());
    let gradient = Repaint::new(&decode(GRADIENT.to_vec(), true).unwrap()).unwrap();
    assert!(gradient.pick((0.5, 0.5)).is_err());
}

#[test]
fn expanded_rotation_keeps_svg_gradients_and_covers_the_whole_original() {
    use pico::geometry::{BoundsMode, Warp};
    let page = decode(GRADIENT.to_vec(), true).unwrap();
    for angle in [-1650, -900, -450, 155, 900, 1350, 1800] {
        let op = Warp::Straighten(angle, BoundsMode::Expand);
        let out = page.edited(Edit::Warp(op, Default::default())).unwrap();
        let (w, h) = op.size((16, 8)).unwrap();
        assert_eq!(out.pixels.dimensions(), (w, h));
        let bytes = settings().encode_source(&out).unwrap().data;
        let xml = std::str::from_utf8(&bytes).unwrap();
        assert!(xml.contains("linearGradient") && !xml.contains("<image"));
        let expected = op.apply(&page.pixels).unwrap();
        for (a, b) in out.pixels.pixels().zip(expected.pixels()) {
            if b[3] < 100 {
                continue;
            }
            assert!(a[3].abs_diff(b[3]) <= 7, "{a:?} {b:?} {angle}");
            assert!(
                a[0].abs_diff(b[0]) < 13 && a[2].abs_diff(b[2]) < 13,
                "{a:?} {b:?} {angle}"
            );
        }
    }
}

#[test]
fn gradient_individual_stop_keeps_same_color_elsewhere_and_does_not_rasterize() {
    use pico::vector::Repaint;
    let original = decode(include_bytes!("../data/tide.svg").to_vec(), true).unwrap();
    let mut paint = Repaint::new(&original).unwrap();
    assert_eq!(paint.gradients().len(), 3);
    let group = paint
        .gradients()
        .iter()
        .position(|g| !g.radial && g.count() == 3)
        .unwrap();
    let stops = [0, 1, 2].map(|i| paint.gradients()[group].id(i).unwrap());
    assert_eq!(
        paint.stop(stops[0]).unwrap().original,
        paint.stop(stops[2]).unwrap().original
    );
    assert!(paint.set_offset(stops[1], 0.71));
    assert!(paint.rules().is_none() && paint.adjusted());
    assert!(paint.set_offset(stops[0], 0.8));
    assert_eq!(paint.stop(stops[0]).unwrap().offset, 0.71);
    assert!(paint.reset_offsets(group));
    assert!(!paint.adjusted());
    paint.assign([39, 59, 99], Some(stops[0]), [255, 122, 48], 65);
    paint.set_offset(stops[1], 0.75);
    let result = paint.render().unwrap();
    assert_eq!(result.pixels[(10, 5)], original.pixels[(10, 5)]);
    // Over the opaque hill a 65% orange start composites against blue.
    let pixel = result.pixels[(290, 336)].0;
    assert!(
        pixel
            .into_iter()
            .zip([185, 104, 71, 255])
            .all(|(a, b)| a.abs_diff(b) < 4)
    );
    // Below the hill only the gradient remains.
    assert!(result.pixels[(290, 352)][3].abs_diff(176) < 4);
    assert!(result.pixels[(510, 519)][0] < 44);
    let data = settings().encode_source(&result).unwrap().data;
    assert!(!std::str::from_utf8(&data).unwrap().contains("<image"));
    let reopened = Repaint::new(&decode(data, true).unwrap()).unwrap();
    let g = &reopened.gradients()[group];
    assert!((reopened.stop(g.id(0).unwrap()).unwrap().alpha - 0.65).abs() < 0.001);
    assert_eq!(reopened.stop(g.id(1).unwrap()).unwrap().offset, 0.75);
}

#[test]
fn gradient_picker_identifies_screen_location_by_position_not_color() {
    use pico::vector::Repaint;
    let source = decode(include_bytes!("../data/tide.svg").to_vec(), true).unwrap();
    let mut paint = Repaint::new(&source).unwrap();
    let select = |p: &Repaint, x: f32, y: f32| {
        let (_, id) = p.pick_paint((x / 720., y / 520.)).unwrap();
        p.stop(id).unwrap()
    };
    let blue = select(&paint, 320., 16.);
    let start = select(&paint, 312., 342.);
    let end = select(&paint, 460., 518.);
    assert_eq!(blue.original, start.original);
    assert_eq!(blue.original, end.original);
    assert_ne!(blue.group, start.group);
    assert_eq!(start.group, end.group);
    assert_ne!(start.index, end.index);
    let sun = select(&paint, 399., 283.);
    assert!(paint.gradients()[sun.group].radial);
    let middle = select(&paint, 245., 425.);
    assert_eq!(middle.index, 1);
    paint.set_offset(middle.id, 0.9);
    assert_eq!(select(&paint, 245., 400.).index, 0);
    let translucent = Repaint::new(&decode(GRADIENT.to_vec(), true).unwrap()).unwrap();
    let (_, id) = translucent.pick_paint((0.8, 0.5)).unwrap();
    assert_eq!(translucent.stop(id).unwrap().index, 1);
}

#[test]
fn svg_avatar_clips_background_and_keeps_art_inside_after_padding_and_repaint() {
    use pico::{
        frame::Frame,
        sizing::{Mode, Padding, Sizing},
        vector::Repaint,
    };
    let src = decode(PANELS.to_vec(), true).unwrap();
    let mut fit = Sizing {
        mode: Mode::Cover,
        position: 100,
        circle: true,
        ..Sizing::new((100, 100))
    };
    assert!(src.edited(Edit::Fit(fit)).unwrap().svg.is_none());
    fit.vector_clip = true;
    let avatar = src.edited(Edit::Fit(fit)).unwrap();
    assert_eq!(avatar.pixels[(50, 50)].0, [0, 0, 255, 255]);
    assert_eq!(avatar.pixels[(3, 3)][3], 0);
    let padded = avatar
        .edited(Edit::Frame(Frame {
            pad: [100, 12, 13, 17],
            ..Default::default()
        }))
        .unwrap();
    let mut colors = Repaint::new(&padded).unwrap();
    colors.change([0, 0, 255], [201, 65, 9]);
    let colored = colors.render().unwrap();
    let bytes = settings().encode_source(&colored).unwrap().data;
    let xml = String::from_utf8_lossy(&bytes);
    assert!(xml.contains("clipPath") && !xml.contains("<image"));
    let visible = decode(bytes, true)
        .unwrap()
        .edited(Edit::Resize((424, 260), false))
        .unwrap();
    assert_eq!(visible.pixels[(300, 126)].0, [201, 65, 9, 255]);
    assert_eq!(visible.pixels[(100, 126)][3], 0);
    assert_eq!(visible.pixels[(206, 32)][3], 0);
    fit.mode = Mode::Contain;
    fit.position = 50;
    fit.padding = Padding::Black;
    let contained = src.edited(Edit::Fit(fit)).unwrap();
    assert!(contained.svg.is_some());
    assert_eq!(contained.pixels[(2, 2)][3], 0);
    assert_eq!(contained.pixels[(50, 8)].0, [0, 0, 0, 255]);
    assert_eq!(contained.pixels[(25, 50)].0, [255, 0, 0, 255]);
    fit.padding = Padding::Mirror;
    assert!(src.edited(Edit::Fit(fit)).unwrap().svg.is_none());
    fit.size = (100, 101);
    fit.padding = Padding::Clear;
    assert!(src.edited(Edit::Fit(fit)).is_err());
}

#[test]
fn rounded_frames_clip_only_foreground_and_isolate_nested_clip_identifiers() {
    use pico::frame::{Frame, Gradient, Shadow};
    let svg=std::str::from_utf8(PANELS).unwrap().replace("<rect width",r#"<defs><clipPath id="pico-clip"><rect width="24" height="24"/></clipPath></defs><rect clip-path="url(#pico-clip)" width"#);
    let src = decode(svg.into_bytes(), true)
        .unwrap()
        .edited(Edit::Resize((240, 120), false))
        .unwrap();
    let mut f = Frame {
        radius: 55,
        pad: [10, 20, 25, 0],
        background: Some([255; 3]),
        ..Default::default()
    };
    assert!(src.edited(Edit::Frame(f.clone())).unwrap().svg.is_none());
    f.vector_clip = true;
    let first = src.edited(Edit::Frame(f.clone())).unwrap();
    assert_eq!(first.pixels[(11, 26)].0, [255; 4]);
    assert_eq!(first.pixels[(21, 85)].0, [255, 0, 0, 255]);
    assert_eq!(first.pixels[(239, 85)].0, [0, 0, 255, 255]);
    f.gradient = Some(Gradient::default());
    let next = first.edited(Edit::Frame(f.clone())).unwrap();
    let bytes = settings().encode_source(&next).unwrap().data;
    assert!(String::from_utf8_lossy(&bytes).contains("linearGradient"));
    let loaded = decode(bytes, true).unwrap();
    assert_eq!(loaded.pixels[(31, 110)].0, [255, 0, 0, 255]);
    assert_eq!(loaded.pixels[(249, 110)].0, [0, 0, 255, 255]);
    assert_ne!(loaded.pixels[(11, 26)].0, [255; 4]);
    f.shadow = Some(Shadow::default());
    assert!(src.edited(Edit::Frame(f)).unwrap().svg.is_none());
}

#[test]
fn current_color_converts_normalized_paints_and_leaves_alpha_unchanged() {
    let image = br##"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="80">
        <defs><mask id="m"><rect width="80" height="80" fill="#888888"/></mask></defs>
        <path d="M0 0H20V20H0Z"/>
        <path fill="none" stroke="red" stroke-width="6" d="M8 35H72"/>
        <path mask="url(#m)" fill="blue" d="M5 45H75V75H5Z"/>
    </svg>"##;
    for bytes in [image.as_slice(), GRADIENT] {
        let page = decode(bytes.to_vec(), true).unwrap();
        for format in [Format::Svg, Format::Svgz] {
            let cfg = Export {
                format,
                current_color: true,
                ..settings()
            };
            let (out, preview) = cfg.preview(&page).unwrap();
            assert_eq!(out.data, cfg.encode_source(&page).unwrap().data);
            let xml = format.text(&out.data, false).unwrap();
            assert!(xml.contains("currentColor"));
            if bytes == image {
                assert!(xml.contains("stroke=\"currentColor\"") && xml.contains("#888888"));
            } else {
                assert_eq!(xml.matches("stop-color=\"currentColor\"").count(), 2);
            }
            let colored = xml.replacen("<svg ", r##"<svg color="#ed5735" "##, 1);
            let embedded = decode(colored.into_bytes(), true).unwrap();
            for (x, y, p) in page.pixels.enumerate_pixels() {
                let normal = preview.pixels[(x, y)];
                assert!(p[3].abs_diff(normal[3]) <= 1);
                if p[3] > 95 {
                    assert_eq!(normal.0[..3], [0; 3]);
                    let q = embedded.pixels[(x, y)];
                    assert!(
                        q[0].abs_diff(237) <= 3 && q[1].abs_diff(87) <= 3 && q[2].abs_diff(53) <= 3,
                        "at {x},{y} got {q:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn current_color_is_consistent_for_cached_traces_and_keeps_white_mask_paths() {
    use pico::files::{MonoSource, Source};
    let img = image::RgbaImage::from_fn(60, 60, |x, _| {
        image::Rgba([80, 10, 70, if x < 30 { 120 } else { 255 }])
    });
    let page = Source {
        pixels: img.into(),
        svg: None,
    };
    let mut cache = Default::default();
    for source in [MonoSource::Coverage, MonoSource::Alpha] {
        let cfg = Export {
            current_color: true,
            trace: Trace {
                source,
                mode: TraceMode::Mono,
                ink: [255; 3],
                ..Default::default()
            },
            ..settings()
        };
        let (out, preview) = cfg.preview_cached(&page, &mut cache).unwrap();
        assert_eq!(out.data, cfg.encode_source(&page).unwrap().data);
        assert_eq!(preview.pixels[(45, 35)].0, [0, 0, 0, 255]);
        let xml = String::from_utf8(out.data).unwrap();
        assert!(xml.contains("currentColor"));
        if source == MonoSource::Coverage {
            assert!(xml.contains("<mask") && xml.contains("#ffffff"));
            assert!(preview.pixels[(10, 35)][3].abs_diff(120) <= 1);
        }
    }
    let normal = settings();
    assert_eq!(
        normal.encode_source(&page).unwrap().data,
        Export {
            current_color: true,
            ..normal
        }
        .encode_source(&page)
        .unwrap()
        .data
    );
}

#[test]
fn svg_backplate_can_be_removed_without_changing_white_details() {
    use pico::batch::{Background, Plan};
    use pico::vector::Repaint;
    let raw = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 60">
    <g transform="translate(-12 -10)"><rect width="125" height="80" fill="white"/></g>
    <circle cx="50" cy="30" r="25" fill="#d85239"/>
    <rect x="45" y="10" width="10" height="38" fill="white"/></svg>"##;
    let page = decode(raw.to_vec(), true).unwrap();
    let out = Plan {
        background: Background::Vector,
        ..Default::default()
    }
    .process_source(page.clone(), &[], None)
    .unwrap();
    assert_eq!(out.pixels[(0, 0)][3], 0);
    assert_eq!(out.pixels[(50, 30)].0, [255; 4]);
    assert_eq!(out.pixels[(34, 30)].0, [216, 82, 57, 255]);
    let saved = settings().encode_source(&out).unwrap();
    assert!(!std::str::from_utf8(&saved.data).unwrap().contains("<image"));
    assert_eq!(page.pixels[(0, 0)][3], 255);
    let large = out.edited(Edit::Resize((800, 480), false)).unwrap();
    assert_eq!(large.pixels[(400, 200)].0, [255; 4]);
    assert_eq!(large.pixels[(10, 10)][3], 0);
    assert!(Repaint::without_background(&large).is_err());
    let cape = decode(include_bytes!("../../assets/cape.svg").to_vec(), true).unwrap();
    assert_eq!(
        Repaint::without_background(&cape).unwrap().pixels[(0, 0)][3],
        0
    );
}
#[test]
fn svg_backplate_declines_partial_shapes_solid_pages_and_opaque_stacks() {
    use pico::vector::Repaint;
    for contents in [
        r#"<rect width="100" height="100"/>"#,
        r#"<rect width="90" height="100"/><circle cx="70" cy="60" r="12" fill="red"/>"#,
        r#"<rect width="100" height="100" rx="36"/><circle cx="70" cy="60" r="12" fill="red"/>"#,
        r#"<rect width="100" height="100"/><rect width="100" height="100" fill="red"/>"#,
    ] {
        let code = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">{contents}</svg>"#
        );
        let page = decode(code.into_bytes(), true).unwrap();
        assert!(Repaint::without_background(&page).is_err());
    }
}

#[test]
fn vector_batch_removes_per_file_plate_then_crops_without_tracing() {
    use pico::batch::{Background, Recipe};
    let dir = tempfile::tempdir().unwrap();
    let mut recipe = Recipe::default();
    recipe.plan.export = settings();
    recipe.plan.export.format = Format::Svgz;
    recipe.plan.export.retain_vectors = true;
    recipe.plan.background = Background::Vector;
    recipe.plan.trim = true;
    recipe.plan.margins.vector_clip = true;
    recipe.plan.margins.margin = 3;
    let plan = Recipe::decode(&recipe.encode().unwrap()).unwrap().plan;
    for (i, color) in ["white", "black"].into_iter().enumerate() {
        let input = dir.path().join(format!("item{i}.svg"));
        let raw = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="160" height="110"><rect width="160" height="110" fill="{color}"/><rect x="50" y="20" width="60" height="40" fill="red"/><rect x="55" y="23" width="10" height="10" fill="{color}"/></svg>"#
        );
        std::fs::write(&input, &raw).unwrap();
        let bytes = plan.convert(&input).unwrap();
        let decoded = decode(bytes, true).unwrap();
        assert_eq!(decoded.pixels.dimensions(), (66, 46));
        assert_eq!(decoded.pixels[(0, 0)][3], 0);
        assert_eq!(
            decoded.pixels[(10, 10)].0,
            if i == 0 { [255; 4] } else { [0, 0, 0, 255] }
        );
        assert_eq!(std::fs::read_to_string(input).unwrap(), raw);
    }
    let raster = dir.path().join("input.png");
    image::RgbaImage::new(100, 90).save(&raster).unwrap();
    assert!(plan.convert(&raster).is_err());
}
