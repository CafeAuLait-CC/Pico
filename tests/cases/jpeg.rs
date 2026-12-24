use image::{Rgba, RgbaImage};
use pico::files::{Export, Format, decode};

#[test]
fn capped_photo_retains_ratio_and_quality_when_allowed() {
    let src = RgbaImage::from_fn(480, 320, |x, y| {
        Rgba([
            (x * y) as u8,
            (x * 49 + y * 27) as u8,
            (y * x * x) as u8,
            255,
        ])
    });
    for (kb, q) in [(1, 85), (10, 100), (8, 40), (400, 90)] {
        let cfg = Export {
            format: Format::Jpeg,
            limit_kib: Some(kb),
            allow_shrink: true,
            quality: q,
            ..Default::default()
        };
        let file = cfg.encode_detailed(&src).unwrap();
        assert!(file.data.len() <= kb as usize * 1024);
        let info = file.compression.unwrap();
        assert!((q.min(70)..=q).contains(&info.quality().unwrap()));
        let (w, h) = info.size;
        assert!((2 * w).abs_diff(3 * h) <= 2);
        assert_eq!(
            decode(file.data, false).unwrap().pixels.dimensions(),
            (w, h)
        );
        if kb < 100 {
            assert!(w < 480 && w > 1);
        } else {
            assert_eq!((w, h), src.dimensions());
        }
    }
}

#[test]
fn parallel_matte_and_capped_output_match_direct_encoder() {
    use image::{
        Rgb, RgbImage,
        codecs::jpeg::{JpegEncoder, PixelDensity},
    };
    let src = RgbaImage::from_fn(537, 307, |x, y| {
        Rgba([
            (x * 143 + y * 64) as u8,
            (x * y / 3) as u8,
            (y * 199) as u8,
            (x + 5 * y) as u8,
        ])
    });
    let matte = [47, 113, 209];
    let rgb = RgbImage::from_fn(src.width(), src.height(), |x, y| {
        let p = src[(x, y)];
        let a = u32::from(p[3]);
        Rgb(std::array::from_fn(|c| {
            ((u32::from(p[c]) * a + u32::from(matte[c]) * (255 - a) + 127) / 255) as u8
        }))
    });
    assert_eq!(pico::edit::flatten(&src, matte), rgb);
    for limit_kib in [None, Some(21), Some(72), Some(500)] {
        let cfg = Export {
            format: Format::Jpeg,
            quality: 95,
            limit_kib,
            dpi: Some(240),
            matte,
            ..Default::default()
        };
        let file = cfg.encode_detailed(&src).unwrap();
        let q = file.compression.unwrap().quality().unwrap();
        let direct = |q| {
            let mut bytes = vec![];
            let mut encoder = JpegEncoder::new_with_quality(&mut bytes, q);
            encoder.set_pixel_density(PixelDensity::dpi(240));
            encoder.encode_image(&rgb).unwrap();
            bytes
        };
        assert_eq!(file.data, direct(q));
        if let Some(max) = limit_kib {
            let max = max as usize * 1024;
            assert!(file.data.len() <= max);
            if q < 95 {
                assert!(direct(q + 1).len() > max);
            }
        }
    }
}
