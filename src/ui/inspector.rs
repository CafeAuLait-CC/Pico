use super::*;

impl Pico {
    /// Keep disclosure state out of the edit history. When a section opens near
    /// the footer, reveal its first controls without scrolling the heading away.
    pub(super) fn disclosure(
        &self,
        section: Section,
        title: &'static str,
        summary: impl Into<SharedString>,
        cx: &mut Cx,
    ) -> Stateful<Div> {
        let open = self.settings.expanded.contains(&section);
        let summary = summary.into();
        let id = format!("section-{section:?}");
        control_row(SharedString::from(id.clone()))
            .debug_selector(move || id)
            .role(Role::DisclosureTriangle)
            .aria_label(title)
            .aria_value(summary.clone())
            .aria_expanded(open)
            .h(px(30.))
            .gap(px(6.))
            .cursor_pointer()
            .hover(|d| d.bg(rgb(theme::panel())))
            .child(icon(if open { "down" } else { "next" }, 14.))
            .child(label(title).flex_none())
            .child(spacer())
            .child(hint(summary).truncate())
            .on_click(cx.listener(move |app, event: &ClickEvent, w, cx| {
                if !matches!(event, ClickEvent::Keyboard(_)) {
                    w.focus(&app.focus, cx);
                }
                app.dispatch(A::ToggleSection(section), w, cx);
                if !open && app.settings.expanded.contains(&section) {
                    let scroll = &app.inspector_scroll;
                    let delta = event.position().y + px(148.) - scroll.bounds().bottom();
                    if delta > px(0.) {
                        scroll.set_offset(scroll.offset() - point(px(0.), delta));
                    }
                }
            }))
    }
    pub(super) fn coords(&self, cx: &mut Cx) -> Div {
        col()
            .gap(px(8.))
            .child(
                row()
                    .gap(px(8.))
                    .child(self.field(tr!("宽"), P::CropW, cx))
                    .child(self.field(tr!("高"), P::CropH, cx)),
            )
            .child(
                row()
                    .gap(px(8.))
                    .child(self.field("X", P::X, cx))
                    .child(self.field("Y", P::Y, cx)),
            )
    }
    fn panel_body(&self, cx: &mut Cx) -> Div {
        let s = &self.settings;
        match self.tool {
            Tool::Browse => unreachable!("browsing has no tool inspector"),
            Tool::Key => {
                if let Some(paints) = &s.vector {
                    self.vector_panel(paints, cx)
                } else {
                    self.key_panel(cx)
                }
            }
            Tool::Remap => self.remap_panel(cx),
            Tool::Alpha => self.alpha_panel(cx),
            Tool::Extract => self.extract_panel(cx),
            Tool::Crop => self.crop_panel(cx),
            Tool::Size => self.size_panel(cx),
            Tool::Tone => self.tone_panel(cx),
            Tool::Local => self.local_panel(cx),
            Tool::Region => self.region_panel(cx),
            Tool::Outline => self.outline_panel(cx),
            Tool::Frame => self.frame_panel(cx),
            Tool::Filter => self.filters(cx),
            Tool::Read => self.read_panel(cx),
            Tool::History => self.history_panel(cx),
            Tool::Compare => self.comparison_panel(cx),
            Tool::Variants => self.variants_panel(cx),
            Tool::Slices => self.slices_panel(cx),
            Tool::Correct => self.correct_panel(cx),
            Tool::Mark | Tool::Stamp | Tool::Overlay => col()
                .gap(px(15.))
                .child(tabs(
                    [
                        (tr!("标注"), A::Tool(Tool::Mark), self.tool == Tool::Mark),
                        (
                            tr!("贴图"),
                            A::Tool(Tool::Overlay),
                            self.tool == Tool::Overlay,
                        ),
                        (tr!("水印"), A::Tool(Tool::Stamp), self.tool == Tool::Stamp),
                    ],
                    cx,
                ))
                .child(if self.tool == Tool::Mark {
                    self.mark_panel(cx)
                } else if self.tool == Tool::Overlay {
                    self.overlay_panel(cx)
                } else {
                    self.stamp_panel(cx)
                }),
            Tool::Export => self.export_panel(cx),
        }
    }
    pub(super) fn inspector(&self, cx: &mut Cx) -> Div {
        if let Some(info) = &self.info {
            return self.info_panel(info, cx);
        }
        let export = self.tool == Tool::Export;
        let show_apply = !matches!(
            self.tool,
            Tool::History
                | Tool::Compare
                | Tool::Export
                | Tool::Slices
                | Tool::Variants
                | Tool::Read
        ) && self.progress.is_none()
            && !self.drawing_polygon()
            && self.settings.pieces.is_none()
            && !(self.tool == Tool::Crop && self.pending.is_some());
        col()
            .flex_none()
            .w(px(inspector_width()))
            .h_full()
            .border_l_1()
            .border_color(rgb(theme::line()))
            .child(
                row()
                    .px(px(20.))
                    .h(px(50.))
                    .flex_none()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(if self.settings.vector.is_some() {
                                tr!("矢量换色")
                            } else {
                                self.tool.label()
                            }),
                    )
                    .when(
                        matches!(self.tool, Tool::Alpha | Tool::Remap | Tool::Extract)
                            && self.settings.vector.is_none(),
                        |d| {
                            d.child(spacer()).child(
                                button(A::Tool(Tool::Key), cx)
                                    .text_size(px(12.))
                                    .child(tr!("换色抠图")),
                            )
                        },
                    )
                    .when(matches!(self.tool, Tool::Frame | Tool::Outline), |d| {
                        let (tool, name) = if self.tool == Tool::Frame {
                            (Tool::Outline, tr!("轮廓描边"))
                        } else {
                            (Tool::Frame, tr!("画布背景"))
                        };
                        d.child(spacer())
                            .child(button(A::Tool(tool), cx).text_size(px(12.)).child(name))
                    })
                    .when(matches!(self.tool, Tool::Region | Tool::Local), |d| {
                        let (t, name) = if self.tool == Tool::Local {
                            (Tool::Region, tr!("矩形"))
                        } else {
                            (Tool::Local, tr!("画笔"))
                        };
                        d.child(spacer())
                            .child(button(A::Tool(t), cx).text_size(px(12.)).child(name))
                    })
                    .when(matches!(self.tool, Tool::Export | Tool::Variants), |d| {
                        let (t, name) = if export {
                            (Tool::Variants, tr!("多尺寸导出"))
                        } else {
                            (Tool::Export, tr!("单张导出"))
                        };
                        d.child(button(A::Tool(t), cx).text_size(px(12.)).child(name))
                    })
                    .when(matches!(self.tool, Tool::Crop | Tool::Slices), |d| {
                        let (t, label) = if self.tool == Tool::Slices {
                            (Tool::Crop, tr!("裁剪"))
                        } else {
                            (Tool::Slices, tr!("切图"))
                        };
                        d.child(spacer())
                            .child(button(A::Tool(t), cx).text_size(px(12.)).child(label))
                    })
                    .when(
                        self.tool == Tool::Key
                            && self.pending.is_none()
                            && !self.drawing_polygon()
                            && self
                                .doc
                                .as_ref()
                                .is_some_and(|d| d.current.image.svg.is_some()),
                        |d| {
                            d.when(self.settings.vector.is_some(), |d| d.child(spacer()))
                                .child(button(A::VectorMode, cx).text_size(px(12.)).child(
                                    if self.settings.vector.is_some() {
                                        tr!("位图换色")
                                    } else {
                                        tr!("矢量换色")
                                    },
                                ))
                        },
                    )
                    .when(
                        cfg!(target_os = "macos")
                            && matches!(self.tool, Tool::Correct | Tool::Read),
                        |d| {
                            let (target, label) = if self.tool == Tool::Read {
                                (Tool::Correct, tr!("校正"))
                            } else {
                                (Tool::Read, tr!("提取文字"))
                            };
                            d.child(spacer())
                                .child(button(A::Tool(target), cx).text_size(px(12.)).child(label))
                        },
                    )
                    .when(self.tool == Tool::History, |d| {
                        d.child(button(A::Restore, cx).child(tr!("还原原图")))
                    })
                    .when(
                        !show_apply
                            && !export
                            && self.settings.pieces.is_none()
                            && !matches!(self.tool, Tool::History | Tool::Compare),
                        |d| {
                            d.child(
                                button(A::Reset, cx)
                                    .text_size(px(12.))
                                    .text_color(rgb(theme::muted()))
                                    .child(if self.drawing_polygon() {
                                        tr!("取消多边形")
                                    } else if self.mask_origin.is_some() {
                                        tr!("返回原选区")
                                    } else {
                                        tr!("重置")
                                    }),
                            )
                        },
                    ),
            )
            .child(self.scroll_panel(
                "inspector",
                self.panel_body(cx).px(px(20.)).pt(px(5.)).pb(px(20.)),
                cx,
            ))
            .child(line())
            .child(
                row()
                    .px(px(20.))
                    .py(px(12.))
                    .id("inspector-actions")
                    .flex_none()
                    .gap(px(8.))
                    .when(show_apply, |d| {
                        d.child(button(A::Reset, cx).child(if self.mask_origin.is_some() {
                            tr!("返回原选区")
                        } else if self.pending.is_some() {
                            tr!("取消")
                        } else {
                            tr!("重置")
                        }))
                        .child(spacer())
                    })
                    .when(self.tool == Tool::Crop && self.pending.is_some(), |d| {
                        d.child(
                            border_button(A::Duplicate, tr!("从选区新建"), cx)
                                .h(px(36.))
                                .flex_1(),
                        )
                    })
                    .child(if let Some(p) = &self.progress {
                        border_button(A::StopExport, p.button(), cx)
                            .h(px(36.))
                            .flex_1()
                    } else if self.drawing_polygon() {
                        primary(A::Apply, tr!("闭合选区"), cx).flex_1()
                    } else if self.settings.pieces.is_some() {
                        primary(A::Pieces(pieces::Action::Save), tr!("全部导出 PNG…"), cx).flex_1()
                    } else if export {
                        primary(A::Save, tr!("另存为…"), cx).flex_1()
                    } else if matches!(self.tool, Tool::History | Tool::Compare) {
                        primary(
                            A::ReturnToEditor,
                            if self.previous_tool == Tool::Browse {
                                tr!("返回浏览")
                            } else {
                                tr!("返回编辑")
                            },
                            cx,
                        )
                        .flex_1()
                    } else if self.tool == Tool::Variants {
                        primary(
                            A::Variants(variants::Action::Start),
                            tr!("导出所有尺寸…"),
                            cx,
                        )
                        .flex_1()
                    } else if self.tool == Tool::Slices {
                        primary(
                            A::Slices(slices::SliceCommand::Save),
                            if self.settings.strip.active {
                                tr!("导出动图…")
                            } else if self.settings.slice_pdf.active {
                                tr!("导出多页 PDF…")
                            } else if self.free_slicing() {
                                tr!("导出全部切片…")
                            } else {
                                tr!("导出选中切片…")
                            },
                            cx,
                        )
                        .flex_1()
                    } else if self.tool == Tool::Read {
                        self.reading_button(cx).flex_1()
                    } else {
                        if self.pending.is_some() || self.field.is_some() {
                            primary(A::Apply, tr!("应用"), cx)
                                .min_w(px(96.))
                                .child(glyph("check", 14., 0xffffff))
                        } else {
                            row()
                                .id("apply-disabled")
                                .justify_center()
                                .rounded(px(6.))
                                .min_w(px(96.))
                                .h(px(31.))
                                .bg(rgb(theme::panel()))
                                .text_color(rgb(theme::muted()))
                                .child(tr!("应用"))
                        }
                    }),
            )
    }
}
