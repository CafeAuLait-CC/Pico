use image::{Rgba, RgbaImage};
use pico::{
    files::{Export, Format},
    indexed::PngMode,
};
use std::io::Cursor;

#[test]
fn png_density_keeps_rgba_and_handles_packed_and_truecolor() {
    for n in [1, 36] {
        let src = RgbaImage::from_fn(17, 17, |x, y| Rgba([(x * n) as u8, (y * n) as u8, 90, 124]));
        for mode in [PngMode::Fast, PngMode::Optimize, PngMode::Indexed] {
            let cfg = Export {
                dpi: Some(300),
                png: mode,
                ..Default::default()
            };
            let data = cfg.encode(&src).unwrap();
            let reader = png::Decoder::new(Cursor::new(&data)).read_info().unwrap();
            let dim = reader.info().pixel_dims.unwrap();
            assert_eq!(dim.unit, png::Unit::Meter);
            assert_eq!((dim.xppu, dim.yppu), (11811, 11811));
            if mode != PngMode::Indexed {
                assert_eq!(image::load_from_memory(&data).unwrap().to_rgba8(), src);
            }
        }
    }
}
#[test]
fn jpeg_density_survives_capped_encoding() {
    let src = RgbaImage::from_pixel(512, 512, Rgba([33, 44, 55, 255]));
    let cfg = Export {
        format: Format::Jpeg,
        dpi: Some(600),
        limit_kib: Some(2),
        allow_shrink: true,
        ..Default::default()
    };
    let file = cfg.encode_detailed(&src).unwrap();
    assert!(file.data.len() <= 2048);
    assert!(file.compression.unwrap().size.0 < 512);
    assert_eq!(&file.data[6..10], b"JFIF");
    assert_eq!(&file.data[13..18], &[1, 2, 88, 2, 88]);
}
#[test]
fn tiff_density_and_unassociated_alpha_are_readable() {
    let src = RgbaImage::from_pixel(13, 42, Rgba([161, 80, 55, 103]));
    let cfg = Export {
        format: Format::Tiff,
        dpi: Some(240),
        ..Default::default()
    };
    let bytes = cfg.encode(&src).unwrap();
    assert_eq!(image::load_from_memory(&bytes).unwrap().to_rgba8(), src);
    use tiff::tags::Tag;
    let mut reader = tiff::decoder::Decoder::new(Cursor::new(&bytes)).unwrap();
    assert_eq!(reader.get_tag_u32(Tag::ResolutionUnit).unwrap(), 2);
    for tag in [Tag::XResolution, Tag::YResolution] {
        assert_eq!(reader.get_tag_u32_vec(tag).unwrap(), vec![240, 1]);
    }
    assert_eq!(reader.get_tag_u32(Tag::ExtraSamples).unwrap(), 2);
}

#[test]
fn crops_marks_never_overlap_a_photograph() {
    use pico::sizing::{
        Sizing,
        sheet::{Sheet, Stock},
    };
    let spec = Sheet {
        photo: Sizing::new((295, 413)),
        paper: Stock::SixInch,
        dpi: 300,
        gap_mm: 2,
        marks: true,
    };
    let layout = spec.layout().unwrap();
    assert_eq!(layout.size, (1200, 1800));
    assert_eq!((layout.columns, layout.rows), (3, 4));
    let src = RgbaImage::from_pixel(295, 413, Rgba([18, 31, 52, 255]));
    for gap_mm in [0, 2, 10] {
        let s = Sheet { gap_mm, ..spec };
        let l = s.layout().unwrap();
        let page = s.render(&src, None).unwrap();
        let (x, y) = l.origin;
        assert_eq!(page[(x - 1, y)], Rgba([145, 145, 145, 255]));
        assert_eq!(page[(0, 0)], Rgba([255; 4]));
        for i in 0..l.columns {
            for j in 0..l.rows {
                let photo =
                    image::imageops::crop_imm(&page, x + l.step.0 * i, y + l.step.1 * j, 295, 413)
                        .to_image();
                assert!(photo == src);
            }
        }
    }
    let horizontal = Sheet {
        photo: Sizing::new((413, 295)),
        ..spec
    }
    .layout()
    .unwrap();
    assert_eq!(horizontal.size, (1800, 1200));
    assert_eq!(horizontal.rows * horizontal.columns, 12);
    for size in [(1200, 1800), (1, 1), (0, 8)] {
        assert!(
            Sheet {
                photo: Sizing::new(size),
                ..spec
            }
            .layout()
            .is_err()
        );
    }
    assert!(
        Sheet {
            paper: Stock::A4,
            dpi: 1200,
            ..spec
        }
        .layout()
        .is_err()
    );
}
