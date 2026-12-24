//! One local font database for both the chooser and the SVG renderer.
//! Persist only a family name. Never copy a font file into an export.
use super::FONTS;
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

pub struct Family {
    pub name: String,
    pub label: String,
    key: String,
}

pub fn valid(name: &str) -> bool {
    name.len() <= 256
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || " .-_+&()".contains(c))
}
pub(super) fn stack(name: &str) -> Cow<'static, str> {
    if name.is_empty() || !valid(name) {
        return Cow::Borrowed(FONTS);
    }
    Cow::Owned(format!("'{}', {FONTS}", super::escape(name)))
}

fn key(name: &str) -> String {
    name.split_whitespace().collect::<String>().to_lowercase()
}
impl Family {
    pub fn matches(&self, text: &str) -> bool {
        self.key.contains(&key(text))
    }
}

pub fn catalog() -> &'static [Family] {
    static FAMILIES: LazyLock<Vec<Family>> = LazyLock::new(|| {
        let mut families = BTreeMap::<String, BTreeSet<String>>::new();
        for face in crate::files::system_fonts().faces() {
            let Some((name, _)) = face.families.first() else {
                continue;
            };
            if !valid(name) || name.is_empty() || name.starts_with('.') {
                continue;
            }
            let names = families.entry(name.clone()).or_default();
            names.extend(face.families.iter().map(|(alias, _)| alias.to_owned()));
        }
        let mut result = vec![Family {
            name: String::new(),
            label: tr!("默认字体").into(),
            key: tr!("默认字体default").into(),
        }];
        let mut choices: Vec<_> = families.into_iter().collect();
        let preferred = [
            "PingFang SC",
            "Songti SC",
            "Hiragino Sans GB",
            "STHeiti",
            "Helvetica Neue",
            "Georgia",
            "Baskerville",
            "Menlo",
            "Arial",
            "Times New Roman",
            "Noto Sans CJK SC",
            "Noto Serif CJK SC",
            "DejaVu Sans",
            "DejaVu Serif",
        ];
        choices.sort_by_key(|(name, _)| {
            preferred
                .iter()
                .position(|v| v == name)
                .unwrap_or(usize::MAX)
        });
        for (name, aliases) in choices {
            let label = aliases
                .iter()
                .find(|s| s.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)))
                .unwrap_or(&name)
                .clone();
            let key = aliases.iter().map(|s| key(s)).collect::<Vec<_>>().join("|");
            result.push(Family { name, label, key });
        }
        result
    });
    &FAMILIES
}

/// usvg can switch a whole chunk to the fallback face if it covers
/// everything. Split at coverage boundaries without breaking graphemes.
/// Mixed RTL text stays in a single chunk for bidirectional reordering.
pub(super) fn runs(line: &str, name: &str, bold: bool) -> Vec<usize> {
    use unicode_segmentation::UnicodeSegmentation;
    if name.is_empty()
        || line.is_ascii()
        || !valid(name)
        || line.contains(['\u{202b}', '\u{202e}', '\u{2067}'])
        || line
            .chars()
            .any(|c| matches!(c,'\u{0590}'..='\u{08ff}'|'\u{fb1d}'..='\u{feff}'))
    {
        return vec![];
    }
    let db = crate::files::system_fonts();
    let Some(id) = db.query(&fontdb::Query {
        families: &[fontdb::Family::Name(name)],
        weight: if bold {
            fontdb::Weight::BOLD
        } else {
            fontdb::Weight::NORMAL
        },
        ..Default::default()
    }) else {
        return vec![];
    };
    db.with_face_data(id, |data, index| {
        let Ok(face) = ttf_parser::Face::parse(data, index) else {
            return vec![];
        };
        let mut cuts = vec![];
        let mut prev = None;
        for (i, g) in line.grapheme_indices(true) {
            let supported = g.chars().all(|c| face.glyph_index(c).is_some());
            if prev.is_some_and(|v| v != supported) {
                cuts.push(i);
            }
            prev = Some(supported);
        }
        cuts
    })
    .unwrap_or_default()
}
