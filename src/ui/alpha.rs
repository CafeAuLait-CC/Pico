use super::*;
use pico::alpha::Output;

impl Pico {
    pub(crate) fn choose_mask(&mut self, cx: &mut Cx) {
        let dialog = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr!("打开蒙版图片").into()),
        });
        self.busy = Some(tr!("选择蒙版"));
        self.pick_target = false;
        cx.spawn(async move |this, cx| {
            let answer = dialog.await;
            _ = this.update(cx, |app, cx| {
                app.busy = None;
                match answer {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.into_iter().next() {
                            app.load_mask(path, cx)
                        }
                    }
                    Ok(Err(e)) => app.message(e.to_string(), true, cx),
                    _ => {}
                }
                cx.notify()
            });
        })
        .detach();
    }

    pub(crate) fn paste_mask(&mut self, cx: &mut Cx) {
        if let Some(item) = cx.read_from_clipboard() {
            self.set_stencil(
                tr!("剪贴板").into(),
                move || crate::overlay::single_image(item),
                cx,
            );
        } else {
            self.message(tr!("请先复制一张图片或蒙版"), true, cx);
        }
    }
    pub(crate) fn load_mask(&mut self, path: PathBuf, cx: &mut Cx) {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        self.set_stencil(name, move || files::open(&path), cx)
    }
    fn set_stencil(
        &mut self,
        name: String,
        read: impl FnOnce() -> anyhow::Result<Source> + Send + 'static,
        cx: &mut Cx,
    ) {
        self.pick_target = false;
        let size = self.size();
        self.job(
            tr!("正在读取蒙版"),
            move || pico::alpha::Stencil::new(&read()?, name, size),
            |app, stencil, cx| {
                app.settings.stencil = Some(stencil);
                app.changed(cx);
            },
            cx,
        )
    }
    fn imported_mask(&self, cx: &mut Cx) -> Div {
        let Some(mask) = &self.settings.stencil else {
            return row()
                .gap(px(8.))
                .child(border_button(A::LoadMask, tr!("导入蒙版…"), cx).flex_1())
                .child(border_button(A::PasteMask, tr!("粘贴蒙版"), cx).flex_1());
        };
        col()
            .gap(px(9.))
            .child(
                row()
                    .child(div().flex_1().min_w_0().truncate().child(mask.name.clone()))
                    .child(button(A::LoadMask, cx).child(tr!("更换")))
                    .child(button(A::PasteMask, cx).child(tr!("粘贴")))
                    .child(button(A::DropMask, cx).child(tr!("移除"))),
            )
            .child(
                row()
                    .gap(px(10.))
                    .child(div().flex_1().child(tabs(
                        [
                            (tr!("亮度"), A::MaskAlpha(false), !mask.alpha),
                            (tr!("透明度"), A::MaskAlpha(true), mask.alpha),
                        ],
                        cx,
                    )))
                    .child(check(tr!("反相"), A::MaskInverse, mask.invert, cx)),
            )
            .when(mask.source_size != self.size(), |d| {
                d.child(hint(trf!(
                    "{} × {} 蒙版已缩放至画布尺寸。",
                    mask.source_size.0,
                    mask.source_size.1
                )))
            })
    }
    pub(super) fn alpha_panel(&self, cx: &mut Cx) -> Div {
        if let Some(sheet) = &self.settings.pieces {
            return sheet.panel(cx);
        }
        let a = self.settings.alpha;
        let image = a.output == Output::Image;
        let matte = a.matte;
        let solid = self.base.as_ref().is_some_and(|t| t.opaque);
        let opaque = solid && self.settings.stencil.is_none();
        col()
            .gap(px(13.))
            .child(tabs(
                [
                    (tr!("彩色图"), Output::Image),
                    (tr!("黑白蒙版"), Output::Mask),
                    (tr!("反向蒙版"), Output::Inverted),
                ]
                .map(|(t, out)| (t, A::AlphaOutput(out), a.output == out)),
                cx,
            ))
            .child(self.imported_mask(cx))
            .when(opaque, |d| {
                d.child(hint(tr!("当前图片完全不透明，可直接降低整体不透明度。")))
            })
            .when(!image, |d| {
                d.child(hint(if a.output == Output::Mask {
                    tr!("输出不透明的灰度图，白色代表原图不透明。")
                } else {
                    tr!("输出不透明的灰度图，白色代表原图透明。")
                }))
            })
            .child(self.slider(tr!("整体不透明度"), P::AlphaOpacity, cx))
            .when(image, |d| {
                d.child(check(tr!("预览蒙版"), A::Mask, self.mask, cx))
            })
            .when(self.mask, |d| d.child(self.mask_buttons(cx)))
            .when(!opaque, |d| {
                d.child(line())
                    .child(row().justify_between().child(label(tr!("透明通道"))))
                    .child(self.slider(tr!("完全透明阈值"), P::AlphaLow, cx))
                    .child(self.slider(tr!("不透明阈值"), P::AlphaHigh, cx))
                    .child(hint(tr!("提高第一项消除淡影，降低第二项让主体更实。")))
                    .child(
                        row()
                            .gap(px(8.))
                            .child(self.field(tr!("去小块"), P::AlphaSpecks, cx))
                            .child(hint(tr!("像素及以下"))),
                    )
                    .when(image && !self.mask, |d| {
                        d.child(border_button(
                            A::Pieces(pieces::Action::Scan),
                            tr!("按透明间隙分离图形…"),
                            cx,
                        ))
                    })
                    .when(image, |d| {
                        d.when(!solid, |d| {
                            d.child(line())
                                .child(label(tr!("去除边缘底色")))
                                .child(tabs(
                                    [
                                        (tr!("关闭"), None),
                                        (tr!("白边"), Some([255; 3])),
                                        (tr!("黑边"), Some([0; 3])),
                                    ]
                                    .map(|(t, c)| (t, A::Matte(c), matte == c)),
                                    cx,
                                ))
                                .when(matte.is_some(), |d| {
                                    d.child(self.slider(tr!("去色强度"), P::AlphaAmount, cx))
                                        .child(self.palette(cx))
                                })
                                .child(hint(tr!("只修正半透明像素。可切换预览底色检查轮廓。")))
                        })
                        .child(check(
                            tr!("清空全透明像素的颜色"),
                            A::Scrub,
                            a.clean,
                            cx,
                        ))
                    })
            })
    }
}

