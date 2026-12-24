use super::*;
use pico::sizing::sheet::{Sheet, Stock};

/// Store tenths of millimetres, independently of the rounded pixel dimensions.
#[derive(Clone, Copy)]
pub(crate) struct Print {
    pub width: u32,
    pub height: u32,
    pub dpi: u16,
    pub stock: Option<Stock>,
    pub gap_mm: u32,
    pub marks: bool,
}
impl Print {
    pub fn new((w, h): (u32, u32), dpi: u16) -> Self {
        let dpi = dpi.clamp(36, 2400);
        let mm = |px: u32| ((px * 254 + dpi as u32 / 2) / dpi as u32).clamp(1, 99999);
        Self {
            width: mm(w),
            height: mm(h),
            dpi,
            stock: None,
            gap_mm: 2,
            marks: true,
        }
    }
    pub fn sheet(self, photo: Sizing) -> Option<Sheet> {
        Some(Sheet {
            photo,
            paper: self.stock?,
            dpi: self.dpi,
            gap_mm: self.gap_mm,
            marks: self.marks,
        })
    }
    pub fn pixels(self) -> (u32, u32) {
        let px = |mm: u32| ((mm * self.dpi as u32 + 127) / 254).max(1);
        (px(self.width), px(self.height))
    }
}
impl Pico {
    pub(super) fn print_units(&self, cx: &mut Cx) -> Div {
        let on = self.settings.print.is_some();
        tabs(
            [
                (tr!("像素"), A::Print(false), !on),
                (tr!("打印尺寸"), A::Print(true), on),
            ],
            cx,
        )
    }
    pub(super) fn print_panel(&self, print: Print, cx: &mut Cx) -> Div {
        let z = self.settings.sizing;
        let (w, h) = z.size;
        col()
            .gap(px(13.))
            .child(self.print_units(cx))
            .child(
                row()
                    .justify_between()
                    .child(label(tr!("成品尺寸 · 毫米")))
                    .child(button(A::Portrait, cx).child(tr!("交换宽高"))),
            )
            .child(
                row()
                    .gap(px(8.))
                    .child(self.field(tr!("宽"), P::MmW, cx))
                    .child(self.field(tr!("高"), P::MmH, cx)),
            )
            .child(tabs(
                [
                    (tr!("一寸"), 250, 350),
                    (tr!("二寸"), 350, 490),
                    (tr!("6 寸"), 1016, 1524),
                    ("A4", 2100, 2970),
                ]
                .map(|(t, a, b)| {
                    (
                        t,
                        A::SheetSize(a, b),
                        (print.width.min(print.height), print.width.max(print.height)) == (a, b),
                    )
                }),
                cx,
            ))
            .child(
                row()
                    .gap(px(8.))
                    .child(self.field("DPI", P::PrintDpi, cx))
                    .children([150, 300, 600].map(|dpi| {
                        button(A::Resolution(dpi), cx)
                            .px(px(6.))
                            .child(dpi.to_string())
                            .when(print.dpi == dpi, |d| d.bg(rgb(theme::selected())))
                    })),
            )
            .child(hint(trf!("单张  {w} × {h} px")))
            .child(line())
            .child(label(tr!("构图")))
            .child(tabs(
                [
                    (tr!("铺满"), SizeMode::Cover),
                    (tr!("留边"), SizeMode::Contain),
                ]
                .map(|(t, m)| (t, A::SizeMode(m), m == z.mode)),
                cx,
            ))
            .when_some(z.travel(self.size()), |d, (horizontal, _)| {
                d.child(self.slider(
                    if horizontal {
                        tr!("水平位置")
                    } else {
                        tr!("垂直位置")
                    },
                    P::Position,
                    cx,
                ))
            })
            .child(line())
            .child(label(tr!("相纸排版")))
            .child(tabs(
                [
                    (tr!("单张"), None),
                    (tr!("6 寸相纸"), Some(Stock::SixInch)),
                    ("A4", Some(Stock::A4)),
                ]
                .map(|(t, v)| (t, A::Stock(v), print.stock == v)),
                cx,
            ))
            .when_some(print.sheet(z), |d, s| {
                d.child(
                    row()
                        .gap(px(14.))
                        .child(self.field(tr!("间距 · mm"), P::PhotoGap, cx))
                        .child(check(tr!("裁切线"), A::Guides, s.marks, cx)),
                )
                .child(match s.layout() {
                    Ok(plan) => hint(trf!(
                        "{} 列 × {} 行，共 {} 张  ·  四边至少 3 mm",
                        plan.columns,
                        plan.rows,
                        plan.columns * plan.rows
                    )),
                    Err(e) => hint(e.to_string()).text_color(rgb(theme::red())),
                })
            })
            .when(self.pending.is_none(), |d| {
                d.child(border_button(
                    A::ExportPrint,
                    tr!("保持像素尺寸，按此 DPI 导出"),
                    cx,
                ))
            })
            .child(hint(tr!("应用后导出 PNG、JPEG 和 TIFF 会写入所选 DPI。")))
    }
    pub(super) fn density_options(&self, cfg: Export, batch: bool, cx: &mut Cx) -> Div {
        let action = |v| {
            if batch {
                A::Batch(batch::BatchCommand::Density(v))
            } else {
                A::Density(v)
            }
        };
        let param = if batch {
            P::Batch(batch::Number::Density)
        } else {
            P::ExportDpi
        };
        col()
            .gap(px(8.))
            .child(check(
                tr!("写入打印分辨率"),
                action(if cfg.dpi.is_some() { None } else { Some(300) }),
                cfg.dpi.is_some(),
                cx,
            ))
            .when_some(cfg.dpi, |d, dpi| {
                d.child(
                    row()
                        .gap(px(6.))
                        .child(self.field("DPI", param, cx))
                        .children([72, 150, 300, 600].map(|n| {
                            button(action(Some(n)), cx)
                                .px(px(5.))
                                .child(n.to_string())
                                .when(dpi == n, |d| d.bg(rgb(theme::selected())))
                        })),
                )
                .when(!batch, |d| {
                    let (w, h) = self
                        .encoded_preview()
                        .and_then(|p| p.compression)
                        .map_or_else(|| self.size(), |v| v.size);
                    let mm = |px: u32| px as f64 * 25.4 / dpi as f64;
                    d.child(hint(trf!("约 {:.1} × {:.1} 毫米", mm(w), mm(h))))
                })
            })
    }
}
