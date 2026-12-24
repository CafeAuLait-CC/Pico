use image::{Rgba, RgbaImage};
use pico::{
    files::{self, Format},
    frames::{self, Input, Sequence},
};
use std::{borrow::Cow, fs, path::Path};

fn read(path: &Path) -> Sequence {
    let Input::Frames(f) = frames::open(path).unwrap() else {
        panic!("not a frame sequence")
    };
    f
}

#[test]
fn gif_restores_previous_canvas_and_exports_snapshot_by_stride() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("demo.gif");
    let mut data = vec![];
    {
        let mut enc = gif::Encoder::new(&mut data, 3, 2, &[0, 0, 0, 255, 0, 0, 0, 0, 255]).unwrap();
        for (width, left, color, dispose) in [
            (3, 0, 1, gif::DisposalMethod::Keep),
            (1, 0, 2, gif::DisposalMethod::Previous),
            (1, 2, 0, gif::DisposalMethod::Keep),
        ] {
            enc.write_frame(&gif::Frame {
                left,
                width,
                height: 2,
                delay: 12,
                dispose,
                buffer: Cow::Owned(vec![color; 2 * width as usize]),
                ..Default::default()
            })
            .unwrap();
        }
    }
    fs::write(&path, data).unwrap();
    let f = read(&path);
    fs::write(&path, b"changed").unwrap();
    assert_eq!(f.count(), 3);
    assert!(f.get(0).is_err() && f.get(4).is_err());
    let nav = frames::Navigator::new(f.clone()).unwrap();
    let start = nav.get(1, Default::default()).unwrap();
    assert!(
        nav.get(
            3,
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true))
        )
        .is_err()
    );
    assert_eq!(
        nav.get(3, Default::default()).unwrap().image,
        f.get(3).unwrap().image
    );
    assert!(std::sync::Arc::ptr_eq(
        &nav.get(1, Default::default()).unwrap(),
        &start
    ));
    assert_eq!(
        nav.get(2, Default::default()).unwrap().image,
        f.get(2).unwrap().image
    );
    let second = f.get(2).unwrap();
    assert_eq!(second.milliseconds, 120.);
    assert_eq!(second.image[(0, 0)].0, [0, 0, 255, 255]);
    assert_eq!(second.image[(1, 0)].0, [255, 0, 0, 255]);
    assert!(
        f.export(dir.path(), 1..=3, 0, Format::Png, |_| true)
            .is_err()
    );
    let (out, n) = f
        .export(dir.path(), 1..=3, 2, Format::Png, |_| true)
        .unwrap();
    assert_eq!(n, 2);
    assert!(out.join("0001.png").is_file() && !out.join("0002.png").exists());
    let third = files::open(&out.join("0003.png")).unwrap();
    assert_eq!(third.pixels[(0, 0)].0, [255, 0, 0, 255]);
    assert_eq!(third.pixels[(2, 0)].0, [0, 0, 0, 255]);
    let (other, n) = f
        .export(dir.path(), 1..=3, 1, Format::WebP, |n| n < 1)
        .unwrap();
    assert_ne!(out, other);
    assert_eq!(n, 1);
    assert_eq!(fs::read_dir(other).unwrap().count(), 1);
}
#[test]
fn apng_composes_partial_frame_and_honors_delay() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("frames.png");
    let mut data = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut data, 3, 2);
        enc.set_color(png::ColorType::Rgba);
        enc.set_animated(2, 0).unwrap();
        let mut out = enc.write_header().unwrap();
        out.write_image_data(&[0, 0, 255, 255].repeat(6)).unwrap();
        out.set_frame_dimension(1, 1).unwrap();
        out.set_frame_position(2, 1).unwrap();
        out.set_blend_op(png::BlendOp::Over).unwrap();
        out.set_frame_delay(1, 8).unwrap();
        out.write_image_data(&[255, 0, 0, 128]).unwrap();
        out.finish().unwrap();
    }
    fs::write(&path, data).unwrap();
    let f = read(&path);
    assert_eq!(f.count(), 2);
    let b = f.get(2).unwrap();
    assert_eq!(b.milliseconds, 125.);
    assert_eq!(b.image[(1, 1)].0, [0, 0, 255, 255]);
    let p = b.image[(2, 1)];
    assert!(p[0].abs_diff(128) <= 1 && p[2].abs_diff(127) <= 1 && p[3] == 255);
}
#[test]
fn webp_still_and_sequence() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.webp");
    let first = RgbaImage::from_pixel(4, 4, Rgba([255, 0, 0, 255]));
    first.save(&path).unwrap();
    assert!(matches!(frames::open(&path).unwrap(), Input::Still(_)));
    let second = RgbaImage::from_pixel(4, 4, Rgba([0, 0, 255, 255]));
    let mut cfg = webp::WebPConfig::new().unwrap();
    cfg.lossless = 1;
    let mut e = webp::AnimEncoder::new(4, 4, &cfg);
    e.add_frame(webp::AnimFrame::from_rgba(&first, 4, 4, 0));
    e.add_frame(webp::AnimFrame::from_rgba(&second, 4, 4, 75));
    fs::write(&path, &*e.encode()).unwrap();
    let f = read(&path);
    assert_eq!(f.count(), 2);
    assert_eq!(f.get(1).unwrap().milliseconds, 75.);
    assert_eq!(f.get(2).unwrap().image, second);
}
