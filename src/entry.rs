//! Native caption input with explicit line breaks. GPUI platforms exchange UTF-16 offsets,
//! while Rust strings and ShapedLine use UTF-8 byte offsets.
use super::*;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

struct Row {
    range: Range<usize>,
    line: ShapedLine,
    origin: Point<Pixels>,
}
impl Row {
    fn x(&self, index: usize) -> Pixels {
        self.line
            .x_for_index(index.clamp(self.range.start, self.range.end) - self.range.start)
    }
    fn span(&self, r: &Range<usize>, dy: f32, height: f32) -> Bounds<Pixels> {
        let start = self.x(r.start);
        Bounds::new(
            self.origin + point(start, px(dy)),
            size((self.x(r.end) - start).max(px(1.5)), px(height)),
        )
    }
    fn contains(&self, i: usize) -> bool {
        i >= self.range.start && i <= self.range.end
    }
}
#[derive(Default)]
pub struct Entry {
    pub active: bool,
    pub text: String,
    anchor: usize,
    caret: usize,
    marked: Option<Range<usize>>,
    layout: Vec<Row>,
    pub multiline: bool,
    pub qr: bool,
}
impl Entry {
    fn to_utf16(&self, index: usize) -> usize {
        self.text[..index].encode_utf16().count()
    }
    fn to_byte(&self, offset: usize) -> usize {
        let mut n = 0;
        for (i, c) in self.text.char_indices() {
            if offset <= n {
                return i;
            }
            n += c.len_utf16();
        }
        self.text.len()
    }
    fn bytes(&self, r: Range<usize>) -> Range<usize> {
        self.to_byte(r.start)..self.to_byte(r.end.max(r.start))
    }
    fn units(&self, r: Range<usize>) -> Range<usize> {
        self.to_utf16(r.start)..self.to_utf16(r.end)
    }
    fn selected(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }
    fn move_to(&mut self, index: usize, extend: bool) {
        self.caret = index;
        if !extend {
            self.anchor = index;
        }
    }
    fn previous(&self) -> usize {
        self.text[..self.caret]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i)
    }
    fn next(&self) -> usize {
        self.caret
            + self.text[self.caret..]
                .graphemes(true)
                .next()
                .map_or(0, str::len)
    }
    pub fn insert(&mut self, value: &str) {
        self.replace(None, value, false, None);
        self.active = true;
    }
    fn replace(
        &mut self,
        r: Option<Range<usize>>,
        text: &str,
        marked: bool,
        selection: Option<Range<usize>>,
    ) {
        let selected = r
            .map(|r| self.bytes(r))
            .or_else(|| self.marked.take())
            .unwrap_or_else(|| self.selected());
        // Keep one extra character beyond QR capacity so an oversized
        // paste is rejected instead of producing a silently truncated code.
        let budget = (if self.qr { 2401usize } else { 512 }).saturating_sub(
            self.text.chars().count() - self.text[selected.clone()].chars().count(),
        );
        let text: String = text
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .chars()
            .filter(|c| !c.is_control() || self.multiline && *c == '\n')
            .take(budget)
            .collect();
        let start = selected.start;
        let end = start + text.len();
        self.text.replace_range(selected, &text);
        self.marked = (marked && !text.is_empty()).then_some(start..end);
        self.anchor = end;
        self.caret = end;
        if let Some(r) = selection {
            let base = self.to_utf16(start);
            self.anchor = self.to_byte(base.saturating_add(r.start)).min(end);
            self.caret = self.to_byte(base.saturating_add(r.end)).min(end);
        }
        self.layout.clear();
    }
    fn hit(&self, p: Point<Pixels>) -> usize {
        let Some(first) = self.layout.first() else {
            return self.text.len();
        };
        let i = (f32::from(p.y - first.origin.y) / 20.) as usize;
        let row = &self.layout[i.min(self.layout.len() - 1)];
        (row.range.start + row.line.closest_index_for_x(p.x - row.origin.x))
            .min(row.range.end)
            .min(self.text.len())
    }
    fn vertical(&mut self, up: bool, shift: bool) {
        let line = self.text[..self.caret].rfind('\n').map_or(0, |i| i + 1);
        let column = self.text[line..self.caret].graphemes(true).count();
        let dest = if up {
            if line == 0 {
                return;
            }
            self.text[..line - 1].rfind('\n').map_or(0, |i| i + 1)
        } else {
            let Some(end) = self.text[self.caret..].find('\n') else {
                return;
            };
            self.caret + end + 1
        };
        let offset = self.text[dest..]
            .split('\n')
            .next()
            .unwrap_or_default()
            .graphemes(true)
            .take(column)
            .map(str::len)
            .sum::<usize>();
        self.move_to(dest + offset, shift);
    }
    pub fn load(&mut self, value: &str) {
        *self = Self::default();
        value.clone_into(&mut self.text);
        self.move_to(value.len(), false);
    }
    pub fn blur(&mut self) {
        self.active = false;
        self.marked = None;
    }
}

