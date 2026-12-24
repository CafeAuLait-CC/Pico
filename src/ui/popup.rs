//! Inspector choices and canvas context menu. Capture the rendered source coordinate
//! and sample at mouse-down so moving onto an item never changes the colour.
use super::search::Direct;
use super::swatches::Action as S;
use super::*;

#[derive(Clone)]
struct Item {
    command: A,
    label: &'static str,
    detail: String,
    divider: bool,
}
pub(crate) struct Popup {
    origin: Point<Pixels>,
    items: Vec<Item>,
    selected: Option<usize>,
    // Choices keep the committed value separate from keyboard and pointer focus.
    checked: Option<usize>,
}

/// Opening this menu never arms a tool. Only a menu item can enter editing.
pub(super) fn edit_menu(cx: &mut Cx) -> Stateful<Div> {
    let anchor = Rc::new(Cell::new(Bounds::<Pixels>::default()));
    let measured = anchor.clone();
    control_row("edit-menu")
        .role(Role::Button)
        .aria_label(tr!("编辑图片，选择工具"))
        .debug_selector(|| "edit-menu".into())
        .relative()
        .cursor_pointer()
        .h(px(30.))
        .px(px(9.))
        .gap(px(5.))
        .rounded(px(4.))
        .text_color(rgb(theme::accent()))
        .font_weight(FontWeight::MEDIUM)
        .hover(|s| s.bg(rgb(theme::selected())))
        .child(glyph("tone", 17., theme::accent()))
        .child(tr!("编辑"))
        .child(glyph("down", 12., theme::accent()))
        .child(
            canvas(move |b, _, _| measured.set(b), |_, _, _, _| {})
                .absolute()
                .inset_0()
                .size_full(),
        )
        .on_click(cx.listener(move |app, _, w, cx| {
            w.focus(&app.focus, cx);
            if app.busy.is_some() || !app.commit_field(cx) {
                return;
            }
            let b = anchor.get();
            app.popup = Some(Popup::editing(point(
                b.right() - px(MENU_WIDTH),
                b.bottom() + px(3.),
            )));
            cx.notify();
        }))
}

