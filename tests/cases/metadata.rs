use image::{
    ImageEncoder, RgbImage,
    codecs::jpeg::{JpegEncoder, PixelDensity},
};
use pico::{files, metadata::Metadata};

// Synthetic little-endian TIFF containing only model, software and a GPS
// version and altitude tags. The test does not read a real camera file or any coordinates.
fn tagged() -> Vec<u8> {
    let mut exif = b"II*\0\x08\x00\x00\x00".to_vec();
    let field = |out: &mut Vec<u8>, tag: u16, kind: u16, count: u32, value: u32| {
        out.extend(tag.to_le_bytes());
        out.extend(kind.to_le_bytes());
        out.extend(count.to_le_bytes());
        out.extend(value.to_le_bytes());
    };
    exif.extend(3u16.to_le_bytes());
    field(&mut exif, 0x110, 2, 7, 50);
    field(&mut exif, 0x131, 2, 5, 58);
    field(&mut exif, 0x8825, 4, 1, 64);
    exif.extend(0u32.to_le_bytes());
    assert_eq!(exif.len(), 50);
    exif.extend(b"Pico-X\0\0Pico\0\0");
    assert_eq!(exif.len(), 64);
    exif.extend(3u16.to_le_bytes());
    field(&mut exif, 0, 1, 4, 0x00000302);
    field(&mut exif, 5, 1, 1, 0);
    field(&mut exif, 6, 5, 1, 106);
    exif.extend(0u32.to_le_bytes());
    exif.extend(42u32.to_le_bytes());
    exif.extend(1u32.to_le_bytes());
    let mut bytes = vec![];
    let mut encoder = JpegEncoder::new_with_quality(&mut bytes, 90);
    encoder.set_pixel_density(PixelDensity::dpi(300));
    encoder.set_exif_metadata(exif).unwrap();
    encoder.encode_image(&RgbImage::new(240, 80)).unwrap();
    bytes
}

#[test]
fn file_properties_are_separate_from_exported_pixels() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("metadata.jpg");
    let original = tagged();
    std::fs::write(&path, &original).unwrap();
    let info = Metadata::read(&path).unwrap();
    assert_eq!(info.format, "JPEG");
    assert_eq!(info.bytes, original.len() as u64);
    #[cfg(target_os = "macos")]
    {
        assert_eq!(info.dpi, Some(300), "{info:?}");
        assert!(info.details.iter().any(|(_, v)| v == "Pico-X"), "{info:?}");
        assert!(info.gps, "{info:?}");
    }
    let cleaned = tmp.path().join("out.jpg");
    let export = files::Export {
        format: files::Format::Jpeg,
        dpi: Some(144),
        ..Default::default()
    };
    let source = files::open(&path).unwrap();
    std::fs::write(&cleaned, export.encode(&source.pixels).unwrap()).unwrap();
    let after = Metadata::read(&cleaned).unwrap();
    assert!(!after.gps);
    assert!(!after.details.iter().any(|(_, v)| v == "Pico-X"));
    #[cfg(target_os = "macos")]
    assert_eq!(after.dpi, Some(144));
    assert_eq!(std::fs::read(path).unwrap(), original);
}

#[test]
fn cleaned_jpeg_preserves_density_and_does_not_clobber_files() {
    use pico::{cleanup, files::Format};
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("in.jpg");
    let out = dir.path().join("clean.jpg");
    let bytes = tagged();
    std::fs::write(&source, &bytes).unwrap();
    assert!(cleanup::write_copy(&source, &source, Format::Jpeg).is_err());
    assert!(cleanup::write_copy(&source, &out, Format::Png).is_err());
    let (before, after) = cleanup::write_copy(&source, &out, Format::Jpeg).unwrap();
    assert!(after < before);
    assert!(cleanup::write_copy(&source, &out, Format::Jpeg).is_err());
    let meta = Metadata::read(&out).unwrap();
    assert!(!meta.gps);
    assert!(!meta.details.iter().any(|(_, v)| v == "Pico-X"));
    #[cfg(target_os = "macos")]
    assert_eq!(meta.dpi, Some(300));
    assert_eq!(
        files::open(&source).unwrap().pixels,
        files::open(&out).unwrap().pixels
    );
    assert_eq!(std::fs::read(&source).unwrap(), bytes);
}

