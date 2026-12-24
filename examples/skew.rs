use pico::{
    files::decode,
    geometry::{BoundsMode, Warp},
    scan::skew,
};
fn main() -> anyhow::Result<()> {
    let sample = decode(include_bytes!("../tests/data/receipt.svg").to_vec(), true)?;
    for angle in [-110, -70, -34, 0, 8, 17, 56, 91, 112] {
        let src = Warp::Straighten(angle, BoundsMode::Expand).apply(&sample.pixels)?;
        let start = std::time::Instant::now();
        let result = skew(&src);
        println!(
            "input {angle} correction {result:?} {:.1} ms",
            start.elapsed().as_secs_f64() * 1000.
        );
        anyhow::ensure!(
            result.is_some_and(|n| (n + angle).abs() <= 2),
            "倾斜角误差过大"
        );
    }
    Ok(())
}
