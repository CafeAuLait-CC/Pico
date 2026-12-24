use image::{Rgba, RgbaImage};
use pico::edit::Edit;
use pico::stamp::Stamp;

#[test]
fn anchor_opacity_and_tiling() {
    let base = RgbaImage::new(200, 100);
    let mut stamp = Stamp {
        logo: Some(RgbaImage::from_pixel(40, 20, Rgba([220, 50, 50, 200])).into()),
        width: 20,
        margin: 5,
        opacity: 50,
        ..Default::default()
    };
    let out = stamp.apply(&base).unwrap();
    assert_eq!(out[(155, 75)][3], 100);
    assert_eq!(out[(154, 75)][3], 0);
    assert_eq!(out[(194, 94)][3], 100);
    assert_eq!(out[(195, 95)][3], 0);
    stamp.tile = true;
    stamp.angle = -27;
    let tiled = stamp.apply(&base).unwrap();
    assert!(tiled.pixels().filter(|p| p[3] > 0).count() > 1600);
    assert!(tiled.pixels().all(|p| p[3] <= 100));
    assert_eq!(tiled[(100, 50)][3], 100);
}
#[test]
fn text_is_escaped_and_scaled() {
    let mut stamp = Stamp::default();
    let src = RgbaImage::new(240, 120);
    assert!(stamp.apply(&src).is_err());
    stamp.text = "<样张> A&B".into();
    stamp.width = 60;
    stamp.opacity = 100;
    let result = stamp.apply(&src).unwrap();
    let visible = result
        .enumerate_pixels()
        .filter(|(_, _, p)| p[3] > 0)
        .collect::<Vec<_>>();
    assert!(visible.len() > 60);
    assert!(visible.iter().all(|(x, y, _)| *x < 236 && *y < 116));
    stamp.angle = 90;
    stamp.anchor = (0, 0);
    let vertical = stamp.apply(&src).unwrap();
    assert!(
        vertical
            .enumerate_pixels()
            .any(|(x, _, p)| x < 35 && p[3] > 0)
    );
}

#[test]
fn batch_uses_output_coordinates() {
    use pico::batch::Plan;
    let dir = tempfile::tempdir().unwrap();
    let mark = Stamp {
        logo: Some(RgbaImage::from_pixel(20, 10, Rgba([215, 0, 30, 255])).into()),
        margin: 0,
        opacity: 100,
        width: 20,
        ..Default::default()
    }
    .prepared()
    .unwrap();
    let plan = Plan {
        max_side: Some(200),
        ..Default::default()
    };
    for (w, h) in [(400, 200), (200, 400)] {
        let path = dir.path().join(format!("input-{w}.png"));
        RgbaImage::new(w, h).save(&path).unwrap();
        let path = plan
            .run_stamped(&path, dir.path(), Some(&mark))
            .unwrap()
            .path;
        let result = pico::files::open(&path).unwrap();
        assert_eq!(result.pixels.dimensions(), (w / 2, h / 2));
        let count = result.pixels.pixels().filter(|p| p[3] != 0).count();
        assert_eq!(count as u32, (w / 10) * (w / 20));
    }
}

#[test]
fn drag_roundtrips_all_pixel_positions_and_scales_between_images() {
    let mut config = Stamp {
        logo: Some(RgbaImage::from_pixel(12, 8, Rgba([10, 20, 30, 255])).into()),
        width: 25,
        margin: 10,
        ..Default::default()
    };
    let dims = (3200, 1800);
    let layer = config.layer(dims).unwrap();
    assert_eq!(
        (layer.bounds(&config).x, layer.bounds(&config).y),
        (2220, 1087)
    );
    for i in 180..=2220 {
        layer.place(&mut config, i, 42);
        let r = layer.bounds(&config);
        assert_eq!(r.x, i as u32);
        assert_eq!(r.y, 180);
    }
    layer.place(&mut config, 1200, 612);
    assert!(layer.matches(dims, &config));
    let small = config.layer((1600, 900)).unwrap();
    let r = small.bounds(&config);
    assert_eq!((r.x, r.y), (600, 306));
    config.angle = 90;
    assert!(!layer.matches(dims, &config));
    let vertical = config.layer(dims).unwrap();
    vertical.place(&mut config, 0, i32::MAX);
    let r = vertical.bounds(&config);
    assert_eq!(r.x, 180);
    assert_eq!(r.y + r.h, dims.1 - 180);
}

