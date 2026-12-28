use super::*;

pub(super) fn icon(name: &str, n: f32) -> impl IntoElement {
    glyph(
        name,
        n,
        if name == "check" {
            0xffffff
        } else {
            theme::text()
        },
    )
}
pub(super) fn glyph(name: &str, n: f32, tint: u32) -> impl IntoElement {
    let d = match name {
        "sample" => "M3 4h18v16H3zM3 16l5-5 4 4 3-3 6 6M15 8a1.5 1.5 0 1 1-3 0 1.5 1.5 0 1 1 3 0",
        "arrow" => "M4 20L20 4M9 4h11v11",
        "box" => "M3 5h18v14H3z",
        "ellipse" => "M21 12a9 7 0 1 1-18 0 9 7 0 1 1 18 0",
        "line" => "M4 20L20 4",
        "marker" => "M14 3l7 7-9 9-7-7zM6.5 14L3 18l3 3 4-3.5M2 21h10",
        "number" => "M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M9 10l3-3v10M9 17h6",
        "text" => "M4 8V5h16v3M12 5v14M8 19h8",
        "batch" => "M7 4h14v13H7zM3 8v13h14M10 13l3-3 2 2 2-2 4 4M17 7h.1",
        "history" => "M3 5v5h5M3 10a9 9 0 1 1 .8 6M12 7v5l4 2",
        "chevrons" => "M7 9l5-5 5 5M7 15l5 5 5-5",
        "drop" => "M12 2C10 6 5 11 5 15a7 7 0 0 0 14 0c0-4-5-9-7-13ZM8.5 15a3.5 3.5 0 0 0 3.5 3.5",
        "person" => {
            "M4 8V4h4m8 0h4v4m0 8v4h-4m-8 0H4v-4M15 10a3 3 0 1 1-6 0 3 3 0 0 1 6 0M6.8 18c.2-5.1 10.2-5.1 10.4 0"
        }
        "pen" => {
            "M4 20l3-11 8-4 4 4-4 8zM4 20l6-6m2-1a1.5 1.5 0 1 1-3 0 1.5 1.5 0 0 1 3 0M15 5l3-3 4 4-3 3"
        }
        "read" => "M3 8V4h5m8 0h5v4m0 8v4h-5m-8 0H3v-4M7 9h10M7 12h10M7 15h7",
        "clipboard" => "M8 5H5v16h14V5h-3M9 3h6v4H9zM8 11h8M8 15h6",
        "blank" => "M14 2H5v20h14V7zM14 2v6h5M9 14h6M12 11v6",
        "help" => {
            "M21.5 12a9.5 9.5 0 1 1-19 0 9.5 9.5 0 1 1 19 0M9 9a3 3 0 1 1 5 2c-1 1-2 1-2 3m0 3v.1"
        }
        "close" => "M6 6l12 12M6 18L18 6",
        "more" => "M5 12h.5m6.25 0h.5m6.25 0h.5M21.5 12a9.5 9.5 0 1 1-19 0 9.5 9.5 0 1 1 19 0",
        "down" => "M5 9l7 7 7-7",
        "pin" => "M14 3l7 7m-6-6L9 9H5l-1 1 10 10 1-1v-4l5-6M9 15l-6 6",
        "prev" => "M15 5l-7 7 7 7",
        "next" => "M9 5l7 7-7 7",
        "find" => "M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0m-2 5 6 6",
        "open" => "M3 18V6a2 2 0 0 1 2-2h5l2 3h7a2 2 0 0 1 2 2v1M3 19l2-8h17l-2 9H4z",
        "undo" => "M4 10h10a6 6 0 0 1 0 12h-3M9 5l-5 5 5 5",
        "redo" => "M20 10H10a6 6 0 0 0 0 12h3M15 5l5 5-5 5",
        "copy" => "M9 8h12v13H9zM15 5V3H3v13h3",
        "export" => "M12 15V2M7.5 6.5 12 2l4.5 4.5M7 10H4v11h16V10h-3",
        "compare" => "M12 2v20M9 5H3v14h6m6 0h6V5h-6m1 4 3 3-3 3M8 9l-3 3 3 3",
        "key" => "M14 6l3-3a2.8 2.8 0 0 1 4 4l-3 3m-6-5 7 7m-6-5L4 16v3l-1 2 2-1h3l9-9M6 14h7",
        "correct" => "M3 5h7M3 5v6M21 19h-7m7 0v-6M7 9l10-5v11l-10 5z",
        "mark" => "M4 16 17 3l4 4L8 20l-5 1zM14 6l4 4m-6 10h9",
        "crop" => "M6 2v16h16M2 6h16v16M15 9l7-7",
        "size" => "M10 4H4v6M4 4l6 6m4 10h6v-6m0 6-6-6M15 4h5v5M9 20H4v-5",
        "tone" => {
            "M3 6h4m4 0h10M3 12h11m4 0h3M3 18h6m4 0h8M11 6a2 2 0 1 1-4 0 2 2 0 0 1 4 0M18 12a2 2 0 1 1-4 0 2 2 0 0 1 4 0M13 18a2 2 0 1 1-4 0 2 2 0 0 1 4 0"
        }
        "region" => "M3 8V3h5m8 0h5v5M3 16v5h5m8 0h5v-5M7 7h5v5H7zm5 5h5v5h-5z",
        "frame" => "M3 3h18v18H3zM7 11q0-4 4-4h6v10H7z",
        "filter" => {
            "M18 8a6 6 0 1 1-12 0 6 6 0 0 1 12 0M14 15a6 6 0 1 1-12 0 6 6 0 0 1 12 0M22 15a6 6 0 1 1-12 0 6 6 0 0 1 12 0"
        }
        "left" => "M4 4v6h6M4 10a8 8 0 1 1 2 8",
        "right" => "M20 4v6h-6m6 0a8 8 0 1 0-2 8",
        "horizontal" => "M12 3v18M3 18l6-12v12zm18 0L15 6v12z",
        "vertical" => "M3 12h18M6 3l12 6H6zm0 18 12-6H6z",
        "minus" => "M5 12h14",
        "plus" => "M5 12h14M12 5v14",
        "info" => "M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M12 11v6m0-10v.4",
        "palette" => "M4 9h16m-16 6h16M9 6v6m6 0v6",
        "check" => "M4 12l5 5L20 6",
        _ => "M4 4h16v16H4z",
    };
    let xml = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24"><path fill="none" stroke="black" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" d="{d}"/></svg>"#
    );
    svg()
        .data(xml.as_bytes())
        .size(px(n))
        .text_color(rgb(tint))
        .flex_none()
}
pub(super) fn row() -> Div {
    div().flex().flex_row().items_center()
}
pub(super) fn col() -> Div {
    div().flex().flex_col()
}
pub(super) fn spacer() -> Div {
    div().flex_1()
}
pub(super) fn line() -> Div {
    div().h(px(1.)).bg(rgb(theme::line())).w_full().flex_none()
}
pub(super) fn separator() -> Div {
    div().w(px(1.)).h(px(20.)).mx(px(6.)).bg(rgb(theme::line()))
}
pub(crate) fn motion_result(report: pico::animation::Report) -> String {
    let (w, h) = report.size;
    trf!(
        "已导出动图  {w} × {h} px · {:.1} KB",
        report.bytes as f64 / 1024.
    )
}
pub(super) fn hint(s: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(19.))
        .text_color(rgb(theme::muted()))
        .child(s.into())
}
pub(super) fn label(s: impl Into<SharedString>) -> Div {
    div()
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(theme::ink()))
        .child(s.into())
}
/// Focused controls report their bounds to the enclosing scroll panel only.
#[derive(gpui::Action, Clone, PartialEq, Default)]
#[action(no_json)]
pub(crate) struct RevealFocus(Cell<Bounds<Pixels>>);

