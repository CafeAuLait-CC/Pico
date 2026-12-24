//! Run each case as a separate process for peak-memory comparisons.
use anyhow::Result;
use pico::files;
use std::{path::Path, time::Instant};

fn main() -> Result<()> {
    let case = std::env::args().nth(1).unwrap_or_else(|| "generate".into());
    let path = Path::new("target/preview-12mp.jpg");
    if case == "pages" {
        let start = Instant::now();
        let png = files::LongPng::open(Path::new("target/preview-long.png"))?;
        let book = pico::pdf::Book {
            paper: pico::pdf::Paper::Portrait,
            margin_mm: 10,
            quality: None,
            searchable: None,
        };
        let plan = book.paginate(png.preview())?;
        let pages = book.png_sections(&plan, &png)?;
        let count = pages.pages().len();
        assert_eq!(pages.pages().iter().map(|p| p.rect.h).sum::<u32>(), 60000);
        assert!(pages.pages().iter().all(|p| p.rect.w == 1600));
        let bytes = pages.save_png(&png, Path::new("target/preview-long.pdf"), true, |_| true)?;
        println!("96 MP, {count} pages, {bytes} bytes, {:?}", start.elapsed());
        return Ok(());
    }
    if case == "screenshot" || case == "long" {
        let path = Path::new("target/preview-long.png");
        if case == "screenshot" {
            use std::io::Write;
            let file = std::io::BufWriter::new(std::fs::File::create(path)?);
            let mut encoder = png::Encoder::new(file, 1600, 60000);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_compression(png::Compression::Fast);
            let mut writer = encoder.write_header()?;
            let mut stream = writer.stream_writer()?;
            for y in 0..60000 {
                let mut row = [255u8; 6400];
                if y % 120 < 50 {
                    row[400..4800].fill(60);
                }
                stream.write_all(&row)?;
            }
            stream.finish()?;
            writer.finish()?;
            return Ok(());
        }
        let start = Instant::now();
        let copy = files::reduced(path, 4096)?;
        assert_eq!(copy.original, (1600, 60000));
        assert_eq!(copy.pixels.dimensions(), (109, 4096));
        assert!(copy.pixels[(45, 1)][3] < 120);
        println!("96 MP, 109×4096, {:?}", start.elapsed());
        return Ok(());
    }
    if case == "panorama" {
        let path = Path::new("target/preview-panorama.jpg");
        let img = image::RgbImage::from_fn(36000, 2000, |x, y| {
            image::Rgb([(x / 150) as u8, (y / 8) as u8, 147])
        });
        img.save(path)?;
        drop(img);
        assert!(files::open(path).is_err());
        let copy = files::reduced(path, 2048)?;
        assert_eq!(copy.original, (36000, 2000));
        let dims = copy.pixels.dimensions();
        println!("panorama {:?} → {dims:?}", copy.original);
        assert_eq!(dims.0, 2048);
        assert!(dims.1.abs_diff(114) <= 1);
        assert!(copy.pixels[(1900, 100)][1] > 180);
        return Ok(());
    }
    if case == "generate" {
        let image = image::RgbImage::from_fn(4032, 3024, |x, y| {
            image::Rgb([(x / 16) as u8, (y / 12) as u8, ((x ^ y) / 16) as u8])
        });
        image.save(path)?;
        return Ok(());
    }
    let start = Instant::now();
    for _ in 0..5 {
        let thumb = if case == "full" {
            let src = files::open(path)?;
            pico::edit::resize(&src.pixels, (160, 120), false)?
        } else {
            let small = files::thumbnail(path, 160)?;
            assert_eq!(small.original, (4032, 3024));
            small.pixels
        };
        assert_eq!(thumb.dimensions(), (160, 120));
        assert!(thumb[(140, 100)][1] > 170);
    }
    println!(
        "{case} 5 x 12 MP, {:.1} ms",
        start.elapsed().as_secs_f64() * 1000.
    );
    Ok(())
}
