//! An editor has one foreground job. Workers publish counts and observe
//! cancellation between files or frames. Redraw at most six times a second.
use super::*;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

pub(crate) struct Progress {
    total: usize,
    done: AtomicUsize,
    stop: AtomicBool,
}
impl Progress {
    pub(crate) fn cancel(&self) {
        self.stop.store(true, Ordering::Release)
    }
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }
    pub(crate) fn button(&self) -> &'static str {
        if self.stopped() {
            tr!("正在停止…")
        } else {
            tr!("停止导出")
        }
    }
    pub(crate) fn status(&self, verb: &str) -> String {
        let n = self.done.load(Ordering::Acquire);
        if n > self.total && self.total > 0 {
            let activity = if self.stopped() {
                tr!("正在停止")
            } else {
                tr!("正在压缩")
            };
            return trf!(
                "{activity} · 第 {} 轮   {} / {}",
                (n - 1) / self.total + 1,
                (n - 1) % self.total + 1,
                self.total
            );
        }
        if self.stopped() {
            trf!("正在停止  {n} / {}", self.total)
        } else {
            format!("{verb}  {n} / {}", self.total)
        }
    }
}

impl Pico {
    pub(crate) fn export_series(
        &mut self,
        total: usize,
        work: impl FnOnce(&mut dyn FnMut(usize) -> bool) -> Result<(PathBuf, usize)> + Send + 'static,
        folder: impl FnOnce(&mut Pico, PathBuf) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.run_export(
            tr!("正在导出图片"),
            total,
            work,
            move |app, (path, n), cx| {
                folder(app, path);
                let message = if n < total {
                    trf!("已停止，保留已导出的 {n} 张图片")
                } else {
                    trf!("已导出 {n} 张图片")
                };
                app.message(message, false, cx)
            },
            cx,
        )
    }
    pub(crate) fn run_export<T: Send + 'static>(
        &mut self,
        label: &'static str,
        total: usize,
        export: impl FnOnce(&mut dyn FnMut(usize) -> bool) -> Result<T> + Send + 'static,
        complete: impl FnOnce(&mut Pico, T, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let progress = Arc::new(Progress {
            total,
            done: 0.into(),
            stop: false.into(),
        });
        self.progress = Some(progress.clone());
        let watcher = progress.clone();
        self.busy = Some(label);
        cx.notify();
        let work = cx.background_spawn(async move {
            guarded(|| {
                export(&mut |n| {
                    progress.done.store(n, Ordering::Release);
                    !progress.stopped()
                })
            })
        });
        cx.spawn(async move |app, cx| {
            let done = work.await;
            _ = app.update(cx, |app, cx| {
                app.busy = None;
                let stopped = app.progress.take().is_some_and(|p| p.stopped());
                match done {
                    Ok(result) => complete(app, result, cx),
                    Err(_) if stopped => app.message(tr!("已停止导出"), false, cx),
                    Err(err) => app.message(format!("{err:#}"), true, cx),
                }
                cx.notify();
            })
        })
        .detach();
        cx.spawn(async move |app, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(180))
                    .await;
                if !app
                    .update(cx, |app, cx| {
                        let active = app
                            .progress
                            .as_ref()
                            .is_some_and(|p| Arc::ptr_eq(p, &watcher));
                        if active {
                            cx.notify()
                        }
                        active
                    })
                    .unwrap_or(false)
                {
                    break;
                }
            }
        })
        .detach();
    }
}