pub(super) fn control_row(id: impl Into<ElementId>) -> Stateful<Div> {
    let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
    let measured = bounds.clone();
    row()
        .on_children_prepainted(move |children, _, _| {
            if let Some(area) = children.into_iter().reduce(|a, b| a.union(&b)) {
                measured.set(area);
            }
        })
        .id(id)
        .on_action(move |action: &RevealFocus, _, cx| {
            action.0.set(bounds.get());
            cx.propagate();
        })
        .focusable()
        .tab_stop(true)
        .focus_visible(|s| {
            s.shadow(vec![BoxShadow {
                color: rgb(theme::accent()).into(),
                offset: Point::default(),
                blur_radius: px(0.),
                spread_radius: px(2.),
                inset: false,
            }])
        })
}
#[derive(Clone, Copy)]
pub(super) struct ButtonAction {
    command: Command,
    enabled: bool,
}
impl From<Command> for ButtonAction {
    fn from(command: Command) -> Self {
        command.enabled(true)
    }
}
impl Command {
    pub(super) fn enabled(self, enabled: bool) -> ButtonAction {
        ButtonAction {
            command: self,
            enabled,
        }
    }
}

#[track_caller]
pub(super) fn plain_button(a: impl Into<ButtonAction>, cx: &mut Cx) -> Stateful<Div> {
    // A command can occur at multiple sites (for example a shape tab and
    // the same option inside the active pane). Keep their focus IDs distinct.
    let site = std::panic::Location::caller();
    let ButtonAction {
        command: a,
        enabled,
    } = a.into();
    let id = SharedString::from(format!("{site}:{a:?}"));
    // Disabled items keep their size and help, but don't register activation
    // listeners or take keyboard focus. Opacity alone still dispatches commands.
    let base = if enabled {
        control_row(id)
            .role(Role::Button)
            .cursor_pointer()
            .on_click(cx.listener(move |app, _, window, cx| {
                window.focus(&app.focus, cx);
                app.dispatch(a, window, cx);
            }))
    } else {
        row().id(id).opacity(0.4)
    };
    base.justify_center()
        .gap(px(6.))
        .h(px(32.))
        .px(px(9.))
        .text_color(rgb(theme::text()))
        .rounded(px(4.))
        .when(enabled, |d| d.active(|s| s.bg(rgb(theme::active()))))
        .when_some(help(a), |d, label| {
            d.aria_label(label)
                .tooltip(move |_, cx| cx.new(|_| Tip(label.into())).into())
        })
}
#[track_caller]
pub(super) fn button(a: impl Into<ButtonAction>, cx: &mut Cx) -> Stateful<Div> {
    let a = a.into();
    plain_button(a, cx).when(a.enabled, |d| {
        d.hover(|s| {
            s.bg(rgb(theme::choose(0xefeff0, 0x37373a)))
                .text_color(rgb(theme::ink()))
        })
    })
}
#[track_caller]
pub(super) fn text_button(
    a: impl Into<ButtonAction>,
    title: &'static str,
    cx: &mut Cx,
) -> Stateful<Div> {
    button(a, cx).aria_label(title).child(title)
}
#[track_caller]
pub(super) fn primary(
    a: impl Into<ButtonAction>,
    title: &'static str,
    cx: &mut Cx,
) -> Stateful<Div> {
    let a = a.into();
    plain_button(a, cx)
        .aria_label(title)
        .h(px(31.))
        .px(px(15.))
        .rounded(px(6.))
        .bg(rgb(theme::action()))
        .text_color(rgb(0xffffff))
        .when(a.enabled, |d| {
            d.hover(|s| s.bg(rgb(theme::action_hover())))
                .active(|s| s.bg(rgb(theme::action_pressed())))
        })
        .font_weight(FontWeight::MEDIUM)
        .child(title)
}
#[track_caller]
pub(super) fn action(a: impl Into<ButtonAction>, cx: &mut Cx) -> Stateful<Div> {
    let a = a.into();
    plain_button(a, cx)
        .h(px(28.))
        .px(px(6.))
        .text_color(rgb(theme::accent()))
        .when(a.enabled, |d| d.hover(|s| s.bg(rgb(theme::selected()))))
}
#[track_caller]
pub(super) fn border_button(
    a: impl Into<ButtonAction>,
    title: &'static str,
    cx: &mut Cx,
) -> Stateful<Div> {
    action(a, cx).aria_label(title).child(title)
}
/// Equal peers share one baseline. Only the current view gets a marker.
#[track_caller]
pub(super) fn tabs(
    options: impl IntoIterator<Item = (&'static str, Command, bool)>,
    cx: &mut Cx,
) -> Div {
    let site = std::panic::Location::caller();
    row()
        .flex_none()
        .children(options.into_iter().map(|(text, a, selected)| {
            plain_button(a, cx)
                .id(SharedString::from(format!("{site}:{a:?}")))
                .role(Role::Tab)
                .aria_label(text)
                .aria_selected(selected)
                .px_0()
                .flex_1()
                .h(px(30.))
                .rounded_none()
                .text_size(px(12.5))
                .border_b(px(if selected { 2. } else { 1. }))
                .border_color(rgb(if selected {
                    theme::accent()
                } else {
                    theme::line()
                }))
                .text_color(rgb(if selected {
                    theme::accent()
                } else {
                    theme::text()
                }))
                .when(selected, |d| d.font_weight(FontWeight::SEMIBOLD))
                .hover(|s| s.text_color(rgb(theme::accent())).bg(rgb(theme::panel())))
                .child(text)
        }))
}
/// Mutually exclusive values, distinct from tabs that change the visible pane.
#[track_caller]
pub(super) fn radios(
    options: impl IntoIterator<Item = (&'static str, Command, bool)>,
    cx: &mut Cx,
) -> Div {
    let site = std::panic::Location::caller();
    row()
        .justify_between()
        .flex_none()
        .children(options.into_iter().map(|(text, a, selected)| {
            plain_button(a, cx)
                .id(SharedString::from(format!("{site}:{a:?}")))
                .role(Role::RadioButton)
                .aria_label(text)
                .aria_toggled(if selected {
                    Toggled::True
                } else {
                    Toggled::False
                })
                .px_0()
                .h(px(26.))
                .gap(px(5.))
                .text_size(px(12.5))
                .hover(|s| s.text_color(rgb(theme::accent())))
                .child(
                    row()
                        .size(px(14.))
                        .justify_center()
                        .rounded_full()
                        .border_1()
                        .border_color(rgb(if selected {
                            theme::action()
                        } else {
                            theme::track()
                        }))
                        .when(selected, |d| {
                            d.bg(rgb(theme::action()))
                                .child(div().size(px(6.)).rounded_full().bg(rgb(0xffffff)))
                        }),
                )
                .child(text)
        }))
}
#[track_caller]
pub(super) fn check(title: &'static str, a: Command, on: bool, cx: &mut Cx) -> Stateful<Div> {
    button(a, cx)
        .role(Role::CheckBox)
        .aria_label(title)
        .aria_toggled(if on { Toggled::True } else { Toggled::False })
        .px_0()
        .justify_start()
        .h(px(25.))
        .gap(px(8.))
        .child(
            row()
                .size(px(14.))
                .rounded(px(3.))
                .border_1()
                .border_color(rgb(if on { theme::accent() } else { theme::track() }))
                .when(on, |d| {
                    d.bg(rgb(theme::action()))
                        .text_color(rgb(0xffffff))
                        .child(icon("check", 12.))
                }),
        )
        .child(title)
}
impl Pico {
    #[track_caller]
    pub(super) fn field(&self, title: &'static str, p: Param, cx: &mut Cx) -> Stateful<Div> {
        let field = self.field.as_ref().filter(|f| f.param == p);
        let value = field.map_or_else(|| self.value_text(p), |f| f.text.clone());
        button(A::Focus(p), cx)
            .role(Role::TextInput)
            .aria_label(match p {
                P::Sample => tr!("取样颜色"),
                P::Target => tr!("目标颜色"),
                _ if title.is_empty() => tr!("数值"),
                _ => title,
            })
            .aria_value(value.clone())
            .flex_1()
            .min_w_0()
            .h(px(29.))
            .px(px(6.))
            .justify_between()
            .cursor(CursorStyle::IBeam)
            .rounded_none()
            .border_b_1()
            .border_color(rgb(if field.is_some() {
                theme::accent()
            } else {
                theme::track()
            }))
            .when(field.is_some(), |d| d.bg(rgb(theme::panel())))
            .child(hint(title))
            .child(
                div()
                    .when(field.is_some_and(|f| f.selected), |s| {
                        s.bg(rgb(theme::selection()))
                    })
                    .child(if field.is_some_and(|f| !f.selected) {
                        format!("{value}│")
                    } else {
                        value
                    }),
            )
    }
    #[track_caller]
    pub(super) fn slider(&self, title: &'static str, p: Param, cx: &mut Cx) -> Div {
        let (n, min, max) = self.range(p);
        let t = (n - min) as f32 / (max - min).max(1) as f32;
        let value = match p {
            P::Ev | P::BgEv => format!("{:.1} EV", n as f32 / 10.),
            P::Inset | P::PaintOffset => format!("{:.1}%", n as f32 / 10.),
            P::Tolerance | P::Falloff
                if self.tool == Tool::Key
                    && self.settings.key.metric == pico::mask::Metric::Hue
                    && !self.settings.key.has_neutral_sample()
                    && self.settings.key.ramp.is_none() =>
            {
                format!("{n}°")
            }
            P::Hue | P::StampAngle => format!("{n}°"),
            P::Angle => format!("{:.1}°", n as f32 / 10.),
            P::Feather => format!("{:.1} px", n as f32 / 10.),
            P::LensFactor => format!("{n}×"),
            P::Grain | P::LensDiameter | P::Fringe => format!("{n} px"),
            P::Radius if n > 0 => format!("{} × {}", n * 2 + 1, n * 2 + 1),
            P::Fade
            | P::Inner
            | P::Noise
            | P::Mix
            | P::Dither
            | P::GradeColor
            | P::GradeLight
            | P::Position
            | P::ShadowOpacity
            | P::BgDesaturate
            | P::PaintOpacity
            | P::Amount
            | P::HeadSize
            | P::AlphaOpacity
            | P::AlphaAmount
            | P::PaddingBlur
            | P::PaddingShade
            | P::StampOpacity
            | P::StampGap
            | P::StampWidth
            | P::StampMargin
            | P::CloneOpacity
            | P::Softness
            | P::ShapeSoftness
            | P::InkOpacity
            | P::VariantQuality
            | P::SliceQuality
            | P::Quality
            | P::Opacity => format!("{n}%"),
            _ => n.to_string(),
        };
        let value_for_reader = value.clone();
        let editor = cx.entity().downgrade();
        let step = |delta: i32| {
            let view = editor.clone();
            move |_: Option<&_>, _: &mut Window, cx: &mut App| {
                let _ = view.update(cx, |app, cx| {
                    if app.busy.is_none() && app.commit_field(cx) {
                        let (n, min, max) = app.range(p);
                        app.set_number(p, (n + delta).clamp(min, max), cx);
                        cx.notify();
                    }
                });
            }
        };
        let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let copy = bounds.clone();
        col()
            .gap_0()
            .child(row().justify_between().child(title).child({
                let f = self.field.as_ref().filter(|f| f.param == p);
                button(A::Focus(p), cx)
                    .debug_selector(move || format!("adjust-{p:?}"))
                    .aria_label(trf!("输入{title}"))
                    .aria_description(tr!("方向键微调，按住 Shift 每次调整 10 格"))
                    .tooltip(|_, cx| {
                        cx.new(|_| Tip(tr!("方向键微调，按住 Shift 每次调整 10 格").into()))
                            .into()
                    })
                    .on_key_down(cx.listener(move |app, event: &KeyDownEvent, _, cx| {
                        let key = &event.keystroke;
                        let modifiers = key.modifiers;
                        if app.busy.is_some()
                            || app.field.is_some()
                            || app.entry.active
                            || app.popup.is_some()
                            || modifiers.platform
                            || modifiers.control
                            || modifiers.alt
                        {
                            return;
                        }
                        let step = if modifiers.shift { 10 } else { 1 };
                        let (n, min, max) = app.range(p);
                        let value = match key.key.as_str() {
                            "left" | "down" => (n - step).max(min),
                            "right" | "up" => (n + step).min(max),
                            "home" => min,
                            "end" => max,
                            _ => return,
                        };
                        cx.stop_propagation();
                        if value != n {
                            app.set_number(p, value, cx);
                            cx.notify();
                        }
                    }))
                    .aria_value(value.clone())
                    .h(px(24.))
                    .px(px(5.))
                    .mr(px(-5.))
                    .cursor(CursorStyle::IBeam)
                    .text_size(px(12.))
                    .text_color(rgb(theme::muted()))
                    .when(f.is_some(), |d| {
                        d.border_1()
                            .border_color(rgb(theme::accent()))
                            .text_color(rgb(theme::ink()))
                    })
                    .child(
                        div()
                            .when(f.is_some_and(|f| f.selected), |d| {
                                d.bg(rgb(theme::selection()))
                            })
                            .child(match f {
                                None => value,
                                Some(f) if f.selected => f.text.clone(),
                                Some(f) => format!("{}│", f.text),
                            }),
                    )
            }))
            .child(
                div()
                    .id(SharedString::from(format!("slide-{p:?}")))
                    .role(Role::Slider)
                    .debug_selector(move || format!("track-{p:?}"))
                    .when(min < 0 && max > 0, |d| {
                        d.tooltip(|_, cx| {
                            cx.new(|_| Tip(tr!("按住 Option 点按可归零").into())).into()
                        })
                    })
                    .aria_label(title)
                    .aria_value(value_for_reader)
                    .aria_min_numeric_value(min as f64)
                    .aria_max_numeric_value(max as f64)
                    .aria_numeric_value(n as f64)
                    .aria_numeric_value_step(1.)
                    .on_a11y_action(AccessibleAction::Increment, step(1))
                    .on_a11y_action(AccessibleAction::Decrement, step(-1))
                    .h(px(22.))
                    .cursor(CursorStyle::ResizeLeftRight)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |app, e: &MouseDownEvent, _, cx| {
                            if app.busy.is_some() || !app.commit_field(cx) {
                                return;
                            }
                            app.entry.blur();
                            if e.modifiers.alt && min < 0 && max > 0 {
                                if app.range(p).0 != 0 {
                                    app.set_number(p, 0, cx);
                                }
                                return;
                            }
                            let track = copy.get();
                            let x = f32::from(track.origin.x) + 7.;
                            let width = (f32::from(track.size.width) - 14.).max(1.);
                            let new = ((f32::from(e.position.x) - x) / width).clamp(0., 1.);
                            app.settings.paint_history.end_drag();
                            app.settings.overlay_history.end_drag();
                            app.drag = Some(Drag::Slider(p, x, width, min, max));
                            app.set_number(p, min + (new * (max - min) as f32).round() as i32, cx)
                        }),
                    )
                    .child(
                        gpui::canvas(
                            move |b, _, _| bounds.set(b),
                            move |b, _, window, _| {
                                let x = b.origin.x + px(7.);
                                let y = b.center().y;
                                let len = b.size.width - px(14.);
                                let zero = if min < 0 && max > 0 {
                                    -(min as f32) / (max - min) as f32
                                } else {
                                    0.
                                };
                                let t = t.clamp(0., 1.);
                                for (start, width, color) in [
                                    (0., 1., theme::track()),
                                    (t.min(zero), (t - zero).abs(), theme::action()),
                                ] {
                                    if width > 0. {
                                        window.paint_quad(
                                            fill(
                                                Bounds::new(
                                                    point(x + len * start, y - px(1.5)),
                                                    size(len * width, px(3.)),
                                                ),
                                                rgb(color),
                                            )
                                            .corner_radii(px(1.5)),
                                        );
                                    }
                                }
                                if zero > 0. {
                                    window.paint_quad(fill(
                                        Bounds::new(
                                            point(x + len * zero, y - px(3.5)),
                                            size(px(1.), px(7.)),
                                        ),
                                        rgb(theme::muted()),
                                    ));
                                }
                                let center = x + len * t;
                                for (r, dy, c) in [
                                    (8., 1., 0x00000014),
                                    (7.5, 0.5, 0x00000026),
                                    (7., 0., 0xffffffff),
                                ] {
                                    window.paint_quad(
                                        fill(
                                            Bounds::new(
                                                point(center - px(r), y + px(dy - r)),
                                                size(px(2. * r), px(2. * r)),
                                            ),
                                            rgba(c),
                                        )
                                        .corner_radii(px(r)),
                                    );
                                }
                            },
                        )
                        .size_full(),
                    ),
            )
    }
    pub(super) fn source_swatches(&self, target: bool, cx: &mut Cx) -> Div {
        let pins = self.dominant();
        if pins.is_empty() {
            return div();
        }
        let current = if target {
            self.target()
        } else {
            self.settings.sample
        };
        row()
            .gap(px(7.))
            .child(hint(tr!("主色")))
            .child(
                row()
                    .flex_1()
                    .gap(px(4.))
                    .children(pins.iter().enumerate().map(|(i, pin)| {
                        let color = pin.color;
                        let code = number(color);
                        plain_button(A::Dominant(i, target), cx)
                            .aria_label(trf!("图片主色 #{code:06X}"))
                            .px_0()
                            .flex_1()
                            .max_w(px(25.))
                            .h(px(22.))
                            .rounded(px(4.))
                            .border_1()
                            .border_color(rgba(theme::swatch_edge()))
                            .bg(rgb(code))
                            .when(color == current, |d| {
                                d.border_color(rgb(theme::ink())).child(glyph(
                                    "check",
                                    14.,
                                    theme::swatch_ink(color),
                                ))
                            })
                            .hover(move |d| d.border_color(rgb(theme::ink())).bg(rgb(code)))
                            .tooltip(move |_, cx| {
                                cx.new(|_| {
                                    Tip(format!(
                                        "{}  #{}",
                                        if target { tr!("填充") } else { tr!("取样") },
                                        controls::hex(color)
                                    )
                                    .into())
                                })
                                .into()
                            })
                    })),
            )
            .when(
                !target
                    || self.tool != Tool::Remap
                        && (self.tool != Tool::Key
                            || !matches!(self.settings.key.mode, Match::Sample(..))
                            || self.settings.brush != 0
                            || self.settings.vector.is_some()),
                |d| {
                    d.child(
                        button(A::CopyPalette, cx)
                            .w(px(23.))
                            .px_0()
                            .h(px(24.))
                            .child(icon("copy", 14.)),
                    )
                },
            )
    }
    pub(super) fn palette(&self, cx: &mut Cx) -> Div {
        let target = self.target();
        let colors = [
            0xffffff,
            0x3f3f3f,
            if self.tool == Tool::Extract {
                0
            } else {
                0x101315
            },
            0xe45239,
            0xffbb49,
            0x5c9971,
            0x146f73,
            0x377edf,
            0x8558b4,
        ];
        col()
            .gap(px(12.))
            .child(
                row()
                    .gap(px(7.))
                    .child(
                        plain_button(A::Details, cx)
                            .px_0()
                            .size(px(32.))
                            .rounded(px(4.))
                            .border_1()
                            .border_color(rgba(theme::swatch_edge()))
                            .bg(rgb(number(target)))
                            .hover(move |d| {
                                d.bg(rgb(number(target))).border_color(rgb(theme::ink()))
                            })
                            .child(glyph("palette", 14., theme::swatch_ink(target))),
                    )
                    .child(self.field("#", P::Target, cx))
                    .child(button(A::CopyHex, cx).px(px(3.)).child(icon("copy", 15.)))
                    .child(
                        button(A::PickTarget, cx)
                            .when(self.pick_target, |s| s.bg(rgb(theme::selected())))
                            .child(icon("key", 17.))
                            .child(tr!("取色")),
                    ),
            )
            .when_some(self.settings.picker, |d, color| {
                d.child(self.color_map(false, color, cx))
                    .child(self.color_map(true, color, cx))
                    .child(self.source_swatches(true, cx))
                    .child(self.saved_colors(cx))
                    .child(
                        row().gap(px(6.)).children(
                            ["R", "G", "B"]
                                .into_iter()
                                .enumerate()
                                .map(|(i, s)| self.field(s, P::Channel(i), cx).px(px(6.))),
                        ),
                    )
            })
            .child(
                row()
                    .justify_between()
                    .children(colors.into_iter().map(|c| {
                        button(A::Color(color(c)), cx)
                            .aria_label(trf!("颜色 #{c:06X}"))
                            .aria_selected(number(target) == c)
                            .px_0()
                            .size(px(23.))
                            .rounded(px(12.))
                            .border_1()
                            .border_color(if number(target) == c {
                                rgb(theme::accent())
                            } else {
                                rgba(theme::swatch_edge())
                            })
                            .child(
                                div()
                                    .size(px(if number(target) == c { 17. } else { 21. }))
                                    .rounded_full()
                                    .bg(rgb(c))
                                    .when(number(target) == c, |d| {
                                        d.flex().items_center().justify_center().child(glyph(
                                            "check",
                                            13.,
                                            theme::swatch_ink(target),
                                        ))
                                    }),
                            )
                    })),
            )
    }
}

