use image::{Rgba, RgbaImage};
use pico::outline::Outline;

#[test]
fn outline_matches_brute_force_distance() {
    for (w, h) in [(1, 1), (1, 17), (22, 1), (38, 31), (97, 5)] {
        let src = RgbaImage::from_fn(w, h, |x, y| {
            if (x * 61 + y * 31 + x * y * 3) % 43 == 0 {
                Rgba([20, 40, 30, 255])
            } else {
                Rgba([0; 4])
            }
        });
        let sites: Vec<_> = src
            .enumerate_pixels()
            .filter_map(|(x, y, p)| (p[3] > 0).then_some((x as i32, y as i32)))
            .collect();
        for width in [1, 2, 5, 12] {
            let style = Outline {
                width,
                exterior: false,
                ..Default::default()
            };
            let result = style.apply(&src).unwrap();
            let pad = i32::from(width);
            for (x, y, p) in result.enumerate_pixels() {
                let d2 = sites
                    .iter()
                    .map(|&(i, j)| (x as i32 - pad - i).pow(2) + (y as i32 - pad - j).pow(2))
                    .min()
                    .unwrap();
                let expected = ((pad + 1) as f32 - (d2 as f32).sqrt()).clamp(0., 1.);
                assert_eq!(
                    p[3],
                    (expected * 255.).round() as u8,
                    "{w} {h} {width} at {x} {y}"
                );
            }
        }
    }
}
#[test]
fn holes_opaque_and_translucent_edges() {
    let mut src = RgbaImage::from_pixel(7, 7, Rgba([20, 120, 220, 255]));
    src[(3, 3)] = Rgba([95, 45, 0, 0]);
    src[(1, 1)] = Rgba([10, 20, 35, 160]);
    src[(0, 1)] = Rgba([0, 0, 255, 160]);
    let mut style = Outline {
        width: 2,
        ..Default::default()
    };
    let result = style.apply(&src).unwrap();
    assert_eq!(result[(5, 5)], src[(3, 3)]);
    assert_eq!(result[(3, 3)], src[(1, 1)]);
    assert_eq!(result[(2, 3)].0, [95, 95, 255, 255]);
    style.exterior = false;
    style.expand = false;
    style.color = [200, 170, 10];
    let out = style.apply(&src).unwrap();
    assert_eq!(out.dimensions(), src.dimensions());
    assert_eq!(out[(3, 3)].0, [200, 170, 10, 255]);
    assert_eq!(out[(0, 0)], src[(0, 0)]);
}
#[test]
fn limits_and_threshold() {
    let mut style = Outline::default();
    let src = RgbaImage::from_pixel(1, 1, Rgba([33, 25, 71, 100]));
    assert!(style.apply(&src).is_err());
    style.threshold = 100;
    assert!(style.apply(&src).is_ok());
    assert!(style.apply(&RgbaImage::new(32768, 1)).is_err());
    style.width = 0;
    assert!(style.apply(&src).is_err());
}