fn orientation() -> Vec<u8> {
    let mut e = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0".to_vec();
    e.extend(b"PRIVATE-CAMERA");
    e
}
fn sample() -> RgbImage {
    RgbImage::from_fn(18, 11, |x, y| {
        image::Rgb([(x * 13) as u8, (y * 17) as u8, (x + y) as u8])
    })
}
fn compare(original: &[u8], kind: files::Format) {
    let (format, clean) = pico::cleanup::strip(original).unwrap();
    assert_eq!(format, kind);
    assert!(!clean.windows(7).any(|w| w == b"PRIVATE"));
    let before = files::decode(original.to_vec(), false).unwrap();
    let after = files::decode(clean.clone(), false).unwrap();
    assert_eq!(before.pixels.dimensions(), (11, 18));
    assert_eq!(before.pixels, after.pixels);
    assert_eq!(pico::cleanup::strip(&clean).unwrap().1, clean);
    for i in (0..original.len()).step_by(5) {
        let _ = pico::cleanup::strip(&original[..i]);
    }
}
#[test]
fn jpeg_scan_and_direction_survive_comments_and_xmp() {
    let mut bytes = vec![];
    let mut enc = JpegEncoder::new(&mut bytes);
    enc.set_exif_metadata(orientation()).unwrap();
    enc.encode_image(&sample()).unwrap();
    let mut input = bytes[..2].to_vec();
    input.extend(b"\xff\xfe\0\x09PRIVATE\xff\xe1\0\x09PRIVATE");
    input.extend_from_slice(&bytes[2..bytes.len() - 2]);
    input.extend(b"\xff\xfe\0\x09PRIVATE\xff\xd9PRIVATE");
    compare(&input, files::Format::Jpeg);
}
#[test]
fn png_direction_survives_while_text_is_removed() {
    let mut data = Vec::new();
    let mut enc = png::Encoder::new(&mut data, 18, 11);
    enc.set_color(png::ColorType::Rgb);
    enc.add_text_chunk("Comment".into(), "PRIVATE".into())
        .unwrap();
    let mut writer = enc.write_header().unwrap();
    writer
        .write_chunk(png::chunk::ChunkType(*b"eXIf"), &orientation())
        .unwrap();
    writer.write_image_data(&sample()).unwrap();
    writer.finish().unwrap();
    compare(&data, files::Format::Png);
    data[19] ^= 4;
    assert!(pico::cleanup::strip(&data).is_err());
}
#[test]
fn webp_direction_and_odd_size_padding() {
    let mut bytes = vec![];
    let mut encoder = image::codecs::webp::WebPEncoder::new_lossless(&mut bytes);
    encoder.set_exif_metadata(orientation()).unwrap();
    encoder
        .write_image(&sample(), 18, 11, image::ExtendedColorType::Rgb8)
        .unwrap();
    bytes[20] |= 4;
    bytes.extend(b"XMP \x07\0\0\0PRIVATE\0");
    let len = (bytes.len() - 8) as u32;
    bytes[4..8].copy_from_slice(&len.to_le_bytes());
    compare(&bytes, files::Format::WebP);
    assert_eq!(pico::cleanup::strip(&bytes).unwrap().1[20] & 0x0c, 8);
}

#[test]
fn cleaning_uses_actual_content_and_custom_names_without_overwriting() {
    use pico::batch::{Naming, clean_named};
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("phone.png");
    let original = tagged();
    std::fs::write(&input, &original).unwrap();
    let naming = Naming {
        pattern: "照片 {序号}".into(),
        first: 7,
        digits: 2,
    };
    let occupied = dir.path().join("照片 09.jpg");
    std::fs::write(&occupied, "untouched").unwrap();
    let out = clean_named(&input, dir.path(), &naming, 2).unwrap();
    assert_eq!(out.path, dir.path().join("照片 09-2.jpg"));
    assert_eq!(out.removed, Some(original.len() - out.size));
    assert!(out.removed.unwrap() > 0);
    assert_eq!(std::fs::read(occupied).unwrap(), b"untouched");
    assert_eq!(std::fs::read(&input).unwrap(), original);
    assert!(!Metadata::read(&out.path).unwrap().gps);
    assert_eq!(
        files::open(&input).unwrap().pixels,
        files::open(&out.path).unwrap().pixels
    );
    assert!(
        clean_named(
            std::path::Path::new("assets/cape.svg"),
            dir.path(),
            &naming,
            2
        )
        .is_err()
    );
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 3);
}

#[test]
fn preview_preserves_display_size_and_orientation_for_all_eight_jpeg_transforms() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("手机 07.jpeg");
    let img = RgbImage::from_fn(280, 140, |x, y| {
        image::Rgb([
            if x < 140 { 220 } else { 25 },
            if y < 70 { 215 } else { 50 },
            45,
        ])
    });
    for n in 1..=8 {
        let mut exif = orientation();
        exif[18] = n;
        let mut bytes = vec![];
        let mut enc = JpegEncoder::new_with_quality(&mut bytes, 92);
        enc.set_exif_metadata(exif).unwrap();
        enc.encode_image(&img).unwrap();
        std::fs::write(&path, bytes).unwrap();
        let full = files::open(&path).unwrap().pixels;
        let thumb = files::thumbnail(&path, 70).unwrap();
        let expected = if n <= 4 { (280, 140) } else { (140, 280) };
        assert_eq!(thumb.original, expected);
        assert_eq!(thumb.original, full.dimensions());
        let (w, h) = thumb.pixels.dimensions();
        assert_eq!((4 * w, 4 * h), expected);
        for x in [w / 4, 3 * w / 4] {
            for y in [h / 4, 3 * h / 4] {
                let p = thumb.pixels[(x, y)];
                let q = full[(4 * x, 4 * y)];
                assert!(
                    (0..4).all(|i| p[i].abs_diff(q[i]) < 8),
                    "{n} at {x} {y} {p:?} {q:?}"
                );
            }
        }
    }
}

