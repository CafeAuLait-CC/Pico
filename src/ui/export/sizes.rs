use super::*;

fn size(n: usize) -> String {
    match n {
        0..=1023 => format!("{n} B"),
        1024..=1048575 => format!("{:.1} KB", n as f64 / 1024.),
        _ => format!("{:.2} MB", n as f64 / 1048576.),
    }
}
fn share(pct: f64) -> String {
    if pct == 0. {
        "0%".into()
    } else if pct < 0.1 {
        "<0.1%".into()
    } else {
        format!("{pct:.1}%")
    }
}
impl tasks::sizes::Table {
    pub(super) fn panel(&self, cx: &mut Cx) -> Div {
        let column = |v: String| div().w(px(61.)).text_right().child(v);
        let mut notes = vec![tr!("点选预览。偏差为通道差值超过 5 的像素占比。").to_string()];
        if let Some(k) = self.capped {
            notes.push(trf!("上限 {k} KB，不缩小。"));
        }
        if self.transparent {
            notes.push(tr!("已跳过不保留透明度的 JPEG。").into());
        }
        if self.dpi {
            notes.push(tr!("WebP 不写入 DPI。").into());
        }
        let head = row()
            .px(px(7.))
            .text_color(rgb(theme::muted()))
            .child(tr!("原尺寸"))
            .child(spacer())
            .child(column(tr!("偏差").into()))
            .child(div().w(px(78.)).text_right().child(tr!("体积")));
        col()
            .gap(px(2.))
            .text_size(px(12.))
            .child(head)
            .children(self.rows.iter().enumerate().map(|(i, r)| {
                let (diff, bytes) = match &r.result {
                    None => ("".to_string(), "…".into()),
                    Some(Err(_)) => ("".to_string(), tr!("未完成").into()),
                    Some(Ok(m)) => (share(m.changed), size(m.size)),
                };
                button(A::UseEncoding(i), cx)
                    .px(px(7.))
                    .h(px(28.))
                    .gap_0()
                    .justify_start()
                    .when(self.selected == Some(i), |d| {
                        d.bg(rgb(theme::selected())).font_weight(FontWeight::MEDIUM)
                    })
                    .child(
                        match r
                            .result
                            .as_ref()
                            .and_then(|v| v.as_ref().ok())
                            .and_then(|m| m.setting)
                        {
                            Some(pico::compress::Setting::Quality(n)) => {
                                format!("{}  {n}", r.label)
                            }
                            Some(pico::compress::Setting::Palette(n)) => trf!("PNG  {n} 色"),
                            None => r.label.to_string(),
                        },
                    )
                    .child(spacer())
                    .child(column(diff))
                    .child(div().w(px(78.)).text_right().child(bytes))
            }))
            .child(hint(notes.concat()))
    }
}
