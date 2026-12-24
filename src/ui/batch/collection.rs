//! One save dialog, progress and cancellation path for sequence exports.
use super::*;

impl Pico {
    pub(super) fn choose_collection(&mut self, cx: &mut Cx) {
        let Some(s) = &mut self.batch else { return };
        let motion = s.mode == Mode::Motion;
        let ext = if motion {
            s.motion.spec.format.ext()
        } else {
            "pdf"
        };
        let name = if motion {
            trf!("图片序列.{ext}")
        } else {
            tr!("图片合并.pdf").to_owned()
        };
        if !(1..=128).contains(&s.rows.len()) || motion && s.rows.len() < 2 {
            s.message = if motion {
                tr!("请选择 2 至 128 张图片")
            } else {
                tr!("请选择 1 至 128 张图片")
            }
            .into();
            return;
        }
        let dir = s.rows[0]
            .input
            .parent()
            .unwrap_or(std::path::Path::new("."));
        let dialog = cx.prompt_for_new_path(dir, Some(&name));
        self.busy = Some(tr!("选择保存位置"));
        cx.spawn(async move |this, cx| {
            let answer = dialog.await;
            _ = this.update(cx, |app, cx| {
                app.busy = None;
                cx.notify();
                let Some(s) = &mut app.batch else { return };
                match answer {
                    Ok(Ok(Some(mut path))) => {
                        let overwrite = path.extension().is_some();
                        if !overwrite {
                            path.set_extension(ext);
                        }
                        app.export_collection(path, overwrite, cx)
                    }
                    Ok(Err(e)) => s.message = e.to_string(),
                    _ => {}
                }
            });
        })
        .detach()
    }
    pub(crate) fn export_collection(&mut self, dest: PathBuf, overwrite: bool, cx: &mut Cx) {
        let Some(s) = &mut self.batch else { return };
        s.running = true;
        s.stop = false;
        s.current = 0;
        s.message.clear();
        s.cancel = Arc::new(AtomicBool::new(false));
        let cancel = s.cancel.clone();
        let inputs: Vec<_> = s.rows.iter().map(|r| r.input.clone()).collect();
        let plan = s.book;
        let correction = s.correction;
        let animation = (s.mode == Mode::Motion).then_some(s.motion.spec);
        let limit_kib = s.motion.limit_kib;
        let delays = s.rows.iter().map(|r| r.delay).collect::<Vec<_>>();
        let (tx, rx) = async_channel::unbounded();
        let task = cx.background_spawn(async move {
            std::panic::catch_unwind(|| {
                let progress = |i| tx.try_send(i).is_ok() && !cancel.load(Ordering::Relaxed);
                let (size, dim) = if let Some(animation) = animation {
                    let report = animation.save_timed_to(
                        &inputs,
                        &delays,
                        pico::animation::Target {
                            path: &dest,
                            overwrite,
                            limit_kib,
                        },
                        progress,
                    )?;
                    (report.bytes, Some(report.size))
                } else {
                    (
                        plan.save_corrected(&inputs, &dest, overwrite, correction, progress)?,
                        None,
                    )
                };
                anyhow::Ok((dest, size, dim))
            })
            .unwrap_or_else(|_| Err(anyhow::anyhow!(tr!("导出失败，请检查原图和尺寸"))))
        });
        cx.spawn(async move |this, cx| {
            while let Ok(i) = rx.recv().await {
                if this
                    .update(cx, |app, cx| {
                        if let Some(s) = &mut app.batch {
                            s.current = i;
                            cx.notify()
                        }
                    })
                    .is_err()
                {
                    return;
                }
            }
            let result = task.await;
            _ = this.update(cx, |app, cx| {
                if let Some(s) = &mut app.batch {
                    s.running = false;
                    s.message = match result {
                        Ok((path, size, Some((w, h)))) => {
                            s.motion.path = Some(path);
                            trf!(
                                "已导出 {} 帧 · {w} × {h} px · {:.1} KB",
                                s.motion.spec.count(s.rows.len()),
                                size as f64 / 1024.
                            )
                        }
                        Ok((path, size, None)) => {
                            s.book_path = Some(path);
                            trf!(
                                "已导出 {} 页  ·  {:.1} KB",
                                s.rows.len(),
                                size as f64 / 1024.
                            )
                        }
                        Err(e) => format!("{e:#}"),
                    };
                    cx.notify();
                }
            });
        })
        .detach()
    }
}
