//! Show each candidate against its actual group representative. Start
//! with no exclusions, and never allow excluding the last group member.
use super::*;
use pico::batch::similar::Info;
use std::collections::BTreeSet;

pub(super) struct Pairs {
    pub(super) rejected: BTreeSet<usize>,
    files: Vec<Option<Info>>,
    pairs: Vec<(usize, usize)>,
    pub(super) at: usize,
    pub(super) focus: Option<(f32, f32)>,
    pub(super) bounds: [Rc<Cell<Bounds<Pixels>>>; 2],
}
impl Pairs {
    pub(super) fn new(scan: &Scan, files: Vec<Option<Info>>) -> Self {
        let pairs = scan
            .groups
            .iter()
            .enumerate()
            .flat_map(|(g, group)| group.iter().skip(1).map(move |&i| (g, i)))
            .collect();
        Self {
            rejected: Default::default(),
            files,
            pairs,
            at: 0,
            focus: None,
            bounds: Default::default(),
        }
    }
    pub(super) fn indices(&self, scan: &Scan) -> [usize; 2] {
        let (g, i) = self.pairs[self.at];
        [scan.groups[g][0], i]
    }
    pub(super) fn go(&mut self, i: usize) -> bool {
        if i >= self.pairs.len() || self.at == i {
            return false;
        }
        if self.pairs[i].0 != self.pairs[self.at].0 {
            self.focus = None
        }
        self.at = i;
        true
    }
    fn allowed(&self, i: usize, scan: &Scan) -> bool {
        scan.groups[self.pairs[self.at].0]
            .iter()
            .any(|&k| k != i && !self.rejected.contains(&k))
    }
    pub(super) fn toggle(&mut self, i: usize, scan: &Scan) {
        if self.indices(scan).contains(&i) && !self.rejected.remove(&i) && self.allowed(i, scan) {
            self.rejected.insert(i);
        }
    }
    fn side(&self, state: &BatchView, scan: &Scan, slot: usize, cx: &mut Cx) -> Div {
        let i = self.indices(scan)[slot];
        let r = &state.rows[i];
        let path = &r.input;
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let full = path.display().to_string();
        let info = self.files[i].expect("candidate has a decoded image");
        let (w, h) = info.size;
        let bytes = info.bytes as f64;
        let weight = if bytes >= 1048576. {
            format!("{:.2} MB", bytes / 1048576.)
        } else {
            format!("{:.1} KB", bytes / 1024.)
        };
        let marked = self.rejected.contains(&i);
        let cached = if slot == 1 {
            state.scroll.other.as_ref()
        } else {
            state
                .book_page
                .as_ref()
                .filter(|_| state.cached_correction == Correction::default())
        };
        let picture = cached.filter(|(p, _)| p == path).map(|(_, t)| t);
        let waiting = || col().size_full().justify_center().items_center();
        let display = match picture {
            Some(Ok(t)) if t.size == info.size => {
                proof::magnified(t, None, Some(self.bounds[slot].clone()), self.focus)
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |app, e: &MouseDownEvent, _, cx| {
                            let Some(v) = app
                                .batch
                                .as_mut()
                                .and_then(|s| s.review.as_mut())
                                .and_then(|r| r.visual.as_mut())
                            else {
                                return;
                            };
                            let b = v.bounds[slot].get();
                            if v.focus.is_some() {
                                v.focus = None
                            } else if b.contains(&e.position) {
                                let pos = e.position - b.origin;
                                v.focus = Some((pos.x / b.size.width, pos.y / b.size.height));
                            }
                            cx.notify();
                        }),
                    )
            }
            Some(Ok(_)) => waiting().child(hint(tr!("文件尺寸已变化，请重新检查"))),
            Some(Err(_)) => waiting().child(hint(tr!("无法读取，请检查原图"))),
            None => waiting().child(hint(tr!("正在读取图片…"))),
        };
        col()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(
                row()
                    .flex_1()
                    .min_h_0()
                    .p(px(18.))
                    .bg(rgb(theme::canvas()))
                    .child(display),
            )
            .child(
                row()
                    .h(px(86.))
                    .px(px(14.))
                    .gap(px(10.))
                    .child(
                        button(cmd(D::Locate(i)), cx)
                            .flex_1()
                            .min_w_0()
                            .h(px(60.))
                            .justify_start()
                            .child(
                                col()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(4.))
                                    .child(div().truncate().child(name))
                                    .child(hint(format!("{w} × {h} px   ·   {weight}")).truncate()),
                            )
                            .tooltip(move |_, cx| cx.new(|_| Tip(full.clone().into())).into()),
                    )
                    .child(if marked {
                        button(cmd(D::Mark(i)), cx)
                            .text_color(rgb(theme::accent()))
                            .child(tr!("撤销移出"))
                    } else if self.allowed(i, scan) {
                        button(cmd(D::Mark(i)), cx).child(tr!("标记移出"))
                    } else {
                        button(cmd(D::Mark(i)), cx)
                            .opacity(0.6)
                            .child(tr!("保留此项"))
                    }),
            )
    }
    pub(super) fn view(&self, scan: &Scan, state: &BatchView, header: Div, cx: &mut Cx) -> Div {
        let count = self.rejected.len();
        let total = self.pairs.len();
        let group = self.pairs[self.at].0;
        col()
            .size_full()
            .child(
                header
                    .gap(px(12.))
                    .child(button(A::Batch(B::Back), cx).child(tr!("返回队列")))
                    .child(separator())
                    .child(label(trf!(
                        "相似图片   ·   第 {} / {} 组",
                        group + 1,
                        scan.groups.len()
                    )))
                    .when(!scan.skipped.is_empty(), |d| {
                        d.child(hint(trf!("跳过 {} 项", scan.skipped.len())))
                    })
                    .child(spacer())
                    .child(hint(if self.focus.is_some() {
                        tr!("4× · 点击还原")
                    } else {
                        tr!("点击图片同步放大")
                    }))
                    .child(
                        button(cmd(D::Pair(self.at.saturating_sub(1))), cx)
                            .id("prev-pair")
                            .when(self.at == 0, |d| d.opacity(0.35))
                            .child(icon("prev", 16.)),
                    )
                    .child(hint(trf!("{} / {total} 对", self.at + 1)))
                    .child(
                        button(cmd(D::Pair(self.at + 1)), cx)
                            .id("next-pair")
                            .when(self.at + 1 == total, |d| d.opacity(0.35))
                            .child(icon("next", 16.)),
                    ),
            )
            .child(line())
            .child(
                row()
                    .flex_1()
                    .min_h_0()
                    .child(self.side(state, scan, 0, cx))
                    .child(div().h_full().w(px(1.)).bg(rgb(theme::line())))
                    .child(self.side(state, scan, 1, cx)),
            )
            .child(line())
            .child(
                row()
                    .h(px(62.))
                    .px(px(20.))
                    .gap(px(16.))
                    .flex_none()
                    .child(hint(tr!("点击文件名定位原图。仅调整队列，不删除文件。")))
                    .child(spacer())
                    .child(label(trf!("将移出 {count} 张")))
                    .child(
                        primary(cmd(D::Apply), tr!("从队列移除"), cx)
                            .when(count == 0, |d| d.opacity(0.4)),
                    ),
            )
    }
}
