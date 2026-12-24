use image::{Rgba, RgbaImage, imageops};
use pico::{collage::Collage, stitch::Stitch};
fn content(w: u32, h: u32) -> RgbaImage {
    RgbaImage::from_fn(w, h, |x, y| {
        let v = ((x * y * 43 + y * y * 13 + x * 7) % 197) as u8;
        Rgba([v, v / 2, v, 255])
    })
}

#[test]
fn three_captures_fixed_bars_and_different_heights() {
    let folder = tempfile::tempdir().unwrap();
    let original = content(160, 530);
    let mut paths = vec![];
    let mut sizes = vec![];
    for (i, (y, h)) in [(0, 260), (156, 214), (310, 220)].into_iter().enumerate() {
        let path = folder.path().join(format!("{i}.png"));
        let mut shot = RgbaImage::from_pixel(160, h + 20, Rgba([255; 4]));
        imageops::replace(
            &mut shot,
            &*imageops::crop_imm(&original, 0, y, 160, h),
            0,
            6,
        );
        shot.save(&path).unwrap();
        paths.push(path);
        sizes.push(shot.dimensions());
    }
    let mut stitch = Stitch {
        header: 6,
        footer: 14,
        ..Default::default()
    };
    stitch.overlaps = stitch.detect(&paths, |_| true).unwrap();
    assert_eq!(stitch.overlaps, [104, 60]);
    assert!(stitch.detect(&paths, |i| i < 2).is_err());
    let sheet = stitch
        .arrange(
            Collage {
                gap: 12,
                rounding: 50,
                margin: true,
                ..Default::default()
            },
            &sizes,
        )
        .unwrap();
    let src = sheet.render(&paths, |_| true).unwrap();
    assert_eq!(src.pixels.dimensions(), (160, 550));
    assert!(imageops::crop_imm(src.pixels.as_ref(), 0, 6, 160, 530).to_image() == original);
    assert_eq!(src.pixels[(30, 549)], Rgba([255; 4]));
}
#[test]
fn periodic_blank_identical_and_unrelated_images_stay_intact() {
    let folder = tempfile::tempdir().unwrap();
    let paths = [folder.path().join("a.png"), folder.path().join("b.png")];
    let s = Stitch::default();
    for (top, bot) in [
        (RgbaImage::new(120, 240), RgbaImage::new(120, 260)),
        (content(120, 130), content(120, 130)),
        (
            RgbaImage::from_fn(120, 130, |x, y| {
                Rgba([200, 0, ((y * 17 + x * 51 + y * y) % 255) as u8, 255])
            }),
            RgbaImage::from_fn(120, 130, |x, y| {
                let y = y + 80;
                Rgba([0, 100, ((y * 17 + x * 51 + y * y) % 255) as u8, 255])
            }),
        ),
        (content(120, 140), imageops::rotate180(&content(120, 180))),
        (content(120, 430), content(120, 530)),
    ] {
        top.save(&paths[0]).unwrap();
        bot.save(&paths[1]).unwrap();
        assert_eq!(s.detect(&paths, |_| true).unwrap(), [0]);
    }
}
#[test]
fn noise_scrollbars_and_invalid_limits() {
    let folder = tempfile::tempdir().unwrap();
    let paths = [folder.path().join("a.png"), folder.path().join("b.png")];
    let original = content(120, 240);
    imageops::crop_imm(&original, 0, 0, 120, 150)
        .to_image()
        .save(&paths[0])
        .unwrap();
    let mut b = imageops::crop_imm(&original, 0, 80, 120, 160).to_image();
    for (x, _y, p) in b.enumerate_pixels_mut() {
        if x >= 117 {
            *p = Rgba([255; 4])
        } else {
            p[1] += 3
        }
    }
    b.save(&paths[1]).unwrap();
    let mut s = Stitch::default();
    assert_eq!(s.detect(&paths, |_| true).unwrap(), [70]);
    let d = Collage::default();
    assert!(s.arrange(d, &[(120, 100), (130, 100)]).is_err());
    s.overlaps = vec![100];
    assert!(s.arrange(d, &[(120, 100); 2]).is_err());
    s.header = u32::MAX;
    assert!(s.arrange(d, &[(120, 100); 2]).is_err());
}

#[test]
fn horizontal_content_with_pinned_columns_and_varying_widths() {
    let folder = tempfile::tempdir().unwrap();
    let original = content(610, 167);
    let mut paths = vec![];
    let mut sizes = vec![];
    for (x, w) in [(0, 301), (206, 248), (381, 229)] {
        let path = folder.path().join(format!("{x}.png"));
        let mut shot = RgbaImage::from_pixel(w + 31, 167, Rgba([33, 45, 71, 255]));
        imageops::replace(
            &mut shot,
            &*imageops::crop_imm(&original, x, 0, w, 167),
            19,
            0,
        );
        shot.save(&path).unwrap();
        sizes.push(shot.dimensions());
        paths.push(path);
    }
    let mut s = Stitch {
        horizontal: true,
        header: 19,
        footer: 12,
        ..Default::default()
    };
    s.overlaps = s.detect(&paths, |_| true).unwrap();
    assert_eq!(s.overlaps, [95, 73]);
    let sheet = s.arrange(Collage::default(), &sizes).unwrap();
    assert_eq!(sheet.size, (641, 167));
    let result = sheet.render(&paths, |_| true).unwrap();
    assert!(imageops::crop_imm(result.pixels.as_ref(), 19, 0, 610, 167).to_image() == original);
    assert_eq!(result.pixels[(640, 25)].0, [33, 45, 71, 255]);
    sizes[1].1 += 1;
    assert!(s.arrange(Collage::default(), &sizes).is_err());
}

#[test]
fn sparse_lighthouse_edges_match_even_without_strong_contrast_across_the_frame() {
    let dir = tempfile::tempdir().unwrap();
    let src = pico::files::decode(include_bytes!("../../assets/cape.svg").to_vec(), true).unwrap();
    let paths = [0, 400, 800].map(|x| {
        let path = dir.path().join(format!("{x}.png"));
        imageops::crop_imm(src.pixels.as_ref(), x, 242, 620, 480)
            .to_image()
            .save(&path)
            .unwrap();
        path
    });
    let s = Stitch {
        horizontal: true,
        ..Default::default()
    };
    assert_eq!(s.detect(&paths, |_| true).unwrap(), [220, 220]);
    for (i, path) in paths.iter().enumerate() {
        RgbaImage::from_fn(298, 96, |x, y| {
            let offset = i as u32 * 150;
            Rgba([((x + offset) % 12 * 20) as u8, y as u8, 10, 255])
        })
        .save(path)
        .unwrap();
    }
    assert_eq!(s.detect(&paths, |_| true).unwrap(), [0, 0]);
}