fn artwork(dim: (u32, u32), color: &str) -> pico::files::Source {
    let (w, h) = dim;
    let xml = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}"><defs><linearGradient id="paint"><stop stop-color="{color}"/><stop offset="1" stop-color="{color}"/></linearGradient></defs><rect width="{w}" height="{h}" fill="url(#paint)"/><rect width="1" height="{h}" fill="#000"/></svg>"##
    );
    pico::files::decode(xml.into_bytes(), true).unwrap()
}
#[test]
fn vector_overlay_isolates_gradient_ids_and_keeps_placement() {
    let base = artwork((120, 80), "#123456");
    let mut logo = Stamp::from_source((120, 80), artwork((4, 2), "#ff5555"));
    logo.anchor = (1_000_000, 0);
    logo.width_px = Some(40);
    for angle in [0, 90, 180, -90] {
        for flip in [false, true] {
            logo.angle = angle;
            logo.flip = flip;
            let vector = base.edited(Edit::VectorStamp(logo.clone())).unwrap();
            let raster = base.edited(Edit::Stamp(logo.clone())).unwrap();
            assert_eq!(vector.pixels, raster.pixels);
            let svg = vector.svg.unwrap();
            let xml = std::str::from_utf8(&svg).unwrap();
            assert!(!xml.contains("<image"));
            assert!(xml.contains("bg_paint") && xml.contains("fg_paint"));
            let doubled = pico::files::raster(&svg, Some((240, 160))).unwrap();
            let rect = logo.placement((120, 80), None).unwrap().bounds(&logo);
            assert_eq!(
                doubled[(rect.x * 2 + rect.w, rect.y * 2 + rect.h)].0,
                [255, 85, 85, 255]
            );
            assert_eq!(doubled[(12, 12)].0, [18, 52, 86, 255]);
        }
    }
    logo.angle = -35;
    logo.opacity = 50;
    logo.anchor = (500_000, 500_000);
    let blend = logo.vector_overlay(&base).unwrap();
    let center = blend.pixels[(60, 40)];
    assert!((135..=138).contains(&center[0]));
    let again = logo.vector_overlay(&blend).unwrap();
    assert!(again.pixels[(60, 40)][0] > center[0]);
}

#[test]
fn qr_on_vector_is_sharp_at_original_size_and_can_be_recolored() {
    let base = artwork((450, 300), "#123456");
    let code = pico::qr::Matrix::encode("海岬", true).unwrap();
    let mut stamp = Stamp::qr((450, 300), &code, [26, 49, 80], 6).unwrap();
    stamp.anchor = (0, 0);
    let svg = stamp.vector_overlay(&base).unwrap();
    let raster = stamp.apply(&base.pixels).unwrap();
    assert_eq!(svg.pixels.as_ref(), &raster);
    let mut palette = pico::vector::Repaint::new(&svg).unwrap();
    palette.changes.insert([26, 49, 80], [0; 3]);
    let painted = palette.render().unwrap();
    assert_eq!(painted.pixels[(24, 24)].0, [0, 0, 0, 255]);
}

#[test]
fn move_partial_alpha_selection_and_return_to_its_origin() {
    let mut base = RgbaImage::new(20, 20);
    base[(4, 7)] = Rgba([200, 50, 64, 180]);
    base[(5, 7)] = Rgba([200, 50, 64, 255]);
    let mut mask = base.clone();
    mask[(4, 7)] = Rgba([128; 4]);
    mask[(5, 7)] = Rgba([255; 4]);
    let (rect, patch) = pico::trim::extract(&base, &mask, false).unwrap();
    let mut stamp = Stamp::from_selection((20, 20), rect, patch).unwrap();
    let layer = stamp.layer((20, 20)).unwrap();
    layer.place(&mut stamp, 8, 10);
    let copy = layer.composite(&base, &stamp);
    assert_eq!(copy[(4, 7)], base[(4, 7)]);
    assert_eq!(copy[(8, 10)], Rgba([200, 50, 64, 90]));
    stamp.lift.as_mut().unwrap().cut = true;
    let cut = layer.composite(&base, &stamp);
    assert_eq!(cut[(4, 7)], Rgba([200, 50, 64, 90]));
    assert_eq!(cut[(5, 7)], Rgba([0; 4]));
    assert_eq!(cut[(9, 10)], base[(5, 7)]);
    layer.place(&mut stamp, 4, 7);
    assert_eq!(stamp.apply(&base).unwrap(), base);
    stamp.flip = true;
    let flipped = stamp.apply(&base).unwrap();
    assert_eq!(flipped[(5, 7)][3], 90);
    assert_eq!(flipped[(4, 7)][3], 255);
}

