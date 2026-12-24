//! A quit request covers all editor windows. Ask once, then re-check that no
//! window or edit was added while the native sheet was open.
use super::*;
use std::collections::HashMap;

type Snapshot = HashMap<WindowHandle<Pico>, (u64, bool)>;

fn snapshot(cx: &App) -> Option<Snapshot> {
    let mut state = Snapshot::new();
    for h in cx
        .windows()
        .into_iter()
        .filter_map(|w| w.downcast::<Pico>())
    {
        let app = h.read(cx).ok()?;
        if app.busy.is_some() || app.batch.as_ref().is_some_and(|b| b.active()) {
            return None;
        }
        state.insert(h, (app.revision, app.dirty()));
    }
    Some(state)
}

fn close_all(handles: Snapshot, cx: &mut App) {
    for h in handles.keys() {
        _ = h.update(cx, |_, window, _| window.remove_window());
    }
}

pub(super) fn quit(window: &Window, cx: &mut App) {
    let Some(active) = window.window_handle().downcast::<Pico>() else {
        return;
    };
    cx.defer(move |cx| {
        let Some(windows) = snapshot(cx) else {
            _ = active.update(cx, |app, _, cx| {
                app.message(
                    tr!("仍有窗口正在处理图片，请等待完成或先停止批量处理"),
                    true,
                    cx,
                )
            });
            return;
        };
        let names: Vec<_> = windows
            .iter()
            .filter(|(_, (_, dirty))| *dirty)
            .filter_map(|(h, _)| Some(h.read(cx).ok()?.doc.as_ref()?.name.clone()))
            .collect();
        if names.is_empty() {
            close_all(windows, cx);
            return;
        }
        let count = names.len();
        let mut detail = names.into_iter().take(4).collect::<Vec<_>>().join("、");
        if count > 4 {
            detail.push('…');
        }
        detail.push_str(tr!("\n如需保留，请取消并分别导出。"));
        let Ok(prompt) = active.update(cx, |_, window, cx| {
            window.prompt(
                PromptLevel::Warning,
                &trf!("退出并放弃 {count} 张图片的修改？"),
                Some(&detail),
                &[
                    PromptButton::Cancel(tr!("取消").into()),
                    PromptButton::Other(tr!("放弃修改并退出").into()),
                ],
                cx,
            )
        }) else {
            return;
        };
        cx.spawn(async move |cx| {
            if let Ok(1) = prompt.await {
                cx.update(|cx| {
                    if snapshot(cx).as_ref() == Some(&windows) {
                        close_all(windows, cx);
                    } else {
                        _ = active.update(cx, |app, _, cx| {
                            app.message(tr!("窗口或图片已变化，请检查后重新退出"), true, cx)
                        });
                    }
                });
            }
        })
        .detach();
    });
}

pub(super) fn new_window(paths: Vec<PathBuf>, cx: &mut App) {
    let task = open_editor(cx, paths, None);
    cx.spawn(async move |_| task.await.map(|_| ()))
        .detach_and_log_err(cx)
}
