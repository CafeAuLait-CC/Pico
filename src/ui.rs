mod alpha;
mod backings;
pub(crate) mod batch;
pub(crate) mod blank;
pub(crate) mod compare;
mod correct;
mod crop;
mod export;
pub(crate) mod filters;
mod frame;
mod gif;
use gif::GifProof;
mod history;
pub(crate) mod info;
mod inspector;
mod key;
mod markup;
#[cfg(target_os = "macos")]
pub(crate) mod pages;
mod picker;
pub(crate) mod pieces;
pub(crate) mod popup;
pub(crate) mod print;
pub(crate) mod qr;
pub(crate) mod read;
mod region;
mod remap;
pub(crate) mod search;
pub(crate) mod slices;
pub(crate) mod swatches;
mod tone;
pub(crate) mod variants;
mod vector;
pub(crate) mod viewer;
mod widgets;
use super::*;
use Command as A;
use Param as P;
use controls::{color, number};
pub(crate) use widgets::RevealFocus;
use widgets::*;

pub(crate) mod theme;
fn localized_width(zh: f32, en: f32) -> f32 {
    if pico::i18n::english() { en } else { zh }
}
fn inspector_width() -> f32 {
    localized_width(294., 346.)
}
type Cx<'a> = Context<'a, Pico>;
fn status_text(text: &str) -> Stateful<Div> {
    let full = SharedString::from(text.to_owned());
    div()
        .flex_1()
        .min_w_0()
        .truncate()
        .id("status-message")
        .role(Role::Status)
        .aria_label(full.clone())
        .child(full.clone())
        .tooltip(move |_, cx| cx.new(|_| Tip(full.clone())).into())
}
/// Reserve the native traffic lights only for windowed macOS content.
/// All document, batch and page toolbars share the same leading inset.
fn titlebar(window: &Window) -> Div {
    let native = cfg!(target_os = "macos") && !window.is_fullscreen();
    row()
        .h(px(50.))
        .flex_none()
        .bg(rgb(theme::bar()))
        .pl(px(if native { 86. } else { 13. }))
        .pr(px(13.))
        .border_b_1()
        .border_color(rgb(theme::line()))
}

