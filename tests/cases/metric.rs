use image::{Rgba, RgbaImage};
use pico::{
    brush::SelectionCache,
    mask::{Color, Key, Match, Metric, Pin, Scope},
    refine::Refinement,
};
use std::sync::Arc;
fn row(pixels: &[Color]) -> RgbaImage {
    RgbaImage::from_fn(pixels.len() as u32, 1, |x, _| {
        let [r, g, b] = pixels[x as usize];
        Rgba([r, g, b, 255])
    })
}
fn sample(c: Color, metric: Metric, t: u8) -> Key {
    Key {
        mode: Match::Sample(c, t),
        metric,
        ..Default::default()
    }
}

#[test]
fn hue_wraps_and_separates_dark_and_neutral_samples() {
    let pixels = row(&[
        [255, 0, 4],
        [255, 4, 0],
        [90, 0, 0],
        [250, 180, 181],
        [230, 230, 230],
        [8, 0, 0],
        [0, 0, 250],
    ]);
    let k = sample([255, 0, 4], Metric::Hue, 2);
    assert_eq!(k.mask(&pixels).as_raw(), &[255, 255, 255, 255, 0, 0, 0]);
    let neutral = sample([222, 222, 222], Metric::Hue, 30);
    assert_eq!(neutral.mask(&pixels).as_raw(), &[0, 0, 0, 0, 255, 0, 0]);
    let k = sample([255, 0, 0], Metric::Hue, 0);
    assert_eq!(k.mask(&pixels).as_raw(), &[0, 0, 255, 0, 0, 0, 0]);
}

#[test]
fn brightness_groups_distinct_colors_of_equal_luma_even_with_zero_tolerance() {
    let src = row(&[
        [255, 0, 0],
        [54, 54, 54],
        [0, 76, 0],
        [55, 55, 55],
        [70, 70, 70],
    ]);
    let mut k = sample([255, 0, 0], Metric::Luma, 0);
    assert_eq!(k.mask(&src).as_raw(), &[255, 255, 255, 0, 0]);
    k.falloff = 2;
    assert_eq!(k.mask(&src).as_raw(), &[255, 255, 255, 128, 0]);
    assert_eq!(
        sample([255, 0, 0], Metric::Color, 0).mask(&src).as_raw(),
        &[255, 0, 0, 0, 0]
    );
}

#[test]
fn switching_metrics_invalidates_both_mask_and_distance_caches() {
    let src = Arc::new(row(&[
        [220, 0, 0],
        [171, 4, 0],
        [45, 45, 45],
        [0, 0, 214],
        [0, 0, 124],
        [0, 0, 255],
    ]));
    let mut k = sample([220, 0, 0], Metric::Color, 5);
    let mut cache = SelectionCache::default();
    let r = Refinement::default();
    for extra in [
        None,
        Some(Pin {
            color: [0, 0, 214],
            point: (3, 0),
        }),
    ] {
        k.extra[0] = extra;
        for scope in [Scope::All, Scope::Point(0, 0)] {
            k.scope = scope;
            for metric in [Metric::Color, Metric::Hue, Metric::Luma, Metric::Color] {
                k.metric = metric;
                for (tol, soft) in [(5, 0), (0, 0), (25, 10), (160, 100), (5, 0)] {
                    k.mode = Match::Sample([220, 0, 0], tol);
                    k.falloff = soft;
                    for mask in [true, false] {
                        let preview = k.preview(&src, &r, mask, &mut cache).unwrap();
                        assert_eq!(preview, k.apply(&src, mask));
                    }
                }
            }
        }
    }
}

#[test]
fn protecting_source_colors_survives_feather_inversion_and_decontamination() {
    use pico::mask::Protection;
    let src = Arc::new(RgbaImage::from_fn(175, 55, |x, _| {
        Rgba(match x % 5 {
            0 | 4 => [255; 4],
            1 | 3 => [255, 128, 128, 128],
            _ => [255, 0, 0, 255],
        })
    }));
    let mut k = Key {
        target: None,
        decontaminate: true,
        ..Default::default()
    };
    let mut cache = SelectionCache::default();
    let r = Refinement::default();
    let check = |k: Key, cache: &mut SelectionCache| {
        for mask in [false, true, false] {
            let p = k.preview(&src, &r, mask, cache).unwrap();
            assert_eq!(p, k.apply(&src, mask));
            if k.protection.is_some() {
                assert_eq!(
                    p[(1, 0)].0,
                    if mask { [0, 0, 0, 255] } else { src[(1, 0)].0 }
                );
            }
        }
    };
    check(k, &mut cache);
    assert_ne!(k.apply(&src, false)[(1, 0)], src[(1, 0)]);
    k.protection = Some(Protection {
        colors: [Some([255, 128, 128]), None, None, None],
        tolerance: 0,
    });
    check(k, &mut cache);
    k.feather = 2.;
    k.grow = 1;
    check(k, &mut cache);
    k.invert = true;
    k.target = Some([0, 0, 255]);
    check(k, &mut cache);
    k.protection.as_mut().unwrap().tolerance = 12;
    check(k, &mut cache);
    k.defocus = Some(Default::default());
    check(k, &mut cache);
    k.protection = None;
    check(k, &mut cache);
}

#[test]
fn protection_tolerance_is_independent_of_hue_and_scope() {
    use pico::mask::Protection;
    let src = row(&[
        [70, 0, 0],
        [255, 0, 0],
        [254, 0, 0],
        [90, 0, 0],
        [130, 0, 0],
    ]);
    let mut k = sample([70, 0, 0], Metric::Hue, 0);
    k.scope = Scope::Point(0, 0);
    k.protection = Some(Protection {
        colors: [None, Some([255, 0, 0]), Some([90, 0, 0]), None],
        tolerance: 0,
    });
    assert_eq!(k.mask(&src).as_raw(), &[255, 0, 255, 0, 255]);
    k.protection.as_mut().unwrap().tolerance = 4;
    assert_eq!(k.mask(&src).as_raw(), &[255, 0, 0, 0, 255]);
    let json = serde_json::to_string(&k).unwrap();
    assert_eq!(serde_json::from_str::<Key>(&json).unwrap(), k);
    k.protection = None;
    assert!(!serde_json::to_string(&k).unwrap().contains("protection"));
}
