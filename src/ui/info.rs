use super::*;
use pico::metadata::Metadata;

#[derive(Default)]
pub(crate) struct Info {
    pub(super) scroll: ScrollHandle,
    pub disk: Option<Result<Metadata, String>>,
    pub(crate) cleaned: Option<PathBuf>,
}

fn dimensions((w, h): (u32, u32)) -> String {
    format!("{w} × {h} px")
}
fn item(title: &'static str, value: impl Into<SharedString>) -> Div {
    row()
        .gap(px(10.))
        .flex_none()
        .child(hint(title).w(px(localized_width(74., 115.))).flex_none())
        .child(div().min_w_0().flex_1().text_right().child(value.into()))
}
impl Pico {
    pub(crate) fn clean_copy(&mut self, format: Format, cx: &mut Cx) {
        let Some(file) = self.doc.as_ref().and_then(|d| d.path.as_ref()) else {
            return;
        };
        let Some(dir) = file.parent() else { return };
        let stem = file.file_stem().unwrap_or_default().to_string_lossy();
        let name = trf!("{stem}-清理.{}", format.ext());
        let dialog = cx.prompt_for_new_path(dir, Some(&name));
        self.busy = Some(tr!("选择保存位置"));
        cx.spawn(async move |this, cx| {
            let response = dialog.await;
            _ = this.update(cx, |app, cx| {
                app.busy = None;
                match response {
                    Ok(Ok(Some(path))) => app.write_clean_copy(path, format, cx),
                    Ok(Err(e)) => app.message(e.to_string(), true, cx),
                    _ => {}
                }
                cx.notify()
            });
        })
        .detach();
    }
    pub(crate) fn write_clean_copy(&mut self, mut path: PathBuf, format: Format, cx: &mut Cx) {
        let Some(input) = self.doc.as_ref().and_then(|d| d.path.clone()) else {
            return;
        };
        let ext = format.ext();
        if path.extension().is_none() {
            path.set_extension(ext);
        }
        if !path.extension().is_some_and(|x| {
            x.eq_ignore_ascii_case(ext)
                || (format == Format::Jpeg && x.eq_ignore_ascii_case("jpeg"))
        }) {
            self.message(trf!("副本须使用 .{ext} 扩展名"), true, cx);
            return;
        }
        self.job(
            tr!("正在清理副本"),
            move || {
                let (before, after) = pico::cleanup::write_copy(&input, &path, format)?;
                Ok((path, before.saturating_sub(after)))
            },
            |app, (path, delta), cx| {
                if let Some(info) = &mut app.info {
                    info.cleaned = Some(path);
                }
                let status = if delta > 0 {
                    trf!("已保存副本，减少 {delta} 字节")
                } else {
                    tr!("已保存副本，文件大小未减少").into()
                };
                app.message(status, false, cx);
            },
            cx,
        )
    }
    pub(crate) fn toggle_info(&mut self, cx: &mut Cx) {
        if self.info.take().is_some() {
            return;
        }
        let Some(path) = self.doc.as_ref().and_then(|d| d.path.clone()) else {
            self.info = Some(Info::default());
            return;
        };
        self.job(
            tr!("正在读取图片信息"),
            move || Ok(Metadata::read(&path).map_err(|e| e.to_string())),
            |app, disk, _| {
                app.info = Some(Info {
                    disk: Some(disk),
                    ..Default::default()
                })
            },
            cx,
        )
    }
    pub(super) fn info_panel(&self, view: &Info, cx: &mut Cx) -> Div {
        let doc = self.doc.as_ref().unwrap();
        let (w, h) = self.size();
        let mut gcd = (w, h);
        while gcd.1 != 0 {
            gcd = (gcd.1, gcd.0 % gcd.1);
        }
        let ratio = format!("{} ∶ {}", w / gcd.0, h / gcd.0);
        let data = view.disk.as_ref().and_then(|result| result.as_ref().ok());
        let base = self.base.as_ref().unwrap();
        let clean_format = data.and_then(|meta| pico::cleanup::supported(&meta.format));
        let mut panel = col()
            .flex_none()
            .gap(px(7.))
            .child(
                div()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(doc.name.clone()),
            )
            .when(data.is_some_and(|m| m.gps), |d| {
                d.child(item(tr!("位置信息"), tr!("检测到 GPS 标签")).text_color(rgb(theme::red())))
            })
            .child(item(
                tr!("原图"),
                dimensions(doc.original.pixels.dimensions()),
            ))
            .child(item(tr!("当前尺寸"), dimensions((w, h))))
            .child(item(tr!("宽高比"), ratio))
            .child(item(
                tr!("透明像素"),
                if base.opaque { tr!("无") } else { tr!("有") },
            ))
            .child(item(
                tr!("图像类型"),
                if doc.current.image.svg.is_some() {
                    tr!("SVG 矢量")
                } else {
                    tr!("RGBA 位图")
                },
            ))
            .when(self.pending.is_some(), |d| {
                d.child(hint(tr!(
                    "当前尺寸为上次应用的结果，未计入正在预览的操作。"
                )))
            })
            .child(line())
            .child(
                row().child(label(tr!("图片主色"))).child(spacer()).child(
                    button(A::CopyPalette, cx)
                        .child(icon("copy", 14.))
                        .child(tr!("复制色值")),
                ),
            )
            .child(
                row()
                    .border_1()
                    .border_color(rgb(theme::line()))
                    .rounded(px(5.))
                    .overflow_hidden()
                    .children(
                        self.dominant()
                            .iter()
                            .map(|p| div().flex_1().h(px(25.)).bg(rgb(number(p.color)))),
                    ),
            );
        if let Some(meta) = data {
            panel = panel
                .child(line())
                .child(
                    row()
                        .child(label(tr!("磁盘文件")))
                        .child(spacer())
                        .child(button(A::ShowOriginal, cx).child(tr!("显示原文件"))),
                )
                .child(item(tr!("格式"), meta.format.clone()))
                .child(item(tr!("文件大小"), meta.length()))
                .children(meta.details.iter().map(|(k, v)| item(k, v.clone())))
                .when_some(meta.dpi, |d, dpi| {
                    d.child(border_button(
                        A::SourceDpi(dpi),
                        tr!("导出时使用原文件 DPI"),
                        cx,
                    ))
                })
                .when(clean_format.is_none(), |d| {
                    d.child(hint(tr!("常规位图导出不复制原文件的 EXIF 和 GPS 标签。")))
                });
        } else if view.disk.is_some() {
            panel = panel
                .child(line())
                .child(hint(tr!("原文件已移动或无法读取。")));
        }
        col()
            .w(px(inspector_width()))
            .flex_none()
            .h_full()
            .border_l_1()
            .border_color(rgb(theme::line()))
            .child(
                row().px(px(20.)).h(px(54.)).flex_none().child(
                    div()
                        .text_size(px(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(tr!("图片信息")),
                ),
            )
            .child(self.scroll_panel("file-properties", panel.px(px(20.)).pb(px(18.)), cx))
            .child(line())
            .child(
                col()
                    .p(px(16.))
                    .flex_none()
                    .gap(px(9.))
                    .when_some(clean_format, |d, f| {
                        d.child(if !doc.past.is_empty() || self.pending.is_some() {
                            hint(tr!(
                                "副本只清理磁盘原图的标签，不含打码等编辑。保留编辑请用顶部导出。"
                            ))
                            .text_color(rgb(theme::red()))
                        } else {
                            hint(tr!(
                                "副本移除原图的拍摄、定位和备注标签，保留方向和颜色配置。"
                            ))
                        })
                        .child(
                            row()
                                .gap(px(6.))
                                .child(
                                    border_button(A::CleanCopy(f), tr!("另存清理副本…"), cx)
                                        .flex_1(),
                                )
                                .when(view.cleaned.is_some(), |d| {
                                    d.child(button(A::RevealCopy, cx).child(tr!("显示副本")))
                                }),
                        )
                    })
                    .child(primary(A::DismissInfo, tr!("返回编辑"), cx)),
            )
    }
}
