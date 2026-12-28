use super::*;
mod visual;
use BatchCommand as B;
use Duplicates as D;
use pico::batch::duplicates::{self, Scan};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Duplicates {
    Scan,
    Similar,
    Pair(usize),
    Mark(usize),
    Keep(usize, usize),
    Skip(usize),
    Locate(usize),
    Apply,
    Undo,
}

pub(super) struct Review {
    visual: Option<visual::Pairs>,
    scan: Scan,
    // One entry per group. None leaves this whole group untouched.
    keep: Vec<Option<usize>>,
    lines: Vec<(usize, usize)>,
}

pub(super) struct Removed {
    rows: Vec<(usize, Row)>,
    page: usize,
}

impl Pico {
    pub(super) fn duplicates(&mut self, action: D, cx: &mut Cx) {
        let Some(s) = self.batch.as_mut() else { return };
        if let Some(review) = s.review.as_mut() {
            match action {
                D::Pair(i) => {
                    if let Some(v) = &mut review.visual
                        && v.go(i)
                    {
                        self.start_thumbnails(cx)
                    }
                }
                D::Mark(i) => {
                    if let Some(v) = &mut review.visual {
                        v.toggle(i, &review.scan)
                    }
                }
                D::Keep(group, index)
                    if review.visual.is_none()
                        && review
                            .scan
                            .groups
                            .get(group)
                            .is_some_and(|g| g.contains(&index)) =>
                {
                    review.keep[group] = Some(index)
                }
                D::Skip(group) if review.visual.is_none() => {
                    if let Some(keep) = review.keep.get_mut(group) {
                        *keep = if keep.is_some() {
                            None
                        } else {
                            Some(review.scan.groups[group][0])
                        }
                    }
                }
                D::Locate(i) => {
                    if let Some(row) = s.rows.get(i) {
                        cx.reveal_path(&row.input)
                    }
                }
                D::Apply => {
                    if review.count() == 0 {
                        return;
                    }
                    s.remove_duplicates(cx);
                    self.start_thumbnails(cx)
                }
                _ => (),
            }
        } else if action == D::Undo {
            if let Some(undo) = s.undo_duplicates.take() {
                s.page = undo.page;
                let mut rows = std::mem::take(&mut s.rows).into_iter();
                s.rows = Vec::with_capacity(rows.len() + undo.rows.len());
                for (index, row) in undo.rows {
                    s.rows.extend(rows.by_ref().take(index - s.rows.len()));
                    s.rows.push(row)
                }
                s.rows.extend(rows);
                s.scroll.reset();
                s.message = trf!("已恢复队列 · 共 {} 张", s.rows.len());
                self.start_thumbnails(cx);
            }
        } else if action == D::Similar && s.rows.len() > 1 {
            let paths: Vec<_> = s.rows.iter().map(|r| r.input.clone()).collect();
            self.scan_queue(
                ScanKind::Similar,
                move |cancel, progress| pico::batch::similar::scan(&paths, cancel, progress),
                |app, found, cx| {
                    let Some(s) = app.batch.as_mut() else { return };
                    if found.scan.groups.is_empty() {
                        s.message = if found.scan.skipped.is_empty() {
                            tr!("未找到相似静态图片").into()
                        } else {
                            trf!("未找到相似静态图片 · 跳过 {} 项", found.scan.skipped.len())
                        };
                    } else {
                        let visual = Some(visual::Pairs::new(&found.scan, found.files));
                        s.review = Some(Review {
                            visual,
                            scan: found.scan,
                            lines: vec![],
                            keep: vec![],
                        });
                        app.start_thumbnails(cx)
                    }
                },
                cx,
            );
        } else if action == D::Scan && s.rows.len() > 1 {
            let paths: Vec<_> = s.rows.iter().map(|r| r.input.clone()).collect();
            self.scan_queue(
                ScanKind::Duplicates,
                move |cancel, progress| duplicates::scan(&paths, cancel, progress),
                |app, scan, _| {
                    let Some(s) = app.batch.as_mut() else { return };
                    if scan.groups.is_empty() {
                        s.message = if scan.skipped.is_empty() {
                            tr!("没有完全相同的文件").into()
                        } else {
                            trf!("未发现重复 · 跳过 {} 项", scan.skipped.len())
                        }
                    } else {
                        let lines = scan
                            .groups
                            .iter()
                            .enumerate()
                            .flat_map(|(g, rows)| rows.iter().map(move |&i| (g, i)))
                            .collect();
                        let keep = scan.groups.iter().map(|rows| Some(rows[0])).collect();
                        s.review = Some(Review {
                            scan,
                            lines,
                            keep,
                            visual: None,
                        })
                    }
                },
                cx,
            );
        }
    }
}

