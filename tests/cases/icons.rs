use pico::files::{self, Export, Format};
const ART:&[u8]=br#"<svg width="8" height="4" viewBox="0 0 1024 512" xmlns="http://www.w3.org/2000/svg"><rect width="1024" height="512" fill="red"/><path fill="blue" d="M511 0h2v512h-2Z"/></svg>"#;
fn container(format: Format) -> Vec<u8> {
    let src = files::decode(ART.to_vec(), true).unwrap();
    Export {
        format,
        ..Default::default()
    }
    .encode_source(&src)
    .unwrap()
    .data
}

#[test]
fn tiny_svg_continues_to_render_at_icon_resolution() {
    for format in [Format::Icns, Format::Ico] {
        let bytes = container(format);
        let img = files::decode(bytes, false).unwrap().pixels;
        let n = if format == Format::Icns { 1024 } else { 256 };
        assert_eq!(img.dimensions(), (n, n));
        assert_eq!(img[(n / 2, n / 4 - 1)][3], 0);
        assert_eq!(img[(n / 2 - 2, n / 4)].0, [255, 0, 0, 255]);
        assert!(img[(n / 2, n / 2)][2] >= if n == 1024 { 255 } else { 55 });
    }
}
fn entry(payload: &[u8]) -> Vec<u8> {
    let size = payload.len() as u32;
    let mut bytes = b"icns".to_vec();
    bytes.extend_from_slice(&(size + 16).to_be_bytes());
    bytes.extend_from_slice(b"ic04");
    bytes.extend_from_slice(&(size + 8).to_be_bytes());
    bytes.extend_from_slice(payload);
    bytes
}
#[test]
fn icns_small_argb_rle_and_damaged_tables() {
    let mut compressed = b"ARGB".to_vec();
    for v in [125, 33, 66, 99] {
        compressed.extend_from_slice(&[253, v, 253, v]);
    }
    let bytes = entry(&compressed);
    let image = files::decode(bytes.clone(), false).unwrap().pixels;
    assert_eq!(image.dimensions(), (16, 16));
    assert!(image.pixels().all(|p| p.0 == [33, 66, 99, 125]));
    for n in 4..bytes.len() {
        assert!(files::decode(bytes[..n].to_vec(), false).is_err());
    }
    for length in [0, 3, 7, 8, 15, u32::MAX] {
        let mut corrupt = bytes.clone();
        corrupt[12..16].copy_from_slice(&length.to_be_bytes());
        assert!(files::decode(corrupt, false).is_err());
    }
    assert!(files::decode(entry(b"ARGB\xff\x01\xff\x02"), false).is_err());
}

#[cfg(target_os = "macos")]
#[test]
fn apple_iconutil_can_unpack_every_representation() {
    let svg = include_bytes!("../../macos/icon.svg");
    let src = files::decode(svg.to_vec(), true).unwrap();
    let cfg = Export {
        format: Format::Icns,
        ..Default::default()
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Pico.icns");
    let out = dir.path().join("Pico.iconset");
    let bytes = cfg.encode_source(&src).unwrap().data;
    files::save(&path, &bytes, false).unwrap();
    let status = std::process::Command::new("iconutil")
        .args(["--convert", "iconset", "--output"])
        .arg(&out)
        .arg(path)
        .status()
        .unwrap();
    assert!(status.success());
    for side in [16, 32, 128, 256, 512] {
        for (scale, suffix) in [(1, ""), (2, "@2x")] {
            let decoded = image::open(out.join(format!("icon_{side}x{side}{suffix}.png")))
                .unwrap()
                .into_rgba8();
            let n = side * scale;
            let expected = files::raster(svg, Some((n, n))).unwrap();
            assert_eq!(decoded.dimensions(), (n, n));
            // iconutil treats straight ARGB as premultiplied on extraction,
            // even for icons it produced itself. Test these two entries in
            // isolation via ImageIO, checking all ten slot names above.
            let decoded = if scale == 1 && side <= 32 {
                let tag = if side == 16 { b"ic04" } else { b"ic05" };
                let at = bytes.windows(4).position(|s| s == tag).unwrap();
                let len = u32::from_be_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
                let mut single = b"icns".to_vec();
                single.extend_from_slice(&((8 + len) as u32).to_be_bytes());
                single.extend_from_slice(&bytes[at..at + len]);
                assert_eq!(
                    *files::decode(single.clone(), false).unwrap().pixels,
                    expected
                );
                let input = dir.path().join(format!("small{side}.icns"));
                let png = dir.path().join(format!("small{side}.png"));
                files::save(&input, &single, false).unwrap();
                let output = std::process::Command::new("sips")
                    .args(["-s", "format", "png"])
                    .arg(input)
                    .arg("--out")
                    .arg(&png)
                    .output()
                    .unwrap();
                assert!(output.status.success());
                image::open(png).unwrap().into_rgba8()
            } else {
                decoded
            };
            assert_eq!(decoded.dimensions(), (n, n));
            for (p, q) in decoded.pixels().zip(expected.pixels()) {
                assert_eq!(p[3], q[3], "{side} {suffix} {p:?} {q:?}");
                for c in 0..3 {
                    let channel = |v: &image::Rgba<u8>| u16::from(v[c]) * u16::from(v[3]);
                    assert!(
                        channel(p).abs_diff(channel(q)) <= 255,
                        "{side} {suffix} {p:?} {q:?}"
                    );
                }
            }
        }
    }
}
