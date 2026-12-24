use super::*;
use BatchCommand as B;
use pico::batch::Naming;

pub(super) struct Names {
    pub custom: bool,
    pub config: Naming,
    // While this window is in batch mode the single native input handler
    // edits the template. Retain the previous caption and selection here.
    pub parked: entry::Entry,
}
impl Default for Names {
    fn default() -> Self {
        Self {
            custom: false,
            config: Naming {
                pattern: tr!("{序号}-{原名}").into(),
                ..Default::default()
            },
            parked: Default::default(),
        }
    }
}
impl Names {
    pub fn current(&self) -> Naming {
        if self.custom {
            self.config.clone()
        } else {
            Naming::default()
        }
    }
}
impl BatchView {
    pub(crate) fn name_changed(&mut self, value: &str) {
        if self.watermark_open && !self.running {
            value.clone_into(&mut self.edit_stamp().text);
        } else if self.mode == Mode::Convert && self.names.custom && !self.running {
            value.clone_into(&mut self.names.config.pattern);
            self.message.clear();
        }
    }
    pub(super) fn valid_names(&mut self) -> bool {
        if self.names.custom {
            for (i, r) in self.rows.iter().enumerate() {
                if let Err(err) = self.names.config.stem(&r.input, i) {
                    self.message = trf!("第 {} 张 · {err}", i + 1);
                    return false;
                }
            }
        }
        true
    }
    pub(super) fn output_label(&self, i: usize, r: &Row) -> Option<String> {
        if let Status::Done(out) = &r.status {
            return Some(format!("→ {}", out.path.file_name()?.to_string_lossy()));
        }
        self.names
            .custom
            .then(|| match self.names.config.stem(&r.input, i) {
                Ok(n) if self.clean => trf!("→ {n} · 原格式"),
                Ok(n) => format!("→ {n}.{}", self.plan.export.format.ext()),
                Err(e) => e.to_string(),
            })
    }
    pub(super) fn name_options(&self, editor: &Pico, cx: &mut Cx) -> Div {
        col().gap(px(9.)).child(label(tr!("文件名"))).map(|d| {
            let cfg = &self.names.config;
            let result = cfg.stem(
                self.rows
                    .first()
                    .map_or(std::path::Path::new(tr!("照片/海岬.png")), |r| &r.input),
                0,
            );
            d.child(editor.caption_field(cx))
                .child(
                    row().gap(px(4.)).children(
                        [
                            (tr!("原名"), tr!("{原名}")),
                            (tr!("序号"), tr!("{序号}")),
                            (tr!("目录"), tr!("{目录}")),
                        ]
                        .map(|(t, k)| {
                            border_button(A::Batch(B::Insert(k)), t, cx)
                                .child("＋")
                                .flex_1()
                                .h(px(28.))
                        }),
                    ),
                )
                .when(
                    cfg.pattern.contains("{序号}") || cfg.pattern.contains("{index}"),
                    |d| {
                        d.child(
                            row()
                                .gap(px(8.))
                                .child(editor.field(tr!("起始"), P::Batch(Number::First), cx))
                                .child(editor.field(tr!("位数"), P::Batch(Number::Digits), cx)),
                        )
                    },
                )
                .child(match result {
                    Ok(name) if self.clean => hint(trf!("示例  {name} · 原格式")).truncate(),
                    Ok(name) => {
                        hint(trf!("示例  {name}.{}", self.plan.export.format.ext())).truncate()
                    }
                    Err(e) => hint(e.to_string()).text_color(rgb(theme::red())),
                })
                .child(hint(tr!("按列表顺序编号，遇到同名文件另加尾号。")))
        })
    }
}
