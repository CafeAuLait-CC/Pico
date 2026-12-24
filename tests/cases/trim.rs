use image::{Rgba, RgbaImage};
use pico::{edit::Rect, trim::Trim};

#[test]
fn cutout_crops_margins_multiplies_coverage_and_scrubs_hidden_rgb() {
    use pico::trim::cutout;
    let mut pixels = RgbaImage::from_pixel(8, 6, Rgba([44, 97, 167, 180]));
    let mut mask = RgbaImage::new(8, 6);
    assert!(cutout(&pixels, &mask, false).is_err());
    pixels[(0, 0)][3] = 0;
    for (x, y, value) in [(0, 0, 255), (3, 2, 128), (6, 4, 255)] {
        mask[(x, y)][0] = value
    }
    let part = cutout(&pixels, &mask, false).unwrap();
    assert_eq!(part.dimensions(), (4, 3));
    assert_eq!(part[(0, 0)].0, [44, 97, 167, 90]);
    assert_eq!(part[(1, 0)].0, [0; 4]);
    assert_eq!(part[(3, 2)].0, [44, 97, 167, 180]);
    let outside = cutout(&pixels, &mask, true).unwrap();
    assert_eq!(outside.dimensions(), pixels.dimensions());
    assert_eq!(outside[(3, 2)][3], 90);
    assert_eq!(outside[(6, 4)].0, [0; 4]);
    assert!(cutout(&pixels, &part, true).is_err());
}

#[test]
fn tolerance_and_margin_are_reversible() {
    let mut pixels = RgbaImage::from_pixel(13, 20, Rgba([231, 244, 250, 255]));
    pixels[(0, 19)] = Rgba([230, 240, 251, 255]);
    pixels[(5, 4)] = Rgba([210, 240, 251, 255]);
    pixels[(10, 11)] = Rgba([2, 12, 50, 180]);
    pixels[(12, 0)] = Rgba([1, 2, 3, 0]);
    let mut trim = Trim::scan(&pixels, true).unwrap();
    assert_eq!(
        trim.selection(),
        Some(Rect {
            x: 5,
            y: 4,
            w: 6,
            h: 8
        })
    );
    trim.threshold = 21;
    assert_eq!(
        trim.selection(),
        Some(Rect {
            x: 10,
            y: 11,
            w: 1,
            h: 1
        })
    );
    trim.margin = 4;
    assert_eq!(
        trim.selection(),
        Some(Rect {
            x: 6,
            y: 7,
            w: 7,
            h: 9
        })
    );
    trim.margin = 0;
    trim.threshold = 0;
    assert_eq!(
        trim.selection(),
        Some(Rect {
            x: 0,
            y: 4,
            w: 11,
            h: 16
        })
    );
    trim.threshold = 240;
    assert!(trim.selection().is_none());
}
#[test]
fn alpha_bounds_include_faint_pixels_by_default() {
    let mut pixels = RgbaImage::new(1, 20);
    assert!(Trim::scan(&pixels, false).is_err());
    pixels[(0, 0)] = Rgba([1, 2, 3, 1]);
    pixels[(0, 15)] = Rgba([4, 5, 6, 200]);
    let mut trim = Trim::scan(&pixels, false).unwrap();
    assert_eq!(trim.selection().unwrap().h, 16);
    trim.threshold = 1;
    assert_eq!(trim.selection().unwrap().h, 1);
    trim.threshold = 200;
    assert_eq!(trim.selection(), None);
}
