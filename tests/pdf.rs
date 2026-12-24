use pico::pdf::{Book, Paper};
use std::{fs, path::PathBuf};
fn paths() -> Vec<PathBuf> {
    ["assets/cape.svg", "assets/reading.svg", "macos/icon.svg"]
        .map(PathBuf::from)
        .into()
}
#[test]
fn page_sizes_center_content_within_margins() {
    for paper in [Paper::Image, Paper::Auto, Paper::Portrait, Paper::Landscape] {
        for dim in [(100, 300), (440, 220), (600, 600), (32768, 1), (1, 1)] {
            let format = Book {
                searchable: None,
                paper,
                margin_mm: 12,
                quality: None,
            };
            let page = format.layout(dim).unwrap();
            let (w, h) = page.size;
            assert!((w / h - dim.0 as f64 / dim.1 as f64).abs() < 0.00001);
            assert!(page.origin.0 >= 34.0 && page.origin.1 >= 34.0);
            assert!((2. * page.origin.0 + w - page.paper.0).abs() < 1e-7);
            assert!((2. * page.origin.1 + h - page.paper.1).abs() < 1e-7);
            if paper == Paper::Auto {
                assert_eq!(page.paper.0 > page.paper.1, dim.0 > dim.1);
            }
        }
    }
}

#[test]
fn cancellation_or_bad_page_does_not_replace_an_existing_file() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("output.pdf");
    fs::write(&path, "old").unwrap();
    let cfg = Book::default();
    let inputs = vec![PathBuf::from("tests/data/pico.heic")];
    assert!(cfg.save(&inputs, &path, true, |_| false).is_err());
    let pages = vec![PathBuf::from("macos/icon.svg"), tmp.path().join("bad")];
    assert!(cfg.save(&pages, &path, true, |_| true).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"old");
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
}

#[test]
fn album_offsets_and_trailer_are_consistent() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("ordered.pdf");
    let book = Book {
        searchable: None,
        paper: Paper::Auto,
        margin_mm: 10,
        quality: Some(85),
    };
    let n = book.save(&paths(), &path, false, |_| true).unwrap();
    let bytes = fs::read(path).unwrap();
    assert_eq!(n, bytes.len() as u64);
    let tail = std::str::from_utf8(&bytes[bytes.len() - 30..]).unwrap();
    let start: usize = tail
        .split("startxref\n")
        .nth(1)
        .unwrap()
        .lines()
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let xref = std::str::from_utf8(&bytes[start..]).unwrap();
    assert!(xref.starts_with("xref\n0 12\n"));
    for (i, line) in xref.lines().skip(3).take(11).enumerate() {
        let off: usize = line[..10].parse().unwrap();
        assert!(bytes[off..].starts_with(format!("{} 0 obj", i + 1).as_bytes()));
    }
}

// Optional Poppler check also exercises the lossless stream decoder.
#[test]
fn inspect_album() {
    use std::process::Command;
    if ["pdfinfo", "pdftoppm"]
        .iter()
        .any(|tool| Command::new(tool).arg("-v").output().is_err())
    {
        return;
    }
    fs::create_dir_all("tmp/pdfs").unwrap();
    let tmp = tempfile::tempdir_in("tmp/pdfs").unwrap();
    let path = tmp.path().join("album.pdf");
    Book {
        searchable: None,
        paper: Paper::Auto,
        margin_mm: 10,
        quality: None,
    }
    .save(&paths(), &path, false, |_| true)
    .unwrap();
    assert!(
        Command::new("pdfinfo")
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new("pdftoppm")
            .args(["-scale-to", "500", "-png"])
            .arg(&path)
            .arg(tmp.path().join("page"))
            .status()
            .unwrap()
            .success()
    );
    let jpeg = Book {
        searchable: None,
        paper: Paper::Auto,
        margin_mm: 10,
        quality: Some(90),
    };
    let single = tmp.path().join("single.pdf");
    fs::write(
        &single,
        jpeg.single(&pico::files::open(&paths()[0]).unwrap().pixels)
            .unwrap(),
    )
    .unwrap();
    assert!(
        Command::new("pdftoppm")
            .args(["-scale-to", "500", "-png"])
            .arg(&single)
            .arg(tmp.path().join("single"))
            .status()
            .unwrap()
            .success()
    );
    for file in ["page-1.png", "page-2.png", "page-3.png", "single-1.png"] {
        let img = image::open(tmp.path().join(file)).unwrap().into_rgb8();
        assert!(img.pixels().any(|p| p[0] < 100));
        assert_eq!(img[(1, 1)].0, [255; 3]);
        assert_eq!(img.width() > img.height(), file != "page-3.png");
    }
    if std::env::var_os("PICO_REVIEW_PDF").is_some() {
        println!("{}", tmp.path().display());
        let mut line = String::new();
        std::io::stdin().read_line(&mut line).unwrap();
    }
}
#[test]
fn single_page_preview_shows_composited_paper_and_matches_saved_file() {
    use image::{Rgba, RgbaImage};
    let pixels = RgbaImage::from_pixel(110, 90, Rgba([43, 10, 21, 155]));
    for quality in [None, Some(90)] {
        let cfg = Book {
            searchable: None,
            paper: Paper::Landscape,
            margin_mm: 20,
            quality,
        };
        let (proof, img) = cfg.preview(&pixels).unwrap();
        assert_eq!(proof, cfg.single(&pixels).unwrap());
        assert_eq!(img[(2, 2)].0, [255; 4]);
        let center = img[(img.width() / 2, img.height() / 2)].0;
        assert_eq!(center[3], 255);
        assert!(center[0].abs_diff(126) < 5);
    }
}

