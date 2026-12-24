use super::*;
use pico::grade::{Grade, Profile};

impl Pico {
    pub(crate) fn grade_reference(&mut self, paste: bool, cx: &mut Cx) {
        if paste {
            let Some(item) = cx.read_from_clipboard() else {
                self.message(tr!("请先复制一张参考图"), true, cx);
                return;
            };
            self.load_grade(move || crate::overlay::single_image(item), cx);
        } else {
            self.choose_reference(
                |app, path, cx| app.load_grade(move || files::open(&path), cx),
                cx,
            )
        }
    }
    pub(crate) fn load_grade(
        &mut self,
        read: impl FnOnce() -> anyhow::Result<Source> + Send + 'static,
        cx: &mut Cx,
    ) {
        let Some(doc) = &self.doc else { return };
        let src = doc.current.image.pixels.clone();
        let input = self.settings.grade_input;
        self.job(
            tr!("正在分析参考图"),
            move || {
                let sample = read()?;
                let reference = Profile::measure(&sample.pixels)?;
                let source = match input {
                    Some(p) => p,
                    None => Profile::measure(&src)?,
                };
                let (w, h) = sample.pixels.dimensions();
                let fit = |n: u32| (n * 512 / w.max(h).max(512)).max(1);
                let thumb =
                    tasks::upload(pico::edit::resize(&sample.pixels, (fit(w), fit(h)), false)?);
                Ok((reference, source, thumb))
            },
            |app, (reference, source, thumb), cx| {
                let s = &mut app.settings;
                if let Some(old) = s.grade_thumb.replace(thumb) {
                    cx.drop_image(old, None);
                }
                s.grade_input = Some(source);
                s.grade
                    .get_or_insert_with(|| Grade::new(reference))
                    .reference = reference;
                app.changed(cx)
            },
            cx,
        );
    }
    pub(super) fn grade_panel(&self, cx: &mut Cx) -> Div {
        let s = &self.settings;
        let mut panel = col().gap(px(12.));
        if let Some(t) = &s.grade_thumb {
            panel = panel.child(
                div()
                    .w_full()
                    .h(px(128.))
                    .rounded(px(5.))
                    .overflow_hidden()
                    .bg(rgb(theme::panel()))
                    .child(img(t.clone()).size_full().object_fit(ObjectFit::Contain)),
            );
        }
        let load = if s.grade.is_some() {
            tr!("更换参考图")
        } else {
            tr!("选择参考图")
        };
        panel = panel.child(
            row()
                .gap(px(6.))
                .child(border_button(A::GradeRef(false), load, cx).flex_1())
                .child(border_button(A::GradeRef(true), tr!("粘贴参考图"), cx).flex_1()),
        );
        let Some(g) = s.grade else {
            return panel.child(hint(tr!(
                "选一张喜欢的照片，分别匹配它的明暗和色彩。两张图的尺寸和构图可以不同。"
            )));
        };
        panel
            .child(tabs(
                [
                    (tr!("只调明暗"), 100, 0),
                    (tr!("均衡"), 65, 65),
                    (tr!("只调色彩"), 0, 100),
                ]
                .map(|(name, l, c)| (name, A::GradeMix(l, c), (l, c) == (g.light, g.color))),
                cx,
            ))
            .child(self.slider(tr!("明暗"), P::GradeLight, cx))
            .child(self.slider(tr!("色彩"), P::GradeColor, cx))
            .child(hint(if s.grade_thumb.is_none() {
                tr!("已载入参考图的明暗和色彩数据，无需原文件。")
            } else {
                tr!("按 ⌥⌘C 复制调色参数，可在其他照片上复用。")
            }))
    }
}
