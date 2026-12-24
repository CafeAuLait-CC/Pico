use pico::batch::{Naming, Plan};
use std::path::Path;

#[test]
fn paths_reject_unsafe_names_and_substitute_once() {
    let input = Path::new("照片/{序号}-01.png");
    let mut n = Naming {
        pattern: "{目录} {序号} - {原名}".into(),
        first: 18,
        digits: 3,
    };
    assert_eq!(n.stem(input, 4).unwrap(), "照片 022 - {序号}-01");
    for bad in [
        "  ",
        "..",
        "../escape",
        "a/b",
        "a\\b",
        ":b",
        "a{目录",
        "未知}",
        "{非法}",
        "xx\nyy",
    ] {
        n.pattern = bad.into();
        assert!(n.stem(input, 0).is_err(), "{bad}");
    }
}

#[test]
fn custom_outputs_do_not_clobber_the_source_or_existing_files() {
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("01.png");
    image::RgbaImage::new(8, 12).save(&a).unwrap();
    let b = tmp.path().join("01-2.png");
    std::fs::write(&b, b"existing").unwrap();
    let names = Naming {
        pattern: "{序号}".into(),
        first: 0,
        digits: 2,
    };
    let result = Plan::default()
        .run_named(&a, tmp.path(), &[], None, &names, 1)
        .unwrap();
    assert_eq!(result.path, tmp.path().join("01-3.png"));
    assert_eq!(std::fs::read(&b).unwrap(), b"existing");
    assert_eq!(image::image_dimensions(&a).unwrap(), (8, 12));
}

#[test]
fn numbered_copies_publish_each_payload_once_when_writers_race() {
    use pico::files::{Format, save_numbered};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("图-Pico.png"), b"keep").unwrap();
    let sync = std::sync::Barrier::new(12);
    std::thread::scope(|s| {
        let jobs: Vec<_> = (0..12)
            .map(|index| {
                let barrier = &sync;
                s.spawn(move || {
                    let payload = vec![index as u8; 100_000];
                    barrier.wait();
                    let path = save_numbered(root, "图-Pico", Format::Png, &payload).unwrap();
                    (path, payload)
                })
            })
            .collect();
        let copies: Vec<_> = jobs.into_iter().map(|j| j.join().unwrap()).collect();
        for (path, data) in copies {
            assert_eq!(std::fs::read(path).unwrap(), data);
        }
    });
    assert_eq!(std::fs::read(root.join("图-Pico.png")).unwrap(), b"keep");
    for i in 2..=13 {
        assert!(root.join(format!("图-Pico-{i}.png")).is_file());
    }
    assert_eq!(root.read_dir().unwrap().count(), 13);
    assert!(save_numbered(root, "../bad", Format::Png, b"x").is_err());
}

#[cfg(unix)]
#[test]
fn numbered_export_skips_dangling_symlink_and_directory() {
    use pico::files::{Format, save_numbered};
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let link = dir.join("pic-Pico.png");
    let other = dir.join("should-not-create");
    std::os::unix::fs::symlink(&other, &link).unwrap();
    std::fs::create_dir(dir.join("pic-Pico-2.png")).unwrap();
    let saved = save_numbered(dir, "pic-Pico", Format::Png, b"out").unwrap();
    assert_eq!(saved, dir.join("pic-Pico-3.png"));
    assert!(link.is_symlink() && !other.exists());
}
