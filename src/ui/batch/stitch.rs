use super::*;
use BatchCommand as B;
use pico::stitch::Stitch;

#[derive(Default)]
pub(super) struct ScrollShots {
    pub enabled: bool,
    pub inspect: bool,
    pub seam: usize,
    pub detecting: bool,
    pub spec: Stitch,
    pub other: Option<(PathBuf, Result<Thumb, String>)>,
}

impl ScrollShots {
    pub fn reset(&mut self) {
        self.spec.overlaps.clear();
        self.seam = 0;
        self.inspect = false;
    }
}

impl BatchView {
    pub(super) fn magnified(&self) -> bool {
        self.mode == Mode::Join
            && self.scroll.enabled
            && self.scroll.inspect
            && (2..=128).contains(&self.rows.len())
    }
    pub(super) fn stitch_options(&self, editor: &Pico, cx: &mut Cx) -> Div {
        use Number as N;
        let n = self.rows.len();
        let valid = (2..=128).contains(&n);
        let i = self.scroll.seam;
        let inspect = self.scroll.inspect;
        let across = self.scroll.spec.horizontal;
        let b = |a| A::Batch(a);
        col()
            .gap(px(10.))
            .child(tabs(
                [
                    (tr!("向下滚动"), b(B::Across(false)), !across),
                    (tr!("向右滚动"), b(B::Across(true)), across),
                ],
                cx,
            ))
            .child(hint(if across {
                tr!("同高截图按顺序拼接，首图保留左栏，末图保留右栏。")
            } else {
                tr!("同宽截图按顺序拼接，首图保留顶栏，末图保留底栏。")
            }))
            .child(editor.batch_number(
                if across {
                    tr!("固定左栏 · 像素")
                } else {
                    tr!("固定顶栏 · 像素")
                },
                N::Header,
                cx,
            ))
            .child(editor.batch_number(
                if across {
                    tr!("固定右栏 · 像素")
                } else {
                    tr!("固定底栏 · 像素")
                },
                N::Footer,
                cx,
            ))
            .child(
                border_button(b(B::Detect), tr!("识别重叠区域"), cx)
                    .when(!valid, |d| d.opacity(0.45)),
            )
            .when(valid, |d| {
                d.child(line())
                    .child(
                        row()
                            .child(div().font_weight(FontWeight::MEDIUM).child(trf!(
                                "第 {} 和 {} 张",
                                i + 1,
                                i + 2
                            )))
                            .child(spacer())
                            .child(
                                button(b(B::Seam(i.saturating_sub(1))), cx)
                                    .when(i == 0, |d| d.opacity(0.3))
                                    .child(tr!("上一处")),
                            )
                            .child(
                                button(b(B::Seam(i + 1)), cx)
                                    .when(i + 2 >= n, |d| d.opacity(0.3))
                                    .child(tr!("下一处")),
                            ),
                    )
                    .child(editor.batch_number(
                        if across {
                            tr!("重叠宽度 · 像素")
                        } else {
                            tr!("重叠高度 · 像素")
                        },
                        N::Overlap,
                        cx,
                    ))
                    .child(tabs(
                        [
                            (tr!("整张预览"), b(B::Inspect(false)), !inspect),
                            (tr!("查看接缝"), b(B::Inspect(true)), inspect),
                        ],
                        cx,
                    ))
            })
    }
}
impl Pico {
    pub(super) fn detect_seams(&mut self, cx: &mut Cx) {
        let Some(state) = self.batch.as_mut() else {
            return;
        };
        if !state.scroll.enabled
            || state.mode != Mode::Join
            || !(2..=128).contains(&state.rows.len())
        {
            return;
        }
        let paths = state
            .rows
            .iter()
            .map(|r| r.input.clone())
            .collect::<Vec<_>>();
        let spec = state.scroll.spec.clone();
        state.scroll.detecting = true;
        state.running = true;
        state.stop = false;
        state.cancel = Arc::new(AtomicBool::new(false));
        let cancel = state.cancel.clone();
        state.current = 0;
        state.message.clear();
        let (tx, rx) = async_channel::unbounded();
        let worker = cx.background_spawn(async move {
            std::panic::catch_unwind(|| {
                spec.detect(&paths, |i| {
                    let _ = tx.try_send(i + 1);
                    !cancel.load(Ordering::Relaxed)
                })
            })
            .unwrap_or_else(|_| Err(anyhow::anyhow!(tr!("无法识别重叠"))))
        });
        cx.spawn(async move |this, cx| {
            while let Ok(i) = rx.recv().await {
                _ = this.update(cx, |app, cx| {
                    if let Some(s) = &mut app.batch {
                        s.current = i;
                        cx.notify()
                    }
                });
            }
            let result = worker.await;
            _ = this.update(cx, |app, cx| {
                let Some(s) = &mut app.batch else { return };
                s.running = false;
                s.scroll.detecting = false;
                s.message = if s.stop {
                    tr!("已停止识别").into()
                } else {
                    match result {
                        Err(e) => format!("{e:#}"),
                        Ok(rows) => {
                            let n = rows.len();
                            let found = rows.iter().filter(|&&v| v != 0).count();
                            s.scroll.seam = rows.iter().position(|&v| v == 0).unwrap_or(0);
                            s.scroll.spec.overlaps = rows;
                            if found == n {
                                trf!("已识别 {n} 处重叠，请检查接缝")
                            } else {
                                trf!("识别到 {found} / {n} 处，未确定的接缝保留原图")
                            }
                        }
                    }
                };
                app.start_thumbnails(cx);
                cx.notify();
            });
        })
        .detach();
    }
}
