use image::{Rgba, RgbaImage};
use pico::scan::{Paper, Scan};

#[test]
fn shaded_sheet() {
    let src = RgbaImage::from_fn(512, 256, |x, y| {
        let shade = 148 + x / 6;
        let value = if (32..480).contains(&x) && y % 16 < 4 {
            shade / 2
        } else {
            shade
        };
        Rgba([value as u8, value as u8, value as u8, 220])
    });
    for mode in [Paper::Color, Paper::Gray, Paper::Mono] {
        let mut copy = src.clone();
        Scan { mode, ink: 55 }.enhance(&mut copy);
        for (x, y, p) in copy.enumerate_pixels() {
            assert_eq!(p[3], 220);
            if (32..480).contains(&x) && y % 16 < 4 {
                assert!(p[0] < 30, "{x} {y} {p:?}");
            } else {
                assert!(p[0] > 248, "{x} {y} {p:?}");
            }
        }
    }
}

#[test]
fn color_modes_keep_alpha_and_ink_density() {
    let mut src = RgbaImage::from_pixel(8, 1, Rgba([190, 190, 190, 255]));
    src[(0, 0)] = Rgba([144, 10, 20, 250]);
    src[(1, 0)] = Rgba([45, 21, 98, 0]);
    let render = |mode, ink| {
        let mut img = src.clone();
        Scan { mode, ink }.enhance(&mut img);
        assert_eq!(img[(1, 0)], src[(1, 0)]);
        assert_eq!(img[(0, 0)][3], 250);
        img
    };
    assert_eq!(render(Paper::Original, 0), src);
    let gray = render(Paper::Gray, 15)[(0, 0)];
    assert_eq!(gray[0], gray[2]);
    let red = render(Paper::Color, 30)[(0, 0)];
    assert!(red[0] > red[1]);
    assert!(render(Paper::Color, 100)[(0, 0)][0] < red[0]);
    let mut single = RgbaImage::from_pixel(1, 1, Rgba([4, 5, 6, 255]));
    Scan {
        mode: Paper::Mono,
        ink: 50,
    }
    .enhance(&mut single);
    assert_eq!(single[(0, 0)].0, [0, 0, 0, 255]);
}
