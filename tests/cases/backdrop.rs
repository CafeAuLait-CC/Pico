use image::{Rgba, RgbaImage};
use pico::{
    backdrop::{Fit, Photo},
    edit::Edit,
};
use std::sync::Arc;

fn picture() -> Photo {
    Photo::new(Arc::new(RgbaImage::from_fn(8, 4, |x, y| {
        Rgba([x as u8, y as u8, 200, 255])
    })))
}
#[test]
fn position_and_tiling() {
    let mut photo = picture();
    for (pos, start) in [(0, 0), (50, 2), (100, 4)] {
        photo.x = pos;
        let result = photo.place((4, 4)).unwrap();
        assert_eq!(result[(0, 1)][0], start);
    }
    photo.fit = Fit::Contain;
    let canvas = photo.place((8, 10)).unwrap();
    assert_eq!(canvas[(0, 2)][3], 0);
    assert_eq!(canvas[(0, 3)][3], 255);
    assert_eq!(canvas[(0, 7)][3], 0);
    photo.fit = Fit::Tile;
    let canvas = photo.place((20, 17)).unwrap();
    assert_eq!(canvas[(11, 9)], photo.pixels[(3, 1)]);
}
#[test]
fn background_only_appears_behind_foreground() {
    let mut src = RgbaImage::from_pixel(6, 6, Rgba([180, 180, 180, 255]));
    src[(1, 2)] = Rgba([250, 60, 0, 128]);
    src[(2, 3)] = Rgba([1, 2, 3, 0]);
    let mut photo = picture();
    photo.fit = Fit::Tile;
    let canvas = Edit::Frame(pico::frame::Frame {
        pad: [1; 4],
        radius: 3,
        photo: Some(photo),
        ..Default::default()
    })
    .apply(&src)
    .unwrap();
    assert_eq!(canvas.dimensions(), (8, 8));
    assert_eq!(canvas[(0, 0)], Rgba([0, 0, 200, 255]));
    assert_eq!(canvas[(3, 4)], Rgba([3, 0, 200, 255]));
    assert!((125..=127).contains(&canvas[(2, 3)][0]));
    assert_eq!(canvas[(3, 3)], src[(2, 2)]);
    assert_eq!(canvas[(1, 1)], Rgba([1, 1, 200, 255]));
}

#[test]
fn cover_huge_panorama_is_bounded() {
    let mut photo = Photo::new(Arc::new(RgbaImage::from_pixel(
        16384,
        1,
        Rgba([46, 20, 54, 255]),
    )));
    photo.blur = 32;
    let result = photo.place((2, 16384)).unwrap();
    assert!(result.pixels().all(|p| p.0 == [46, 20, 54, 255]));
}

#[test]
fn shadow_uses_the_cutout_alpha_including_holes_and_rounded_corners() {
    use pico::frame::{Frame, Shadow};
    let mut src = RgbaImage::from_pixel(9, 9, Rgba([123, 222, 33, 255]));
    src[(4, 4)] = Rgba([33, 55, 99, 0]);
    src[(5, 4)] = Rgba([29, 49, 99, 100]);
    let frame = Frame {
        pad: [11; 4],
        radius: 4,
        shadow: Some(Shadow {
            opacity: 50,
            blur: 0,
            offset: 10,
        }),
        ..Default::default()
    };
    let out = frame.apply(&src).unwrap();
    assert_eq!(out[(15, 15)][3], 0);
    assert_eq!(out[(15, 25)][3], 0);
    assert_eq!(out[(16, 25)].0, [0, 0, 0, 50]);
    assert_eq!(out[(17, 25)].0, [0, 0, 0, 128]);
    assert_eq!(out[(11, 21)][3], 0);
    assert_eq!(out[(11, 11)][3], 0);
}
#[test]
fn soft_shadow_does_not_leak_to_the_top_or_change_opaque_foreground() {
    use pico::frame::{Frame, Shadow};
    let src = RgbaImage::from_pixel(180, 120, Rgba([232, 74, 32, 255]));
    let frame = Frame {
        pad: [100; 4],
        shadow: Some(Shadow {
            opacity: 70,
            blur: 16,
            offset: 36,
        }),
        ..Default::default()
    };
    let out = frame.apply(&src).unwrap();
    assert_eq!(out[(150, 219)], src[(0, 0)]);
    assert!(out[(150, 220)][3] > out[(150, 250)][3]);
    assert!(out[(150, 250)][3] > out[(150, 270)][3]);
    assert_eq!(out[(150, 319)][3], 0);
    assert_eq!(out[(150, 70)][3], 0);
}

#[test]
fn asymmetric_canvas_moves_both_subject_and_shadow() {
    use pico::frame::{Frame, Shadow};
    let src = RgbaImage::from_pixel(3, 2, Rgba([22, 53, 191, 255]));
    let mut frame = Frame {
        pad: [1, 5, 3, 9],
        shadow: Some(Shadow {
            blur: 0,
            opacity: 100,
            offset: 4,
        }),
        ..Default::default()
    };
    let output = frame.apply(&src).unwrap();
    assert_eq!(output.dimensions(), (9, 14));
    for (x, y, p) in output.enumerate_pixels() {
        let expected = match (x, y) {
            (1..4, 3..5) => src[(0, 0)].0,
            (1..4, 7..9) => [0, 0, 0, 255],
            _ => [0; 4],
        };
        assert_eq!(p.0, expected, "{x},{y}");
    }
    frame.pad[3] = u32::MAX;
    assert!(frame.apply(&src).is_err());
    frame.pad = [5000; 4];
    assert!(frame.apply(&src).is_err());
}

#[test]
fn live_backdrop_matches_standalone_frame_and_does_not_reuse_stale_image() {
    let front = RgbaImage::from_fn(42, 48, |x, y| Rgba([53, 65, 145, (x * 7 + y * 23) as u8]));
    let mut cache = pico::brush::SelectionCache::default();
    let mut bg = picture();
    for step in 0..7 {
        match step {
            1 => bg.x = 87,
            2 => bg.fit = Fit::Contain,
            3 => bg.blur = 3,
            4 => bg.fit = Fit::Tile,
            5 => bg.pixels = Arc::new(RgbaImage::from_pixel(8, 4, Rgba([243, 26, 69, 185]))),
            6 => {
                bg.pixels = Arc::new(front.clone());
                bg.blur = 0;
            }
            _ => (),
        }
        let expected = Edit::Frame(pico::frame::Frame {
            photo: Some(bg.clone()),
            ..Default::default()
        })
        .apply(&front)
        .unwrap();
        for _ in 0..2 {
            let actual = bg.behind(front.clone(), Some(&mut cache)).unwrap();
            assert_eq!(actual, expected, "setup {step}");
        }
    }
}
