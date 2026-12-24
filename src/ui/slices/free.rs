//! Numbering follows creation order, independent of selection and stacking.
//! One drag produces one undo record, including all its intermediate moves.
use super::*;
type Frame = (Vec<Rect>, usize);

#[derive(Default)]
pub(crate) struct Cuts {
    pub active: usize,
    pub gaps: pico::slices::Gaps,
    pub detecting: bool,
    past: Vec<Frame>,
    future: Vec<Frame>,
}

impl Cuts {
    pub fn available(&self, redo: bool) -> bool {
        !(if redo { &self.future } else { &self.past }).is_empty()
    }
    fn record(&mut self, plan: &Slices) {
        if self.past.len() >= 64 {
            self.past.remove(0);
        }
        self.past.push((plan.areas.clone(), self.active));
        self.future.clear();
    }
    pub(super) fn sync(&self, plan: &Slices, r: &mut Rect) {
        if let Some(current) = plan.areas.get(self.active) {
            *r = *current;
        }
    }
}

type Pos = (u32, u32);
#[derive(Clone, Copy)]
enum Mode {
    Draw,
    Move(Rect),
    Corner(Pos),
}
#[derive(Clone, Copy)]
pub(crate) struct Gesture {
    mode: Mode,
    start: Pos,
    changed: bool,
}
impl Settings {
    pub(crate) fn cut_change(&mut self) {
        let i = self.cuts.active;
        if self.slices.areas.get(i).is_some_and(|r| *r != self.rect) {
            self.cuts.record(&self.slices);
            self.slices.areas[i] = self.rect;
        }
    }
}
impl Pico {
    pub(crate) fn free_slicing(&self) -> bool {
        self.tool == Tool::Slices && self.settings.slices.method == Method::Free
    }
    pub(crate) fn selected_cut(&self) -> Option<Rect> {
        self.free_slicing()
            .then(|| {
                self.settings
                    .slices
                    .areas
                    .get(self.settings.cuts.active)
                    .copied()
            })
            .flatten()
    }
    pub(crate) fn replace_cuts(&mut self, areas: Vec<Rect>) {
        let s = &mut self.settings;
        if areas == s.slices.areas {
            return;
        }
        s.cuts.record(&s.slices);
        s.slices.areas = areas;
        s.cuts.active = 0;
        s.cuts.sync(&s.slices, &mut s.rect);
        self.drag = None;
    }
    pub(crate) fn start_cuts(&mut self, r: Rect) {
        let s = &mut self.settings;
        s.slices.method = Method::Free;
        s.slices.skipped.clear();
        s.slices.breaks.clear();
        s.cuts.record(&s.slices);
        s.slices.areas.push(r);
        s.cuts.active = s.slices.areas.len() - 1;
        s.rect = r;
    }
    pub(crate) fn cut_undo(&mut self, redo: bool, cx: &mut Cx) {
        let s = &mut self.settings;
        let cuts = &mut s.cuts;
        let (from, to) = if redo {
            (&mut cuts.future, &mut cuts.past)
        } else {
            (&mut cuts.past, &mut cuts.future)
        };
        if let Some(mut state) = from.pop() {
            std::mem::swap(&mut s.slices.areas, &mut state.0);
            std::mem::swap(&mut cuts.active, &mut state.1);
            to.push(state);
            cuts.sync(&s.slices, &mut s.rect);
            self.drag = None;
            cx.notify();
        }
    }
    pub(super) fn merge_cuts(&mut self) {
        if !self.free_slicing() {
            return;
        }
        let s = &mut self.settings;
        let n = s.slices.areas.len();
        if n < 2 {
            return;
        }
        s.cuts.record(&s.slices);
        let i = s.cuts.active.min(n - 2);
        let a = s.slices.areas[i];
        let b = s.slices.areas.remove(i + 1);
        let x = a.x.min(b.x);
        let y = a.y.min(b.y);
        s.slices.areas[i] = Rect {
            x,
            y,
            w: (a.x + a.w).max(b.x + b.w) - x,
            h: (a.y + a.h).max(b.y + b.h) - y,
        };
        s.cuts.active = i;
        s.cuts.sync(&s.slices, &mut s.rect);
        self.drag = None;
    }
    pub(super) fn remove_cut(&mut self) {
        if self.selected_cut().is_none() {
            return;
        }
        let s = &mut self.settings;
        s.cuts.record(&s.slices);
        s.slices.areas.remove(s.cuts.active);
        s.cuts.active = s.cuts.active.min(s.slices.areas.len().saturating_sub(1));
        s.cuts.sync(&s.slices, &mut s.rect)
    }
    pub(super) fn select_cut(&mut self, back: bool) {
        if self.selected_cut().is_none() {
            return;
        }
        let (w, h) = self.size();
        let s = &mut self.settings;
        let n = s.slices.areas.len();
        s.cuts.active = (s.cuts.active + if back { n - 1 } else { 1 }) % n;
        s.cuts.sync(&s.slices, &mut s.rect);
        if self.zoom > 0. {
            let r = s.rect;
            self.pan = point(
                px(((w - r.w) as f32 / 2. - r.x as f32) * self.zoom),
                px(((h - r.h) as f32 / 2. - r.y as f32) * self.zoom),
            )
        }
    }
    pub(super) fn clone_cut(&mut self, cx: &mut Cx) {
        let Some(r) = self.selected_cut() else { return };
        if self.settings.slices.areas.len() >= 400 {
            self.message(tr!("单次最多 400 张切片"), true, cx);
            return;
        }
        let offset = |limit: u32, start: u32, len: u32| {
            let d = (len / 8).clamp(2, 48) as i32;
            if limit - start - len >= start { d } else { -d }
        };
        let dim = self.size();
        self.start_cuts(r.moved(offset(dim.0, r.x, r.w), offset(dim.1, r.y, r.h), dim));
    }
    pub(crate) fn start_cut_drag(&mut self, p: Pos, new: bool, scale: f32, cx: &mut Cx) {
        let mut mode = Mode::Draw;
        let s = &mut self.settings;
        if !new {
            let corner = s.slices.areas.get(s.cuts.active).and_then(|r| {
                let corners = r.corners();
                let nearest = corners
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, q)| p.0.abs_diff(q.0) + p.1.abs_diff(q.1))?;
                let (i, &q) = nearest;
                let radius = ((r.w.min(r.h) as f32 * scale) * 0.28).clamp(2., 9.);
                (p.0.abs_diff(q.0).max(p.1.abs_diff(q.1)) as f32 * scale <= radius)
                    .then_some(corners[(i + 2) % 4])
            });
            if let Some(fixed) = corner {
                mode = Mode::Corner(fixed)
            } else if let Some(i) = s.slices.areas.iter().rposition(|r| r.contains(p.0, p.1)) {
                if !s
                    .slices
                    .areas
                    .get(s.cuts.active)
                    .is_some_and(|r| r.contains(p.0, p.1))
                {
                    s.cuts.active = i
                }
                s.cuts.sync(&s.slices, &mut s.rect);
                mode = Mode::Move(s.rect);
            }
        }
        if matches!(mode, Mode::Draw) && s.slices.areas.len() >= 400 {
            self.message(tr!("单次最多 400 张切片"), true, cx);
            return;
        }
        self.drag = Some(Drag::FreeSlice(Gesture {
            mode,
            start: p,
            changed: false,
        }));
    }
    pub(crate) fn drag_cut(&mut self, mut g: Gesture, p: Pos, square: bool, cx: &mut Cx) {
        if !g.changed && p == g.start {
            return;
        }
        if !self.free_slicing() {
            return;
        }
        let dim = self.size();
        let s = &mut self.settings;
        let ratio = if square { (1, 1) } else { (0, 0) };
        let r = match g.mode {
            Mode::Draw => Rect::between(g.start, p, ratio),
            Mode::Move(r) => r.moved(
                p.0 as i32 - g.start.0 as i32,
                p.1 as i32 - g.start.1 as i32,
                dim,
            ),
            Mode::Corner(q) => Rect::between(q, p, ratio),
        };
        let add = matches!(g.mode, Mode::Draw) && !g.changed;
        if !add
            && s.slices
                .areas
                .get(s.cuts.active)
                .is_none_or(|old| *old == r)
        {
            return;
        }
        if !g.changed {
            s.cuts.record(&s.slices);
            if add {
                s.cuts.active = s.slices.areas.len();
                s.slices.areas.push(r);
            }
            g.changed = true;
            self.drag = Some(Drag::FreeSlice(g));
        }
        s.rect = r;
        s.slices.areas[s.cuts.active] = r;
        cx.notify();
    }
    pub(super) fn detect_cuts(&mut self, cx: &mut Cx) {
        let src = self.doc.as_ref().unwrap().current.image.pixels.clone();
        let gaps = self.settings.cuts.gaps;
        self.job(
            tr!("正在查找留白"),
            move || gaps.detect(&src),
            |app, areas, cx| {
                let n = areas.len();
                app.replace_cuts(areas);
                app.fit();
                app.message(trf!("找到 {n} 张切片，可继续调整"), false, cx)
            },
            cx,
        )
    }
    fn gap_controls(&self, cx: &mut Cx) -> Div {
        use SliceCommand as S;
        let show = self.settings.cuts.detecting;
        let gaps = self.settings.cuts.gaps;
        col()
            .gap(px(9.))
            .child(
                row()
                    .justify_between()
                    .child(label(tr!("按留白拆分")))
                    .child(button(A::Slices(S::Gaps), cx).child(if show {
                        tr!("收起")
                    } else {
                        tr!("设置…")
                    })),
            )
            .when(show, |d| {
                d.child(tabs(
                    [
                        (tr!("透明背景"), A::Slices(S::Solid(false)), !gaps.solid),
                        (tr!("纯色背景"), A::Slices(S::Solid(true)), gaps.solid),
                    ],
                    cx,
                ))
                .child(
                    row()
                        .gap(px(8.))
                        .child(self.field(tr!("间隔 ≥"), P::CutGap, cx))
                        .child(self.field(tr!("阈值"), P::CutThreshold, cx)),
                )
                .child(hint(if gaps.solid {
                    tr!("按边缘底色查找空行或空列。增大阈值可忽略压缩杂色。")
                } else {
                    tr!("连续透明的行或列达到指定像素数时分开。提高阈值可忽略淡阴影。")
                }))
                .child(border_button(
                    A::Slices(S::Detect),
                    if self.selected_cut().is_some() {
                        tr!("重新识别并替换选框")
                    } else {
                        tr!("识别切片")
                    },
                    cx,
                ))
            })
    }
    pub(super) fn free_panel(&self, cx: &mut Cx) -> Div {
        use SliceCommand as S;
        let n = self.settings.slices.areas.len();
        let i = self.settings.cuts.active + 1;
        col()
            .gap(px(12.))
            .when(n > 0, |d| {
                d.child(
                    row()
                        .justify_between()
                        .child(button(A::Slices(S::Next(true)), cx).child(tr!("上一张")))
                        .child(label(trf!("切片 {i} / {n}")))
                        .child(button(A::Slices(S::Next(false)), cx).child(tr!("下一张"))),
                )
                .child(self.coords(cx))
                .child(
                    row()
                        .gap(px(8.))
                        .child(border_button(A::Slices(S::Clone), tr!("同尺寸新增"), cx).flex_1())
                        .when(n > 1, |d| {
                            d.child(
                                border_button(
                                    A::Slices(S::Merge),
                                    if i == n {
                                        tr!("合并上张")
                                    } else {
                                        tr!("合并下张")
                                    },
                                    cx,
                                )
                                .flex_1(),
                            )
                        })
                        .child(button(A::Slices(S::Remove), cx).child(tr!("删除"))),
                )
            })
            .child(hint(tr!(
                "拖出多个选框，拖角调整尺寸。按住 ⌘ 可在框内新画，Tab 切换，⌘C 复制当前切片。"
            )))
            .child(line())
            .child(self.gap_controls(cx))
    }
}

pub(super) fn handles(window: &mut Window, b: Bounds<Pixels>) {
    window.paint_quad(outline(b, rgb(theme::accent()), BorderStyle::Solid));
    if b.size.width.min(b.size.height) < px(12.) {
        return;
    }
    for x in [b.left(), b.right()] {
        for y in [b.top(), b.bottom()] {
            let h = Bounds::new(point(x - px(3.5), y - px(3.5)), size(px(7.), px(7.)));
            window.paint_quad(fill(h, rgb(theme::paper())));
            window.paint_quad(outline(h, rgb(theme::ink()), BorderStyle::Solid));
        }
    }
}
