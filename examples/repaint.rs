//! Measure a moving SVG gradient at two document sizes on the same drawing.
use pico::{edit::Edit, files, vector::Repaint};
use std::{hint::black_box, time::Instant};
fn main() -> anyhow::Result<()> {
    let original = files::decode(include_bytes!("../tests/data/tide.svg").to_vec(), true)?;
    for scale in [1, 5] {
        let dim = (720 * scale, 520 * scale);
        let mut p = Repaint::new(&original.edited(Edit::Resize(dim, false))?)?;
        let id = p.gradients()[0].id(1).unwrap();
        let mut timings = Vec::new();
        let mut drafts = Vec::new();
        for i in 0..10 {
            let start = Instant::now();
            p.set_offset(id, 0.4 + i as f32 * 0.025);
            let page = black_box(p.render()?);
            assert_eq!(page.pixels.dimensions(), dim);
            timings.push(start.elapsed());
            let start = Instant::now();
            let small = black_box(p.preview((1440, 1040))?);
            drafts.push(start.elapsed());
            assert_eq!(
                small,
                files::raster(page.svg.as_ref().unwrap(), Some((1440, 1040)))?
            );
        }
        timings.sort_unstable();
        drafts.sort_unstable();
        println!(
            "{dim:?} full {:?} draft {:?}",
            timings[timings.len() / 2],
            drafts[drafts.len() / 2]
        );
    }
    Ok(())
}