impl Pico {
    fn input_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.notify_text_input_changed(&self.focus);
        if self.qr.is_some() {
            if self.entry.marked.is_none() {
                self.refresh_qr(cx);
            }
            cx.notify()
        } else if let Some(search) = &mut self.finder {
            search.reset();
            cx.notify();
        } else if let Some(b) = &mut self.batch {
            if self.entry.marked.is_none() {
                b.name_changed(&self.entry.text);
            }
            cx.notify()
        } else if self.tool == Tool::Read {
            cx.notify()
        } else if self.entry.marked.is_none() {
            self.changed(cx)
        } else {
            cx.notify()
        }
    }
    pub fn entry_key(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) {
        if self.qr.is_some()
            && self.entry.marked.is_none()
            && key.key == "enter"
            && !key.modifiers.shift
        {
            self.dispatch(Command::Apply, window, cx);
            cx.stop_propagation();
            return;
        }
        if self.entry.marked.is_none() && self.search_key(key, window, cx) {
            return;
        }
        if self.entry.marked.is_none()
            && matches!(key.key.as_str(), "k" | "/")
            && (key.modifiers.platform || key.modifiers.control)
            && self.batch.is_none()
        {
            self.dispatch(
                if key.key == "k" {
                    Command::Find
                } else {
                    Command::Guide
                },
                window,
                cx,
            );
            cx.stop_propagation();
            return;
        }
        if self.tool == Tool::Read
            && self.qr.is_none()
            && self.finder.is_none()
            && self.batch.is_none()
            && self.entry.marked.is_none()
            && matches!(key.key.as_str(), "enter" | "tab" | "escape")
            && (key.key == "enter" || self.settings.reading.editing())
        {
            use ui::read::ReadCommand as R;
            let action = match key.key.as_str() {
                "tab" => R::TabCell(key.modifiers.shift),
                "escape" => R::CancelCell,
                _ if self.settings.reading.editing() => R::SaveCell,
                _ => R::Add(pico::ocr::Find::Keyword),
            };
            self.dispatch(Command::Read(action), window, cx);
            cx.stop_propagation();
            return;
        }
        let f = &mut self.entry;
        if f.marked.is_some() {
            return;
        }
        let cmd = key.modifiers.platform || key.modifiers.control;
        let shift = key.modifiers.shift;
        let selected = f.selected();
        match (cmd, key.key.as_str()) {
            (true, "a") => {
                f.anchor = 0;
                f.caret = f.text.len()
            }
            (true, "c" | "x") => {
                if selected.is_empty() {
                    return;
                }
                cx.write_to_clipboard(ClipboardItem::new_string(f.text[selected].into()));
                if key.key == "x" {
                    f.replace(None, "", false, None)
                }
            }
            (true, "v") => {
                if let Some(t) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    f.replace(None, &t, false, None)
                }
            }
            (false, "enter") if shift && f.multiline => f.replace(None, "\n", false, None),
            (false, "up" | "down") if f.multiline => f.vertical(key.key == "up", shift),
            (_, "enter" | "escape" | "tab") => f.blur(),
            (true, "left") | (_, "home") => f.move_to(0, shift),
            (true, "right") | (_, "end") => f.move_to(f.text.len(), shift),
            (false, "left") => f.move_to(
                if !shift && !selected.is_empty() {
                    selected.start
                } else {
                    f.previous()
                },
                shift,
            ),
            (false, "right") => f.move_to(
                if !shift && !selected.is_empty() {
                    selected.end
                } else {
                    f.next()
                },
                shift,
            ),
            (_, "delete" | "backspace") => {
                if selected.is_empty() {
                    f.anchor = if key.key == "delete" {
                        f.next()
                    } else {
                        f.previous()
                    }
                }
                f.replace(None, "", false, None);
            }
            _ => return,
        }
        cx.stop_propagation();
        self.input_change(window, cx);
    }
    pub fn caption_field(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        let f = &self.entry;
        let active = f.active;
        let empty = f.text.is_empty();
        let text: SharedString = if empty {
            if self.finder.is_some() {
                if self.finder.as_ref().is_some_and(|s| s.fonts.is_some()) {
                    tr!("搜索中英文字体名…").into()
                } else if self.finder.as_ref().is_some_and(|s| s.guide) {
                    tr!("在指南中搜索…").into()
                } else {
                    tr!("搜索工具或输入 800×600…").into()
                }
            } else if self.qr.is_some() {
                tr!("输入文字或网址").into()
            } else if self.batch.as_ref().is_some_and(|s| s.watermark_open) {
                tr!("输入水印文字").into()
            } else if self.batch.is_some() {
                tr!("输入文件名，不含扩展名").into()
            } else if self.tool == Tool::Read {
                if self.settings.reading.table.is_some() {
                    tr!("输入单元格文字").into()
                } else if self.settings.reading.line_edit().is_some() {
                    tr!("输入这一行的文字").into()
                } else {
                    tr!("查找关键词…").into()
                }
            } else if self.tool == Tool::Stamp {
                tr!("输入水印文字").into()
            } else {
                tr!("输入标注文字").into()
            }
        } else {
            f.text.clone().into()
        };
        let visible = if f.multiline {
            text.split('\n').count().clamp(1, 4)
        } else {
            1
        };
        let current = f.text[..f.caret].bytes().filter(|&b| b == b'\n').count();
        let first = (current + 1).saturating_sub(visible);
        let height = visible as f32 * 20.;
        let caret = f.caret;
        let selected = f.selected();
        let marked = f.marked.clone();
        let focus = self.focus.clone();
        div()
            .id("caption")
            .role(if f.multiline {
                Role::MultilineTextInput
            } else {
                Role::TextInput
            })
            .aria_label(if self.finder.is_some() {
                tr!("搜索")
            } else if self.qr.is_some() {
                tr!("二维码内容")
            } else if self.tool == Tool::Read {
                tr!("识别文字")
            } else if self.tool == Tool::Stamp
                || self.batch.as_ref().is_some_and(|s| s.watermark_open)
            {
                tr!("水印文字")
            } else if self.batch.is_some() {
                tr!("文件名")
            } else {
                tr!("标注文字")
            })
            .aria_value(f.text.clone())
            .w_full()
            .h(px(height + 16.))
            .flex_none()
            .px(px(9.))
            .flex()
            .items_center()
            .rounded(px(6.))
            .border_1()
            .border_color(rgb(if active {
                ui::theme::accent()
            } else {
                ui::theme::line()
            }))
            .cursor(CursorStyle::IBeam)
            .overflow_hidden()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    if this.busy.is_some()
                        || this.batch.as_ref().is_some_and(|s| s.active())
                        || !this.commit_field(cx)
                    {
                        return;
                    }
                    window.focus(&this.focus, cx);
                    let f = &mut this.entry;
                    f.active = true;
                    if event.click_count > 1 {
                        f.anchor = 0;
                        f.caret = f.text.len()
                    } else {
                        f.move_to(f.hit(event.position), event.modifiers.shift)
                    }
                    cx.notify()
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if this.entry.active && event.dragging() && this.entry.marked.is_none() {
                    this.entry.caret = this.entry.hit(event.position);
                    cx.notify()
                }
            }))
            .child(
                gpui::canvas(
                    move |_, window, _| {
                        let style = window.text_style();
                        let mut start = 0;
                        text.split('\n')
                            .map(|value| {
                                let range = start..start + value.len();
                                start = range.end + 1;
                                (range, value)
                            })
                            .skip(first)
                            .take(visible)
                            .map(|(range, value)| {
                                let run = TextRun {
                                    len: value.len(),
                                    font: style.font(),
                                    color: rgb(if empty {
                                        ui::theme::muted()
                                    } else {
                                        ui::theme::ink()
                                    })
                                    .into(),
                                    background_color: None,
                                    underline: None,
                                    strikethrough: None,
                                };
                                let line = window.text_system().shape_line(
                                    value.to_owned().into(),
                                    px(13.),
                                    &[run],
                                    None,
                                );
                                Row {
                                    range,
                                    line,
                                    origin: Point::default(),
                                }
                            })
                            .collect::<Vec<_>>()
                    },
                    move |bounds, mut lines, window, cx| {
                        if active {
                            window.handle_input(
                                &focus,
                                ElementInputHandler::new(bounds, entity.clone()),
                                cx,
                            );
                        }
                        for (i, row) in lines.iter_mut().enumerate() {
                            let offset = if row.contains(caret) {
                                (row.x(caret) - bounds.size.width + px(2.)).max(px(0.))
                            } else {
                                px(0.)
                            };
                            row.origin = bounds.origin + point(-offset, px(20. * i as f32));
                            if active {
                                let overlaps = |r: &Range<usize>| {
                                    r.start <= row.range.end && r.end > row.range.start
                                };
                                if !selected.is_empty() && overlaps(&selected) {
                                    window.paint_quad(fill(
                                        row.span(&selected, 0., 20.),
                                        rgb(ui::theme::selection()),
                                    ));
                                }
                                if let Some(r) = &marked
                                    && overlaps(r)
                                {
                                    window.paint_quad(fill(
                                        row.span(r, 19., 1.),
                                        rgb(ui::theme::accent()),
                                    ));
                                }
                                if selected.is_empty() && row.contains(caret) {
                                    window.paint_quad(fill(
                                        row.span(&(caret..caret), 1., 18.),
                                        rgb(ui::theme::accent()),
                                    ));
                                }
                            }
                            _ = row.line.paint(
                                row.origin,
                                px(20.),
                                TextAlign::Left,
                                None,
                                window,
                                cx,
                            );
                        }
                        entity.update(cx, |app, _| app.entry.layout = lines);
                    },
                )
                .w_full()
                .h(px(height)),
            )
    }
}

