use image::{Rgba, RgbaImage};
use pico::files::{Export, Format, decode};

fn noisy() -> RgbaImage {
    RgbaImage::from_fn(249, 131, |x, y| {
        Rgba([
            (x * y) as u8,
            (x * 13 + y * 77) as u8,
            (y * x * x) as u8,
            (x + y) as u8,
        ])
    })
}
fn settings() -> Export {
    Export {
        format: Format::WebP,
        lossy_webp: true,
        ..Default::default()
    }
}

#[test]
fn lossy_webp_preserves_alpha_and_obeys_the_size_cap() {
    let src = noisy();
    let mut options = settings();
    let file = options.encode_detailed(&src).unwrap();
    assert!(file.data.windows(4).any(|s| s == b"VP8 "));
    assert_eq!(
        file.compression.unwrap().quality().unwrap(),
        options.quality
    );
    let result = decode(file.data, false).unwrap();
    assert_eq!(result.pixels.dimensions(), src.dimensions());
    assert!(
        src.pixels()
            .zip(result.pixels.pixels())
            .all(|(a, b)| a[3] == b[3])
    );
    options.limit_kib = Some(1);
    assert!(options.encode(&src).is_err());
    options.allow_shrink = true;
    let file = options.encode_detailed(&src).unwrap();
    assert!(file.data.len() <= 1024);
    let info = file.compression.unwrap();
    assert!(info.size.0 < src.width());
    assert!(info.quality().unwrap() >= 70);
    assert_eq!(
        decode(file.data, false).unwrap().pixels.dimensions(),
        info.size
    );
    options.lossy_webp = false;
    let lossless = options.encode_detailed(&src).unwrap();
    assert!(lossless.compression.is_none());
    assert_eq!(*decode(lossless.data, false).unwrap().pixels, src);
}

#[test]
fn large_dimensions_are_checked_before_calling_the_codec() {
    let src = RgbaImage::new(16384, 1);
    assert!(settings().encode(&src).is_err());
    let small = Export {
        allow_shrink: true,
        limit_kib: Some(100),
        ..settings()
    }
    .encode(&src)
    .unwrap();
    assert_eq!(
        decode(small, false).unwrap().pixels.dimensions(),
        (16383, 1)
    );
}
