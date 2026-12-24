//! Snapshot neighbors only on request. Holding that order across exports
//! avoids opening each newly created copy as the next input photo.
use super::*;

#[derive(Clone)]
pub(crate) struct Folder {
    files: Arc<Vec<PathBuf>>,
    index: usize,
}
impl Folder {
    pub(crate) fn load(path: &Path) -> Result<Self> {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let list = pico::batch::expand(vec![parent.to_owned()]);
        let index = list
            .files
            .iter()
            .position(|p| p.file_name() == path.file_name())
            .with_context(|| {
                list.errors
                    .first()
                    .cloned()
                    .unwrap_or_else(|| tr!("找不到当前图片，请检查文件是否已移动或隐藏").into())
            })?;
        Ok(Self {
            index,
            files: Arc::new(list.files),
        })
    }
    pub(crate) fn neighbor(&self, forward: bool) -> Result<PathBuf> {
        let path = self.clone().step(forward)?.current().clone();
        anyhow::ensure!(
            path.symlink_metadata()?.file_type().is_file(),
            tr!("文件已移动，请刷新同目录图片列表")
        );
        Ok(path)
    }
    pub(super) fn current(&self) -> &PathBuf {
        &self.files[self.index]
    }
    pub(crate) fn entries(&self) -> (&Arc<Vec<PathBuf>>, usize) {
        (&self.files, self.index)
    }
    pub(crate) fn position(&self) -> String {
        format!("{} / {}", self.index + 1, self.files.len())
    }
    fn step(mut self, forward: bool) -> Result<Self> {
        if forward {
            anyhow::ensure!(self.index + 1 < self.files.len(), tr!("已是最后一张"));
            self.index += 1;
        } else {
            anyhow::ensure!(self.index > 0, tr!("已是第一张"));
            self.index -= 1;
        }
        Ok(self)
    }
}
impl Pico {
    pub(crate) fn browse(
        &mut self,
        forward: Option<bool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(file) = self.doc.as_ref().and_then(|d| d.path.clone()) else {
            self.message(tr!("请先打开磁盘中的图片"), false, cx);
            return;
        };
        // If a neighbor couldn't be decoded, repeating the same direction
        // moves past it. Reversing direction starts at the visible photo.
        let current = if forward.is_some() {
            self.folder.clone()
        } else {
            None
        };
        let failed = self.browse_next.clone();
        self.busy = Some(tr!("正在读取同目录图片"));
        cx.notify();
        let task = cx.background_spawn(async move {
            guarded(|| match current {
                Some(c) => Ok(c),
                None => Folder::load(&file),
            })
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            _ = this.update_in(cx, move |app, window, cx| {
                app.busy = None;
                cx.notify();
                let current = match result {
                    Ok(f) => f,
                    Err(e) => return app.message(e.to_string(), true, cx),
                };
                app.folder = Some(current.clone());
                app.browse_next = None;
                let Some(forward) = forward else {
                    if app.viewing() {
                        app.note.clear();
                        app.error = false;
                        return;
                    }
                    return app.message(trf!("同目录共 {} 张图片", current.files.len()), false, cx);
                };
                let base = failed
                    .filter(|v| {
                        Arc::ptr_eq(&v.files, &current.files)
                            && (v.index > current.index) == forward
                    })
                    .unwrap_or(current);
                match base.step(forward) {
                    Err(e) => app.message(e.to_string(), false, cx),
                    Ok(next) => app.replace_or_open(next.current().clone(), Some(next), window, cx),
                }
            })
        })
        .detach();
    }
    pub(crate) fn browse_index(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mut folder) = self.folder.clone() else {
            return;
        };
        if index == folder.index || index >= folder.files.len() {
            return;
        }
        folder.index = index;
        self.replace_or_open(folder.current().clone(), Some(folder), window, cx)
    }
    pub(super) fn open_at(
        &mut self,
        path: PathBuf,
        folder: Option<Folder>,
        cx: &mut Context<Self>,
    ) {
        let browsing = folder.is_some();
        self.browse_next = folder;
        if browsing
            && !path
                .symlink_metadata()
                .is_ok_and(|m| m.file_type().is_file())
        {
            self.message(tr!("图片已移走，继续切换可跳过"), true, cx);
            return;
        }
        self.open(path, cx)
    }
}
