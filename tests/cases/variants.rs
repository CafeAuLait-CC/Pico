use image::{Rgba, RgbaImage};
use pico::{
    files::{self, Format, Source},
    variants::{Kind, Plan},
};

fn photo() -> Source {
    Source {
        pixels: RgbaImage::from_pixel(50, 20, Rgba([55, 100, 170, 255])).into(),
        svg: None,
    }
}

#[test]
fn icons_pad_or_cover_and_read_source_svg() {
    let mut cfg = Plan::default();
    let photo = photo();
    let target = cfg.target((50, 20), "海岬.png", 0).unwrap();
    let fit = target.render(&photo).unwrap();
    assert_eq!(fit.pixels.dimensions(), (16, 16));
    assert_eq!(fit.pixels[(1, 1)][3], 0);
    assert_eq!(fit.pixels[(8, 8)].0, [55, 100, 170, 255]);
    cfg.fill = true;
    let full = cfg
        .target((50, 20), "a.png", 0)
        .unwrap()
        .render(&photo)
        .unwrap();
    assert!(full.pixels.pixels().all(|p| p[3] == 255));
    let svg=br#"<svg width="2" height="2" xmlns="http://www.w3.org/2000/svg"><rect width="0.5" height="2" fill="red"/></svg>"#;
    let input = files::decode(svg.to_vec(), true).unwrap();
    let target = cfg.target((2, 2), "stencil.svg", 5).unwrap();
    let out = target.render(&input).unwrap();
    assert_eq!(out.pixels[(42, 85)].0, [255, 0, 0, 255]);
    assert_eq!(out.pixels[(67, 85)][3], 0);
}

#[test]
fn scales_have_predictable_names_and_validate_before_io() {
    let tmp = tempfile::tempdir().unwrap();
    let mut plan = Plan::default();
    plan.switch(Kind::Scale);
    plan.base = 20000;
    let src = photo();
    assert!(plan.save(&src, "over.png", tmp.path()).is_err());
    assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 0);
    plan.base = 45;
    plan.format = Format::WebP;
    assert!(plan.add(3).is_err());
    assert!(plan.add(9).is_err());
    plan.add(4).unwrap();
    let (dir, count) = plan.save(&src, "banner.png", tmp.path()).unwrap();
    assert_eq!(count, 4);
    for (name, wh) in [
        ("banner.webp", (45, 18)),
        ("banner@2x.webp", (90, 36)),
        ("banner@3x.webp", (135, 54)),
        ("banner@4x.webp", (180, 72)),
    ] {
        assert_eq!(
            files::open(&dir.join(name)).unwrap().pixels.dimensions(),
            wh
        );
    }
    let (dir2, _) = plan.save(&src, "banner.png", tmp.path()).unwrap();
    assert_ne!(dir, dir2);
    assert_eq!(src.pixels.dimensions(), (50, 20));
}
#[test]
fn long_edge_works_in_both_directions() {
    let mut p = Plan::default();
    p.switch(Kind::LongEdge);
    assert_eq!(p.target((2, 7), "p", 0).unwrap().sizing.size, (91, 320));
    assert_eq!(p.target((7, 2), "p", 0).unwrap().sizing.size, (320, 91));
    assert_eq!(p.target((32768, 1), "p", 0).unwrap().sizing.size, (320, 1));
}
