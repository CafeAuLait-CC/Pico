// The locale applies to the entire process, including background tasks.
// Exercise both languages in a separate integration-test executable.
use pico::{batch::Naming, document::Document, edit::Edit, files, i18n::set_english};
use std::path::Path;

#[test]
fn switch_with_open_document_and_existing_presets() {
    let source = files::decode(include_bytes!("../assets/summit.svg").to_vec(), true).unwrap();
    let mut doc = Document::new(None, "风景.svg".into(), source);
    let op = Edit::Resize((32, 24), false);
    doc.apply_edit(doc.current.image.edited(op.clone()).unwrap(), &op);
    assert_eq!(doc.current.label(), "调整尺寸");
    let path = Path::new("冬季/风景.svg");
    let old = Naming::default();
    set_english(true);
    assert_eq!(doc.name, "风景.svg");
    assert_eq!(doc.current.label(), "Resize");
    assert_eq!(doc.past[0].label(), "Original");
    assert_eq!(old.stem(path, 0).unwrap(), "风景-Pico");
    assert_eq!(Naming::default().pattern, "{name}-Pico");
    assert!(
        pico::edit::check_size((0, 1))
            .unwrap_err()
            .to_string()
            .contains("64 MP")
    );
    let preset = Naming {
        pattern: "{folder}-{index}-{name}".into(),
        ..Default::default()
    };
    set_english(false);
    assert_eq!(preset.stem(path, 0).unwrap(), "冬季-001-风景");
    assert!(doc.undo());
    assert_eq!(doc.current.label(), "原图");
}