impl BatchView {
    pub(crate) fn turn_page(&self, forward: bool) -> Option<B> {
        let step = if forward { 1 } else { -1 };
        if let Some(v) = self.review.as_ref().and_then(|r| r.visual.as_ref()) {
            Some(B::Duplicates(D::Pair(v.at.saturating_add_signed(step))))
        } else if matches!(self.mode, Mode::Motion | Mode::Book) {
            Some(B::Page(self.page.saturating_add_signed(step)))
        } else {
            None
        }
    }
    fn remove_duplicates(&mut self, cx: &mut Cx) {
        let Some(review) = self.review.take() else {
            return;
        };
        let mut removed = Removed {
            rows: vec![],
            page: self.page,
        };
        let mut drop = vec![false; self.rows.len()];
        if let Some(v) = review.visual {
            for i in v.rejected {
                drop[i] = true
            }
        }
        for (g, i) in review.lines {
            drop[i] = review.keep[g].is_some_and(|keep| keep != i);
        }
        self.page -= drop[..self.page].iter().filter(|&&d| d).count();
        for (i, mut row) in std::mem::take(&mut self.rows).into_iter().enumerate() {
            if drop[i] {
                row.release_thumb(cx);
                removed.rows.push((i, row))
            } else {
                self.rows.push(row)
            }
        }
        self.page = self.page.min(self.rows.len().saturating_sub(1));
        self.scroll.reset();
        self.message = trf!(
            "移出 {} 张 · 剩余 {} 张",
            removed.rows.len(),
            self.rows.len()
        );
        self.undo_duplicates = Some(removed)
    }
}

fn cmd(action: D) -> A {
    A::Batch(B::Duplicates(action))
}

