//! Compare two directories of corresponding PNG exports without modifying them.
use anyhow::{Context, Result};
use pico::{compare::Comparison, files};
fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let old = args.next().context("需要第一组 PNG 文件夹路径")?;
    let new = args.next().context("需要第二组 PNG 文件夹路径")?;
    for path in std::fs::read_dir(old)? {
        let path = path?.path();
        if path
            .extension()
            .is_none_or(|ext| !ext.eq_ignore_ascii_case("png"))
        {
            continue;
        }
        let name = path.file_name().context("文件名无效")?;
        let file = std::path::Path::new(&new).join(name);
        let a = files::open(&path)?;
        let b = files::open(&file)?;
        let map = Comparison::new(&a.pixels, b)?;
        let stats = map.above(0);
        println!(
            "{}  {:?} → {:?}  变化 {}  最大 {}  {:?}",
            name.to_string_lossy(),
            a.pixels.dimensions(),
            map.native,
            stats.count,
            map.maximum,
            stats.bounds
        );
    }
    Ok(())
}
