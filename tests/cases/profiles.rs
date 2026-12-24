use image::{ExtendedColorType, ImageEncoder, Rgba, RgbaImage, codecs::png::PngEncoder};
use moxcms::ColorProfile;
use pico::files::{self, Export};
fn encode(src: &RgbaImage, profile: Vec<u8>) -> Vec<u8> {
    let mut data = vec![];
    let mut encoder = PngEncoder::new(&mut data);
    encoder.set_icc_profile(profile).unwrap();
    encoder
        .write_image(src, src.width(), src.height(), ExtendedColorType::Rgba8)
        .unwrap();
    data
}
#[test]
fn display_p3_to_srgb_preserves_alpha_and_roundtrips() {
    let src = RgbaImage::from_fn(257, 261, |x, y| Rgba([220, 120, 80, ((x + y) % 256) as u8]));
    let file = encode(&src, ColorProfile::new_display_p3().encode().unwrap());
    let original = image::load_from_memory(&file).unwrap().to_rgba8();
    assert_eq!(original[(1, 1)], src[(1, 1)]);
    let decoded = files::decode(file, false).unwrap();
    let first = decoded.pixels[(0, 0)];
    assert!(
        first[0].abs_diff(235) < 3 && first[1].abs_diff(113) < 3 && first[2].abs_diff(68) < 4,
        "{first:?}"
    );
    for (p, q) in src.pixels().zip(decoded.pixels.pixels()) {
        assert_eq!(p[3], q[3]);
        assert_eq!(q.0[..3], first.0[..3]);
    }
    let out = Export::default().encode(&decoded.pixels).unwrap();
    let restored = files::decode(out, false).unwrap();
    assert!(restored.pixels == decoded.pixels);
}
#[test]
fn srgb_and_unknown_rgb_profiles_dont_damage_input() {
    let src = RgbaImage::from_fn(256, 3, |x, y| {
        Rgba([x as u8, 255 - x as u8, (x * y) as u8, 231])
    });
    for profile in [ColorProfile::new_srgb().encode().unwrap(), vec![2; 512]] {
        let file = encode(&src, profile);
        let decoded = files::decode(file, false).unwrap();
        for (p, q) in src.pixels().zip(decoded.pixels.pixels()) {
            assert!(
                p.0.iter().zip(q.0).all(|(a, b)| a.abs_diff(b) <= 1),
                "{p:?} {q:?}"
            );
        }
    }
}
