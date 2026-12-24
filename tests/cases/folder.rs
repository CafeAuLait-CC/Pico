use pico::batch::{expand, name_order};
use std::{fs, path::Path};

#[test]
fn numeric_names_sort_naturally() {
    let mut files = [
        "页010.png",
        "页2.png",
        "页100000000000000000000001.png",
        "页02.png",
        "页10.png",
        "页9.png",
        "页1.png",
    ];
    files.sort_by(|a, b| name_order(Path::new(a), Path::new(b)));
    assert_eq!(
        files,
        [
            "页1.png",
            "页2.png",
            "页02.png",
            "页9.png",
            "页10.png",
            "页010.png",
            "页100000000000000000000001.png"
        ]
    );
}
#[test]
fn only_direct_visible_files_are_added() {
    let dir = tempfile::tempdir().unwrap();
    let f = |s: &str| dir.path().join(s);
    fs::create_dir(f("nested.png")).unwrap();
    for path in [
        "nested.png/a.jpg",
        ".private.png",
        "test.txt",
        "IMG10.JPG",
        "IMG2.png",
        "IMG1.svg",
    ] {
        fs::write(f(path), b"").unwrap();
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(f("IMG2.png"), f("link.jpg")).unwrap();
    let input = expand(vec![dir.path().into(), f("special")]);
    assert!(input.errors.is_empty());
    assert_eq!(
        input.files,
        [f("IMG1.svg"), f("IMG2.png"), f("IMG10.JPG"), f("special")]
    );
}
