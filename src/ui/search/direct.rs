//! Short, deterministic commands entered into the tool finder. Every
//! command opens an editable preview, never a file chooser or a save job.
use super::*;
use crate::controls::{hex, parse_hex};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Direct {
    Fit(Sizing),
    Width(u32),
    Height(u32),
    Percent(u32),
    Recolor(Color, Option<Color>),
    Point(Color, Option<Color>, u32, u32),
    Limit(Format, u32),
}
pub(super) struct Choice {
    pub action: Direct,
    pub title: String,
    pub detail: &'static str,
}
fn amount(s: &str, max: u32) -> Option<u32> {
    let n = s.parse().ok()?;
    ((1..=max).contains(&n) && s.bytes().all(|b| b.is_ascii_digit())).then_some(n)
}

pub(super) fn choices(query: &str) -> Vec<Choice> {
    let mut out = vec![];
    let mut push = |action, title, detail| {
        out.push(Choice {
            action,
            title,
            detail,
        })
    };
    let q = query
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            '！'..='～' => char::from_u32(c as u32 - 0xfee0).unwrap(),
            '×' | '✕' => 'x',
            '→' => '>',
            _ => c,
        })
        .collect::<String>()
        .to_ascii_lowercase()
        .replace("->", ">");
    if let Some((a, b)) = q.split_once('>')
        && let Some(a) = parse_hex(a)
    {
        let from = hex(a);
        if matches!(b, "透明" | "transparent" | "clear") {
            push(
                Direct::Recolor(a, None),
                trf!("#{from} → 透明"),
                tr!("移除全图匹配色，可调整范围"),
            );
        } else if let Some(b) = parse_hex(b) {
            push(
                Direct::Recolor(a, Some(b)),
                format!("#{from} → #{}", hex(b)),
                tr!("全图精确替换，可调整容差"),
            );
        }
        return out;
    }
    for (prefix, format, name, detail) in [
        ("jpg", Format::Jpeg, "JPEG", tr!("调整照片质量，保留尺寸")),
        ("jpeg", Format::Jpeg, "JPEG", tr!("调整照片质量，保留尺寸")),
        ("webp", Format::WebP, "WebP", tr!("有损压缩，保留尺寸")),
        ("png", Format::Png, "PNG", tr!("索引色压缩，保留尺寸")),
    ] {
        if let Some(s) = q.strip_prefix(prefix)
            && let Some(s) = s
                .strip_suffix("kb")
                .or_else(|| s.strip_suffix('k'))
                .or_else(|| s.strip_suffix("kib"))
            && let Some(n) = amount(
                s.strip_prefix("<=")
                    .or_else(|| s.strip_prefix('≤'))
                    .unwrap_or(s),
                99999,
            )
        {
            push(Direct::Limit(format, n), format!("{name} ≤ {n} KB"), detail);
            return out;
        }
    }
    let q = q.strip_suffix("px").unwrap_or(&q);
    let pair = q
        .split_once("pxx")
        .or_else(|| q.split_once("px*"))
        .or_else(|| q.split_once(['x', '*']));
    if let Some((x, y)) = pair
        && let (Some(w), Some(h)) = (amount(x, 32768), amount(y, 32768))
    {
        let size = (w, h);
        if pico::edit::check_size(size).is_err() {
            return out;
        }
        for (label, detail, mode, padding) in [
            (
                tr!("留边"),
                tr!("完整保留，空白区域透明"),
                SizeMode::Contain,
                pico::sizing::Padding::Clear,
            ),
            (
                tr!("铺满"),
                tr!("等比裁切，可拖动构图"),
                SizeMode::Cover,
                pico::sizing::Padding::Clear,
            ),
            (
                tr!("虚化留边"),
                tr!("完整保留，原图虚化填充"),
                SizeMode::Contain,
                pico::sizing::Padding::SOFT,
            ),
            (
                tr!("拉伸"),
                tr!("按指定宽高缩放，可能变形"),
                SizeMode::Stretch,
                pico::sizing::Padding::Clear,
            ),
        ] {
            push(
                Direct::Fit(Sizing {
                    mode,
                    padding,
                    ..Sizing::new(size)
                }),
                format!("{w} × {h} · {label}"),
                detail,
            );
        }
    } else if let Some(v) = q.strip_suffix('%').and_then(|s| amount(s, 3200)) {
        push(Direct::Percent(v), trf!("缩放至 {v}%"), tr!("按原比例缩放"));
    } else if let Some(n) = q
        .strip_prefix(['w', '宽'])
        .or_else(|| q.strip_suffix('x'))
        .and_then(|s| amount(s, 32768))
    {
        push(Direct::Width(n), trf!("宽度 {n} px"), tr!("等比例调整高度"));
    } else if let Some(n) = q
        .strip_prefix(['h', '高', 'x'])
        .and_then(|s| amount(s, 32768))
    {
        push(
            Direct::Height(n),
            trf!("高度 {n} px"),
            tr!("等比例调整宽度"),
        );
    }
    out
}

