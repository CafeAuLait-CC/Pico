use super::*;
use BatchCommand as B;

impl BatchView {
    fn direction_panel(&self, cx: &mut Cx) -> Div {
        use pico::scan::{Aspect, Direction, Mirror, Turn};
        let book = self.mode == Mode::Book;
        let cfg = if book {
            self.correction.direction
        } else {
            self.plan.direction
        };
        let turns = [
            (tr!("不旋转"), Turn::None),
            (tr!("左转"), Turn::Left),
            (tr!("右转"), Turn::Right),
            ("180°", Turn::Half),
        ];
        let mirrors = [
            (tr!("不翻转"), Mirror::None),
            (tr!("水平翻转"), Mirror::Horizontal),
            (tr!("垂直翻转"), Mirror::Vertical),
        ];
        let groups = [
            (tr!("全部"), Aspect::All),
            (tr!("仅横图"), Aspect::Landscape),
            (tr!("仅竖图"), Aspect::Portrait),
        ];
        let active = cfg.turn != Turn::None || cfg.mirror != Mirror::None;
        let mut status = Vec::new();
        if active {
            for (name, v) in groups {
                if cfg.scope == v && v != Aspect::All {
                    status.push(name)
                }
            }
            for (name, v) in turns {
                if cfg.turn == v && v != Turn::None {
                    status.push(name)
                }
            }
            if cfg.mirror != Mirror::None {
                status.push(if cfg.mirror == Mirror::Horizontal {
                    tr!("水平翻转")
                } else {
                    tr!("垂直翻转")
                })
            }
        } else {
            status.push(tr!("原样"))
        }
        let orient = |cfg| A::Batch(B::Orient(cfg));
        col()
            .gap(px(9.))
            .child(
                button(A::Batch(B::Direction), cx)
                    .role(Role::DisclosureTriangle)
                    .aria_label(tr!("旋转与翻转"))
                    .aria_value(status.join(" · "))
                    .aria_expanded(self.direction_open)
                    .px_0()
                    .child(icon(if self.direction_open { "down" } else { "next" }, 14.))
                    .child(label(tr!("旋转与翻转")))
                    .child(spacer())
                    .child(hint(status.join(" · "))),
            )
            .when(self.direction_open, |d| {
                d.child(tabs(
                    turns.map(|(t, v)| (t, orient(Direction { turn: v, ..cfg }), cfg.turn == v)),
                    cx,
                ))
                .child(tabs(
                    mirrors
                        .map(|(t, v)| (t, orient(Direction { mirror: v, ..cfg }), cfg.mirror == v)),
                    cx,
                ))
                .child(tabs(
                    groups.map(|(t, v)| (t, orient(Direction { scope: v, ..cfg }), cfg.scope == v)),
                    cx,
                ))
                .child(hint(if book {
                    tr!("先旋转再翻转，然后校正文稿。")
                } else {
                    tr!("按裁剪后尺寸判断横竖，先旋转再翻转。")
                }))
                .when(cfg.scope != Aspect::All, |d| {
                    d.child(hint(tr!("正方形图片保持原方向。")))
                })
            })
    }
    pub(super) fn document_panel(&self, editor: &Pico, cx: &mut Cx) -> Div {
        let book = self.mode == Mode::Book;
        let (level_text, scan, ink) = if book {
            (
                self.correction.level_text,
                self.correction.scan,
                Number::BookInk,
            )
        } else {
            (self.plan.level_text, self.plan.scan, Number::InkDepth)
        };
        let mut active = vec![];
        if level_text {
            active.push(tr!("自动拉直"));
        }
        match scan.mode {
            Paper::Original => {}
            Paper::Color => active.push(tr!("彩色")),
            Paper::Gray => active.push(tr!("灰度")),
            Paper::Mono => active.push(tr!("黑白")),
        }
        let summary = if active.is_empty() {
            tr!("关闭").into()
        } else {
            active.join(" · ")
        };
        col()
            .gap(px(9.))
            .child(self.direction_panel(cx))
            .child(
                button(A::Batch(B::Document), cx)
                    .role(Role::DisclosureTriangle)
                    .aria_label(tr!("文稿校正"))
                    .aria_value(summary.clone())
                    .aria_expanded(self.document_open)
                    .px_0()
                    .child(icon(if self.document_open { "down" } else { "next" }, 14.))
                    .child(label(tr!("文稿校正")))
                    .child(spacer())
                    .child(hint(summary)),
            )
            .when(self.document_open, |d| {
                d.child(check(
                    tr!("逐张按文字行拉直"),
                    A::Batch(B::LevelText),
                    level_text,
                    cx,
                ))
                .when(level_text, |d| {
                    d.child(hint(if book {
                        tr!("每页估算 ±12° 内的倾斜，保留四角。遇到无法识别的页面会停止导出。")
                    } else {
                        tr!("裁剪后估算 ±12° 内的倾斜，保留四角。无法识别时跳过该图。")
                    }))
                })
                .child(label(tr!("文档去阴影")))
                .child(tabs(
                    [
                        (tr!("关闭"), Paper::Original),
                        (tr!("彩色"), Paper::Color),
                        (tr!("灰度"), Paper::Gray),
                        (tr!("黑白"), Paper::Mono),
                    ]
                    .map(|(t, v)| (t, A::Batch(B::Paper(v)), scan.mode == v)),
                    cx,
                ))
                .when(scan.mode != Paper::Original, |d| {
                    d.child(editor.batch_number(tr!("墨色深度"), ink, cx))
                })
            })
    }
}
