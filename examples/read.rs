#[cfg(target_os = "macos")]
fn main() -> anyhow::Result<()> {
    use pico::{
        edit::Rect,
        ocr::{Language, recognize},
    };
    let svg = include_bytes!("../assets/reading.svg");
    let page = pico::files::raster(svg, None)?;
    let lines = recognize(
        &page,
        Rect::full(page.dimensions()),
        Language::Chinese,
        true,
    )?;
    for line in &lines {
        println!("{}  {:?}", line.text, line.area);
    }
    anyhow::ensure!(
        lines.iter().any(|l| l.text.contains("图片"))
            && lines.iter().any(|l| l.text.contains("12345"))
    );
    let lower = Rect {
        x: 40,
        y: 165,
        w: 720,
        h: 120,
    };
    let selected = recognize(&page, lower, Language::English, false)?;
    anyhow::ensure!(
        selected.iter().any(|l| l.text.contains("12345"))
            && selected
                .iter()
                .all(|l| l.area.y >= lower.y && !l.text.contains("图片"))
    );
    let table = pico::files::raster(include_bytes!("../tests/data/inventory.svg"), None)?;
    let items = recognize(
        &table,
        Rect::full(table.dimensions()),
        Language::Chinese,
        false,
    )?;
    let grid = pico::ocr::Table::new(&items)?;
    println!("{}", grid.text());
    anyhow::ensure!(grid.rows().len() == 8 && grid.columns() == 4);
    anyhow::ensure!(grid.rows()[4][2].is_empty() && grid.rows()[4][3] == "24");
    Ok(())
}
#[cfg(not(target_os = "macos"))]
fn main() {}
