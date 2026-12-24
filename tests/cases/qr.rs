use pico::{files, qr::Matrix};

#[test]
fn quiet_zone_and_vector_agree_with_raster() {
    for text in [
        "hello",
        "https://example.org/path?q=1&z=2",
        "  海岬\n风向 <东> 🌅  ",
    ] {
        for high in [false, true] {
            let code = Matrix::encode(text, high).unwrap();
            let scale = 4;
            let side = code.side() * scale;
            let image = code.render(scale, [26, 49, 80]).unwrap();
            let svg = image.svg.as_ref().unwrap();
            assert!(!std::str::from_utf8(svg).unwrap().contains(text));
            assert_eq!(image.pixels.dimensions(), (side, side));
            assert_eq!(&files::raster(svg, None).unwrap(), image.pixels.as_ref());
            for (x, y, p) in image.pixels.enumerate_pixels() {
                if x.min(y).min(side - x - 1).min(side - y - 1) < 4 * scale {
                    assert_eq!(p.0, [255; 4]);
                } else {
                    assert_eq!(
                        p,
                        image.pixels.get_pixel(x / scale * scale, y / scale * scale)
                    );
                    assert!(p.0 == [255; 4] || p.0 == [26, 49, 80, 255]);
                }
            }
            assert_eq!(image.pixels[(4 * scale, 4 * scale)].0, [26, 49, 80, 255]);
        }
    }
}

#[test]
fn oversize_qr_payload_or_scale_is_not_silently_clamped() {
    assert!(Matrix::encode(" \n", false).is_err());
    assert!(Matrix::encode(&"1".repeat(2401), false).is_err());
    assert!(Matrix::encode(&"海".repeat(600), true).is_err());
    let code = Matrix::encode("123", false).unwrap();
    assert!(code.render(0, [0; 3]).is_err());
    assert!(code.render(17, [0; 3]).is_err());
}

#[test]
fn placement_preserves_modules_when_shrunk_to_fit() {
    let code = Matrix::encode("https://example.org/pico", false).unwrap();
    let ink = [26, 49, 80];
    let side = code.side();
    let dim = (side * 5, side * 4 + 1);
    assert!(pico::stamp::Stamp::qr((side - 1, side), &code, ink, 4).is_err());
    let mut stamp = pico::stamp::Stamp::qr(dim, &code, ink, 12).unwrap();
    stamp.anchor = (0, 0);
    let out = stamp.apply(&image::RgbaImage::new(dim.0, dim.1)).unwrap();
    let crop = image::imageops::crop_imm(&out, 0, 0, side * 4, side * 4).to_image();
    assert_eq!(&crop, code.render(4, ink).unwrap().pixels.as_ref());
    assert_eq!(out[(side * 4, 0)][3], 0);
}
