//! Probe local OCR on project samples and write test documents for
//! reader interoperability checks. Run in a native macOS terminal.
#[cfg(target_os = "macos")]
fn main() -> anyhow::Result<()> {
    use pico::{
        edit::Rect,
        files,
        ocr::{Language, Line},
        pdf::{Book, Paper},
        slices::{Method, Slices},
    };
    let root = std::path::Path::new("target/pdf-check");
    std::fs::create_dir_all(root)?;
    let input = [
        std::path::PathBuf::from("assets/reading.svg"),
        "tests/data/receipt.svg".into(),
    ];
    let book = Book {
        searchable: Some(Language::Chinese),
        paper: Paper::Auto,
        margin_mm: 10,
        quality: None,
    };
    let src = files::open(&input[0])?;
    let pdf = book.single(&src.pixels)?;
    std::fs::write(root.join("single.pdf"), pdf)?;
    book.save(&input, &root.join("album.pdf"), true, |_| true)?;
    let plan = Slices {
        method: Method::Height,
        length: 160,
        ..Default::default()
    };
    book.sections(&plan, src.pixels.dimensions())?.save(
        &src.pixels,
        None,
        &root.join("pages.pdf"),
        true,
        |_| true,
    )?;
    let lines = [
        Line {
            text: "图片处理工具".into(),
            area: Rect {
                x: 80,
                y: 64,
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
    std::fs::write(
        root.join("review.pdf"),
        book.with_text(&src.pixels, &lines)?,
    )?;
    let long = (0..14)
        .map(|row| Line {
            area: Rect {
                x: 20,
                y: row * 21,
                w: 730,
                h: 20,
            },
            text: (0..32)
                .map(|col| char::from_u32(0x4e00 + row * 32 + col).unwrap())
                .collect(),
        })
        .collect::<Vec<_>>();
    std::fs::write(root.join("long.pdf"), book.with_text(&src.pixels, &long)?)?;
    let plain = Book {
        searchable: None,
        ..book
    };
    std::fs::write(root.join("plain.pdf"), plain.single(&src.pixels)?)?;
    for name in ["single", "album", "pages", "review"] {
        let path = root.join(format!("{name}.pdf"));
        let text = std::process::Command::new("pdftotext")
            .arg(&path)
            .arg("-")
            .output()?;
        let value = String::from_utf8(text.stdout)?;
        println!("{name}: {value:?}");
        anyhow::ensure!(text.status.success() && value.contains("图片") && value.contains("12345"));
    }
    Ok(())
}
#[cfg(not(target_os = "macos"))]
fn main() {}