impl Pico {
    pub(crate) fn direct_preview(&mut self, request: Direct, cx: &mut Cx) {
        if self.doc.is_none() {
            return;
        }
        let tool = match request {
            Direct::Limit(..) => T::Export,
            Direct::Recolor(..) | Direct::Point(..) => T::Key,
            _ => T::Size,
        };
        if self.pending.is_some() && !(tool == T::Size && self.tool == T::Size) {
            self.apply(Some(A::Direct(request)), cx);
            return;
        }
        use pico::collage::scaled;
        let (w, h) = self.size();
        let sizing = match request {
            Direct::Fit(z) => Some(z),
            Direct::Width(n) => Some(Sizing::new((n, scaled(h, n, w)))),
            Direct::Height(n) => Some(Sizing::new((scaled(w, n, h), n))),
            Direct::Percent(n) => Some(Sizing::new((scaled(w, n, 100), scaled(h, n, 100)))),
            _ => None,
        };
        if let Some(z) = sizing
            && let Err(err) = pico::edit::check_size(z.size)
        {
            self.message(err.to_string(), true, cx);
            return;
        }
        self.discard(cx);
        self.enter_tool(tool);
        match request {
            Direct::Recolor(a, b) | Direct::Point(a, b, ..) => {
                let s = &mut self.settings;
                if let Direct::Point(_, _, x, y) = request {
                    s.point = Some((x, y));
                    if b.is_none() {
                        s.key.scope = Scope::Point(x, y)
                    }
                }
                s.sample = a;
                s.tol = 0;
                s.key.mode = Match::Sample(a, 0);
                s.key.target = b;
                if let Some(c) = b {
                    s.target = c;
                }
            }
            Direct::Limit(format, kb) => {
                self.export.format = format;
                if format == Format::WebP {
                    self.export.lossy_webp = true
                }
                if format == Format::Png {
                    self.export.png = pico::indexed::PngMode::Indexed
                }
                self.export.set_limit(Some(kb));
                if self.export.may_shrink() {
                    self.export.toggle_shrink()
                }
            }
            _ => self.settings.sizing = sizing.unwrap(),
        }
        self.changed(cx);
        if tool == T::Export && !self.live_export() {
            self.preview_file(cx)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::{Direct, Format, choices};
    #[test]
    fn direct_inputs() {
        let first = |q: &str| choices(q).first().map(|item| item.action);
        for q in [
            "宽０",
            "０×１",
            "10×20x10",
            "32768x32768",
            "1.5%",
            "-50%",
            "++10%",
            "##FFF→透明",
            "#ffff>fff",
            "png <=<=90k",
            "jpg 0k",
            "svg300k",
            "jpeg 100000kb",
        ] {
            assert_eq!(first(q), None, "{q}");
        }
        assert_eq!(first("Ｗ１２３ px"), Some(Direct::Width(123)));
        assert_eq!(first("高 1200"), Some(Direct::Height(1200)));
        assert_eq!(first("５０％"), Some(Direct::Percent(50)));
        assert_eq!(choices("800 × 600 px").len(), 4);
        assert_eq!(choices("128px × 64 px").len(), 4);
        assert_eq!(first("800×"), Some(Direct::Width(800)));
        assert_eq!(first("×600"), Some(Direct::Height(600)));
        assert_eq!(
            first("＃fff -> #c00"),
            Some(Direct::Recolor([255; 3], Some([204, 0, 0])))
        );
        assert_eq!(first("333→透明"), Some(Direct::Recolor([51; 3], None)));
        assert_eq!(
            first("JpG ≤ 120 KiB"),
            Some(Direct::Limit(Format::Jpeg, 120))
        );
    }
}