impl Pico {
    pub(crate) fn show_popup(&mut self, e: &MouseDownEvent, _: &mut Window, cx: &mut Cx) {
        self.popup = None;
        cx.notify();
        if self.busy.is_some()
            || self.viewer.is_some()
            || self.finder.is_some()
            || self.info.is_some()
            || self.drawing_polygon()
            || self.drag.is_some()
            || !self.commit_field(cx)
            || !self.finish_recognition_edit(false, cx)
        {
            return;
        }
        self.entry.blur();
        let mut items = vec![];
        let mut add = |command, label, detail: &str, divider| {
            items.push(Item {
                command,
                label,
                detail: detail.to_owned(),
                divider,
            });
        };
        let probe = self.probe_at(e.position, false, 0);
        if let Some(hit) = &probe
            && !self.proof_active()
        {
            let [r, g, b, a] = hit.sample;
            add(
                A::Swatches(S::Copy(hit.sample)),
                tr!("复制颜色"),
                &hit.code(),
                false,
            );
            add(A::Swatches(S::Keep(hit.sample)), tr!("加入色板"), "", false);
            if a > 0
                && !self.mask
                && !self.before
                && self.settings.pieces.is_none()
                && !matches!(
                    self.tool,
                    Tool::Compare | Tool::Export | Tool::Variants | Tool::Slices
                )
                && (self.pending.is_none()
                    || !matches!(self.tool, Tool::Correct | Tool::Crop)
                        && self
                            .preview
                            .as_ref()
                            .is_some_and(|p| p.revision == self.revision))
            {
                if (self.pending.is_none() || self.settings.vector.is_some())
                    && self
                        .doc
                        .as_ref()
                        .is_some_and(|d| d.current.image.svg.is_some())
                {
                    let b = self.layout.get().image;
                    let local = e.position - b.origin;
                    add(
                        A::VectorAt(local.x / b.size.width, local.y / b.size.height),
                        tr!("只改这个图形…"),
                        "SVG",
                        false,
                    );
                }
                let color = [r, g, b];
                let target = if self.settings.target == color {
                    if color == [255; 3] { [63; 3] } else { [255; 3] }
                } else {
                    self.settings.target
                };
                let change = |target| A::Direct(Direct::Point(color, target, hit.x, hit.y));
                add(
                    change(Some(target)),
                    tr!("替换这种颜色…"),
                    tr!("全图"),
                    false,
                );
                add(change(None), tr!("去掉相连色块…"), tr!("透明"), false);
            }
        }
        if self.tool == Tool::Key
            && self.settings.vector.is_none()
            && !self.before
            && self.pending.is_some()
            && matches!(self.settings.refine.seed, Seed::Color)
            && let Some(src) = self.probe_at(e.position, true, 0)
            && src.sample[3] != 0
        {
            let [r, g, b, _] = src.sample;
            let c = [r, g, b];
            let active = self
                .settings
                .key
                .protection
                .is_some_and(|p| p.colors.contains(&Some(c)));
            add(
                A::ProtectColor(c),
                if active {
                    tr!("取消保护原色")
                } else {
                    tr!("保护原图颜色")
                },
                &format!("#{}", controls::hex(c)),
                false,
            );
        }
        let table = self.tool == Tool::Read && self.settings.reading.table.is_some();
        add(
            A::Copy,
            if table {
                tr!("复制表格")
            } else if self.copy_selection() {
                tr!("复制选区")
            } else {
                tr!("复制图片")
            },
            "⌘C",
            true,
        );
        if self.mask {
            add(A::CopyMask, tr!("复制蒙版"), "", false);
        }
        add(A::Duplicate, tr!("制作副本"), "⌘D", false);
        add(A::PasteOver, tr!("粘贴为贴图"), "⇧⌘V", false);
        add(A::Zoom(100), tr!("实际大小"), "⌘1", true);
        add(A::Zoom(0), tr!("适应窗口"), "⌘0", false);
        add(A::Info, tr!("图片信息"), "⌘I", false);
        self.popup = Some(Popup {
            origin: e.position,
            items,
            selected: None,
            checked: None,
        });
    }
    fn choose_popup_item(&mut self, index: usize, window: &mut Window, cx: &mut Cx) {
        let Some(menu) = self.popup.as_ref() else {
            return;
        };
        // Re-selecting a checked preset should not refit a manually moved crop.
        if menu.checked == Some(index) {
            self.popup = None;
            cx.notify();
        } else {
            self.dispatch(menu.items[index].command, window, cx);
        }
    }
    pub(crate) fn popup_key(&mut self, k: &Keystroke, window: &mut Window, cx: &mut Cx) -> bool {
        let Some(p) = self.popup.as_mut() else {
            return false;
        };
        let n = p.items.len();
        match k.key.as_str() {
            "escape" => self.popup = None,
            "up" | "down" | "tab" => {
                let up = k.key == "up" || k.key == "tab" && k.modifiers.shift;
                p.selected = Some(if up {
                    (p.selected.unwrap_or(0) + n - 1) % n
                } else {
                    (p.selected.unwrap_or(n - 1) + 1) % n
                });
            }
            "enter" => {
                if let Some(i) = p.selected {
                    self.choose_popup_item(i, window, cx)
                }
            }
            _ => {
                self.popup = None;
                cx.notify();
                return false;
            }
        }
        cx.stop_propagation();
        cx.notify();
        true
    }
}
const MENU_WIDTH: f32 = 224.;
impl Popup {
    fn editing(origin: Point<Pixels>) -> Self {
        let items = [
            (A::Tool(Tool::Crop), tr!("裁剪与旋转"), "2", false),
            (A::Tool(Tool::Size), tr!("调整尺寸"), "3", false),
            (A::Tool(Tool::Mark), tr!("标注"), "8", false),
            (A::Tool(Tool::Key), tr!("换色与抠图"), "1", true),
            (A::Tool(Tool::Tone), tr!("调整颜色"), "4", false),
            (A::Tool(Tool::Region), tr!("局部处理与打码"), "5", false),
            (A::Find, tr!("查找所有工具…"), "⌘K", true),
        ]
        .into_iter()
        .map(|(command, label, detail, divider)| Item {
            command,
            label,
            detail: detail.into(),
            divider,
        })
        .collect();
        Self {
            origin,
            items,
            selected: None,
            checked: None,
        }
    }
    pub(super) fn draw(&self, cx: &mut Cx) -> Div {
        let close = |app: &mut Pico, _: &MouseDownEvent, _: &mut Window, cx: &mut Cx| {
            app.popup = None;
            cx.notify();
            cx.stop_propagation()
        };
        let mut menu = col()
            .id("image-popup")
            .role(Role::Menu)
            .aria_label(tr!("可选操作"))
            .w(px(if self.checked.is_some() {
                choice_width()
            } else {
                MENU_WIDTH
            }))
            .bg(rgb(theme::paper()))
            .p(px(5.))
            .rounded(px(8.))
            .shadow_md()
            .border_1()
            .border_color(rgb(theme::line()))
            .occlude();
        for (i, item) in self.items.iter().enumerate() {
            if i > 0 && item.divider {
                menu = menu.child(line().my(px(4.)))
            }
            let cmd = item.command;
            menu = menu.child(
                row()
                    .id(("context-item", i))
                    .role(Role::MenuItem)
                    .aria_label(item.label)
                    .when_some(self.checked, |d, current| {
                        d.role(Role::MenuItemRadio).aria_toggled(if i == current {
                            Toggled::True
                        } else {
                            Toggled::False
                        })
                    })
                    .when(self.selected == Some(i), |d| d.aria_active_descendant())
                    .debug_selector(move || format!("popup-item-{i}"))
                    .h(px(ITEM_HEIGHT))
                    .px(px(9.))
                    .rounded(px(4.))
                    .when(self.selected == Some(i), |d| d.bg(rgb(theme::selected())))
                    .on_hover(cx.listener(move |app, on: &bool, _, cx| {
                        if *on
                            && let Some(p) = app.popup.as_mut()
                            && p.selected != Some(i)
                        {
                            p.selected = Some(i);
                            cx.notify()
                        }
                    }))
                    .on_click(
                        cx.listener(move |app, _, window, cx| app.choose_popup_item(i, window, cx)),
                    )
                    .when_some(self.checked, |d, current| {
                        d.child(div().w(px(21.)).when(current == i, |c| {
                            c.child(glyph("check", 14., theme::accent()))
                        }))
                    })
                    .child(item.label)
                    .child(spacer())
                    .when_some(
                        match cmd {
                            A::Swatches(S::Copy([r, g, b, a])) => {
                                Some(rgba((number([r, g, b]) << 8) | u32::from(a)))
                            }
                            _ => None,
                        },
                        |d, c| {
                            d.child(
                                div()
                                    .size(px(13.))
                                    .mr(px(6.))
                                    .rounded(px(3.))
                                    .bg(c)
                                    .border_1()
                                    .border_color(rgb(theme::line())),
                            )
                        },
                    )
                    .child(hint(item.detail.clone())),
            );
        }
        div()
            .absolute()
            .inset_0()
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, cx.listener(close))
                    .on_mouse_down(MouseButton::Right, cx.listener(close)),
            )
            .child(
                anchored()
                    .position(self.origin)
                    .snap_to_window_with_margin(px(8.))
                    .child(menu),
            )
    }
}

