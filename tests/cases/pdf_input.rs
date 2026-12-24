use image::{Rgba, RgbaImage};
use pico::files::{Format, open};
use pico::{
    edit::Rect,
    pdf_input::{Options, Pdf, Region},
};

fn sample() -> Pdf {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.png");
    let b = dir.path().join("b.png");
    let doc = dir.path().join("test.pdf");
    RgbaImage::from_fn(192, 96, |x, y| {
        Rgba([
            if x < 96 { 255 } else { 0 },
            0,
            if y < 48 { 255 } else { 0 },
            255,
        ])
    })
    .save(&a)
    .unwrap();
    RgbaImage::from_pixel(96, 192, Rgba([100, 20, 30, 255]))
        .save(&b)
        .unwrap();
    pico::pdf::Book {
        quality: None,
        ..Default::default()
    }
    .save(&[a, b], &doc, false, |_| true)
    .unwrap();
    Pdf::open(&doc).unwrap()
}

#[test]
fn quartz_render_and_page_bounds() {
    let pdf = sample();
    assert_eq!(pdf.count(), 2);
    let opt = Options {
        dpi: 96,
        ..Default::default()
    };
    for i in [0, 3] {
        assert!(pdf.page(i, opt, true).is_err());
    }
    let img = pdf.page(1, opt, false).unwrap().image;
    assert_eq!(img.dimensions(), (192, 96));
    assert_eq!(img[(11, 10)].0, [255, 0, 255, 255]);
    assert_eq!(img[(11, 70)].0, [255, 0, 0, 255]);
    assert_eq!(img[(180, 70)].0, [0, 0, 0, 255]);
    let b = pdf.page(2, Options::default(), true).unwrap();
    assert_eq!(b.size, (144, 288));
    assert_eq!(b.image[(17, 17)].0, [100, 20, 30, 255]);
}

#[test]
fn page_rendering_is_bounded_numbered_and_cancellable() {
    let dir = tempfile::tempdir().unwrap();
    let pdf = sample();
    let opt = Options {
        dpi: 72,
        ..Default::default()
    };
    let (folder, n) = pdf
        .export(dir.path(), 2..=2, opt, Format::Png, |_| true)
        .unwrap();
    assert_eq!(n, 1);
    assert_eq!(
        open(&folder.join("002.png")).unwrap().pixels.dimensions(),
        (72, 144)
    );
    let (second, n) = pdf
        .export(dir.path(), 1..=2, opt, Format::WebP, |i| i == 0)
        .unwrap();
    assert_ne!(folder, second);
    assert_eq!(n, 1);
    assert!(second.join("001.webp").exists());
    assert!(!second.join("002.webp").exists());
    assert!(
        pdf.export(dir.path(), 1..=3, opt, Format::Png, |_| true)
            .is_err()
    );
}

#[test]
fn rotated_page_crop_and_transparency() {
    use std::fmt::Write;
    let stream = "1 0 0 rg 10 20 20 10 re f";
    let mut pdf = String::from("%PDF-1.4\n");
    let objects=[
        "<</Type/Catalog/Pages 2 0 R>>".to_string(),
        "<</Type/Pages/Count 1/Kids[3 0 R]>>".into(),
        "<</Type/Page/Parent 2 0 R/Rotate 90/MediaBox[0 0 120 90]/CropBox[10 20 110 70]/Contents 4 0 R/Resources<<>>>>".into(),
        format!("<</Length {}>>\nstream\n{stream}\nendstream",stream.len())
    ];
    let mut xref = String::from("xref\n0 5\n0000000000 65535 f \n");
    for (i, obj) in objects.iter().enumerate() {
        writeln!(&mut xref, "{:010} 00000 n ", pdf.len()).unwrap();
        writeln!(&mut pdf, "{} 0 obj\n{obj}\nendobj", i + 1).unwrap();
    }
    let end = pdf.len();
    writeln!(
        &mut pdf,
        "{xref}trailer\n<</Size 5/Root 1 0 R>>\nstartxref\n{end}\n%%EOF"
    )
    .unwrap();
    let pdf = Pdf::from_data(pdf.into_bytes(), "rotated".into()).unwrap();
    let img = pdf
        .page(
            1,
            Options {
                dpi: 72,
                transparent: true,
            },
            false,
        )
        .unwrap()
        .image;
    assert_eq!(img.dimensions(), (50, 100));
    assert_eq!(img[(1, 1)].0, [255, 0, 0, 255]);
    assert_eq!(img[(20, 10)].0, [0; 4]);
    assert_eq!(img[(2, 21)].0, [0; 4]);
    let opaque = pdf
        .page(
            1,
            Options {
                dpi: 72,
                transparent: false,
            },
            false,
        )
        .unwrap()
        .image;
    assert_eq!(opaque[(20, 10)].0, [255; 4]);
    let r = Rect {
        x: 3,
        y: 6,
        w: 18,
        h: 68,
    };
    let cropped = pdf
        .with_region(Region::new(r, img.dimensions()))
        .page(
            1,
            Options {
                dpi: 72,
                transparent: true,
            },
            false,
        )
        .unwrap();
    assert_eq!(cropped.image, r.crop(&img).unwrap());
}