impl Pico {
    fn sidebar(&self, compact: bool, cx: &mut Cx) -> Div {
        // Reserve the selection stripe even on inactive rows and the Guide button.
        let sidebar_row = |button: Stateful<Div>| {
            button
                .w_full()
                .h(px(35.))
                .px_0()
                .gap(px(10.))
                .rounded_none()
                .border_l(px(3.))
                .border_color(rgba(0))
                .when(!compact, |d| d.justify_start().pl(px(13.)))
                .when(compact, |d| d.pr(px(3.)))
        };
        let tools = [
            (Tool::Key, "key", tr!("换色")),
            (Tool::Crop, "crop", tr!("裁剪")),
            (Tool::Size, "size", tr!("尺寸")),
            (Tool::Tone, "tone", tr!("调色")),
            (Tool::Region, "region", tr!("局部")),
            (Tool::Frame, "frame", tr!("画布")),
            (Tool::Filter, "filter", tr!("滤镜")),
            (Tool::Mark, "mark", tr!("标注")),
            (Tool::Correct, "correct", tr!("校正")),
            #[cfg(target_os = "macos")]
            (Tool::Read, "read", tr!("识别")),
        ];
        let mut list = col()
            .debug_selector(|| "sidebar".to_string())
            .w(px(if compact {
                52.
            } else {
                localized_width(104., 122.)
            }))
            .flex_none()
            .h_full()
            .bg(rgb(theme::choose(0xf3f3f5, 0x212123)))
            .border_r_1()
            .border_color(rgb(theme::line()))
            .py(px(14.))
            .gap(px(3.));
        for (i, (tool, name, title)) in tools.into_iter().enumerate() {
            if i == 3 || i == 7 {
                list = list.child(div().mx(px(14.)).my(px(6.)).child(line()));
            }
            let active = self.tool == tool
                || matches!(
                    (self.tool, tool),
                    (Tool::Extract | Tool::Alpha | Tool::Remap, Tool::Key)
                        | (Tool::Local, Tool::Region)
                        | (Tool::Outline, Tool::Frame)
                        | (Tool::Slices, Tool::Crop)
                        | (Tool::Stamp | Tool::Overlay, Tool::Mark)
                );
            let ink = if active {
                theme::accent()
            } else {
                theme::text()
            };
            list = list.child(
                sidebar_row(plain_button(A::Tool(tool), cx))
                    .aria_selected(active)
                    .text_color(rgb(ink))
                    .when(active, |d| {
                        d.border_color(rgb(theme::accent()))
                            .bg(rgb(theme::selected()))
                            .font_weight(FontWeight::SEMIBOLD)
                    })
                    .when(!active, |d| d.hover(|s| s.bg(rgb(theme::active()))))
                    .child(glyph(name, 18., ink))
                    .when(!compact, |d| d.child(title)),
            );
        }
        list.child(spacer()).child(
            sidebar_row(button(A::Guide, cx))
                .child(icon("help", 18.))
                .when(!compact, |d| d.child(tr!("指南"))),
        )
    }
    fn can_step(&self, doc: &Document, redo: bool) -> bool {
        let s = &self.settings;
        if self.tool == Tool::Read && s.reading.has_history() {
            s.reading.available(redo)
        } else if let Some(sheet) = &s.pieces {
            sheet.available(redo)
        } else if self.free_slicing() {
            s.cuts.available(redo)
        } else if self.drawing_polygon() {
            !redo || s.polygon.can_redo()
        } else if redo {
            s.polygon.can_redo()
                || s.overlay_history.can_redo()
                || s.ink.has_redo()
                || s.paint_history.available(true)
                || !s.redo.is_empty()
                || !s.regions.redo.is_empty()
                || (!doc.future.is_empty() && self.pending.is_none())
        } else {
            !doc.past.is_empty()
                || self.pending.is_some()
                || self.mask_origin.is_some()
                || s.ink.has_undo()
                || s.paint_history.available(false)
        }
    }
    fn toolbar(&self, doc: &Document, window: &Window, cx: &mut Cx) -> Div {
        let wide = window.viewport_size().width >= px(localized_width(1000., 1100.));
        let browse = self.tool == Tool::Browse;
        let history = !browse || !doc.past.is_empty() || !doc.future.is_empty();
        titlebar(window)
            .gap(px(3.))
            .child(
                button(A::Open, cx)
                    .debug_selector(|| "toolbar-open".into())
                    .child(icon("open", 17.))
                    .when(wide || browse, |d| d.child(tr!("打开"))),
            )
            .child(
                button(A::Batch(batch::BatchCommand::Open), cx)
                    .child(icon("batch", 17.))
                    .when(wide || browse, |d| d.child(tr!("批量"))),
            )
            .when(!browse, |d| {
                d.child(
                    button(A::Find, cx)
                        .when(self.finder.is_some(), |d| d.bg(rgb(theme::selected())))
                        .child(icon("find", 16.)),
                )
            })
            .when(history, |d| {
                d.child(separator())
                    .child(
                        button(A::Undo.enabled(self.can_step(doc, false)), cx)
                            .debug_selector(|| "toolbar-undo".into())
                            .child(icon("undo", 17.)),
                    )
                    .child(
                        button(A::Redo.enabled(self.can_step(doc, true)), cx)
                            .debug_selector(|| "toolbar-redo".into())
                            .child(icon("redo", 17.)),
                    )
                    .child(
                        button(A::Tool(Tool::History), cx)
                            .when(self.tool == Tool::History, |d| d.bg(rgb(theme::selected())))
                            .child(icon("history", 17.)),
                    )
            })
            .child(spacer())
            .when(doc.path.is_some(), |d| {
                d.child(
                    button(A::Neighbor(false), cx)
                        .px(px(4.))
                        .child(icon("prev", 14.)),
                )
            })
            .child(
                div()
                    .min_w_0()
                    .id("document-name")
                    .debug_selector(|| "document-name".into())
                    .max_w(px(300.))
                    .truncate()
                    .text_ellipsis_middle()
                    .font_weight(FontWeight::MEDIUM)
                    .child(doc.name.clone())
                    .tooltip({
                        let name = doc.name.clone();
                        move |_, cx| cx.new(|_| Tip(name.clone().into())).into()
                    }),
            )
            .when(self.dirty(), |d| {
                d.child(div().size(px(5.)).rounded_full().bg(rgb(theme::accent())))
            })
            .when_some(self.folder.as_ref(), |d, f| {
                d.child(hint(f.position()).flex_none())
            })
            .when(doc.path.is_some(), |d| {
                d.child(
                    button(A::Neighbor(true), cx)
                        .px(px(4.))
                        .child(icon("next", 14.)),
                )
            })
            .child(spacer())
            .when(!browse || self.before || !doc.past.is_empty(), |d| {
                d.child(
                    button(A::Split, cx)
                        .when(self.before, |d| {
                            d.bg(rgb(theme::selected())).text_color(rgb(theme::ink()))
                        })
                        .child(icon("compare", 17.))
                        .when(wide || self.before, |d| {
                            d.child(if self.before {
                                tr!("返回")
                            } else {
                                tr!("对比")
                            })
                        }),
                )
            })
            .child(
                button(A::Copy, cx)
                    .child(icon("copy", 16.))
                    .child(if self.copy_selection() {
                        tr!("复制选区")
                    } else {
                        tr!("复制")
                    }),
            )
            .child(separator())
            .when(browse, |d| d.child(popup::edit_menu(cx)))
            .when(!browse, |d| {
                d.child(
                    action(A::Tool(Tool::Browse), cx)
                        .debug_selector(|| "finish-editing".into())
                        .child(if self.pending.is_some() {
                            tr!("应用并完成")
                        } else {
                            tr!("完成")
                        }),
                )
            })
            .child(
                action(A::Tool(Tool::Export), cx)
                    .px(px(9.))
                    .font_weight(FontWeight::MEDIUM)
                    .debug_selector(|| "toolbar-export".into())
                    .when(browse, |d| d.text_color(rgb(theme::text())))
                    .child(glyph(
                        "export",
                        18.,
                        if browse {
                            theme::text()
                        } else {
                            theme::accent()
                        },
                    ))
                    .child(if self.tool == Tool::Slices && self.settings.strip.active {
                        tr!("导出动图")
                    } else if self.tool == Tool::Slices && self.settings.slice_pdf.active {
                        tr!("导出 PDF")
                    } else if self.tool == Tool::Slices {
                        tr!("导出切片")
                    } else if self.tool == Tool::Compare {
                        tr!("导出 PNG")
                    } else {
                        tr!("导出")
                    }),
            )
    }
    fn error_notice(&self, cx: &mut Cx) -> Div {
        row()
            .flex_none()
            .bg(rgb(theme::bar()))
            .border_t_1()
            .border_color(rgb(theme::line()))
            .px(px(15.))
            .py(px(5.))
            .gap(px(9.))
            .child(glyph("info", 16., theme::red()))
            .child(
                div()
                    .id("error-text")
                    .role(Role::Alert)
                    .aria_label(self.note.clone())
                    .flex_1()
                    .min_w_0()
                    .max_h(px(76.))
                    .overflow_y_scroll()
                    .text_color(rgb(theme::red()))
                    .child(self.note.clone()),
            )
            .child(
                control_row("dismiss-error")
                    .debug_selector(|| "dismiss-error".into())
                    .role(Role::Button)
                    .aria_label(tr!("关闭提示"))
                    .size(px(26.))
                    .justify_center()
                    .rounded(px(4.))
                    .cursor_pointer()
                    .hover(|d| d.bg(rgb(theme::active())))
                    .child(icon("close", 16.))
                    .on_click(cx.listener(|app, _, window, cx| {
                        app.note.clear();
                        app.error = false;
                        window.focus(&app.focus, cx);
                        cx.notify();
                    })),
            )
    }
    fn status(&self, probe: Option<String>, cx: &mut Cx) -> Div {
        let (w, h) = self.display_size();
        let export_status = self
            .progress
            .as_ref()
            .map(|p| p.status(self.busy.unwrap_or_default()));
        let message = if let Some(message) = export_status.as_deref() {
            message
        } else if let Some(b) = self.busy {
            b
        } else if let Some(f) = &self.finder {
            if f.fonts.is_some() {
                tr!("选择字体 · Esc 返回编辑")
            } else if f.guide {
                tr!("使用指南 · Esc 返回编辑")
            } else {
                tr!("查找工具 · Esc 返回编辑")
            }
        } else if self.info.is_some() {
            if self.error || self.note.is_empty() {
                tr!("图片信息 · Esc 返回编辑")
            } else {
                &self.note
            }
        } else if self.inspect && !self.error && !self.note.is_empty() && probe.is_none() {
            &self.note
        } else if let Some(text) = probe.as_deref() {
            text
        } else if self.inspect {
            if self.contrast.active {
                tr!("点击取色 · Shift 点击收集 · Esc 退出")
            } else {
                tr!("点击复制颜色 · Esc 退出")
            }
        } else if self.pick_target {
            if self.tool == Tool::Tone && self.settings.tone_tab == ToneTab::Mixer {
                tr!("点击图片选择原图中的色系")
            } else if self.tool == Tool::Tone {
                tr!("点击灰白区域校正白平衡")
            } else {
                tr!("点击图片选取目标颜色")
            }
        } else if self.split.is_some() {
            if self.tool == Tool::Compare && self.preview.is_some() {
                tr!("左为当前图，右为对比结果 · 拖动分隔线")
            } else if self.preview.is_some() {
                tr!("左为调整前，右为预览 · 拖动分隔线对比")
            } else {
                tr!("左为原图，右为当前图 · 拖动分隔线对比")
            }
        } else if self.before {
            if self.preview.is_some() {
                tr!("调整前 · 空格返回")
            } else {
                tr!("原图 · 空格返回")
            }
        } else if self.rendering || (self.live_export() && self.export_running) {
            tr!("正在更新预览…")
        } else if !self.error && !self.note.is_empty() {
            self.note.as_str()
        } else if self.proof_active() {
            tr!("拖动定位细节 · Option 拖动平移")
        } else if self.pair_cut() {
            tr!("拖动分界 · Option 拖动平移")
        } else if matches!(self.tool, Tool::Region | Tool::Local)
            && self.settings.paint == Treatment::Sample
            && !self.inspect
            && !self.mask
        {
            if self.settings.donor.is_none() || self.settings.resample {
                tr!("先点击可借用的纹理 · Option 拖动平移")
            } else if self.tool == Tool::Region {
                tr!("拖动框选修补范围 · ⌘ 点击重新取样")
            } else {
                tr!("十字为取样位置 · ⌘ 点击重新取样")
            }
        } else if self.mask && self.settings.mask_view != MaskView::Gray {
            if self.tool == Tool::Alpha {
                if self.settings.alpha.output == pico::alpha::Output::Inverted {
                    tr!("叠色为透明区域 · M 返回")
                } else {
                    tr!("叠色为不透明区域 · M 返回")
                }
            } else {
                tr!("叠色为选中区域 · M 返回")
            }
        } else if self.settings.pieces.is_some() {
            tr!("点击图形 · ← → 切换 · ⌘C 复制 · Esc 返回")
        } else if self.mask && self.tool == Tool::Alpha {
            if self.settings.alpha.output == pico::alpha::Output::Inverted {
                tr!("白色为透明区域 · M 返回")
            } else {
                tr!("白色为不透明区域 · M 返回")
            }
        } else if self.mask
            && self.tool == Tool::Key
            && self.settings.key.target.is_none()
            && self.settings.key.defocus.is_none()
        {
            tr!("白色为抠除区域 · M 返回")
        } else if self.mask {
            tr!("白色为选中区域")
        } else if matches!(self.tool, Tool::Alpha | Tool::Extract | Tool::Outline) {
            tr!("选择 PNG 或 WebP 保留透明背景")
        } else if self.free_slicing() {
            tr!("拖动框选 · Shift 正方形 · 方向键微调")
        } else if self.tool == Tool::Slices {
            tr!("点击选择切片 · Option 拖动平移")
        } else if self.tool == Tool::Read {
            if self.settings.reading.lines.is_empty() {
                tr!("拖动选择识别区域 · Return 识别")
            } else if self.settings.reading.line_edit().is_some() {
                tr!("Return 确认 · Tab 下一行 · Esc 取消")
            } else if self
                .settings
                .reading
                .table
                .as_ref()
                .is_some_and(|t| t.editing.is_some())
            {
                tr!("Return 确认 · Tab 下一格 · Esc 取消")
            } else if self.settings.reading.table.is_some() {
                tr!("点击增减分隔线 · Return 复制表格")
            } else if self.settings.reading.codes {
                tr!("点击图案选择 · Return 复制")
            } else {
                tr!("点击文字选择行 · Return 复制")
            }
        } else if self.tool == Tool::Correct {
            if self.settings.correct.rotate {
                tr!("绕中心拖动 · Shift 每 15° 吸附 · 方向键微调")
            } else if self.settings.correct.editing() {
                tr!("拖动四角 · 方向键微调")
            } else if self.settings.correct.show {
                tr!("透视校正预览")
            } else {
                tr!("沿水平或垂直参考线拖动以拉直")
            }
        } else if self.tool == Tool::Size && self.settings.sizing.travel(self.size()).is_some() {
            tr!("拖动构图 · Option 拖动平移")
        } else if self.tool == Tool::Overlay {
            if self.settings.stamp.quad.is_some() {
                tr!("拖动四角 · ⌘Z 撤销变形")
            } else {
                tr!("拖动贴图 · ⇧⌘V 继续粘贴")
            }
        } else if self.tool == Tool::Stamp {
            if self.settings.stamp.tile {
                tr!("调整水印后可进入批量处理复用")
            } else {
                tr!("拖动放置水印 · 方向键微调")
            }
        } else if self.tool == Tool::Frame && self.can_set_center() {
            tr!("拖动渐变中心 · Option 拖动平移")
        } else if self.tool == Tool::Filter && self.settings.effect == Effect::Vignette {
            tr!("拖动调整光照中心 · Option 拖动平移")
        } else if self.tool == Tool::Mark {
            if self.settings.moving_mark {
                tr!("拖动标注 · Delete 删除 · V 绘制")
            } else {
                tr!("V 选择移动 · 方向键微调")
            }
        } else if self.settings.vector.is_some() {
            tr!("点击选同色 · ⌘ 点击选单处或渐变色标")
        } else if self.settings.stroke_tool == StrokeTool::Wand
            && self.settings.brush != 0
            && matches!(self.tool, Tool::Key | Tool::Local)
        {
            tr!("点击相连色块 · Shift 临时反向 · M 检查掩码")
        } else if matches!(self.settings.stroke_tool, StrokeTool::Marquee(_))
            && self.settings.brush != 0
            && matches!(self.tool, Tool::Key | Tool::Local)
        {
            tr!("拖动选择范围 · Shift 等宽高 · Esc 取消")
        } else if self.polygon_tool() {
            tr!("点起点或回车闭合 · ⌘Z 撤回 · Esc 取消")
        } else if self.settings.stroke_tool == StrokeTool::Lasso
            && self.settings.brush != 0
            && matches!(self.tool, Tool::Key | Tool::Local)
        {
            tr!("拖动圈选 · Esc 取消 · M 检查掩码")
        } else if self.tool == Tool::Remap {
            tr!("点击图片取原色 · 按 M 查看掩码")
        } else if self.tool == Tool::Key {
            match self.settings.brush {
                1 => tr!("拖动涂选 · 按 M 检查掩码"),
                2 => tr!("拖动保护原图细节 · 按 M 检查掩码"),
                _ => tr!("左右拖调容差 · Shift 加取 · ⌘ 保护色"),
            }
        } else if self.tool == Tool::Local {
            tr!("拖动涂抹 · [ ] 改变直径 · M 查看掩码")
        } else if self.tool == Tool::Crop && self.settings.ratio != (0, 0) {
            tr!("拖动框选 · 已锁定宽高比")
        } else if matches!(self.tool, Tool::Crop | Tool::Region) {
            tr!("拖动框选 · 按住 Shift 拖出正方形")
        } else {
            if self.tool == Tool::Browse {
                tr!("拖动平移 · 滚轮缩放 · 双击切换实际大小")
            } else {
                tr!("拖动平移 · 滚轮缩放")
            }
        };
        row()
            .h(px(34.))
            .bg(rgb(theme::bar()))
            .flex_none()
            .border_t_1()
            .border_color(rgb(theme::line()))
            .px(px(14.))
            .gap(px(4.))
            .text_size(px(12.))
            .text_color(rgb(theme::muted()))
            .child(
                button(A::Info, cx)
                    .text_size(px(12.))
                    .px(px(4.))
                    .h(px(24.))
                    .when(self.info.is_some(), |d| d.bg(rgb(theme::selected())))
                    .child(icon("info", 14.))
                    .child(
                        if self.tool == Tool::Export
                            && self.export.format == Format::Pdf
                            && self.preview.is_some()
                            && !self.before
                        {
                            tr!("PDF 页面预览").to_owned()
                        } else {
                            format!("{w} × {h} px")
                        },
                    ),
            )
            .child(separator())
            .child(status_text(message))
            .when(self.tool != Tool::Browse || self.inspect, |d| {
                d.child(
                    button(A::Inspect, cx)
                        .h(px(26.))
                        .when(self.inspect, |d| d.bg(rgb(theme::selected())))
                        .child(icon("key", 14.))
                        .child(tr!("取色")),
                )
                .when(self.can_sample_area(), |d| {
                    let side = 2 * self.sample_radius + 1;
                    d.child(
                        button(A::SampleArea(true), cx)
                            .h(px(26.))
                            .px(px(4.))
                            .text_size(px(12.))
                            .when(side > 1, |d| {
                                d.text_color(rgb(theme::ink())).bg(rgb(theme::selected()))
                            })
                            .child(if side == 1 {
                                tr!("单点").to_owned()
                            } else {
                                format!("{side}×{side}")
                            }),
                    )
                })
                .when(self.shows_vector(), |d| {
                    let vector = !self.vector_view.pixels
                        && !self.pixel_grid
                        && !self.inspect
                        && !self.pick_target;
                    d.child(button(A::VectorView, cx).h(px(26.)).child(if vector {
                        tr!("矢量")
                    } else {
                        tr!("像素")
                    }))
                })
                .when(
                    self.pixel_grid || self.zoom >= 7. || self.zoom == 0. && w.max(h) <= 128,
                    |d| {
                        d.child(
                            button(A::PixelGrid, cx)
                                .h(px(26.))
                                .when(self.pixel_grid, |d| d.bg(rgb(theme::selected())))
                                .child(tr!("网格")),
                        )
                    },
                )
                .child(self.backdrop_button(cx))
                .child(separator())
            })
            .child(self.zoom_controls(cx))
    }

