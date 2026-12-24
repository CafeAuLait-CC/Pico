use pico::batch::duplicates::scan;
use std::{
    fs,
    sync::atomic::{AtomicBool, Ordering},
};

#[test]
fn queue_order_is_preserved_and_only_exact_matches_count() {
    let dir = tempfile::tempdir().unwrap();
    let mut paths = [
        "b", "a", "b2", "b3", "a2", "other", "empty", "missing", "sub",
    ]
    .map(|p| dir.path().join(p))
    .to_vec();
    let mut bytes = vec![66u8; 131073];
    for i in [0, 2, 3] {
        fs::write(&paths[i], &bytes).unwrap()
    }
    *bytes.last_mut().unwrap() = 12;
    for i in [1, 4] {
        fs::write(&paths[i], &bytes).unwrap()
    }
    bytes[65536] = 7;
    fs::write(&paths[5], bytes).unwrap();
    fs::write(&paths[6], []).unwrap();
    fs::create_dir(&paths[8]).unwrap();
    let next = paths[8].join("a");
    fs::copy(&paths[0], &next).unwrap();
    paths.push(next);
    #[cfg(unix)]
    {
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&paths[0], &link).unwrap();
        paths.push(link)
    }
    let cancel = AtomicBool::new(false);
    let result = scan(&paths, &cancel, |_| {}).unwrap();
    assert_eq!(result.groups, [vec![0, 2, 3, 9], vec![1, 4]]);
    assert_eq!(&result.skipped[..3], &[6, 7, 8]);
    #[cfg(unix)]
    assert!(result.skipped.contains(&10));
    assert!(
        scan(&paths, &cancel, |i| if i == 4 {
            cancel.store(true, Ordering::Relaxed)
        })
        .is_none()
    );
}

#[test]
fn similar_stills_survive_resizing_and_compression_but_not_new_content() {
    use image::{Rgba, RgbaImage};
    use pico::{animation::Animation, batch::similar};
    let dir = tempfile::tempdir().unwrap();
    let paths = [
        "one.png",
        "web.jpg",
        "mini.png",
        "edit.png",
        "alpha.png",
        "hidden.png",
        "blank.png",
        "blank2.png",
        "tall.png",
        "movie.gif",
        "bad.png",
        "missing.png",
    ]
    .map(|s| dir.path().join(s));
    let image = RgbaImage::from_fn(512, 384, |x, y| {
        Rgba([
            (x / 3) as u8,
            (y / 2) as u8,
            if (x / 64).is_multiple_of(2) { 120 } else { 240 },
            255,
        ])
    });
    image.save(&paths[0]).unwrap();
    image::DynamicImage::from(image.clone())
        .to_rgb8()
        .save(&paths[1])
        .unwrap();
    pico::edit::resize(&image, (128, 96), false)
        .unwrap()
        .save(&paths[2])
        .unwrap();
    let mut changed = image.clone();
    for x in 40..88 {
        for y in 90..115 {
            changed[(x, y)] = Rgba([0, 0, 0, 255])
        }
    }
    changed.save(&paths[3]).unwrap();
    for (i, c) in [(4, 0), (5, 230)] {
        let mut t = image.clone();
        for p in t.pixels_mut().take(512 * 48) {
            *p = Rgba([c, c, c, 0])
        }
        t.save(&paths[i]).unwrap();
    }
    RgbaImage::from_pixel(32, 32, Rgba([180; 4]))
        .save(&paths[6])
        .unwrap();
    RgbaImage::from_pixel(32, 32, Rgba([185; 4]))
        .save(&paths[7])
        .unwrap();
    pico::edit::resize(&image, (128, 110), false)
        .unwrap()
        .save(&paths[8])
        .unwrap();
    Animation::default()
        .save(&paths[0..2], &paths[9], false, |_| true)
        .unwrap();
    fs::write(&paths[10], b"broken").unwrap();
    let cancel = AtomicBool::new(false);
    let found = similar::scan(&paths, &cancel, |_| {}).unwrap();
    assert_eq!(found.scan.groups, [vec![0, 1, 2], vec![4, 5]]);
    assert_eq!(found.scan.skipped, [9, 10, 11]);
    assert_eq!(found.files[2].unwrap().size, (128, 96));
    assert_eq!(
        found.files[1].unwrap().bytes,
        paths[1].metadata().unwrap().len()
    );
    assert!(
        similar::scan(&paths, &cancel, |i| if i == 2 {
            cancel.store(true, Ordering::Relaxed)
        })
        .is_none()
    );
}

#[test]
fn similar_is_not_transitive() {
    use image::{Rgba, RgbaImage};
    let d = tempfile::tempdir().unwrap();
    let paths = [0, 5, 10].map(|delta| {
        let p = d.path().join(format!("{delta}.png"));
        RgbaImage::from_fn(32, 32, |x, _| Rgba([40 + delta + x as u8, 70, 10, 255]))
            .save(&p)
            .unwrap();
        p
    });
    let result = pico::batch::similar::scan(&paths, &AtomicBool::new(false), |_| {}).unwrap();
    assert_eq!(result.scan.groups, [vec![0, 1]]);
}