fn thumb(scroll: &ScrollHandle) -> Option<(Bounds<Pixels>, f32)> {
    let view = scroll.bounds();
    let extra = scroll.max_offset().y;
    let track = view.size.height - px(8.);
    if extra <= px(0.) || track <= px(28.) {
        return None;
    }
    let height = (track * (view.size.height / (view.size.height + extra))).max(px(24.));
    let ratio = extra / (track - height);
    let origin = point(
        view.right() - px(8.),
        view.origin.y + px(4.) - scroll.offset().y / ratio,
    );
    Some((Bounds::new(origin, size(px(4.), height)), ratio))
}
impl Pico {
    pub(crate) fn active_scroll(&self) -> &ScrollHandle {
        #[cfg(target_os = "macos")]
        if let Some(p) = &self.pages {
            return &p.scroll;
        }
        if let Some(s) = &self.batch {
            return &s.options_scroll;
        }
        if let Some(f) = &self.finder {
            return &f.scroll;
        }
        if let Some(i) = &self.info {
            return &i.scroll;
        }
        &self.inspector_scroll
    }
    pub(super) fn scroll_panel(&self, id: &'static str, content: Div, cx: &mut Cx) -> Div {
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                col()
                    .id(id)
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(self.active_scroll())
                    .on_action(cx.listener(|app, request: &RevealFocus, _, cx| {
                        let scroll = app.active_scroll();
                        let viewport = scroll.bounds();
                        let item = request.0.get();
                        if item.size.height == px(0.) {
                            return;
                        }
                        let dy = (item.top() - viewport.top() - px(12.)).min(px(0.))
                            + (item.bottom() - viewport.bottom() + px(12.)).max(px(0.));
                        if dy != px(0.) {
                            scroll.set_offset(scroll.offset() - point(px(0.), dy));
                            cx.notify();
                        }
                    }))
                    .child(content.flex_none()),
            )
            .child(self.scrollbar(cx))
    }
    pub(super) fn scrollbar(&self, cx: &mut Cx) -> impl IntoElement {
        let handle = self.active_scroll().clone();
        let held = matches!(self.drag, Some(Drag::Scroll(..)));
        div()
            .id("inspector-bar")
            .absolute()
            .top_0()
            .bottom_0()
            .right_0()
            .w(px(13.))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|app, event: &MouseDownEvent, _, cx| {
                    if let Some((bounds, ratio)) = thumb(app.active_scroll()) {
                        let y = event.position.y;
                        let mut start = app.active_scroll().offset().y;
                        if y < bounds.origin.y || y > bounds.bottom() {
                            start = (start - (y - bounds.center().y) * ratio)
                                .clamp(-app.active_scroll().max_offset().y, px(0.));
                            app.active_scroll().set_offset(point(px(0.), start));
                        }
                        app.drag = Some(Drag::Scroll(y, start, ratio));
                        cx.notify();
                    }
                }),
            )
            .child(
                gpui::canvas(
                    |_, _, _| (),
                    move |_, _, window, _| {
                        if let Some((bounds, _)) = thumb(&handle) {
                            let color = if held {
                                0x717176
                            } else {
                                theme::choose(0xc4c4c7, 0x626267)
                            };
                            window.paint_quad(fill(bounds, rgb(color)).corner_radii(px(2.)));
                        }
                    },
                )
                .size_full(),
            )
    }
}