#[test]
fn oversized_later_page_is_rejected_before_any_write() {
    let dir = tempfile::tempdir().unwrap();
    let tiny = dir.path().join("tiny.png");
    let wide = dir.path().join("wide.png");
    let doc = dir.path().join("mixed.pdf");
    RgbaImage::from_pixel(12, 10, Rgba([45, 67, 78, 255]))
        .save(&tiny)
        .unwrap();
    RgbaImage::from_pixel(6200, 24, Rgba([51, 58, 93, 255]))
        .save(&wide)
        .unwrap();
    pico::pdf::Book {
        quality: None,
        ..Default::default()
    }
    .save(&[tiny, wide], &doc, false, |_| true)
    .unwrap();
    let pdf = Pdf::open(&doc).unwrap();
    let opt = Options {
        dpi: 600,
        transparent: false,
    };
    let preview = pdf.page(2, opt, true).unwrap();
    assert_eq!(preview.image.width(), 1600);
    assert_eq!(preview.size.0, 38750);
    assert!(pdf.page(2, opt, false).is_err());
    let err = pdf
        .export(dir.path(), 1..=2, opt, Format::Png, |_| true)
        .unwrap_err();
    assert!(format!("{err:#}").contains("第 2 页过大"));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 3);
    let r = Rect {
        x: 33800,
        y: 23,
        w: 4200,
        h: 35,
    };
    let cropped = pdf.with_region(Region::new(r, preview.size));
    let (folder, n) = cropped
        .export(dir.path(), 1..=2, opt, Format::Png, |_| true)
        .unwrap();
    assert_eq!(n, 2);
    let wide = open(&folder.join("002.png")).unwrap();
    assert_eq!(wide.pixels.dimensions(), (4200, 35));
    assert_eq!(wide.pixels[(1200, 20)].0, [51, 58, 93, 255]);
}

#[test]
fn cropped_pdf_tracks_dpi_and_both_edges_on_mixed_pages() {
    let root = tempfile::tempdir().unwrap();
    let pdf = sample();
    let region = Region::new(
        Rect {
            x: 57,
            y: 18,
            w: 63,
            h: 54,
        },
        (192, 96),
    )
    .unwrap();
    assert!(
        Region::new(
            Rect {
                x: u32::MAX,
                y: 0,
                w: 2,
                h: 2
            },
            (20, 20)
        )
        .is_none()
    );
    let cropped = pdf.clone().with_region(Some(region));
    for dpi in [72, 96, 144] {
        let opt = Options {
            dpi,
            transparent: false,
        };
        let (folder, n) = cropped
            .export(root.path(), 1..=2, opt, Format::Png, |_| true)
            .unwrap();
        assert_eq!(n, 2);
        for i in 1..=2 {
            let full = pdf.page(i, opt, false).unwrap();
            let r = region.project(full.size);
            let img = open(&folder.join(format!("{i:03}.png"))).unwrap();
            let want = r.crop(&full.image).unwrap();
            assert!(*img.pixels == want, "{dpi} page {i}");
            assert_eq!(cropped.page(i, opt, true).unwrap().size, want.dimensions());
        }
    }
}
