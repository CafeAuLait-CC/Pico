use super::*;
use BatchCommand as B;

impl BatchView {
    pub(super) fn book_options(&self, editor: &Pico, cx: &mut Cx) -> Div {
        super::super::export::pdf_options(self.book, |b| A::Batch(B::Book(b)), cx)
            .gap(px(10.))
            .p(px(18.))
            .child(line())
            .child(self.document_panel(editor, cx))
            .child(hint(tr!("点击左侧图片翻页，用上下箭头调整顺序。")))
            .when(self.book_path.is_some(), |d| {
                d.child(border_button(
                    A::Batch(B::RevealBook),
                    tr!("显示上次导出的 PDF"),
                    cx,
                ))
            })
    }
    pub(super) fn book_preview(&self, cx: &mut Cx) -> Div {
        let panel = col()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(rgb(theme::canvas()))
            .items_center()
            .justify_center()
            .p(px(20.))
            .gap(px(16.));
        let n = self.rows.len();
        if n == 0 {
            return panel.child(hint(tr!("拖入图片，按顺序生成 PDF")));
        }
        if n > 128 {
            return panel.child(hint(tr!("单次可导出 128 页，请移除部分图片。")));
        }
        let i = self.page.min(n - 1);
        let input = &self.rows[i];
        let hi = self
            .book_page
            .as_ref()
            .filter(|(path, _)| path == &input.input && self.cached_correction == self.correction)
            .map(|(_, t)| t);
        if hi.is_none() && self.correction != Correction::default() {
            return panel.child(hint(tr!("正在校正文稿…")));
        }
        let Some(thumb) = hi.or(input.thumb.as_ref()) else {
            return panel.child(hint(tr!("正在读取图片")));
        };
        let t = match thumb {
            Ok(t) => t,
            Err(e) => return panel.child(hint(e.clone())),
        };
        let Ok(page) = self.book.layout(t.size) else {
            return panel.child(hint(tr!("图片尺寸无效")));
        };
        let data = t.tex.data.clone();
        panel
            .child(
                gpui::canvas(
                    |_, _, _| (),
                    move |area, _, window, _| {
                        let (w, h) = page.paper;
                        let scale = (f64::from(f32::from(area.size.width)) / w)
                            .min(f64::from(f32::from(area.size.height)) / h);
                        let unit = |v| px((v * scale) as f32);
                        let origin = area.center() - point(unit(w), unit(h)) / 2.;
                        let paper = Bounds::new(origin, size(unit(w), unit(h)));
                        window.paint_quad(fill(paper, rgb(0xffffff)));
                        let content = Bounds::new(
                            origin + point(unit(page.origin.0), unit(page.origin.1)),
                            size(unit(page.size.0), unit(page.size.1)),
                        );
                        _ = window.paint_image(
                            content,
                            content,
                            Corners::default(),
                            data,
                            0,
                            false,
                        );
                    },
                )
                .flex_1()
                .w_full(),
            )
            .child(
                row()
                    .gap(px(10.))
                    .child(
                        button(A::Batch(B::Page(i.saturating_sub(1))), cx)
                            .id("prev-page")
                            .child(tr!("上一页"))
                            .when(i == 0, |d| d.opacity(0.35)),
                    )
                    .child(hint(format!("{} / {n}", i + 1)))
                    .child(
                        button(A::Batch(B::Page((i + 1).min(n - 1))), cx)
                            .id("next-page")
                            .child(tr!("下一页"))
                            .when(i + 1 == n, |d| d.opacity(0.35)),
                    ),
            )
    }
}

#[cfg(test)]
impl BatchView {
    pub(crate) fn preview_settings(&self) -> (Correction, bool) {
        (
            self.cached_correction,
            matches!(self.book_page, Some((_, Ok(_)))),
        )
    }
}