    // Use the same physical pixel ratio in the viewer and the editor.
    fn zoom_controls(&self, cx: &mut Cx) -> Div {
        let layout = self.layout.get();
        let scale = if self.zoom == 0. {
            layout.scale
        } else {
            self.zoom
        };
        let percent = scale * layout.device_scale.max(1.) * 100.;
        let text = if let Some(view) = self.read_view {
            view.label().to_owned()
        } else if percent < 1. {
            format!("{percent:.2}%")
        } else {
            format!("{percent:.0}%")
        };
        let (fit, label) = self.fit_action();
        row()
            .flex_none()
            .child(
                button(A::Zoom(-10), cx)
                    .h(px(26.))
                    .child(icon("minus", 15.)),
            )
            .child(
                button(A::Zoom(100), cx)
                    .debug_selector(|| "zoom-percent".into())
                    .min_w(px(54.))
                    .h(px(26.))
                    .px(px(4.))
                    .aria_value(text.clone())
                    .child(text),
            )
            .child(button(A::Zoom(10), cx).h(px(26.)).child(icon("plus", 15.)))
            .when(
                self.zoom != 0. || self.read_view.is_some() || fit != A::Zoom(0),
                |d| d.child(button(fit, cx).h(px(26.)).child(label)),
            )
    }
    fn welcome(&self, cx: &mut Cx) -> Div {
        let entry = |command, symbol, title: &'static str, keys: &'static str, cx: &mut Cx| {
            plain_button(command, cx)
                .aria_label(title)
                .h(px(40.))
                .gap(px(12.))
                .px(px(10.))
                .hover(|d| d.bg(rgb(theme::selected())))
                .child(glyph(symbol, 19., theme::accent()))
                .child(label(title))
                .child(spacer())
                .child(hint(keys))
        };
        let recent = menu::recent::shortcuts(cx);
        let actions = col()
            .w(px(localized_width(258., 286.)))
            .child(
                row()
                    .pl(px(10.))
                    .child(
                        div()
                            .text_size(px(29.))
                            .line_height(px(35.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Pico"),
                    )
                    .child(spacer())
                    .when(self.finder.is_none(), |d| {
                        d.child(
                            button(A::Guide, cx)
                                .debug_selector(|| "welcome-guide".into())
                                .child(icon("help", 17.))
                                .child(tr!("指南")),
                        )
                    }),
            )
            .child(
                hint(tr!("拖入图片即可打开"))
                    .pl(px(10.))
                    .mt(px(6.))
                    .mb(px(17.)),
            )
            .child(entry(A::Open, "open", tr!("打开图片…"), "⌘O", cx))
            .child(entry(A::Paste, "clipboard", tr!("从剪贴板粘贴"), "⌘V", cx))
            .child(entry(A::Blank, "blank", tr!("新建画布…"), "⇧⌘N", cx))
            .child(entry(
                A::Batch(batch::BatchCommand::Open),
                "batch",
                tr!("批量处理…"),
                "",
                cx,
            ))
            .when(self.finder.is_some(), |d| {
                d.child(entry(A::Example, "sample", tr!("打开示例图片"), "", cx))
            })
            .when(!recent.is_empty(), |d| {
                d.child(line().my(px(9.)))
                    .child(hint(tr!("最近打开的图片")).pl(px(10.)).mb(px(3.)))
                    .children(recent.into_iter().map(|(key, name)| {
                        button(A::Recent(key), cx)
                            .debug_selector(move || format!("welcome-recent-{key}"))
                            .justify_start()
                            .gap(px(10.))
                            .aria_label(name.clone())
                            .child(glyph("history", 15., theme::muted()))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_ellipsis_middle()
                                    .child(name.clone()),
                            )
                            .tooltip(move |_, cx| cx.new(|_| Tip(name.clone().into())).into())
                    }))
            });
        col()
            .size_full()
            .bg(rgb(theme::landing()))
            .items_center()
            .justify_center()
            .child(
                row()
                    .gap(px(58.))
                    .when(self.finder.is_none(), |d| {
                        d.child(
                            plain_button(A::Example, cx)
                                .id("welcome-image")
                                .aria_label(tr!("打开雪山示例"))
                                .flex_col()
                                .gap(px(17.))
                                .w(px(328.))
                                .h(px(290.))
                                .px_0()
                                .text_color(rgb(theme::accent()))
                                .hover(|d| d.text_color(rgb(theme::ink())))
                                .child(
                                    div()
                                        .w(px(328.))
                                        .h(px(246.))
                                        .shadow_lg()
                                        .child(img(self.landing.data.clone()).size_full()),
                                )
                                .child(row().gap(px(4.)).child(tr!("打开示例图片")).child(glyph(
                                    "next",
                                    13.,
                                    theme::muted(),
                                ))),
                        )
                    })
                    .child(actions),
            )
            .child(
                div()
                    .h(px(32.))
                    .mt(px(8.))
                    .text_color(rgb(if self.error {
                        theme::red()
                    } else {
                        theme::muted()
                    }))
                    .child(self.busy.unwrap_or(&self.note).to_owned()),
            )
    }
}
impl Render for Pico {
    fn render(&mut self, window: &mut Window, cx: &mut Cx) -> impl IntoElement {
        theme::begin(window, cx);
        if let Some(batch) = self.batch.as_mut() {
            batch.refresh_stamp(cx)
        }
        let title = if self.batch.is_some() {
            tr!("批量处理")
        } else {
            self.doc.as_ref().map_or("Pico", |doc| doc.name.as_str())
        };
        #[cfg(target_os = "macos")]
        if let Some(p) = self.pages.as_mut() {
            p.refresh_detail(cx);
        }
        #[cfg(target_os = "macos")]
        let page_title = self.pages.as_ref().map(pages::Pages::title);
        #[cfg(target_os = "macos")]
        let title = page_title.as_deref().unwrap_or(title);
        if title != self.window_title {
            window.set_window_title(title);
            title.clone_into(&mut self.window_title);
        }
        let root = col()
            .id("pico-editor")
            .role(Role::Application)
            .aria_label("Pico")
            .size_full()
            .bg(rgb(theme::paper()))
            .text_color(rgb(theme::ink()))
            .text_size(px(13.))
            .line_height(px(19.))
            .track_focus(&self.focus)
            .key_context(if self.field.is_none() && !self.entry.active {
                "Editor"
            } else {
                "Input"
            })
            .on_action(cx.listener(|app, a: &menu::Invoke, window, cx| {
                // A menu key binding (notably Esc) runs before on_key_down.
                let control_focused = !app.focus.is_focused(window) && window.focused(cx).is_some();
                if control_focused {
                    window.focus(&app.focus, cx);
                    if a.0 == A::Reset && app.popup.is_none() {
                        return;
                    }
                }
                app.dispatch(a.0, window, cx)
            }))
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::finish_drag))
            .on_drop(cx.listener(Self::dropped));
        #[cfg(target_os = "macos")]
        if let Some(p) = &self.pages {
            return root.child(p.render(self, titlebar(window), cx));
        }
        if let Some(qr) = &self.qr {
            return root.child(qr.render(self, cx));
        }
        let strip = self.filmstrip(cx);
        if let Some(blank) = self.blank {
            root.child(blank.render(self, cx))
        } else if let Some(batch) = &self.batch {
            root.child(batch.render(self, titlebar(window), cx))
                .when_some(self.popup.as_ref(), |d, p| d.child(p.draw(cx)))
        } else if let Some(doc) = &self.doc {
            if self.viewer.is_some() {
                return root
                    .child(row().flex_1().min_h_0().child(self.workspace(None, cx)))
                    .when_some(strip, |d, s| d.child(s))
                    .child(self.viewer_bar(doc, cx));
            }
            let probe = self.probe(window.mouse_position());
            let caption = probe.as_ref().map(|p| {
                if self.inspect {
                    format!("{}    ({}, {})", p.code(), p.x, p.y)
                } else {
                    p.caption()
                }
            });
            let inspect = self.inspect.then(|| self.inspect_panel(probe.as_ref(), cx));
            root.child(
                self.toolbar(doc, window, cx)
                    .id("main-toolbar")
                    .role(Role::Toolbar)
                    .aria_label(tr!("文件与编辑")),
            )
            .child(
                row()
                    .flex_1()
                    .min_h_0()
                    .when(self.tool != Tool::Browse, |d| {
                        d.child(
                            self.sidebar(window.viewport_size().width < px(1000.), cx)
                                .id("tools")
                                .role(Role::Toolbar)
                                .aria_label(tr!("图像工具")),
                        )
                    })
                    .child(self.canvas_and_detail(probe, cx))
                    .when_some(
                        if let Some(f) = &self.finder {
                            Some(self.search_panel(f, cx))
                        } else if inspect.is_some() {
                            inspect
                        } else {
                            (self.tool != Tool::Browse || self.info.is_some())
                                .then(|| self.inspector(cx))
                        },
                        |d, panel| d.child(panel),
                    ),
            )
            .when(self.error && !self.note.is_empty(), |d| {
                d.child(self.error_notice(cx))
            })
            .child(
                self.status(caption, cx)
                    .id("view-controls")
                    .role(Role::Toolbar)
                    .aria_label(tr!("画布显示")),
            )
            .when(self.backdrop_menu, |d| d.child(self.backdrop_panel(cx)))
            .when_some(self.popup.as_ref(), |d, p| d.child(p.draw(cx)))
        } else {
            root.child(
                row()
                    .flex_1()
                    .min_h_0()
                    .child(self.welcome(cx).flex_1().min_w_0())
                    .when_some(self.finder.as_ref(), |d, guide| {
                        d.child(self.search_panel(guide, cx))
                    }),
            )
        }
    }
}
