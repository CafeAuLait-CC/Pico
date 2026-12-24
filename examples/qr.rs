#[cfg(target_os = "macos")]
fn main() -> anyhow::Result<()> {
    use pico::{edit::Rect, ocr, qr::Matrix};
    for (text, high) in [
        ("https://example.org/pico?value=5&copy=1", false),
        ("  海岬 你好\nPico 123  ", true),
    ] {
        let src = Matrix::encode(text, high)?.render(12, [35, 40, 65])?;
        let data = ocr::codes(&src.pixels, Rect::full(src.pixels.dimensions()))?;
        anyhow::ensure!(
            data.len() == 1 && data[0].text == text,
            "payload mismatch {data:?}"
        );
        println!(
            "{} px · {} bytes · verified",
            src.pixels.width(),
            text.len()
        );
    }
    Ok(())
}
#[cfg(not(target_os = "macos"))]
fn main() {}
