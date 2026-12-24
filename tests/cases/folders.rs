use pico::batch::{expand, folders::scan};
use std::{
    fs,
    sync::atomic::{AtomicBool, Ordering},
};
#[test]
fn natural_order_preorder_skip_hidden_and_overlapping_roots() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("album");
    let files = [
        "page2.png",
        "page10.png",
        "set2/1.svg",
        "set2/sub/1.SVGZ",
        "set10/1.webp",
    ];
    for f in files
        .into_iter()
        .chain(["set3/file.txt", ".hidden/1.svg", "set2/.ignore.png"])
    {
        let path = root.join(f);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, []).unwrap();
    }
    assert_eq!(
        expand(vec![root.clone()]).files,
        files[..2].iter().map(|s| root.join(s)).collect::<Vec<_>>()
    );
    let tree = scan(
        vec![root.clone(), root.join("set2")],
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    assert!(tree.errors.is_empty());
    assert_eq!(tree.items.len(), 5);
    for ((file, folder), f) in tree.items.iter().zip(files) {
        assert_eq!(file, &root.join(f));
        assert_eq!(
            folder.relative(),
            file.parent().unwrap().strip_prefix(tmp.path()).unwrap()
        );
    }
}
#[test]
fn cancellation_abandons_the_whole_scan() {
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir(tmp.path().join("child")).unwrap();
    fs::write(tmp.path().join("pic.jpg"), []).unwrap();
    let stop = AtomicBool::new(false);
    assert!(
        scan(vec![tmp.path().to_owned()], &stop, |n| {
            assert_eq!(n, 1);
            stop.store(true, Ordering::Relaxed)
        })
        .is_none()
    );
}
#[test]
#[cfg(unix)]
fn symlinks_in_inputs_and_outputs_are_not_followed() {
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("gallery");
    let outside = tmp.path().join("outside");
    let dest = tmp.path().join("dest");
    for dir in [root.join("A/B"), outside.clone(), dest.clone()] {
        fs::create_dir_all(dir).unwrap();
    }
    fs::write(outside.join("hidden.jpg"), []).unwrap();
    fs::write(root.join("A/B/1.png"), []).unwrap();
    symlink(&outside, root.join("linked")).unwrap();
    symlink(&root, root.join("loop")).unwrap();
    symlink(outside.join("hidden.jpg"), root.join("link.jpg")).unwrap();
    let tree = scan(
        vec![root.clone(), root.join("linked")],
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    assert_eq!(tree.items.len(), 1);
    assert_eq!(tree.errors.len(), 1);
    let (_, folder) = &tree.items[0];
    symlink(&outside, dest.join("gallery")).unwrap();
    assert!(folder.prepare(&dest).is_err());
    assert!(!outside.join("A").exists());
    let other = tempfile::tempdir().unwrap();
    let path = folder.prepare(other.path()).unwrap();
    assert_eq!(path, other.path().join("gallery/A/B"));
    assert_eq!(folder.prepare(other.path()).unwrap(), path);
    assert!(path.is_dir());
}
