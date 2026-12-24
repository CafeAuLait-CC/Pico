//! Compare SVG size and accuracy on project-owned artwork. No external files.
use pico::files::{Contour::*, Trace, raster};
use std::time::Instant;
fn main() -> anyhow::Result<()> {
    for (name, bytes, size) in [
        (
            "cape",
            include_bytes!("../assets/cape.svg").as_slice(),
            (720, 540),
        ),
        (
            "beacon",
            include_bytes!("../assets/beacon.svg").as_slice(),
            (256, 256),
        ),
        (
            "portrait",
            include_bytes!("../tests/data/portrait.svg").as_slice(),
            (384, 384),
        ),
    ] {
        let src = raster(bytes, Some(size))?;
        let mut cache = Default::default();
        Trace::default().run_cached(&src, &mut cache)?;
        for contour in [Smooth, Compact, Polygon, Pixel] {
            let trace = Trace {
                contour,
                ..Default::default()
            };
            let timer = Instant::now();
            let data = trace.run(&src)?;
            let elapsed = timer.elapsed();
            let timer = Instant::now();
            let warmed = trace.run_cached(&src, &mut cache)?;
            let cached = timer.elapsed().as_secs_f64() * 1000.;
            assert_eq!(warmed, data);
            let dst = raster(&data, None)?;
            assert_eq!(src.dimensions(), dst.dimensions());
            let mut color = 0.;
            let mut alpha = 0.;
            for (p, q) in src.pixels().zip(dst.pixels()) {
                let a = f64::from(p[3]);
                let b = f64::from(q[3]);
                for i in 0..3 {
                    color += (a * f64::from(p[i]) - b * f64::from(q[i])).abs() / 255.;
                }
                alpha += (a - b).abs();
            }
            let count = f64::from(src.width() * src.height());
            println!(
                "{name:10} {contour:10?} {:8} B {:6.1} ms cached {cached:5.1} ms  premultiplied MAE {:5.2}  alpha MAE {:5.2}",
                data.len(),
                elapsed.as_secs_f64() * 1000.,
                color / (count * 3.),
                alpha / count
            );
        }
    }
    Ok(())
}