#[test]
fn resizing_a_rotated_stamp_keeps_the_opposite_corner_and_stays_in_bounds() {
    use pico::stamp::Resize;
    let canvas = (701, 513);
    let mut stamp = Stamp::overlay(canvas, RgbaImage::from_pixel(85, 57, Rgba([255; 4])).into());
    for angle in [-90, -35, 0, 12, 45, 135, 180] {
        stamp.angle = angle;
        for east in [false, true] {
            for south in [false, true] {
                let at = |s: &Stamp| {
                    let r = s.placement(canvas, None).unwrap().bounds(s);
                    assert!(r.x + r.w <= canvas.0 && r.y + r.h <= canvas.1);
                    (
                        if east { r.x } else { r.x + r.w },
                        if south { r.y } else { r.y + r.h },
                    )
                };
                let grip = Resize::start(canvas, &stamp, east, south).unwrap();
                let mut changed = stamp.clone();
                let d = |v: f32| (if east { v } else { -v }, if south { v } else { -v });
                for delta in [d(25.), d(2000.), d(-20.), d(0.)] {
                    assert!(grip.update(canvas, &mut changed, delta));
                    assert_eq!(at(&stamp), at(&changed));
                }
                assert_eq!(changed.width_px, stamp.width_px);
            }
        }
    }
}

#[test]
fn resizing_code_uses_whole_module_steps() {
    let canvas = (700, 500);
    let code = pico::qr::Matrix::encode("Pico", false).unwrap();
    let mut stamp = Stamp::qr(canvas, &code, [0; 3], 4).unwrap();
    let grip = pico::stamp::Resize::start(canvas, &stamp, true, true).unwrap();
    for delta in [40., 100., -200., 812., -30.] {
        grip.update(canvas, &mut stamp, (delta, delta));
        let r = stamp.placement(canvas, None).unwrap().bounds(&stamp);
        assert_eq!(r.w, r.h);
        assert_eq!(r.w % code.side(), 0);
        assert!(r.w >= code.side());
    }
}

#[test]
fn cutout_preserves_internal_paper_and_ink_removes_it() {
    use pico::{files, stamp::Cutout};
    let mut pixels = RgbaImage::from_pixel(80, 64, Rgba([255; 4]));
    for x in 20..60 {
        for y in 16..48 {
            if !(28..52).contains(&x) || !(24..40).contains(&y) {
                pixels[(x, y)] = Rgba([10, 26, 38, 220]);
            }
        }
    }
    let logo = files::Source {
        pixels: pixels.into(),
        svg: None,
    };
    let outer = Cutout::Edge.apply(logo.clone(), false).unwrap();
    assert_eq!(outer.pixels[(40, 32)][3], 255);
    assert_eq!(outer.pixels[(0, 0)][3], 0);
    assert_eq!(outer.pixels[(23, 20)][3], 220);
    let ink = Cutout::Ink.apply(logo.clone(), true).unwrap();
    assert_eq!(ink.pixels.dimensions(), (40, 32));
    assert_eq!(ink.pixels[(20, 16)][3], 0);
    assert_eq!(ink.pixels[(2, 2)][3], 220);
    assert_eq!(logo.pixels[(0, 0)][3], 255);
}

#[test]
fn trimming_keeps_vectors_until_matte_removal_and_rejects_empty_ink() {
    use pico::{files, stamp::Cutout};
    let src = files::decode(include_bytes!("../data/white-icon.svg").to_vec(), true).unwrap();
    let trim = Cutout::Keep.apply(src.clone(), true).unwrap();
    assert!(trim.svg.is_some());
    assert!(trim.pixels.width() < src.pixels.width());
    assert!(Cutout::Ink.apply(src, true).is_err());
    let src = files::decode(include_bytes!("../data/ink.svg").to_vec(), true).unwrap();
    let trim = Cutout::Ink.apply(src, true).unwrap();
    assert!(trim.svg.is_none());
    assert!(trim.pixels.width() < 380);
    assert!(trim.pixels.height() < 160);
}