pub(super) struct Tip(pub(super) SharedString);
impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .text_size(px(12.))
            .line_height(px(18.))
            .text_color(rgb(theme::paper()))
            .bg(rgb(theme::choose(0x333337, 0xeaeaed)))
            .max_w(px(380.))
            .px(px(9.))
            .py(px(5.))
            .rounded(px(5.))
            .shadow_sm()
            .child(self.0.clone())
    }
}
fn help(a: Command) -> Option<&'static str> {
    Some(match a {
        A::Batch(batch::BatchCommand::Open) => tr!("批量处理"),
        A::Tool(Tool::Local) => tr!("局部画笔"),
        A::Tool(Tool::Outline) => tr!("轮廓描边"),
        A::Tool(Tool::Slices) => tr!("切图"),
        A::Tool(Tool::Variants) => tr!("多尺寸导出"),
        A::Tool(Tool::Alpha) => tr!("调整透明度"),
        A::Tool(Tool::Remap) => tr!("多色分别替换"),
        A::Tool(Tool::Extract) => tr!("提取线稿"),
        A::MapRemove => tr!("恢复原色"),
        A::MapSwap => tr!("互换两色"),
        A::Spotlight => tr!("突出选区"),
        A::FlipRatio => tr!("交换宽高"),
        A::Transform(Transform::Left) => tr!("向左旋转 90°"),
        A::Transform(Transform::Right) => tr!("向右旋转 90°"),
        A::Transform(Transform::FlipH) => tr!("水平翻转"),
        A::Transform(Transform::FlipV) => tr!("垂直翻转"),
        A::CaptionSpace => tr!("预留题注区"),
        A::Screenshot => tr!("套用截图样式"),
        A::Restore => tr!("还原原图"),
        A::DeleteMark => tr!("删除标注"),
        A::Fonts => tr!("选择字体"),
        A::CompareSizes => tr!("比较导出体积"),
        A::VectorMode => tr!("切换矢量与位图换色"),
        A::Guide => tr!("使用指南   ⌘/"),
        A::Open => tr!("打开图片   ⌘O"),
        A::Tool(Tool::Browse) => tr!("完成编辑并返回浏览"),
        A::Tool(Tool::Key) => tr!("换色与抠图   1"),
        A::Tool(Tool::Crop) => tr!("裁剪、旋转与翻转   2"),
        A::Tool(Tool::Size) => tr!("调整尺寸   3"),
        A::Tool(Tool::Tone) => tr!("色彩调整   4"),
        A::Tool(Tool::Region) => tr!("局部模糊与打码   5"),
        A::Tool(Tool::Frame) => tr!("画布与背景   6"),
        A::Tool(Tool::Filter) => tr!("图像滤镜   7"),
        A::Tool(Tool::Mark) => tr!("标注与水印   8"),
        A::Tool(Tool::Stamp) => tr!("添加水印   0"),
        A::Tool(Tool::Correct) => tr!("旋转与校正   9"),
        A::Tool(Tool::Read) => tr!("提取文字   T"),
        A::Tool(Tool::Export) => tr!("导出设置   ⌘S"),
        A::CopyAdjustment(_) => tr!("复制这一步的调整参数"),
        A::PasteAdjustment => tr!("粘贴调整   ⌥⌘V"),
        A::Duplicate => tr!("制作副本   ⌘D"),
        A::Tool(Tool::History) => tr!("查看编辑历史与还原原图"),
        A::Undo => tr!("撤销   ⌘Z"),
        A::Redo => tr!("重做   ⇧⌘Z"),
        A::Copy => tr!("复制 PNG   ⌘C"),
        A::CopyPalette => tr!("复制图片主色，每行一个颜色代码"),
        A::Find => tr!("查找工具   ⌘K"),
        A::Info => tr!("图片信息   ⌘I"),
        A::Neighbor(false) => tr!("同目录上一张  ⌥←"),
        A::Neighbor(true) => tr!("同目录下一张  ⌥→"),
        A::CopyHex => tr!("复制颜色代码"),
        A::PickTarget => tr!("从图中取色"),
        A::Details => tr!("展开或收起选色器"),
        A::Save => tr!("另存为   ⇧⌘S"),
        A::Apply => tr!("应用当前调整   Return"),
        A::Reset => tr!("取消本次调整   Esc"),
        A::Split => tr!("分屏对比，空格查看整张"),
        A::SampleArea(_) => tr!("切换取色范围 · 单点、3 × 3、5 × 5、9 × 9   [ ]"),
        A::Swatches(swatches::Action::Save) => tr!("将当前颜色加入色板"),
        A::Swatches(swatches::Action::Remove(_)) => tr!("移除颜色"),
        A::Swatches(swatches::Action::Copy(_)) => tr!("复制颜色"),
        A::Inspect => tr!("放大并复制颜色   I"),
        A::PixelGrid => tr!("切换像素网格   G"),
        A::VectorBackground => tr!("隐藏最底层铺满画布的纯色填充，保留前景的同色图形"),
        A::VectorView => tr!("切换 SVG 矢量预览与原始像素，取色时使用像素视图"),
        A::Backdrop | A::BackdropMenu => tr!("切换透明区域底色，不影响导出"),
        A::Zoom(10) => tr!("放大   ⌘+"),
        A::Zoom(-10) => tr!("缩小   ⌘−"),
        A::Zoom(100) => tr!("实际大小   ⌘1"),
        A::Zoom(0) => tr!("适应窗口   ⌘0"),
        A::ProtectColor(_) => tr!("移除这一种保护色"),
        A::RemovePin(_) => tr!("移除这个取样点"),
        A::Shade => tr!("以主取样色为基准，保留阴影和高光"),
        A::ZoomMask(false) => tr!("定位蒙版中非黑色的区域，包括半透明边缘"),
        A::ZoomMask(true) => tr!("定位蒙版中非白色的区域，包括半透明边缘"),
        A::MatchBy(pico::mask::Metric::Color) => {
            tr!("综合比较颜色和明暗，容差与过渡都为 0 时精确匹配 RGB")
        }
        A::MatchBy(pico::mask::Metric::Hue) => {
            tr!("忽略深浅，按色相角度选择。灰色样本只匹配明暗相近的灰色")
        }
        A::MatchBy(pico::mask::Metric::Luma) => tr!("忽略颜色，选中明暗相似的像素"),
        A::PastePhoto => tr!("把剪贴板图片放到透明区域下方"),
        A::CopyOverlay => tr!("按当前变换和不透明度复制透明 PNG，不含底图"),
        A::CopyCutout(false) => tr!("从调整前的图片复制选中区域，自动去掉透明边缘"),
        A::CopyCutout(true) => tr!("从调整前的图片复制未选区域，自动去掉透明边缘"),
        A::ManualLevels => tr!("拖动直方图上的黑场和白场，或输入数值"),
        A::ResetLevels => tr!("恢复黑场 0、白场 255"),
        A::Levels => tr!("自动拉伸亮度范围"),
        _ => return None,
    })
}
