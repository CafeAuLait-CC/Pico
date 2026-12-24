//! Conservative whole-line shortcuts for selecting recognized text. A hit
//! only adds a selection. It never modifies the source or exports by itself.
use super::Line;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Find {
    Keyword,
    At,
    Link,
    Digits,
}

fn normalized(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            '！'..='～' => char::from_u32(c as u32 - 0xfee0).unwrap(),
            '。' => '.',
            _ => c,
        })
        .flat_map(char::to_lowercase)
        .collect()
}
fn long_number(s: &str) -> bool {
    let mut n = 0;
    for c in s.chars() {
        match c {
            '0'..='9' => n += 1,
            '-' | '−' | '–' | '—' | '(' | ')' | '.' | '*' | '•' => continue,
            _ => n = 0,
        }
        if n >= 6 {
            return true;
        }
    }
    false
}
impl Find {
    pub fn indices(self, lines: &[Line], keyword: &str) -> Vec<usize> {
        let q = normalized(keyword);
        if self == Self::Keyword && q.is_empty() {
            return vec![];
        }
        lines
            .iter()
            .enumerate()
            .filter_map(|(i, line)| {
                let s = normalized(&line.text);
                let hit = match self {
                    Self::Keyword => s.contains(&q),
                    Self::At => s.contains('@'),
                    Self::Link => s.contains("://") || s.contains("www."),
                    Self::Digits => long_number(&s),
                };
                hit.then_some(i)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn find_handles_spaced_text_and_fullwidth_characters() {
        let lines = [
            "序号：１２ 34－５６",
            "１２３ × 456",
            "通知 ticket＠example.org",
            "ＨＴＴＰＳ ： ／／example.org",
            "wWw．example.org",
            "Pico 试 用版",
            "电话 (+86) 100-0000-0000",
        ]
        .map(|text| Line {
            area: crate::edit::Rect::full((1, 1)),
            text: text.into(),
        });
        assert_eq!(Find::Digits.indices(&lines, ""), [0, 6]);
        assert_eq!(Find::At.indices(&lines, ""), [2]);
        assert_eq!(Find::Link.indices(&lines, ""), [3, 4]);
        assert_eq!(Find::Keyword.indices(&lines, " PＩＣＯ试用 "), [5]);
        assert_eq!(Find::Keyword.indices(&lines, "example."), [2, 3, 4]);
        assert!(Find::Keyword.indices(&lines, "   ").is_empty());
    }
}