#[test]
fn thumbnails_render_at_requested_edge_without_allowing_invalid_source_sizes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hero.svg");
    let svg = |w| {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="6000"><rect width="4000" height="6000" fill="red"/></svg>"#
        )
    };
    std::fs::write(&path, svg(8000)).unwrap();
    let t = files::thumbnail(&path, 160).unwrap();
    assert_eq!(t.original, (8000, 6000));
    assert_eq!(t.pixels.dimensions(), (160, 120));
    assert_eq!(t.pixels[(70, 50)].0, [255, 0, 0, 255]);
    assert_eq!(t.pixels[(90, 50)][3], 0);
    assert!(files::thumbnail(&path, 0).is_err());
    assert!(files::thumbnail(&path, u32::MAX).is_err());
    std::fs::write(&path, svg(35000)).unwrap();
    assert!(files::thumbnail(&path, 160).is_err());
    let copy = files::reduced(&path, 2048).unwrap();
    assert_eq!(copy.original, (35000, 6000));
    assert_eq!(copy.pixels.dimensions(), (2048, 351));
    assert_eq!(copy.pixels[(100, 50)][0], 255);
    std::fs::write(&path, svg(50000)).unwrap();
    assert!(files::reduced(&path, 4096).is_err());
    assert!(files::open(dir.path()).is_err());
    std::fs::File::create(&path)
        .unwrap()
        .set_len(33 << 20)
        .unwrap();
    assert!(files::thumbnail(&path, 256).is_err());
}

#[test]
fn png_stream_handles_chunks_palette_alpha_and_sixteen_bit_rows() {
    use png::{BitDepth as D, ColorType as C};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.png");
    for (kind, depth) in [
        (C::Indexed, D::Two),
        (C::Grayscale, D::One),
        (C::Grayscale, D::Sixteen),
        (C::GrayscaleAlpha, D::Sixteen),
        (C::Rgb, D::Sixteen),
        (C::Rgba, D::Eight),
    ] {
        let mut bytes = vec![];
        let mut enc = png::Encoder::new(&mut bytes, 47, 61);
        enc.set_color(kind);
        enc.set_depth(depth);
        if kind == C::Indexed {
            enc.set_palette(vec![255, 15, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255]);
            enc.set_trns(vec![255, 0, 64, 192]);
        }
        let mut writer = enc.write_header().unwrap();
        let stride = (47 * depth as usize * kind.samples()).div_ceil(8);
        let data: Vec<_> = (0..stride * 61).map(|i| (i * 43 + i / 7) as u8).collect();
        writer.write_image_data(&data).unwrap();
        writer.finish().unwrap();
        std::fs::write(&path, &bytes).unwrap();
        let source = files::open(&path).unwrap();
        for edge in [1, 5, 7, 9, 16, 30, 43, 59, 60, 61, 100] {
            let small = files::reduced(&path, edge).unwrap();
            assert_eq!(small.original, (47, 61));
            let expected =
                pico::edit::resize(&source.pixels, small.pixels.dimensions(), false).unwrap();
            assert!(expected == small.pixels, "{kind:?} {depth:?} at {edge}");
        }
        std::fs::write(&path, &bytes[..bytes.len() - 14]).unwrap();
        assert!(files::reduced(&path, 5).is_err());
    }
}
#[test]
fn png_stream_orients_after_sampling_and_converts_profile_before_sampling() {
    use image::codecs::png::PngEncoder;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p3.png");
    let mut bytes = vec![];
    let mut enc = PngEncoder::new(&mut bytes);
    enc.set_icc_profile(moxcms::ColorProfile::new_display_p3().encode().unwrap())
        .unwrap();
    enc.set_exif_metadata(orientation()).unwrap();
    enc.write_image(&sample(), 18, 11, image::ExtendedColorType::Rgb8)
        .unwrap();
    std::fs::write(&path, &bytes).unwrap();
    let src = files::open(&path).unwrap();
    let copy = files::thumbnail(&path, 9).unwrap();
    assert_eq!(copy.original, (11, 18));
    assert_eq!(copy.pixels.dimensions(), (6, 9));
    let expected = pico::edit::resize(&src.pixels, (6, 9), false).unwrap();
    assert!(
        copy.pixels
            .iter()
            .zip(expected.iter())
            .all(|(a, b)| a.abs_diff(*b) <= 1)
    );
}
#[test]
fn long_transparent_screenshot_scales_without_hidden_color_bleed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("long.png");
    let img = image::RgbaImage::from_fn(12, 40000, |x, _| {
        if x % 2 == 0 {
            image::Rgba([237, 87, 53, 255])
        } else {
            image::Rgba([0, 0, 255, 0])
        }
    });
    img.save(&path).unwrap();
    assert!(files::open(&path).is_err());
    assert!(files::thumbnail(&path, 100).is_err());
    let small = files::reduced(&path, 2048).unwrap();
    assert_eq!(small.original, (12, 40000));
    assert_eq!(small.pixels.dimensions(), (1, 2048));
    assert!(
        small
            .pixels
            .pixels()
            .all(|p| p.0[..3] == [237, 87, 53] && p[3].abs_diff(128) <= 1)
    );
}
