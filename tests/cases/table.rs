use pico::{
    edit::Rect,
    ocr::{Line, Table},
};
fn cell(x: u32, y: u32, s: &str) -> Line {
    Line {
        area: Rect { x, y, w: 18, h: 10 },
        text: s.into(),
    }
}

#[test]
fn columns_tolerate_baselines_and_missing_entries() {
    let items = [
        cell(1, 2, "甲"),
        cell(0, 20, "乙"),
        cell(1, 40, "丙"),
        cell(32, 0, "4"),
        cell(32, 41, "9"),
        cell(62, 1, "5"),
        cell(62, 22, "7"),
        cell(62, 42, "8"),
    ];
    let mut t = Table::new(&items).unwrap();
    assert_eq!(t.text(), "甲\t4\t5\n乙\t\t7\n丙\t9\t8");
    assert_eq!(t.columns(), 3);
    let x = t.cuts(false)[0];
    assert_eq!(t.toggle(false, x + 1, 2).unwrap(), x);
    assert_eq!(t.text(), "甲 4\t5\n乙\t7\n丙 9\t8");
    let y = t.cuts(true)[0];
    t.toggle(true, y, 0).unwrap();
    assert_eq!(t.text(), "甲 4 乙\t5 7\n丙 9\t8");
    t.toggle(false, x, 0).unwrap();
    assert_eq!(t.text(), "甲 乙\t4\t5 7\n丙\t9\t8");
    assert!(t.toggle(true, 100, 0).is_err());
}

#[test]
fn tsv_protects_formula_prefixes_and_preserves_signed_numbers() {
    let items = [
        cell(1, 2, "\u{200b} \u{feff}=1+1"),
        cell(33, 2, "@A\t\nB"),
        cell(1, 20, "-3.5"),
        cell(33, 20, "+42"),
    ];
    let t = Table::new(&items).unwrap();
    assert_eq!(t.text(), "'\u{200b} \u{feff}=1+1\t'@A B\n-3.5\t+42");
}

#[test]
fn too_many_cuts_or_invalid_bounds_are_rejected() {
    assert!(Table::new(&[]).is_err());
    assert!(Table::new(&[cell(u32::MAX, 3, "X")]).is_err());
    let many: Vec<_> = (0..65).map(|i| cell(30 * i, 1, "x")).collect();
    assert!(Table::new(&many).is_err());
    let mut t = Table::new(&many[..64]).unwrap();
    assert!(t.toggle(false, 6, 0).is_err());
}

#[test]
fn corrections_follow_new_separators_and_snapshot_restores_both() {
    let mut t = Table::new(&[cell(0, 0, "A"), cell(40, 0, "B"), cell(40, 20, "D")]).unwrap();
    let state = t.snapshot();
    assert_eq!(t.text(), "A\tB\n\tD");
    assert!(t.correct(1, 0, " C\r\n").unwrap());
    assert!(t.correct(0, 0, "").unwrap());
    assert!(!t.correct(1, 0, "C").unwrap());
    assert!(t.correct(2, 0, "X").is_err());
    assert!(t.correct(1, 0, &"X".repeat(513)).is_err());
    t.toggle(false, t.cuts(false)[0], 0).unwrap();
    assert_eq!(t.text(), "B\nC D");
    t.restore(state);
    assert_eq!(t.text(), "A\tB\n\tD");
}