#[test]
fn failed_document_correction_identifies_page_and_keeps_prior_output() {
    use pico::scan::Correction;
    let dir = tempfile::tempdir().unwrap();
    let empty = dir.path().join("空白.png");
    image::RgbaImage::new(180, 140).save(&empty).unwrap();
    let dest = dir.path().join("old.pdf");
    fs::write(&dest, "old").unwrap();
    let error = Book::default()
        .save_corrected(
            &["tests/data/receipt.svg".into(), empty],
            &dest,
            true,
            Correction {
                level_text: true,
                ..Default::default()
            },
            |_| true,
        )
        .unwrap_err();
    assert!(
        error.to_string().contains("第 2 页「空白.png」"),
        "{error:#}"
    );
    assert_eq!(fs::read(dest).unwrap(), b"old");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[test]
fn lossless_odd_width_gray_binary_and_single_color_pixel() {
    use image::{Rgba, RgbaImage};
    use std::io::Read;
    let mut img = RgbaImage::from_fn(101, 83, |x, y| {
        if (x + y * 7) % 11 < 6 {
            Rgba([0, 0, 0, 255])
        } else {
            Rgba([100, 88, 32, 0])
        }
    });
    let cfg = Book {
        quality: None,
        ..Default::default()
    };
    for (channels, bits) in [("Gray", 1), ("Gray", 8), ("RGB", 8)] {
        match (channels, bits) {
            ("Gray", 8) => img[(10, 3)] = Rgba([23, 23, 23, 180]),
            ("RGB", _) => img[(100, 82)] = Rgba([88, 89, 88, 255]),
            _ => {}
        }
        let bytes = cfg.single(&img).unwrap();
        let name = format!("/Device{channels} /BitsPerComponent {bits} ");
        let dict = bytes
            .windows(name.len())
            .position(|w| w == name.as_bytes())
            .unwrap();
        let start = dict
            + bytes[dict..]
                .windows(7)
                .position(|w| w == b"stream\n")
                .unwrap()
            + 7;
        let mut data = Vec::new();
        flate2::read::ZlibDecoder::new(&bytes[start..])
            .read_to_end(&mut data)
            .unwrap();
        let expected = pico::edit::flatten(&img, [255; 3]);
        if channels == "RGB" {
            assert_eq!(data, expected.as_raw().as_slice());
            continue;
        }
        let stride = if bits == 1 { 13 } else { 101 };
        assert_eq!(data.len(), stride * 83);
        for (x, y, p) in expected.enumerate_pixels() {
            let row = &data[stride * y as usize..];
            let v = if bits == 1 {
                ((row[x as usize / 8] >> (7 - x % 8)) & 1) * 255
            } else {
                row[x as usize]
            };
            assert_eq!(v, p[0], "{x},{y}");
        }
    }
}

#[test]
fn lossless_scan_roundtrip() {
    use pico::{
        files,
        scan::{Correction, Paper, Scan},
    };
    use std::process::Command;
    let cfg = Book {
        quality: None,
        ..Default::default()
    };
    let input = PathBuf::from("tests/data/receipt.svg");
    let dir = tempfile::tempdir().unwrap();
    for (mode, bits) in [(Paper::Mono, 1), (Paper::Gray, 8)] {
        let opt = Correction {
            level_text: true,
            scan: Scan { mode, ink: 50 },
            ..Default::default()
        };
        let path = dir.path().join("document.pdf");
        let size = cfg
            .save_corrected(std::slice::from_ref(&input), &path, true, opt, |_| true)
            .unwrap();
        let expected = opt.apply(files::open(&input).unwrap()).unwrap().pixels;
        let bytes = fs::read(&path).unwrap();
        let needle = format!("/DeviceGray /BitsPerComponent {bits} ");
        assert!(bytes.windows(needle.len()).any(|w| w == needle.as_bytes()));
        let old_stream = {
            use std::io::Write;
            let mut zip = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
            zip.write_all(pico::edit::flatten(&expected, [255; 3]).as_raw())
                .unwrap();
            zip.finish().unwrap().len()
        };
        println!("{mode:?} {size} bytes, previous RGB stream {old_stream}");
        assert!(size < old_stream as u64);
        #[cfg(target_os = "macos")]
        {
            use pico::pdf_input::{Options, Pdf};
            let output = Pdf::open(&path)
                .unwrap()
                .page(
                    1,
                    Options {
                        dpi: 96,
                        transparent: false,
                    },
                    false,
                )
                .unwrap()
                .image;
            assert_eq!(output.dimensions(), expected.dimensions());
            let mismatch = output
                .iter()
                .zip(expected.iter())
                .filter(|(a, b)| a != b)
                .count();
            assert_eq!(
                mismatch,
                0,
                "{mode:?} first difference {:?}",
                output.pixels().zip(expected.pixels()).find(|(a, b)| a != b)
            );
        }
        if Command::new("pdftoppm").arg("-v").output().is_ok() {
            let name = dir.path().join("check");
            assert!(
                Command::new("pdftoppm")
                    .args(["-r", "96", "-png", "-singlefile"])
                    .arg(&path)
                    .arg(&name)
                    .status()
                    .unwrap()
                    .success()
            );
            let result = image::open(name.with_extension("png"))
                .unwrap()
                .into_rgba8();
            assert_eq!(result.dimensions(), expected.dimensions());
            let err: u64 = result
                .iter()
                .zip(expected.iter())
                .map(|(a, b)| a.abs_diff(*b) as u64)
                .sum();
            assert!(err < expected.len() as u64 * 3, "{mode:?} {err}");
        }
    }
}

#[test]
fn paginate_balances_sections_avoids_ink_and_keeps_pixel_rows() {
    use image::{Rgba, RgbaImage};
    let book = Book {
        searchable: None,
        paper: Paper::Portrait,
        margin_mm: 10,
        quality: None,
    };
    let mut src = RgbaImage::from_pixel(380, 1200, Rgba([255; 4]));
    for y in (385..410).chain(796..840) {
        for x in 40..300 {
            src[(x, y)] = Rgba([20; 4]);
        }
    }
    let plan = book.paginate(&src).unwrap();
    assert_eq!(plan.length, 554);
    assert_eq!(plan.breaks, [412, 794]);
    let pages = book.sections(&plan, src.dimensions()).unwrap();
    let mut height = 0;
    let width = pages.pages()[0].layout.size.0;
    for section in pages.pages() {
        assert_eq!(section.rect.y, height);
        assert_eq!(section.rect.w, 380);
        height += section.rect.h;
        assert_eq!(section.layout.size.0, width);
        let l = section.layout;
        assert!((l.origin.1 + l.size.1 - l.paper.1 + 10. * 72. / 25.4).abs() < 0.0001);
        assert!(l.origin.1 > 28.);
    }
    assert_eq!(height, 1200);
    assert!(book.paginate(&RgbaImage::new(1, 401)).is_err());
}

#[test]
fn screenshot_sections_top_align_skip_and_round_trip() {
    use image::{Rgba, RgbaImage};
    use pico::slices::{Method, Slices};
    use std::process::Command;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pages.pdf");
    let book = Book {
        searchable: None,
        paper: Paper::Portrait,
        margin_mm: 10,
        quality: None,
    };
    let src = RgbaImage::from_fn(190, 612, |_, y| {
        Rgba(match y {
            0..277 => [180, 10, 30, 255],
            277..554 => [40, 40, 40, 255],
            554..605 => [50, 90, 190, 255],
            _ => [255, 0, 0, 0],
        })
    });
    let mut plan = Slices {
        method: Method::Height,
        length: 277,
        ..Default::default()
    };
    plan.skipped.insert(1);
    let sections = book.sections(&plan, src.dimensions()).unwrap();
    assert_eq!(sections.pages().len(), 2);
    assert_eq!(sections.pages()[1].index, 2);
    let mut progress = vec![];
    let bytes = sections
        .save(&src, None, &path, false, |i| {
            progress.push(i);
            true
        })
        .unwrap();
    assert_eq!(bytes, path.metadata().unwrap().len());
    assert_eq!(progress, [0, 1, 2]);
    let check = |n: usize, img: &RgbaImage| {
        let (w, h) = img.dimensions();
        let at = |x: u32, y: u32| img[(x * w / 210, y * h / 297)].0;
        assert_eq!(at(3, 9), [255; 4]);
        assert_eq!(
            at(16, 15),
            if n == 1 {
                [180, 10, 30, 255]
            } else {
                [50, 90, 190, 255]
            }
        );
        assert_eq!(
            at(180, 66),
            if n == 1 { [180, 10, 30, 255] } else { [255; 4] }
        );
        assert_eq!(
            at(180, 280),
            if n == 1 { [180, 10, 30, 255] } else { [255; 4] }
        );
    };
    #[cfg(target_os = "macos")]
    {
        use pico::pdf_input::{Options, Pdf};
        let pdf = Pdf::open(&path).unwrap();
        assert_eq!(pdf.count(), 2);
        for n in 1..=2 {
            let page = pdf
                .page(
                    n,
                    Options {
                        dpi: 72,
                        transparent: false,
                    },
                    false,
                )
                .unwrap();
            check(n, &page.image);
        }
    }
    if Command::new("pdftoppm").arg("-v").output().is_ok() {
        assert!(
            Command::new("pdftoppm")
                .args(["-r", "72", "-png"])
                .arg(&path)
                .arg(dir.path().join("image"))
                .status()
                .unwrap()
                .success()
        );
        for n in 1..=2 {
            check(
                n,
                &image::open(dir.path().join(format!("image-{n}.png")))
                    .unwrap()
                    .into_rgba8(),
            );
        }
    }
    let before = fs::read(&path).unwrap();
    for i in 0..=2 {
        assert!(sections.save(&src, None, &path, true, |p| p != i).is_err());
    }
    assert!(
        sections
            .save(&src, Some(&path), &path, true, |_| true)
            .is_err()
    );
    assert!(sections.save(&src, None, &path, false, |_| true).is_err());
    assert_eq!(before, fs::read(&path).unwrap());
    plan.skipped.extend([0, 2]);
    assert!(book.sections(&plan, src.dimensions()).is_err());
}

#[test]
fn reviewed_text_is_selectable_without_affecting_image_pixels() {
    use pico::{edit::Rect, ocr::Line};
    use std::process::Command;
    let src = pico::files::open(std::path::Path::new("assets/reading.svg")).unwrap();
    let book = Book {
        quality: None,
        ..Default::default()
    };
    let lines = [
        Line {
            text: "图片处理工具".into(),
            area: Rect {
                x: 80,
                y: 60,
                w: 350,
                h: 55,
            },
        },
        Line {
            text: "Pico Studio 12345".into(),
            area: Rect {
                x: 80,
                y: 196,
                w: 442,
                h: 56,
            },
        },
    ];
    let data = book.with_text(&src.pixels, &lines).unwrap();
    let plain = book.single(&src.pixels).unwrap();
    assert_eq!(book.with_text(&src.pixels, &[]).unwrap(), plain);
    assert!(!plain.windows(10).any(|w| w == b"/ToUnicode"));
    assert!(data.windows(10).any(|w| w == b"/ToUnicode"));
    #[cfg(target_os = "macos")]
    {
        use pico::pdf_input::{Options, Pdf};
        let decode = |bytes| {
            Pdf::from_data(bytes, "read.pdf".into())
                .unwrap()
                .page(
                    1,
                    Options {
                        dpi: 144,
                        transparent: false,
                    },
                    false,
                )
                .unwrap()
                .image
        };
        assert_eq!(decode(plain), decode(data.clone()));
    }
    if Command::new("pdftotext").arg("-v").output().is_ok() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("text.pdf");
        fs::write(&path, &data).unwrap();
        let read = || {
            let result = Command::new("pdftotext")
                .arg(&path)
                .arg("-")
                .output()
                .unwrap();
            assert!(result.status.success());
            assert!(result.stderr.is_empty());
            String::from_utf8(result.stdout).unwrap()
        };
        assert_eq!(
            read().split_whitespace().collect::<Vec<_>>(),
            ["图片处理工具", "Pico", "Studio", "12345"]
        );
        let text = (0x4e00..0x4e00 + 240)
            .map(|v| char::from_u32(v).unwrap())
            .collect::<String>();
        let mut blocks = vec![];
        for (i, chars) in text.chars().collect::<Vec<_>>().chunks(30).enumerate() {
            blocks.push(Line {
                area: Rect {
                    x: 0,
                    y: i as u32 * 36,
                    w: 775,
                    h: 25,
                },
                text: chars.iter().collect(),
            })
        }
        fs::write(&path, book.with_text(&src.pixels, &blocks).unwrap()).unwrap();
        assert_eq!(read().split_whitespace().collect::<String>(), text);
    }
}

