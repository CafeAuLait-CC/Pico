//! Small copies for navigation, layout or explicit import. Keep source dimensions
//! separate so a preview can never become a full-resolution document.
use super::*;
mod rows;
pub use rows::LongPng;

pub struct Thumbnail {
    pub original: (u32, u32),
    pub pixels: RgbaImage,
}
fn fit((w, h): (u32, u32), edge: u32) -> (u32, u32) {
    let base = w.max(h);
    let target = base.min(edge);
    (
        crate::collage::scaled(w, target, base),
        crate::collage::scaled(h, target, base),
    )
}

pub fn thumbnail(path: &Path, edge: u32) -> Result<Thumbnail> {
    load(path, edge, false)
}
/// Explicit small-copy import only. The full-resolution input may be
/// larger than any editable image and must never enter the layout path.
pub fn reduced(path: &Path, edge: u32) -> Result<Thumbnail> {
    load(path, edge, true)
}
pub(crate) fn check_preview_size((w, h): (u32, u32), reduced: bool) -> Result<()> {
    if !reduced {
        return check_size((w, h));
    }
    ensure!(
        (1..=65535).contains(&w)
            && (1..=65535).contains(&h)
            && u64::from(w) * u64::from(h) <= 256_000_000,
        tr!("原图单边最多 65535 像素，总像素最多 2.56 亿")
    );
    Ok(())
}
fn load(path: &Path, edge: u32, reduced: bool) -> Result<Thumbnail> {
    ensure!((1..=4096).contains(&edge), tr!("缩略图尺寸无效"));
    if svg_path(path) {
        let bytes = read_bytes(path, 32)?;
        let tree = svg_tree(&bytes)?;
        let size = tree.size();
        let original = (
            size.width().round().max(1.) as u32,
            size.height().round().max(1.) as u32,
        );
        check_preview_size(original, reduced)?;
        return Ok(Thumbnail {
            original,
            pixels: render_tree(&tree, Some(fit(original, edge)), None)?,
        });
    }
    let header = signature(path)?;
    if header.starts_with(b"\x89PNG\r\n\x1a\n")
        && let Some(thumb) = rows::png_copy(path, edge, reduced)?
    {
        return Ok(thumb);
    }
    #[cfg(target_os = "macos")]
    if (header.starts_with(&[255, 216, 255]) || super::heif(&header))
        && let Ok(thumb) = crate::apple::thumbnail(path, edge, reduced)
    {
        return Ok(thumb);
    }
    let src = open(path)?;
    let original = src.pixels.dimensions();
    let size = fit(original, edge);
    let pixels = if original == size {
        Arc::unwrap_or_clone(src.pixels)
    } else {
        crate::edit::resize(&src.pixels, size, false)?
    };
    Ok(Thumbnail { original, pixels })
}

// Never hand arbitrary vector markup or document data to a second parser.
fn signature(path: &Path) -> Result<[u8; 12]> {
    use std::io::Read;
    let m = path.metadata()?;
    ensure!(
        m.is_file() && m.len() <= 256 << 20,
        tr!("请选择不超过 256 MB 的图片")
    );
    let mut h = [0; 12];
    if std::fs::File::open(path)?.read_exact(&mut h).is_err() {
        return Ok([0; 12]);
    }
    Ok(h)
}