impl Pico {
    pub(crate) fn mask_stats(&self) -> Option<pico::trim::MaskStats> {
        self.preview
            .as_ref()
            .filter(|p| self.mask && p.revision == self.revision)?
            .texture
            .mask_stats
    }

    pub(super) fn mask_buttons(&self, cx: &mut Cx) -> Div {
        let mode = self.settings.mask_view;
        col()
            .gap(px(7.))
            .child(tabs(
                [
                    (tr!("黑白"), MaskView::Gray),
                    (tr!("叠红"), MaskView::Red),
                    (tr!("叠蓝"), MaskView::Blue),
                ]
                .map(|(t, v)| (t, A::MaskView(v), mode == v)),
                cx,
            ))
            .child({
                let stats = self.mask_stats();
                let text = match stats.map(|s| s.fraction) {
                    None => tr!("计算中…").into(),
                    Some(0.) => tr!("选区为空").into(),
                    Some(1.) => tr!("已选全图").into(),
                    Some(f) if f < 0.001 => tr!("选中 <0.1%").into(),
                    Some(f) if f > 0.999 => tr!("选中 >99.9%").into(),
                    Some(f) => trf!("选中 {:.1}%", 100. * f),
                };
                row()
                    .justify_between()
                    .child(hint(text))
                    .child(
                        button(
                            A::ZoomMask(false).enabled(stats.is_some_and(|s| s.inside.is_some())),
                            cx,
                        )
                        .text_size(px(12.))
                        .child(tr!("定位选区")),
                    )
                    .child(
                        button(
                            A::ZoomMask(true).enabled(stats.is_some_and(|s| s.outside.is_some())),
                            cx,
                        )
                        .text_size(px(12.))
                        .child(tr!("定位外部")),
                    )
            })
            .when(
                self.tool == Tool::Key
                    && self.settings.key.target.is_none()
                    && self.settings.key.defocus.is_none(),
                |d| {
                    d.child(hint(if mode == MaskView::Gray {
                        tr!("白色为抠除区域。导入后勾选反相可保留主体。")
                    } else {
                        tr!("叠色为抠除区域。另存蒙版为黑白图。")
                    }))
                },
            )
            .child(self.disclosure(
                Section::MaskActions,
                tr!("蒙版操作"),
                tr!("复制、保存与复用"),
                cx,
            ))
            .when(
                self.settings.expanded.contains(&Section::MaskActions),
                |d| {
                    d.child(
                        row()
                            .gap(px(8.))
                            .child(border_button(A::CopyMask, tr!("复制蒙版"), cx).flex_1())
                            .child(border_button(A::SaveMask, tr!("另存蒙版 PNG…"), cx).flex_1()),
                    )
                    .when(self.mask_origin.is_none(), |d| {
                        d.child(
                            row()
                                .gap(px(8.))
                                .when(self.tool != Tool::Local, |d| {
                                    d.child(
                                        border_button(
                                            A::TransferMask(Tool::Local),
                                            tr!("选区局部处理"),
                                            cx,
                                        )
                                        .flex_1(),
                                    )
                                })
                                .when(self.tool != Tool::Key, |d| {
                                    d.child(
                                        border_button(
                                            A::TransferMask(Tool::Key),
                                            tr!("选区换色"),
                                            cx,
                                        )
                                        .flex_1(),
                                    )
                                }),
                        )
                        .when(self.tool != Tool::Alpha, |d| {
                            d.child(border_button(
                                A::TransferMask(Tool::Overlay),
                                tr!("复制选区为贴图"),
                                cx,
                            ))
                        })
                    })
                    .when(self.tool != Tool::Alpha, |d| {
                        d.child(
                            row()
                                .gap(px(8.))
                                .child(
                                    border_button(A::CopyCutout(false), tr!("复制选中图像"), cx)
                                        .flex_1(),
                                )
                                .child(
                                    border_button(A::CopyCutout(true), tr!("复制选区外"), cx)
                                        .flex_1(),
                                ),
                        )
                    })
                },
            )
    }
}