#[test]
fn text_layer_uses_only_mapped_glyphs_and_valid_boxes() {
    use pico::{edit::Rect, ocr::Line};
    let src = image::RgbaImage::new(500, 100);
    let line = Line {
        area: Rect::full(src.dimensions()),
        text: "(报价) ] /OpenAction (🌀)".into(),
    };
    let book = Book::default();
    let pdf = book.with_text(&src, std::slice::from_ref(&line)).unwrap();
    assert!(!pdf.windows(11).any(|w| w == b"/OpenAction"));
    assert!(pdf.windows(8).any(|w| w == b"D83CDF00"));
    let mut invalid = line;
    invalid.area.x = u32::MAX;
    assert!(book.with_text(&src, &[invalid]).is_err());
}

#[test]
fn long_png_uses_original_rows_on_every_page_even_if_path_changes() {
    use pico::{
        files::LongPng,
        slices::{Method, Slices},
    };
    use std::io::Read;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("log.png");
    let pixel = |x, y| image::Rgb([x as u8, (y >> 8) as u8, y as u8]);
    image::RgbImage::from_fn(13, 35791, pixel)
        .save(&path)
        .unwrap();
    let png = LongPng::open(&path).unwrap();
    fs::write(&path, b"changed").unwrap();
    assert_eq!(png.preview().height(), 16384);
    let book = Book {
        quality: None,
        paper: Paper::Portrait,
        ..Default::default()
    };
    let mut cuts = Slices {
        method: Method::Height,
        length: 4200,
        breaks: vec![3371, 8123, 14209],
        ..Default::default()
    };
    let pdf = dir.path().join("long.pdf");
    for skip in [false, true] {
        if skip {
            cuts.skipped.insert(1);
        }
        let plan = book.png_sections(&cuts, &png).unwrap();
        let n = plan.pages().len();
        assert_eq!(n, if skip { 3 } else { 4 });
        let mut previous = 0;
        for page in plan.pages() {
            assert_eq!(page.rect.w, 13);
            if skip && page.index == 2 {
                assert!(page.rect.y > previous);
            } else {
                assert_eq!(page.rect.y, previous);
            }
            previous = page.rect.y + page.rect.h;
        }
        assert_eq!(previous, 35791);
        plan.save_png(&png, &pdf, true, |_| true).unwrap();
        let data = fs::read(&pdf).unwrap();
        let mut remaining = &data[..];
        for page in plan.pages() {
            let object = b"/Subtype /Image /Width 13 ";
            let offset = remaining
                .windows(object.len())
                .position(|s| s == object)
                .unwrap();
            remaining = &remaining[offset..];
            let offset = remaining.windows(7).position(|s| s == b"stream\n").unwrap() + 7;
            remaining = &remaining[offset..];
            let mut decoder = flate2::read::ZlibDecoder::new(remaining);
            let mut raw = vec![];
            decoder.read_to_end(&mut raw).unwrap();
            assert_eq!(raw.len(), 13 * 3 * page.rect.h as usize);
            for (j, row) in raw.as_chunks::<39>().0.iter().enumerate() {
                let y = page.rect.y + j as u32;
                for (x, p) in row.as_chunks::<3>().0.iter().enumerate() {
                    assert_eq!(*p, pixel(x as u32, y).0);
                }
            }
            remaining = &remaining[decoder.total_in() as usize..];
        }
        let (folder, count) = cuts.save_png_strips(&png, dir.path(), |_| true).unwrap();
        assert_eq!(count, n);
        for page in plan.pages() {
            let path = folder.join(format!("{:03}.png", page.index + 1));
            let pixels = image::open(path).unwrap().into_rgb8();
            assert_eq!(pixels.dimensions(), (13, page.rect.h));
            assert!(
                pixels
                    .enumerate_pixels()
                    .all(|(x, y, p)| *p == pixel(x, y + page.rect.y))
            );
        }
        assert!(plan.save_png(&png, &pdf, true, |i| i < 1).is_err());
        assert_eq!(data, fs::read(&pdf).unwrap());
    }
    cuts.method = Method::Grid;
    assert!(book.png_sections(&cuts, &png).is_err());
}
