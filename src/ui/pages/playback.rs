//! Keep at most one decoded page ahead of the playing frame. Editing
//! parameters, seeking or leaving the picker cancels outstanding reads.
use super::*;
use std::time::Duration;

pub(super) struct Playback {
    cancel: Arc<AtomicBool>,
    _task: Task<()>,
}
impl Drop for Playback {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

impl Pico {
    pub(super) fn play_pages(&mut self, cx: &mut Cx) {
        let Some(p) = &mut self.pages else { return };
        let Book::Frames(reader) = &p.file else {
            return;
        };
        let (first, last, step) = (p.first, p.last, p.stride);
        if last - first < step {
            self.message(tr!("请至少选取两帧再播放"), true, cx);
            return;
        }
        let reader = reader.clone();
        let effect = p.active_effect();
        let spec = if p.mode.adjusted() {
            p.clip
        } else {
            Default::default()
        };
        let len = (last - first) / step + 1;
        let total = spec.steps(len);
        let mut pos = p
            .play_pos
            .take()
            .into_iter()
            .chain(0..total - 1)
            .find(|&n| {
                spec.group(n, len)
                    .is_some_and(|i| first + i * step == p.current)
            })
            .unwrap_or(0);
        let mut player = pico::frames::Player::new(reader, first..=last, step, spec.order);
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let task = cx.spawn(async move |this, cx| {
            let mut wait = None;
            loop {
                let Some(group) = spec.group(pos, len) else {
                    return;
                };
                let index = first + group * step;
                let flag = stop.clone();
                let effect = effect.clone();
                let load = cx.background_spawn(async move {
                    let result = tasks::guarded(|| {
                        let (still, ms) = player.get(group, flag)?;
                        Ok((Page::frame(still, effect.as_ref())?, ms))
                    });
                    (player, result)
                });
                if let Some(timer) = wait.take() {
                    timer.await;
                }
                let (next, item) = load.await;
                player = next;
                let Ok(Some(ms)) = this.update(cx, |app, cx| {
                    let p = app.pages.as_mut()?;
                    if stop.load(Ordering::Acquire) {
                        return None;
                    }
                    match item {
                        Ok((page, ms)) => {
                            p.page.gif.release(cx);
                            cx.drop_image(p.page.texture.data.clone(), None);
                            p.page = page;
                            p.current = index;
                            p.play_pos = Some(pos);
                            cx.notify();
                            Some(ms)
                        }
                        Err(e) => {
                            p.playback = None;
                            app.message(e.to_string(), true, cx);
                            None
                        }
                    }
                }) else {
                    return;
                };
                pos += 1;
                if pos >= total {
                    if !spec.looping {
                        _ = this.update(cx, |app, cx| {
                            if let Some(p) = &mut app.pages {
                                p.playback = None;
                                p.play_pos = None;
                            }
                            cx.notify();
                        });
                        return;
                    }
                    pos = 0;
                }
                let duration =
                    Duration::from_secs_f64((ms * 0.1 / f64::from(spec.speed_percent)).max(0.01));
                wait = Some(cx.background_executor().timer(duration));
            }
        });
        p.playback = Some(Playback {
            cancel,
            _task: task,
        });
    }
}

#[cfg(test)]
impl Pages {
    pub(crate) fn playback(&self) -> (usize, bool) {
        (self.current, self.playback.is_some())
    }
}
