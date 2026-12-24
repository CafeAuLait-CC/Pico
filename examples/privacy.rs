//! An offline Vision smoke test with a synthetic EAN-13. The number starts
//! with zero, so the left half uses six odd-parity patterns.
#[cfg(target_os = "macos")]
fn main() -> anyhow::Result<()> {
    use anyhow::ensure;
    use image::{Rgba, RgbaImage};
    use pico::privacy::{Kind, locate};
    let digits = [
        "0001101", "0011001", "0010011", "0111101", "0100011", "0110001", "0101111", "0111011",
        "0110111", "0001011",
    ];
    let mut code = String::from("101");
    for d in [1, 2, 3, 4, 5, 6] {
        code.push_str(digits[d]);
    }
    code.push_str("01010");
    for d in [7, 8, 9, 0, 1, 2] {
        code.extend(digits[d].chars().map(|c| if c == '1' { '0' } else { '1' }));
    }
    code.push_str("101");
    let mut image = RgbaImage::from_pixel(1080, 720, Rgba([255; 4]));
    for (i, bit) in code.bytes().enumerate() {
        if bit == b'1' {
            let start = 100 + 6 * i as u32;
            for y in 126..396 {
                for x in start..start + 6 {
                    image.put_pixel(x, y, Rgba([0, 0, 0, 255]));
                }
            }
        }
    }
    let found = locate(&image, Kind::Code)?;
    println!("barcode boxes: {found:?}");
    ensure!(
        found
            .iter()
            .any(|r| r.contains(100, 126) && r.contains(669, 395))
    );
    let codes = pico::ocr::codes(
        &image,
        pico::edit::Rect {
            x: 40,
            y: 30,
            w: 820,
            h: 460,
        },
    )?;
    ensure!(
        codes.len() == 1 && codes[0].text == "0123456789012",
        "{codes:?}"
    );
    ensure!(codes[0].area.contains(300, 240));
    println!("EAN-13 content and crop verified");
    let faces = locate(&image, Kind::Face)?;
    ensure!(faces.is_empty());
    let portrait = pico::files::raster(include_bytes!("../tests/data/portrait.svg"), None)?;
    let subjects = locate(&portrait, Kind::Face)?;
    println!("face boxes: {subjects:?}");
    ensure!(
        subjects
            .iter()
            .any(|r| r.contains(220, 225) && r.contains(220, 310))
    );
    let mut group = RgbaImage::from_pixel(1500, 620, Rgba([242, 242, 242, 255]));
    for x in [30, 530, 1030] {
        image::imageops::replace(&mut group, &portrait, x, 40);
    }
    let people = locate(&group, Kind::Face)?;
    println!("group: {people:?}");
    for x in [250, 750, 1250] {
        ensure!(
            people
                .iter()
                .any(|r| r.contains(x, 265) && r.contains(x, 350))
        );
    }
    let covered =
        pico::edit::Edit::Regions(found, pico::edit::Paint::Cover(Some([40; 3]))).apply(&image)?;
    ensure!(locate(&covered, Kind::Code)?.is_empty());
    Ok(())
}
#[cfg(not(target_os = "macos"))]
fn main() {}
