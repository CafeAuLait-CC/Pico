use image::{Rgba, RgbaImage};
use pico::remap::Palette;

#[test]
fn swaps_and_cycles_use_original_colors() {
    let (a, b, c) = ([255, 0, 0], [0, 0, 255], [255, 223, 64]);
    let image = RgbaImage::from_fn(3, 1, |x, _| {
        let [r, g, b] = [a, b, c][x as usize];
        Rgba([r, g, b, 127])
    });
    let mut p = Palette::default();
    p.change(a, Some(b)).unwrap();
    p.exchange(a).unwrap();
    assert_eq!(
        p.apply(&image, false).as_raw(),
        &[0, 0, 255, 127, 255, 0, 0, 127, 255, 223, 64, 127]
    );
    p.change(b, Some(c)).unwrap();
    p.change(c, Some(a)).unwrap();
    let before = p.clone();
    assert!(p.exchange(a).is_err());
    assert_eq!(before, p);
    assert_eq!(
        p.apply(&image, false).as_raw(),
        &[0, 0, 255, 127, 255, 223, 64, 127, 255, 0, 0, 127]
    );
    p.change(a, Some(a)).unwrap();
    assert!(p.find(a).is_none());
}

#[test]
fn overlapping_tolerance_and_partial_erasure() {
    let mut p = Palette::default();
    p.change([100; 3], Some([25, 30, 100])).unwrap();
    p.change([120; 3], None).unwrap();
    p.tolerance = 30;
    p.falloff = 25;
    let img = RgbaImage::from_fn(5, 1, |x, _| {
        let c = [103, 118, 160, 200, 100][x as usize];
        Rgba([c, c, c, if x == 4 { 0 } else { 127 }])
    });
    let mask = p.apply(&img, true);
    let out = p.apply(&img, false);
    assert_eq!(out[(0, 0)].0, [25, 30, 100, 127]);
    assert_eq!(out[(1, 0)][3], 0);
    assert!((1..127).contains(&out[(2, 0)][3]));
    assert!((1..255).contains(&mask[(2, 0)][0]));
    assert_eq!(out[(3, 0)], img[(3, 0)]);
    assert_eq!(mask[(4, 0)].0, [0, 0, 0, 255]);
    p.shade = true;
    assert!(p.apply(&img, false)[(0, 0)][2] > 100);
}

#[test]
fn exact_and_limits() {
    let mut p = Palette::default();
    for j in 0..12 {
        p.change([j, 0, 0], None).unwrap();
    }
    assert!(p.change([12, 0, 0], None).is_err());
    p.change([0; 3], Some([255; 3])).unwrap();
    let img = RgbaImage::from_pixel(1, 1, Rgba([0, 0, 1, 255]));
    assert_eq!(img, p.apply(&img, false));
}