#[test]
fn perspective_overlay_rotated_entry_translation_and_cache() {
    let canvas = (180, 130);
    let sticker = RgbaImage::from_fn(26, 42, |x, y| Rgba([x as u8, y as u8, 34, 156]));
    for angle in [0, 90, 180, -90] {
        let mut s = Stamp::overlay(canvas, sticker.clone().into());
        s.angle = angle;
        let plain = s.layer(canvas).unwrap();
        s.begin_projection(canvas).unwrap();
        let projected = s.layer(canvas).unwrap();
        assert_eq!(plain.pixels(), projected.pixels(), "{angle}");
        assert!(!plain.matches(canvas, &s));
        assert_eq!(plain.bounds(&s), projected.bounds(&s));
    }
    let mut s = Stamp::overlay(canvas, sticker.into());
    s.quad = Some([(35, 34), (100, 15), (126, 84), (44, 94)]);
    let layer = s.layer(canvas).unwrap();
    layer.place(&mut s, -12, 500);
    assert_eq!(s.quad, Some([(0, 70), (65, 51), (91, 120), (9, 130)]));
    assert!(layer.matches(canvas, &s));
    let blank = RgbaImage::new(canvas.0, canvas.1);
    assert_eq!(layer.composite(&blank, &s), s.apply(&blank).unwrap());
    assert!(!s.adjust_corner(canvas, 0, (90, 130)));
    assert!(!s.adjust_corner(canvas, 0, (181, 30)));
    assert!(s.adjust_corner(canvas, 0, (5, 60)));
    assert!(!layer.matches(canvas, &s));
    s.quad = Some([(0, 0), (92, 22), (22, 9), (120, 12)]);
    assert!(s.layer(canvas).is_err());
    s.quad = Some(pico::geometry::full(canvas));
    s.modules = true;
    assert!(s.layer(canvas).is_err());
}

#[test]
fn perspective_uses_projective_uv_and_premultiplied_edges() {
    let canvas = (324, 220);
    let coordinates = RgbaImage::from_fn(160, 120, |x, y| Rgba([x as u8, y as u8, 0, 255]));
    let mut s = Stamp::overlay(canvas, coordinates.into());
    let q = [(56, 8), (199, 16), (319, 184), (6, 218)];
    s.quad = Some(q);
    let map = pico::geometry::Homography::checked(q, canvas).unwrap();
    for flip in [false, true] {
        s.flip = flip;
        let result = s.apply(&RgbaImage::new(canvas.0, canvas.1)).unwrap();
        for (u, v) in [(0.25, 0.5), (0.5, 0.5), (0.75, 0.25), (0.8, 0.95)] {
            let (x, y) = map.at(u, v);
            let p = result[(x as u32, y as u32)];
            assert!(p[0].abs_diff(((if flip { 1. - u } else { u }) * 160.) as u8) <= 2);
            assert!(p[1].abs_diff((v * 120.) as u8) <= 2);
            assert_eq!(p[3], 255);
        }
        let covered: f64 = result.pixels().map(|p| p[3] as f64 / 255.).sum();
        let area = (0..4)
            .map(|i| {
                let ((x, y), (a, b)) = (q[i], q[(i + 1) % 4]);
                (x * b) as f64 - (a * y) as f64
            })
            .sum::<f64>()
            * 0.5;
        assert!((covered - area).abs() < 1.);
    }
    s.logo = Some(
        RgbaImage::from_fn(60, 100, |x, _| {
            if x < 29 {
                Rgba([240, 32, 62, 255])
            } else {
                Rgba([0, 255, 0, 0])
            }
        })
        .into(),
    );
    s.opacity = 60;
    let layer = s.layer(canvas).unwrap();
    let mut soft = 0;
    for p in layer.pixels().pixels() {
        if p[3] > 0 {
            assert_eq!(&p.0[..3], &[240, 32, 62]);
            assert!(p[3] <= 153);
            if p[3] < 153 {
                soft += 1;
            }
        }
    }
    assert!(soft > 250);
}

#[test]
fn overlay_blend_can_reuse_raster_and_preserve_the_foreground() {
    use pico::stamp::Blend;
    let color = Rgba([78, 107, 203, 255]);
    let canvas = RgbaImage::from_pixel(120, 80, color);
    for (mode, rgb) in [(Blend::Screen, [0; 4]), (Blend::Multiply, [255; 4])] {
        let mut pixel = rgb;
        pixel[3] = 255;
        let mut stamp = Stamp::overlay(
            canvas.dimensions(),
            RgbaImage::from_pixel(20, 40, Rgba(pixel)).into(),
        );
        let layer = stamp.layer(canvas.dimensions()).unwrap();
        assert_ne!(layer.composite(&canvas, &stamp), canvas);
        stamp.blend = mode;
        assert!(layer.matches(canvas.dimensions(), &stamp));
        assert_eq!(layer.composite(&canvas, &stamp), canvas);
        assert_eq!(layer.pixels()[(0, 0)].0, pixel);
        stamp.tile = true;
        stamp.width_px = None;
        assert_eq!(stamp.apply(&canvas).unwrap(), canvas);
    }
}
