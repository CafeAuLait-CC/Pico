//! At most one decode runs at a time per strip. All cached textures are
//! for the currently visible group and released when leaving the viewer.
use super::*;
use std::ops::Range;

const COUNT: usize = 9;
type Preview = Result<Texture, String>;

#[derive(Default)]
pub(super) struct Strip {
    files: Arc<Vec<PathBuf>>,
    current: usize,
    group: usize,
    items: Vec<Option<Preview>>,
    pending: Option<Arc<()>>,
}
fn thumbnail(path: &std::path::Path) -> anyhow::Result<Texture> {
    anyhow::ensure!(
        path.symlink_metadata()?.file_type().is_file(),
        tr!("文件已移动")
    );
    Ok(tasks::texture(&files::thumbnail(path, 160)?.pixels))
}
impl Strip {
    pub(super) fn clear(&mut self, cx: &mut Cx) {
        for t in self.items.drain(..).flatten().flatten() {
            cx.drop_image(t.data, None)
        }
    }
    fn range(&self) -> Range<usize> {
        let first = self.group * COUNT;
        first..(first + COUNT).min(self.files.len())
    }
    pub(super) fn step(&mut self, forward: bool, cx: &mut Cx) {
        let next = if forward {
            self.group + 1
        } else {
            self.group.saturating_sub(1)
        };
        if next != self.group && next * COUNT < self.files.len() {
            self.clear(cx);
            self.group = next;
            cx.notify()
        }
    }
    fn refresh(&mut self, folder: &tasks::browse::Folder, cx: &mut Cx) {
        let (files, index) = folder.entries();
        if !Arc::ptr_eq(files, &self.files) {
            self.clear(cx);
            self.files = files.clone();
            self.group = index / COUNT;
        } else if self.current != index && !self.range().contains(&index) {
            self.clear(cx);
            self.group = index / COUNT;
        }
        self.current = index;
        let visible = self.range();
        self.items.resize_with(visible.len(), || None);
        if self.pending.is_some() {
            return;
        }
        let Some(slot) = self.items.iter().position(Option::is_none) else {
            return;
        };
        let page = self.group;
        let paths = files.clone();
        let token = Arc::new(());
        self.pending = Some(token.clone());
        let input = paths[visible.start + slot].clone();
        let work = cx.background_spawn(async move {
            tasks::guarded(|| thumbnail(&input)).map_err(|e| format!("{e:#}"))
        });
        cx.spawn(async move |this, cx| {
            let thumb = work.await;
            _ = this.update(cx, |app, cx| {
                let Some(s) = app.viewer.as_mut().and_then(|v| v.strip.as_mut()) else {
                    return;
                };
                if !s.pending.as_ref().is_some_and(|v| Arc::ptr_eq(v, &token)) {
                    return;
                }
                s.pending = None;
                if page == s.group
                    && Arc::ptr_eq(&paths, &s.files)
                    && let Some(item) = s.items.get_mut(slot)
                {
                    *item = Some(thumb);
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn draw(&self, cx: &mut Cx) -> Div {
        let arrow = |forward: bool, cx: &mut Cx| {
            let enabled = if forward {
                self.range().end < self.files.len()
            } else {
                self.group > 0
            };
            button(A::FilmStep(forward), cx)
                .px_0()
                .w(px(26.))
                .child(icon(if forward { "next" } else { "prev" }, 16.))
                .when(!enabled, |d| d.opacity(0.25))
        };
        row()
            .h(px(85.))
            .flex_none()
            .px(px(10.))
            .gap(px(6.))
            .justify_center()
            .border_t_1()
            .border_color(rgb(theme::line()))
            .when(self.files.len() > COUNT, |d| d.child(arrow(false, cx)))
            .children(self.range().zip(&self.items).map(|(i, item)| {
                let mut label = self.files[i]
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                if let Some(Err(e)) = item {
                    label.push_str(&format!(" · {e}"))
                }
                let active = i == self.current;
                plain_button(A::FilmSelect(i), cx)
                    .p(px(3.))
                    .w(px(76.))
                    .h(px(66.))
                    .flex_shrink_1()
                    .border_2()
                    .border_color(rgb(if active {
                        theme::accent()
                    } else {
                        theme::paper()
                    }))
                    .tooltip(move |_, cx| cx.new(|_| Tip(label.clone().into())).into())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size_full()
                            .bg(rgb(theme::panel()))
                            .overflow_hidden()
                            .map(|d| match item {
                                Some(Ok(t)) => d.child(
                                    img(t.data.clone())
                                        .size_full()
                                        .object_fit(ObjectFit::Contain),
                                ),
                                Some(Err(_)) => d.child(hint(tr!("无法读取"))),
                                None => d.child(hint((i + 1).to_string())),
                            }),
                    )
            }))
            .when(self.files.len() > COUNT, |d| d.child(arrow(true, cx)))
    }
}
impl Pico {
    pub(crate) fn toggle_strip(&mut self, window: &mut Window, cx: &mut Cx) {
        let Some(viewer) = &mut self.viewer else {
            return;
        };
        if let Some(mut s) = viewer.strip.take() {
            s.clear(cx);
        } else if self.doc.as_ref().is_some_and(|d| d.path.is_some()) {
            viewer.strip = Some(Strip::default());
            if self.folder.is_none() {
                self.browse(None, window, cx)
            }
        }
        cx.notify()
    }
    pub(in crate::ui) fn filmstrip(&mut self, cx: &mut Cx) -> Option<Div> {
        if !self.viewing() {
            return None;
        }
        let strip = self.viewer.as_mut()?.strip.as_mut()?;
        let Some(folder) = &self.folder else {
            strip.clear(cx);
            strip.files = Default::default();
            return None;
        };
        strip.refresh(folder, cx);
        Some(strip.draw(cx))
    }
}

#[cfg(all(test, feature = "ui-tests"))]
impl Pico {
    pub(crate) fn strip_state(&self) -> Option<(Range<usize>, usize, usize)> {
        let strip = self.viewer.as_ref()?.strip.as_ref()?;
        Some((
            strip.range(),
            strip.items.iter().flatten().count(),
            strip.items.iter().flatten().filter(|r| r.is_err()).count(),
        ))
    }
}
