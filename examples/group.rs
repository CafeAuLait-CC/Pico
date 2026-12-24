#[cfg(target_os = "macos")]
fn main() -> anyhow::Result<()> {
    use image::{Rgba, RgbaImage, imageops};
    use pico::subject::Subjects;
    use std::time::Instant;
    let portrait = pico::files::raster(include_bytes!("../tests/data/portrait.svg"), None)?;
    let mut group = RgbaImage::from_pixel(1120, 780, Rgba([200, 214, 225, 255]));
    for x in [65, 615] {
        imageops::replace(&mut group, &portrait, x, 240);
    }
    let start = Instant::now();
    let parts = Subjects::detect(&group)?;
    println!("{} instances in {:?}", parts.count(), start.elapsed());
    let a = parts.hit(285, 500);
    let b = parts.hit(835, 500);
    println!("left {a:?} right {b:?}");
    anyhow::ensure!(a.is_some() && b.is_some() && a != b);
    let left = parts.background(1 << a.unwrap())?;
    let right = parts.background(1 << b.unwrap())?;
    anyhow::ensure!(left[(285, 500)][0] < 40 && left[(835, 500)][0] > 210);
    anyhow::ensure!(right[(835, 500)][0] < 40 && right[(285, 500)][0] > 210);
    anyhow::ensure!(std::sync::Arc::ptr_eq(
        &parts.all,
        &parts.background(parts.full())?
    ));
    let root = tempfile::tempdir()?;
    let (folder, n) = parts.save(
        &group,
        parts.full(),
        Default::default(),
        root.path(),
        "test.png",
    )?;
    anyhow::ensure!(n == 2);
    for i in 1..=n {
        let png = image::open(folder.join(format!("{i:02}.png")))?.into_rgba8();
        println!("PNG {i} {:?}", png.dimensions());
        anyhow::ensure!(png.width() < 600 && png.height() < 700);
        anyhow::ensure!(png.pixels().all(|p| p[3] > 0 || p.0 == [0; 4]));
        anyhow::ensure!(png.pixels().any(|p| p[3] == 255));
    }
    let (next, _) = parts.save(&group, 2, Default::default(), root.path(), "test.png")?;
    anyhow::ensure!(
        next != folder && !next.join("01.png").exists() && next.join("02.png").is_file()
    );
    Ok(())
}
#[cfg(not(target_os = "macos"))]
fn main() {}
