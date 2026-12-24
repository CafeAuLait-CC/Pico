use pico::{
    markup::{Mark, Shape},
    stamp::Stamp,
};
fn main() {
    for text in [
        "Pico 1 / 11",
        "海岬",
        "海岬 Pico 1 / 11",
        "Pico 1 / 11 海岬",
    ] {
        for name in ["", "Menlo", "Helvetica Neue", "Songti SC", "Georgia"] {
            let s = Stamp {
                text: text.into(),
                family: name.into(),
                ..Default::default()
            }
            .prepared()
            .unwrap()
            .logo
            .unwrap();
            let mut mark = Mark::new((1500, 340));
            mark.family = name.into();
            mark.shape = Shape::Text;
            mark.size = 72;
            mark.label = text.into();
            mark.points.push((10, 8));
            let m = mark.apply(&image::RgbaImage::new(1500, 340)).unwrap();
            println!(
                "{text:<17} {name:<15} {:?} {} {}",
                s.dimensions(),
                crc32fast::hash(&s),
                crc32fast::hash(&m)
            );
        }
    }
}
