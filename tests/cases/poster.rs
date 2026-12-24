use image::{Rgba, RgbaImage};
use pico::poster::Poster;
fn bw(dither: u8, grain: u8) -> Poster {
    Poster {
        colors: vec![[0; 3], [255; 3]],
        dither,
        grain,
    }
}

#[test]
fn ramps_preserve_order_and_average_tone_across_every_tile() {
    let cfg = bw(100, 1);
    let img = RgbaImage::from_fn(8, 8 * 256, |_, y| {
        let c = (y / 8) as u8;
        Rgba([c, c, c, 255])
    });
    let out = cfg.apply(&img).unwrap();
    let mut prev = [0; 64];
    for (n, block) in out.as_raw().as_chunks::<256>().0.iter().enumerate() {
        let mut white = 0;
        for (p, before) in block.as_chunks::<4>().0.iter().zip(&mut prev) {
            assert!(p[0] >= *before);
            assert!(*p == [0, 0, 0, 255] || *p == [255; 4]);
            *before = p[0];
            white += i32::from(p[0]);
        }
        assert!((white - n as i32 * 64).abs() <= 128);
    }
}

#[test]
fn transparency_exact_swatches_and_reordering_are_stable() {
    let mut config = Poster {
        dither: 91,
        grain: 3,
        ..Default::default()
    };
    let img = RgbaImage::from_fn(256, 256, |x, y| {
        let [r, g, b] =
            config
                .colors
                .get(x as usize)
                .copied()
                .unwrap_or([x as u8, y as u8, (x * y) as u8]);
        Rgba([r, g, b, y as u8])
    });
    let a = config.apply(&img).unwrap();
    for (x, y, p) in a.enumerate_pixels() {
        if y == 0 || x < config.colors.len() as u32 {
            assert_eq!(*p, img[(x, y)]);
        } else {
            assert_eq!(p[3], img[(x, y)][3]);
            assert!(config.colors.iter().any(|ink| ink == &p.0[..3]));
        }
    }
    config.colors.reverse();
    assert_eq!(config.apply(&img).unwrap(), a);
    assert_eq!(config.apply(&a).unwrap(), a);
}

#[test]
fn grain_and_strength_control_coverage() {
    let gray = RgbaImage::from_pixel(24, 24, Rgba([64, 64, 64, 211]));
    for (dither, white) in [(0, 0), (50, 8), (100, 16)] {
        let out = bw(dither, 3).apply(&gray).unwrap();
        for (x, y, p) in out.enumerate_pixels() {
            assert_eq!(*p, out[(x / 3 * 3, y / 3 * 3)]);
        }
        assert_eq!(out.pixels().filter(|p| p[0] == 255).count(), 9 * white);
    }
    assert!(bw(100, 0).apply(&gray).is_err());
    assert!(bw(101, 1).apply(&gray).is_err());
}

#[test]
fn nearest_neutral_stops_win_over_more_distant_inks() {
    let gray = RgbaImage::from_pixel(8, 8, Rgba([129, 129, 129, 255]));
    let mut cfg = bw(100, 1);
    cfg.colors.extend([[192; 3], [64; 3]]);
    let out = cfg.apply(&gray).unwrap();
    assert!(out.pixels().all(|p| matches!(p[0], 64 | 192)));
}
