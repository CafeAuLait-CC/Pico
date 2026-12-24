use super::*;
use pico::variants::{Kind, Plan};

pub(crate) struct State {
    pub plan: Plan,
    pub value: u32,
    preview: Option<(usize, String)>,
    folder: Option<PathBuf>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            plan: Plan::default(),
            value: 1024,
            preview: None,
            folder: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Action {
    Kind(Kind),
    Format(Format),
    Fill(bool),
    Nearest,
    Add,
    Remove(usize),
    Preview(usize),
    Reveal,
    Start,
}
use self::Action as V;
use Command::Variants as Cmd;
impl Pico {
    pub(crate) fn variant_step(&mut self, delta: i32, cx: &mut Cx) {
        let s = &self.settings.variants;
        let len = s.plan.edges.len();
        if len == 0 {
            return;
        }
        let index = s
            .preview
            .as_ref()
            .filter(|_| self.preview.is_some())
            .map_or(if delta > 0 { 0 } else { len - 1 }, |(i, _)| {
                (*i as i32 + delta).rem_euclid(len as i32) as usize
            });
        self.variant_preview(index, cx);
    }
    pub(crate) fn variants_action(&mut self, cmd: Action, cx: &mut Cx) {
        if self.tool != Tool::Variants {
            return;
        }
        let size = self.size();
        let s = &mut self.settings.variants;
        let plan = &mut s.plan;
        match cmd {
            V::Kind(kind) => {
                if kind == plan.kind {
                    return;
                }
                plan.switch(kind);
                s.value = match kind {
                    Kind::Icon => 1024,
                    Kind::LongEdge => 1920,
                    Kind::Scale => 4,
                };
            }
            V::Format(format) => plan.format = format,
            V::Fill(fill) => plan.fill = fill,
            V::Nearest => plan.nearest = !plan.nearest,
            V::Add => {
                if let Err(e) = plan.add(s.value) {
                    self.message(e.to_string(), true, cx);
                    return;
                }
            }
            V::Remove(i) => {
                if i < plan.edges.len() {
                    plan.edges.remove(i);
                }
            }
            V::Preview(i) => {
                self.variant_preview(i, cx);
                return;
            }
            V::Reveal => {
                if let Some(p) = &s.folder {
                    cx.open_with_system(p)
                }
                return;
            }
            V::Start => {
                if let Err(e) = plan.targets(size, "Pico") {
                    self.message(e.to_string(), true, cx);
                    return;
                }
                self.choose_folder(tr!("选择存放位置"), Self::save_variants, cx);
                return;
            }
        }
        self.changed(cx)
    }