impl Review {
    pub(super) fn pair(&self) -> Option<[usize; 2]> {
        self.visual.as_ref().map(|v| v.indices(&self.scan))
    }
    fn count(&self) -> usize {
        if let Some(v) = &self.visual {
            return v.rejected.len();
        }
        self.scan
            .groups
            .iter()
            .zip(&self.keep)
            .filter(|(_, k)| k.is_some())
            .map(|(g, _)| g.len() - 1)
            .sum()
    }
    fn item(&self, state: &BatchView, index: usize, cx: &mut Cx) -> Div {
        let (group, i) = self.lines[index];
        let file = &state.rows[i];
        let first = self.scan.groups[group][0] == i;
        let skip = self.keep[group].is_none();
        let chosen = self.keep[group] == Some(i);
        let path = &file.input;
        let title = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let folder = path
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .display()
            .to_string();
        row()
            .w_full()
            .h(px(68.))
            .gap(px(14.))
            .px(px(24.))
            .when(first, |d| d.border_t_1().border_color(rgb(theme::line())))
            .child(
                div()
                    .w(px(64.))
                    .flex_none()
                    .when(first, |d| d.child(label(trf!("第 {} 组", group + 1)))),
            )
            .child(hint(format!("{:02}", i + 1)).w(px(32.)))
            .child(file.thumbnail())
            .child(
                button(cmd(D::Locate(i)), cx)
                    .h(px(52.))
                    .min_w_0()
                    .flex_1()
                    .justify_start()
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(3.))
                            .child(div().truncate().child(title))
                            .child(hint(folder).truncate()),
                    ),
            )
            .child(
                button(cmd(D::Keep(group, i)), cx)
                    .gap(px(8.))
                    .w(px(100.))
                    .justify_start()
                    .child(
                        row()
                            .size(px(15.))
                            .justify_center()
                            .border_1()
                            .rounded_full()
                            .border_color(rgb(if chosen {
                                theme::accent()
                            } else {
                                theme::muted()
                            }))
                            .when(chosen, |d| {
                                d.child(div().size(px(9.)).rounded_full().bg(rgb(theme::accent())))
                            }),
                    )
                    .child(if chosen {
                        tr!("保留")
                    } else if skip {
                        tr!("只留此项")
                    } else {
                        tr!("改留此项")
                    }),
            )
            .child(div().w(px(100.)).when(first, |d| {
                d.child(button(cmd(D::Skip(group)), cx).child(if skip {
                    tr!("恢复去重")
                } else {
                    tr!("全部保留")
                }))
            }))
    }
    pub(super) fn view(&self, state: &BatchView, header: Div, cx: &mut Cx) -> Div {
        if let Some(v) = &self.visual {
            return v.view(&self.scan, state, header, cx);
        }
        let count = self.count();
        col()
            .size_full()
            .child(
                header
                    .gap(px(12.))
                    .child(button(A::Batch(B::Back), cx).child(tr!("返回队列")))
                    .child(separator())
                    .child(label(trf!("{} 组重复文件", self.keep.len())))
                    .child(hint(tr!("逐字节相同 · 点击文件名定位原图")))
                    .when(!self.scan.skipped.is_empty(), |d| {
                        d.child(hint(trf!("跳过 {} 项", self.scan.skipped.len())))
                    }),
            )
            .child(
                div().flex_1().min_h_0().child(
                    uniform_list(
                        "duplicates",
                        self.lines.len(),
                        cx.processor(|app, range: std::ops::Range<usize>, _, cx| {
                            let Some(state) = &app.batch else {
                                return Vec::new();
                            };
                            let Some(review) = &state.review else {
                                return Vec::new();
                            };
                            range
                                .filter(|i| *i < review.lines.len())
                                .map(|i| review.item(state, i, cx))
                                .collect()
                        }),
                    )
                    .size_full(),
                ),
            )
            .child(line())
            .child(
                row()
                    .h(px(64.))
                    .px(px(24.))
                    .gap(px(16.))
                    .child(hint(tr!("仅调整队列，原文件和已导出的图片都不会删除。")))
                    .child(spacer())
                    .child(label(trf!("将移出 {count} 张")))
                    .child(primary(
                        cmd(D::Apply).enabled(count > 0),
                        tr!("从队列移除"),
                        cx,
                    )),
            )
    }
}

#[cfg(all(test, feature = "ui-tests"))]
impl BatchView {
    pub(crate) fn comparison_area(&self, slot: usize) -> (Bounds<Pixels>, bool) {
        let v = self.review.as_ref().unwrap().visual.as_ref().unwrap();
        (v.bounds[slot].get(), v.focus.is_some())
    }
    pub(crate) fn pair_review(&self) -> Option<([usize; 2], usize)> {
        let r = self.review.as_ref()?;
        let [a, b] = r.pair()?;
        assert!(
            self.book_page
                .as_ref()
                .is_some_and(|(p, t)| *p == self.rows[a].input && t.is_ok())
        );
        assert!(
            self.scroll
                .other
                .as_ref()
                .is_some_and(|(p, t)| *p == self.rows[b].input && t.is_ok())
        );
        Some(([a, b], r.count()))
    }
    pub(crate) fn queue_snapshot(&self) -> (Vec<PathBuf>, usize, usize) {
        (
            self.rows.iter().map(|r| r.input.clone()).collect(),
            self.page,
            self.finished().0,
        )
    }
}
