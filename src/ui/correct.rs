use super::*;

impl Pico {
    pub(super) fn correct_panel(&self, cx: &mut Cx) -> Div {
        let c = self.settings.correct;
        let result = c.warp().size(self.size());
        let available = c.pending(self.size()) && result.is_ok();
        col()
            .gap(px(10.))
            .child(tabs(
                [
                    (tr!("拉直"), A::Correct(false), !c.perspective && !c.rotate),
                    (tr!("旋转"), A::Rotate, c.rotate),
                    (tr!("透视校正"), A::Correct(true), c.perspective),
                ],
                cx,
            ))
            .when(c.rotate, |d| {
                d.child(hint(tr!("围绕图片中心拖动，按住 Shift 每 15° 吸附。")))
                    .child(self.slider(tr!("旋转角度"), P::Angle, cx))
                    .child(tabs(
                        [("−90°", -900), ("0°", 0), ("90°", 900), ("180°", 1800)]
                            .map(|(text, n)| (text, A::Turn(n), c.turn == n)),
                        cx,
                    ))
                    .child(hint(
                        if self
                            .doc
                            .as_ref()
                            .is_some_and(|p| p.current.image.svg.is_some())
                        {
                            tr!("自动扩展画布，保留 SVG 路径。")
                        } else {
                            tr!("自动扩展画布，空白处透明。")
                        },
                    ))
            })
            .when(!c.perspective && !c.rotate, |d| {
                d.child(border_button(A::DetectSkew, tr!("按文字行自动拉直"), cx))
                    .child(hint(tr!("也可沿水平线或竖线拖动，松开拉直。")))
                    .child(self.slider(tr!("旋转角度"), P::Angle, cx))
                    .child(label(tr!("边缘处理")))
                    .child(radios(
                        [
                            (tr!("自动裁边"), BoundsMode::Fill),
                            (tr!("保持尺寸"), BoundsMode::Keep),
                            (tr!("扩展"), BoundsMode::Expand),
                        ]
                        .map(|(t, m)| (t, A::Bound(m), c.mode == m)),
                        cx,
                    ))
                    .child(check(tr!("显示参考线"), A::Grid, c.grid, cx))
            })
            .when(c.perspective, |d| {
                d.child(hint(tr!("拖动四角对齐纸边，方向键微调。")))
                    .map(|d| {
                        #[cfg(target_os = "macos")]
                        let d = d.child(border_button(A::DetectPage, tr!("自动查找四角"), cx));
                        d
                    })
                    .child(popup::choice(
                        "aspect-picker",
                        tr!("输出比例"),
                        [
                            (tr!("自动"), Aspect::Auto),
                            ("A4", Aspect::Paper),
                            ("1:1", Aspect::Square),
                            ("4:3", Aspect::Photo),
                        ]
                        .map(|(t, m)| (t, A::Aspect(m), m == c.aspect)),
                        cx,
                    ))
                    .child(self.slider(tr!("边缘内缩"), P::Inset, cx))
                    .child(
                        border_button(
                            A::CheckPage,
                            if c.show {
                                tr!("返回调整四角")
                            } else {
                                tr!("预览校正结果")
                            },
                            cx,
                        )
                        .when(!available && !c.show, |d| d.opacity(0.4)),
                    )
            })
            .when(!c.rotate, |d| {
                d.child(line())
                    .child(popup::choice(
                        "paper-picker",
                        tr!("文档去阴影"),
                        [
                            (tr!("关闭"), Paper::Original),
                            (tr!("彩色"), Paper::Color),
                            (tr!("灰度"), Paper::Gray),
                            (tr!("黑白"), Paper::Mono),
                        ]
                        .map(|(t, m)| (t, A::Paper(m), c.scan.mode == m)),
                        cx,
                    ))
                    .when(c.scan.mode != Paper::Original, |d| {
                        d.child(self.slider(tr!("墨色深度"), P::Density, cx))
                    })
            })
            .child(match result {
                Ok((w, h)) => hint(trf!("输出  {w} × {h} px")),
                Err(e) => hint(e.to_string()).text_color(rgb(theme::red())),
            })
    }
}