    pub(crate) fn save_variants(&mut self, root: PathBuf, cx: &mut Cx) {
        let d = self.doc.as_ref().unwrap();
        let source = d.current.image.clone();
        let name = d.name.clone();
        let plan = self.settings.variants.plan.clone();
        self.export_series(
            plan.edges.len(),
            move |progress| plan.save_with_progress(&source, &name, &root, progress),
            |app, folder| app.settings.variants.folder = Some(folder),
            cx,
        );
    }
    fn variant_preview(&mut self, index: usize, cx: &mut Cx) {
        let d = self.doc.as_ref().unwrap();
        let source = d.current.image.clone();
        let name = d.name.clone();
        let plan = self.settings.variants.plan.clone();
        self.job(
            tr!("正在生成预览"),
            move || {
                let target = plan.target(source.pixels.dimensions(), &name, index)?;
                let (bytes, image) = plan.settings().preview(&target.render(&source)?)?;
                let tex = tasks::texture(&image.pixels);
                Ok((image, tex, bytes.summary()))
            },
            move |app, (image, texture, summary), cx| {
                app.settings.variants.preview = Some((index, summary));
                if let Some(old) = app.preview.replace(Preview {
                    image,
                    texture,
                    revision: app.revision,
                    exported: None,
                }) {
                    cx.drop_image(old.texture.data, None);
                }
                app.before = false;
                app.split = None;
                app.fit();
                app.message(tr!("预览 · ⌘C 复制此尺寸 · Esc 返回"), false, cx);
            },
            cx,
        );
    }
    pub(super) fn variants_panel(&self, cx: &mut Cx) -> Div {
        let state = &self.settings.variants;
        let plan = &state.plan;
        let is_scale = plan.kind == Kind::Scale;
        let is_icon = plan.kind == Kind::Icon;
        let rows = (0..plan.edges.len())
            .map(|i| {
                let selected = state
                    .preview
                    .as_ref()
                    .filter(|(k, _)| self.preview.is_some() && *k == i);
                let dim = plan.target(self.size(), "Pico", i).map(|t| t.sizing.size);
                let valid = dim.is_ok();
                let title = match dim {
                    Ok((w, h)) if is_scale => format!("{}×   {w} × {h}", plan.edges[i]),
                    Ok((w, h)) => format!("{w} × {h}"),
                    Err(_) => trf!("{} 超出上限", plan.edges[i]),
                };
                row()
                    .flex_none()
                    .child(
                        button(Cmd(V::Preview(i)), cx)
                            .aria_label(trf!("预览 {title}"))
                            .aria_selected(selected.is_some())
                            .flex_1()
                            .px(px(8.))
                            .justify_between()
                            .when(selected.is_some(), |d| d.bg(rgb(theme::selected())))
                            .when(!valid, |d| d.text_color(rgb(theme::red())))
                            .child(title)
                            .child(hint(
                                selected.map_or(tr!("预览"), |(_, n)| n.as_str()).to_owned(),
                            )),
                    )
                    .child(
                        button(Cmd(V::Remove(i)), cx)
                            .aria_label(trf!("移除第 {} 个尺寸", i + 1))
                            .child(icon("minus", 15.)),
                    )
            })
            .collect::<Vec<_>>();
        col()
            .gap(px(12.))
            .child(tabs(
                [
                    (tr!("方形图标"), Kind::Icon),
                    (tr!("指定长边"), Kind::LongEdge),
                    (tr!("倍率"), Kind::Scale),
                ]
                .map(|(t, k)| (t, Cmd(V::Kind(k)), plan.kind == k)),
                cx,
            ))
            .when(is_scale, |d| {
                d.child(row().child(self.field(tr!("1× 宽度 · px"), P::VariantBase, cx)))
                    .child(hint(tr!("按原图比例计算高度，倍率写入文件名。")))
            })
            .when(is_icon, |d| {
                d.child(tabs(
                    [(tr!("完整留边"), false), (tr!("铺满裁切"), true)]
                        .map(|(t, f)| (t, Cmd(V::Fill(f)), plan.fill == f)),
                    cx,
                ))
            })
            .child(
                row()
                    .gap(px(8.))
                    .child(self.field(
                        if is_scale {
                            tr!("倍率")
                        } else {
                            tr!("边长 · px")
                        },
                        P::VariantEdge,
                        cx,
                    ))
                    .child(border_button(Cmd(V::Add), tr!("添加"), cx)),
            )
            .child(
                col()
                    .gap(px(2.))
                    .children(rows)
                    .when(plan.edges.is_empty(), |d| {
                        d.child(hint(tr!("请添加导出尺寸。")))
                    }),
            )
            .child(line())
            .child(tabs(
                [
                    ("PNG", Format::Png),
                    ("JPEG", Format::Jpeg),
                    ("WebP", Format::WebP),
                ]
                .map(|(t, f)| (t, Cmd(V::Format(f)), f == plan.format)),
                cx,
            ))
            .when(plan.format == Format::Jpeg, |d| {
                d.child(self.slider(tr!("图像质量"), P::VariantQuality, cx))
                    .child(hint(tr!("透明区域会合成到白底。")))
            })
            .child(check(tr!("像素图模式"), Cmd(V::Nearest), plan.nearest, cx))
            .child(hint(tr!(
                "每种尺寸从当前图片独立生成，保存到新文件夹。原图尺寸不变。"
            )))
            .when(state.folder.is_some(), |d| {
                d.child(button(Cmd(V::Reveal), cx).child(tr!("打开输出文件夹")))
            })
    }
}
