//! Local Vision integration smoke test using a synthetic trapezoidal page.
#[cfg(target_os = "macos")]
fn main() -> anyhow::Result<()> {
    let corners = [(220, 69), (647, 95), (710, 680), (160, 720)];
    let project = pico::geometry::Homography::checked(corners, (900, 800)).unwrap();
    let mut xml = String::from(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="900" height="800">
    <rect width="900" height="800" fill="dimgray"/>
    <defs><linearGradient id="paper"><stop stop-color="silver"/><stop offset="1" stop-color="white"/></linearGradient></defs>
    <path fill="url(#paper)" d="M220 69 L647 95 L710 680 L160 720Z"/>"#,
    );
    for j in 0..17 {
        let y = 0.22 + (j as f64 - 1.) * 0.045;
        let (left, right, y, color, width) = if j == 0 {
            (0.28, 0.72, 0.12, "black", 16)
        } else {
            (0.12, if j % 4 == 0 { 0.6 } else { 0.88 }, y, "gray", 4)
        };
        let (x0, y0) = project.at(left, y);
        let (x1, y1) = project.at(right, y);
        xml.push_str(&format!(
            r#"<path d="M{x0} {y0} L{x1} {y1}" stroke="{color}" stroke-width="{width}"/>"#
        ));
    }
    xml.push_str("</svg>");
    if std::env::args().any(|arg| arg == "--fixture") {
        std::fs::write("target/page.svg", xml.as_bytes())?;
        return Ok(());
    }
    let src = pico::files::raster(xml.as_bytes(), None)?;
    let q = pico::subject::page(&src)?;
    println!("{q:?}");
    for ((x, y), (x0, y0)) in q.into_iter().zip(corners) {
        anyhow::ensure!(
            x.abs_diff(x0) < 45 && y.abs_diff(y0) < 45,
            "文档角点超出测试误差"
        );
    }
    Ok(())
}
#[cfg(not(target_os = "macos"))]
fn main() {}