impl EntityInputHandler for Pico {
    fn text_for_range(
        &mut self,
        r: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let bytes = self.entry.bytes(r);
        *actual = Some(self.entry.units(bytes.clone()));
        Some(self.entry.text[bytes].into())
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.entry.units(self.entry.selected()),
            reversed: self.entry.caret < self.entry.anchor,
        })
    }
    fn set_selected_text_range(&mut self, r: Range<usize>, _: &mut Window, cx: &mut Context<Self>) {
        let b = self.entry.bytes(r);
        self.entry.anchor = b.start;
        self.entry.caret = b.end;
        cx.notify();
    }
    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.entry.to_utf16(self.entry.text.len()))
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.entry.marked.clone().map(|r| self.entry.units(r))
    }
    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.entry.marked = None;
        self.input_change(window, cx)
    }
    fn replace_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.entry.active {
            return;
        }
        self.entry.replace(r, text, false, None);
        self.input_change(window, cx)
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        text: &str,
        selection: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.entry.active {
            return;
        }
        self.entry.replace(r, text, true, selection);
        self.input_change(window, cx)
    }
    fn bounds_for_range(
        &mut self,
        r: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let bytes = self.entry.bytes(r);
        Some(
            self.entry
                .layout
                .iter()
                .find(|row| row.contains(bytes.start))
                .map_or(bounds, |row| row.span(&bytes, 0., 20.)),
        )
    }
    fn character_index_for_point(
        &mut self,
        p: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.entry.to_utf16(self.entry.hit(p)))
    }
}
#[cfg(test)]
mod tests {
    use super::Entry;
    #[test]
    fn explicit_breaks_do_not_affect_other_fields() {
        let mut regular = Entry::default();
        regular.insert("A\r\nB");
        assert_eq!(regular.text, "AB");
        let mut f = Entry {
            multiline: true,
            ..Default::default()
        };
        f.insert("🦉e\u{301}\r\n末行");
        assert_eq!(f.text, "🦉e\u{301}\n末行");
        f.vertical(true, false);
        assert_eq!(f.caret, "🦉e\u{301}".len());
        f.vertical(false, true);
        let selection = f.selected();
        assert_eq!(&f.text[selection.clone()], "\n末行");
        f.replace(Some(f.units(selection)), "\nzhong", true, Some(6..6));
        assert_eq!(f.marked, Some("🦉e\u{301}".len()..f.text.len()));
        f.replace(None, "\n中", false, None);
        assert_eq!(f.text, "🦉e\u{301}\n中");
    }
    #[test]
    fn composition_and_graphemes() {
        let mut e = Entry::default();
        e.replace(None, "🦉", false, None);
        e.replace(None, "zhong", true, Some(5..5));
        assert_eq!(e.units(e.marked.clone().unwrap()), 2..7);
        e.replace(None, "中", false, None);
        assert_eq!(e.text, "🦉中");
        e.replace(Some(0..2), "e\u{301}", false, None);
        assert_eq!(e.previous(), 0);
        assert_eq!(e.text, "e\u{301}中");
    }
}
