#[cfg(target_os = "macos")]
fn main() -> anyhow::Result<()> {
    let src = pico::files::decode(include_bytes!("../assets/cape.svg").to_vec(), true)?;
    let bg = pico::subject::background(&src.pixels)?;
    let n = bg.iter().filter(|v| **v < 128).count();
    println!("foreground: {n}/{}", bg.len());
    let bytes = pico::batch::Plan {
        background: pico::batch::Background::Subject,
        trim: true,
        ..Default::default()
    }
    .convert(std::path::Path::new("assets/cape.svg"))?;
    let trimmed = pico::files::decode(bytes, false)?;
    anyhow::ensure!(
        trimmed.pixels.width() < src.pixels.width() && trimmed.pixels.pixels().any(|p| p[3] == 0)
    );
    println!("trimmed: {:?}", trimmed.pixels.dimensions());
    let key = pico::mask::Key {
        defocus: Some(pico::mask::Defocus {
            blur: 12,
            desaturate: 100,
            ev: -2,
        }),
        ..Default::default()
    };
    let plan = pico::batch::Plan {
        background: pico::batch::Background::Detect(key),
        ..Default::default()
    };
    let batch = plan.process(std::path::Path::new("assets/cape.svg"), &[], None)?;
    anyhow::ensure!(batch.pixels.dimensions() == src.pixels.dimensions());
    let mut gray = 0;
    let mut color = 0;
    for (p, q) in batch.pixels.pixels().zip(src.pixels.pixels()) {
        anyhow::ensure!(p[3] == q[3]);
        if q[0].abs_diff(q[2]) > 50 {
            if p[0] == p[1] && p[1] == p[2] {
                gray += 1;
            }
            if p == q {
                color += 1;
            }
        }
    }
    println!("background desaturated {gray}, foreground unchanged {color}");
    anyhow::ensure!(gray > 5000 && color > 500);
    let shifted = pico::batch::Adjustment::capture(
        &pico::edit::Edit::Transform(pico::edit::Transform::FlipH),
        src.pixels.dimensions(),
    )
    .unwrap();
    let mirrored = plan.process(std::path::Path::new("assets/cape.svg"), &[shifted], None)?;
    let red = |img: &image::RgbaImage| {
        img.enumerate_pixels()
            .filter(|(_, _, p)| p[0].saturating_sub(p[2]) > 120)
            .map(|(x, _, _)| x as u64)
            .collect::<Vec<_>>()
    };
    let centroid = |v: Vec<u64>| v.iter().sum::<u64>() / v.len().max(1) as u64;
    let x = centroid(red(&batch.pixels));
    let y = centroid(red(&mirrored.pixels));
    println!("subject x {x}, mirrored x {y}");
    anyhow::ensure!(x > 800 && y > 0 && y < 640);

    Ok(())
}
#[cfg(not(target_os = "macos"))]
fn main() {}
