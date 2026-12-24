use super::*;

impl Pages {
    fn sheet_grid(&self, total: usize) -> anyhow::Result<pico::frames::Grid> {
        let cell = self.clip.animation().fit(self.output_size())?.size;
        self.sheet.grid(cell, total)
    }
    pub(super) fn sheet_options(&self, app: &Pico, total: usize, cx: &mut Cx) -> Div {
        let controls = col()
            .gap(px(11.))
            .child(self.crop_summary(cx))
            .child(
                row()
                    .gap(px(10.))
                    .child(app.field(tr!("列数"), P::Page(N::Columns), cx))
                    .child(app.field(tr!("间距"), P::Page(N::Gap), cx)),
            )
            .child(app.field(tr!("单帧长边上限"), P::Page(N::Edge), cx))
            .child(hint(tr!("列数 0 自动排列 · 长边 0 保留原尺寸")));
        let controls = match self.sheet_grid(total) {
            Ok(g) => controls
                .child(label(format!("{} × {} px", g.size.0, g.size.1)))
                .child(hint(trf!(
                    "{} 列 × {} 行 · 每帧 {} × {} px",
                    g.columns,
                    g.rows,
                    g.cell.0,
                    g.cell.1
                ))),
            Err(e) => controls.child(hint(e.to_string()).text_color(rgb(theme::red()))),
        };
        controls
            .child(hint(tr!("逐行排列，空位透明。生成后在新窗口编辑。")))
            .child(line())
            .child(self.order_options(cx))
            .when(self.clip.speed_percent != 100, |d| {
                d.child(hint(trf!(
                    "帧时长沿用「另存动图」中的 {}% 播放速度。",
                    self.clip.speed_percent
                )))
            })
            .child(self.effect_options(cx))
    }
}

impl Pico {
    pub(super) fn make_sheet(&mut self, cx: &mut Cx) {
        let Some(p) = &self.pages else { return };
        let Book::Frames(nav) = &p.file else { return };
        let range = p.first..=p.last;
        let stride = p.stride;
        let total = p.clip.steps((p.last - p.first) / stride + 1);
        if let Err(err) = p.sheet_grid(total) {
            self.message(err.to_string(), true, cx);
            return;
        }
        let seq = nav.file().clone();
        let sheet = p.sheet;
        let adjusted = pico::frames::AdjustedClip {
            clip: p.clip,
            effect: p.active_effect(),
            crop: p.active_crop(),
        };
        self.run_export(
            tr!("正在生成帧图"),
            total,
            move |progress| {
                let output = seq.timed_sheet(range, stride, adjusted, sheet, progress)?;
                let pixels = Arc::new(output.image);
                let stem = seq.path().file_stem().unwrap_or_default().to_string_lossy();
                let tex = tasks::texture(&pixels);
                Ok((
                    output.layout,
                    (trf!("{stem}-帧图.png"), Source { pixels, svg: None }, tex),
                ))
            },
            |_, (layout, source), cx| {
                let task = open_editor(cx, vec![], Some(source));
                cx.spawn(async move |this, cx| match task.await {
                    Ok(window) => {
                        _ = window.update(cx, |app, _, cx| {
                            app.sheet_layout = Some(layout);
                            app.reset_tools(false, cx);
                        });
                    }
                    Err(e) => {
                        _ = this.update(cx, |app, cx| app.message(e.to_string(), true, cx));
                    }
                })
                .detach()
            },
            cx,
        );
    }
}
