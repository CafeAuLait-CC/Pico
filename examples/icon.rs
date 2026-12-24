//! Package all ten macOS entries from Pico's own SVG using the same pipeline
//! as the editor. Each entry is rasterized at its final physical resolution.
use pico::files::{self, Export, Format};
fn main() -> anyhow::Result<()> {
    let source = files::decode(include_bytes!("../macos/icon.svg").to_vec(), true)?;
    let icon = Export {
        format: Format::Icns,
        ..Default::default()
    }
    .encode_source(&source)?;
    let path = std::env::args_os()
        .nth(1)
        .unwrap_or_else(|| "target/Pico.icns".into());
    files::save(std::path::Path::new(&path), &icon.data, true)?;
    Ok(())
}
