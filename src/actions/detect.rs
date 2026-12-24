use super::*;

impl Pico {
    pub(super) fn detect_skew(&mut self, cx: &mut Context<Self>) {
        let pixels = self.doc.as_ref().unwrap().current.image.pixels.clone();
        self.job(
            tr!("正在检查文字倾斜角"),
            move || {
                let angle = pico::scan::skew(&pixels).ok_or_else(|| {
                    anyhow::anyhow!(tr!("未找到清晰的文字行，请沿参考线手动拉直"))
                })?;
                Warp::Straighten(angle, BoundsMode::Expand).size(pixels.dimensions())?;
                Ok(angle)
            },
            |app, angle, cx| {
                app.settings.correct.angle = angle;
                app.settings.correct.mode = BoundsMode::Expand;
                app.changed(cx);
                let text = if angle == 0 {
                    tr!("文稿已水平").into()
                } else {
                    trf!("建议旋转 {:.1}°，可继续微调", angle as f32 / 10.)
                };
                app.message(text, false, cx);
            },
            cx,
        )
    }

    #[cfg(target_os = "macos")]
    pub(super) fn detect_page(&mut self, cx: &mut Context<Self>) {
        let src = self.doc.as_ref().unwrap().current.image.pixels.clone();
        self.job(
            tr!("正在查找纸张"),
            move || pico::subject::page(&src),
            |app, q, cx| {
                app.settings.correct.quad = q;
                app.settings.correct.show = false;
                app.changed(cx);
                app.message(tr!("已定位四角，可继续拖动调整"), false, cx)
            },
            cx,
        )
    }
    #[cfg(target_os = "macos")]
    pub(super) fn detect_portrait(&mut self, cx: &mut Context<Self>) {
        let (w, h) = self.size();

        let image = self.doc.as_ref().unwrap().current.image.pixels.clone();
        self.job(
            tr!("正在本机查找人脸"),
            move || {
                let faces = pico::privacy::locate(&image, pico::privacy::Kind::Face)?;
                pico::crop::Portrait::new((w, h), faces)
            },
            |app, faces, cx| {
                app.frame_portrait(faces, cx);
            },
            cx,
        );
    }
    #[cfg(target_os = "macos")]
    pub(super) fn extract_subject(&mut self, cx: &mut Context<Self>) {
        let src = self.doc.as_ref().unwrap().current.image.pixels.clone();
        self.job(
            tr!("正在识别主体"),
            move || pico::subject::Subjects::detect(&src),
            |app, subjects, cx| {
                let ids = subjects.full();
                app.settings.refine.seed = Seed::Subject(subjects.all.clone());
                app.settings.subjects = (subjects.count() > 1).then(|| (Arc::new(subjects), ids));
                app.settings.key = Key {
                    defocus: app.settings.key.defocus,
                    target: None,
                    ..Default::default()
                };
                app.settings.brush = 2;
                app.mask = false;
                app.pick_target = false;
                app.changed(cx)
            },
            cx,
        )
    }
    #[cfg(target_os = "macos")]
    pub(crate) fn save_subjects(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        let Some((subjects, ids)) = self.settings.subjects.clone() else {
            return;
        };
        let d = self.doc.as_ref().unwrap();
        let name = d.name.clone();
        let pixels = d.current.image.pixels.clone();
        let key = self.settings.key;
        self.export_series(
            ids.count_ones() as usize,
            move |progress| subjects.save_with_progress(&pixels, ids, key, &dir, &name, progress),
            |app, folder| app.settings.subject_folder = Some(folder),
            cx,
        )
    }
    #[cfg(target_os = "macos")]
    pub(crate) fn keep_subjects(&mut self, ids: u16, cx: &mut Context<Self>) {
        let Some((subjects, selected)) = &self.settings.subjects else {
            return;
        };
        if *selected == ids || !matches!(self.settings.refine.seed, Seed::Subject(_)) {
            return;
        }
        if ids == 0 {
            self.message(tr!("请至少保留一个主体"), false, cx);
            return;
        }
        let subjects = subjects.clone();
        self.job(
            tr!("正在更新主体"),
            move || subjects.background(ids),
            move |app, mask, cx| {
                if let Some((_, active)) = &mut app.settings.subjects {
                    *active = ids;
                }
                app.settings.refine.seed = Seed::Subject(mask);
                app.changed(cx)
            },
            cx,
        )
    }
    pub(super) fn automatic_background(&mut self, cx: &mut Context<Self>) {
        let src = self.doc.as_ref().unwrap().current.image.clone();
        self.job(
            tr!("正在检测背景"),
            move || pico::mask::background(&src.pixels),
            |app, key, cx| {
                if let Match::Sample(c, tol) = key.mode {
                    app.settings.sample = c;
                    app.settings.tol = tol;
                }
                app.settings.refine.seed = Seed::Color;
                app.settings.brush = 0;
                app.settings.key = Key {
                    defocus: app.settings.key.defocus,
                    ..key
                };
                app.settings.point = None;
                app.mask = false;
                app.pick_target = false;
                app.changed(cx)
            },
            cx,
        )
    }
    pub(super) fn automatic_balance(&mut self, cx: &mut Context<Self>) {
        self.pick_target = false;
        let src = self.doc.as_ref().unwrap().current.image.pixels.clone();
        self.job(
            tr!("正在估算白平衡"),
            move || {
                pico::tone::estimate_neutral(&src)
                    .ok_or_else(|| anyhow::anyhow!(tr!("未找到可靠的灰白区域，请手动取样")))
            },
            |app, color, cx| app.correct_balance(color, cx),
            cx,
        );
    }
    pub(super) fn automatic_trim(&mut self, solid: bool, cx: &mut Context<Self>) {
        let src = self.doc.as_ref().unwrap().current.image.pixels.clone();
        self.job(
            tr!("正在检测边缘"),
            move || pico::trim::Trim::scan(&src, solid),
            |app, trim, cx| {
                app.settings.people = None;
                app.settings.trim = Some(trim);
                app.update_trim(cx)
            },
            cx,
        )
    }
}