const ITEM_HEIGHT: f32 = 29.;
fn choice_width() -> f32 {
    localized_width(114., 168.)
}

/// Align the current item with the control when there is room in the window.
pub(super) fn choice(
    id: &'static str,
    title: &'static str,
    options: impl IntoIterator<Item = (&'static str, A, bool)>,
    cx: &mut Cx,
) -> Stateful<Div> {
    let mut checked = None;
    let items: Vec<_> = options
        .into_iter()
        .enumerate()
        .map(|(i, (label, command, current))| {
            if current {
                checked = Some(i);
            }
            Item {
                label,
                command,
                detail: String::new(),
                divider: false,
            }
        })
        .collect();
    let current = checked.unwrap_or_default();
    let value = checked.map_or(tr!("自定"), |i| items[i].label);
    let anchor = Rc::new(std::cell::Cell::new(Bounds::<Pixels>::default()));
    let measured = anchor.clone();
    control_row(id)
        .relative()
        .role(Role::ComboBox)
        .aria_label(title)
        .aria_value(value)
        .debug_selector(move || id.to_string())
        .h(px(ITEM_HEIGHT))
        .flex_none()
        .gap(px(6.))
        .cursor_pointer()
        .hover(|d| d.bg(rgb(theme::panel())))
        .child(label(title))
        .child(spacer())
        .child(value)
        .child(glyph("chevrons", 15., theme::accent()))
        .child(
            canvas(move |b, _, _| measured.set(b), |_, _, _, _| {})
                .absolute()
                .inset_0()
                .size_full(),
        )
        .on_click(cx.listener(move |app, _, w, cx| {
            w.focus(&app.focus, cx);
            if app.busy.is_some()
                || app.batch.as_ref().is_some_and(|b| b.active())
                || !app.commit_field(cx)
            {
                return;
            }
            app.entry.blur();
            let b = anchor.get();
            app.popup = Some(Popup {
                origin: point(
                    b.right() - px(choice_width()),
                    b.top() - px(6. + current as f32 * ITEM_HEIGHT),
                ),
                items: items.clone(),
                selected: checked,
                checked,
            });
            cx.notify();
        }))
}
