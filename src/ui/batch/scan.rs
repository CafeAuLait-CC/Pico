//! List scans are read-only, cancellable and publish their
//! results only on success. In particular, Esc cannot half-add a folder.
use super::*;
use pico::batch::folders;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ScanKind {
    Folders,
    Duplicates,
    Similar,
}

impl Pico {
    pub(crate) fn add_folders(&mut self, roots: Vec<PathBuf>, cx: &mut Cx) {
        let Some(state) = self.batch.as_ref() else {
            return;
        };
        if state.mode != Mode::Convert || state.running || state.review.is_some() {
            return;
        }
        self.scan_queue(
            ScanKind::Folders,
            move |cancel, progress| folders::scan(roots, cancel, progress),
            |app, tree, cx| {
                let Some(s) = app.batch.as_mut() else { return };
                let before = s.rows.len();
                let found = tree.items.len();
                s.append(
                    tree.items
                        .into_iter()
                        .map(|(path, folder)| (path, Some(folder))),
                );
                let added = s.rows.len() - before;
                s.message = if let Some(err) = tree.errors.first() {
                    trf!("已添加 {added} 张，跳过 {} 项 · {err}", tree.errors.len())
                } else if found == 0 {
                    tr!("文件夹内未找到支持的图片").into()
                } else if added == 0 {
                    tr!("所选图片已在列表中").into()
                } else {
                    trf!("已添加 {added} 张图片，列表共 {} 张", s.rows.len())
                };
                app.start_thumbnails(cx)
            },
            cx,
        )
    }

    pub(super) fn scan_queue<T: Send + 'static>(
        &mut self,
        kind: ScanKind,
        work: impl FnOnce(&AtomicBool, &mut dyn FnMut(usize)) -> Option<T> + Send + 'static,
        complete: impl FnOnce(&mut Self, T, &mut Cx) + 'static,
        cx: &mut Cx,
    ) {
        let Some(s) = self.batch.as_mut() else { return };
        self.entry.blur();
        s.cancel = Default::default();
        s.current = 0;
        s.running = true;
        s.scanning = Some(kind);
        s.stop = false;
        s.message.clear();
        let cancel = s.cancel.clone();
        let (tx, rx) = async_channel::bounded(1);
        let task = cx.background_spawn(async move {
            tasks::guarded(|| {
                Ok(work(&cancel, &mut |n| {
                    let _ = tx.try_send(n);
                }))
            })
        });
        cx.spawn(async move |this, cx| {
            while let Ok(n) = rx.recv().await {
                if this
                    .update(cx, |app, cx| {
                        if let Some(s) = app.batch.as_mut() {
                            s.current = n;
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    return;
                }
            }
            let result = task.await;
            _ = this.update(cx, |app, cx| {
                let Some(s) = app.batch.as_mut() else { return };
                s.scanning = None;
                s.running = false;
                match result {
                    Ok(Some(value)) if !s.stop => complete(app, value, cx),
                    Err(e) => s.message = e.to_string(),
                    _ => {
                        s.message = match kind {
                            ScanKind::Folders => tr!("已取消导入，列表未改变"),
                            ScanKind::Duplicates | ScanKind::Similar => tr!("已停止检查"),
                        }
                        .into()
                    }
                }
                cx.notify();
            })
        })
        .detach();
        cx.notify();
    }
}
