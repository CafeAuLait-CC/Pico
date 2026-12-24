use super::*;

impl Pico {
    pub(crate) fn choose_band(&mut self, i: usize, cx: &mut Context<Self>) {
        let s = &mut self.settings;
        self.pick_target = false;
        self.note.clear();
        self.error = false;
        s.band = i.min(7);
        if s.tone.mixer.solo.is_some() {
            s.tone.mixer.solo = Some(s.band as u8);
            self.changed(cx)
        } else {
            cx.notify()
        }
    }
    pub(crate) fn select_paint(&mut self, i: usize) {
        self.select_slot(i, None)
    }
    pub(crate) fn select_slot(&mut self, i: usize, id: Option<pico::vector::PaintId>) {
        let s = &mut self.settings;
        let Some(v) = &s.vector else { return };
        let Some(&(original, _)) = v.colors().get(i) else {
            return;
        };
        s.swatch = i;
        s.paint_slot = id;
        s.target = v.at(original, id).0;
        s.picker = s.picker.map(|old| Hsv::from_rgb(s.target, old.h));
        self.pick_target = false;
        self.note.clear();
        self.error = false;
    }
    pub(crate) fn correct_balance(&mut self, c: Color, cx: &mut Context<Self>) {
        self.pick_target = false;
        if c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2]) <= 1 {
            self.settings.tone.balance = None;
            self.changed(cx);
            self.message(tr!("取样区域已接近中性灰"), false, cx);
        } else {
            self.settings.tone.balance = Some(c);
            self.changed(cx);
        }
    }
    pub(crate) fn set_color(&mut self, c: Color, cx: &mut Context<Self>) {
        if self.tool == Tool::Remap {
            self.update_mapping(Some(c), cx);
            return;
        }
        self.pick_target = false;
        if let Some(previous) = self.settings.picker {
            self.settings.picker = Some(Hsv::from_rgb(c, previous.h));
        }
        if self.tool == Tool::Export {
            if self.export.format.is_svg() && self.export.trace.mode == TraceMode::Mono {
                self.export.trace.ink = c;
            } else {
                self.export.matte = c
            }
        } else if matches!(self.tool, Tool::Frame | Tool::Key) && self.settings.blend_bg {
            if self.settings.edit_light {
                self.settings.gradient.end = c
            } else {
                self.settings.gradient.start = c
            }
        } else if self.tool == Tool::Filter && self.settings.effect == Effect::Poster {
            self.settings.poster.colors[self.settings.ink_index] = c;
        } else if self.tool == Tool::Filter && self.settings.effect == Effect::Duotone {
            if self.settings.edit_light {
                self.settings.duo.light = c
            } else {
                self.settings.duo.dark = c
            }
        } else if self.tool == Tool::Extract && self.settings.line_art.matte.is_some() {
            self.settings.line_art.matte = Some(c);
        } else if self.tool == Tool::Stamp {
            self.settings.stamp.color = c
        } else if self.tool == Tool::Mark {
            self.settings.mark.color = c
        } else {
            if let Some(v) = &mut self.settings.vector {
                let source = v.colors()[self.settings.swatch].0;
                let id = self.settings.paint_slot;
                let p = v.at(source, id).1;
                self.edit_paint(c, p, cx);
                return;
            }
            if self.tool == Tool::Alpha {
                self.settings.alpha.matte = Some(c);
            }
            if self.tool == Tool::Extract {
                self.settings.line_art.tint = Some(c)
            }
            self.settings.target = c;
            self.settings.key.target = Some(c);
            if let Some(v) = self.settings.key.defocus.take() {
                self.settings.background_adjust = v;
            }
        }
        self.changed(cx)
    }
    pub(super) fn use_swatch(&mut self, i: usize, target: bool, cx: &mut Context<Self>) {
        let Some(pin) = self.dominant().get(i).copied() else {
            return;
        };
        if target {
            self.set_color(pin.color, cx);
        } else if self.tool == Tool::Remap {
            self.select_mapping(pin.color, cx)
        } else {
            let s = &mut self.settings;
            let point = (pin.point.0 as u32, pin.point.1 as u32);
            s.refine.seed = Seed::Color;
            s.key.ramp = None;
            s.sample = pin.color;
            s.point = Some(point);
            s.key.extra = [None; 5];
            s.key.mode = Match::Sample(pin.color, s.tol);
            if matches!(s.key.scope, Scope::Point(..)) {
                s.key.scope = Scope::Point(point.0, point.1)
            }
            self.pick_target = false;
            self.changed(cx);
        }
    }
    pub(super) fn hide_vector_background(&mut self, cx: &mut Context<Self>) {
        let active = self.settings.vector.clone();
        if active.is_none() && self.pending.is_some() {
            return self.message(tr!("请先应用或重置当前预览"), true, cx);
        }
        let source = self.doc.as_ref().unwrap().current.image.clone();
        if source.svg.is_none() {
            return self.message(tr!("请打开 SVG 或 SVGZ 图片"), true, cx);
        }
        self.job(
            tr!("正在检查 SVG 底色"),
            move || {
                let v = match active {
                    Some(v) => v,
                    None => pico::vector::Repaint::new(&source)?,
                };
                let (i, id) = v.background()?;
                Ok((v, i, id))
            },
            |app, (v, i, id), cx| {
                if app.settings.vector.is_none() {
                    app.discard(cx);
                    app.enter_tool(Tool::Key);
                    app.settings.vector = Some(v);
                }
                app.inspect = false;
                app.select_slot(i, Some(id));
                app.edit_paint(app.settings.target, 0, cx);
            },
            cx,
        );
    }
    pub(crate) fn pick_vector_at(&mut self, at: (f32, f32), cx: &mut Context<Self>) {
        let active = self.settings.vector.clone();
        if active.is_none() && self.pending.is_some() {
            return;
        }
        let source = self.doc.as_ref().unwrap().current.image.clone();
        self.job(
            tr!("正在定位矢量图形"),
            move || {
                let palette = if let Some(v) = active {
                    v
                } else {
                    pico::vector::Repaint::new(&source)?
                };
                let (i, slot) = palette.pick_paint(at)?;
                anyhow::Ok((palette, i, slot))
            },
            |app, (palette, i, slot), cx| {
                if app.settings.vector.is_none() {
                    app.discard(cx);
                    app.enter_tool(Tool::Key);
                    app.settings.vector = Some(palette);
                }
                app.inspect = false;
                app.select_slot(i, Some(slot));
            },
            cx,
        )
    }
    pub(super) fn vector_mode(&mut self, cx: &mut Context<Self>) {
        let s = &mut self.settings;

        if s.vector.is_some() {
            self.discard(cx);
            return;
        }
        let source = self.doc.as_ref().unwrap().current.image.clone();
        self.job(
            tr!("正在读取 SVG 颜色"),
            move || pico::vector::Repaint::new(&source),
            |app, palette, cx| {
                app.discard(cx);
                app.settings.vector = Some(palette);
                app.select_paint(0);
            },
            cx,
        );
    }
    pub(super) fn copy_palette(&mut self, cx: &mut Context<Self>) {
        let swatches = self.dominant();
        if !swatches.is_empty() {
            let values = swatches
                .iter()
                .map(|p| format!("#{}", controls::hex(p.color)))
                .collect::<Vec<_>>();
            cx.write_to_clipboard(ClipboardItem::new_string(values.join("\n")));
            self.message(trf!("已复制 {} 个主色", values.len()), false, cx)
        }
    }
    pub(crate) fn protect_color(&mut self, c: Color, cx: &mut Context<Self>) {
        let s = &mut self.settings;
        if self.tool != Tool::Key || s.vector.is_some() || !matches!(s.refine.seed, Seed::Color) {
            return;
        }
        let mut p = s.key.protection.unwrap_or_default();
        if let Some(slot) = p.colors.iter_mut().find(|v| **v == Some(c)) {
            *slot = None;
        } else if let Some(slot) = p.colors.iter_mut().find(|v| v.is_none()) {
            *slot = Some(c);
        } else {
            self.message(tr!("最多保护四种颜色，点色块可移除"), false, cx);
            return;
        }
        s.key.protection = p.valid().then_some(p);
        self.changed(cx)
    }
    pub(super) fn match_mode(&mut self, mode: u8, cx: &mut Context<Self>) {
        let s = &mut self.settings;

        s.refine.seed = Seed::Color;
        s.brush = 0;
        if mode != 2 {
            s.key.metric = Default::default();
            s.key.ramp = None;
            s.key.extra = [None; 5];
        }
        s.key.mode = match mode {
            0 => Match::White(255),
            1 => Match::White(s.white),
            _ => Match::Sample(s.sample, s.tol),
        };
        if mode != 2 && matches!(s.key.scope, Scope::Point(..)) {
            s.key.scope = Scope::All;
        }
        self.changed(cx);
    }
    pub(super) fn select_scope(&mut self, scope: u8, cx: &mut Context<Self>) {
        let s = &mut self.settings;

        s.key.scope = match scope {
            0 => Scope::All,
            1 => Scope::Border,
            _ => {
                let Some((x, y)) = s.point else {
                    self.message(tr!("请先在图上点一下取色"), true, cx);
                    return;
                };
                s.key.mode = Match::Sample(s.sample, s.tol);
                Scope::Point(x, y)
            }
        };
        self.changed(cx);
    }
    pub(super) fn select_brush(&mut self, n: u8, cx: &mut Context<Self>) {
        let s = &mut self.settings;

        self.pick_target = false;
        s.brush = n;
        s.sync_stroke(self.tool);
        if self.tool == Tool::Local {
            return;
        }
        if n == 0 {
            if !matches!(s.refine.seed, Seed::Color) {
                s.refine.seed = Seed::Color;
                self.changed(cx)
            }
        } else if self.pending.is_none() && !self.mask {
            s.refine.seed = Seed::Blank;
            s.key.target = None;
        }
    }
    pub(super) fn auto_levels(&mut self, cx: &mut Context<Self>) {
        let s = &mut self.settings;

        if s.tone.automatic_levels() {
            s.tone.levels = None;
        } else if let Some(range) = self.base.as_ref().unwrap().histogram.levels() {
            s.tone.fixed_levels = false;
            s.tone.levels = Some(range);
        } else {
            self.message(tr!("图片亮度范围已足够或过于均匀"), false, cx);
            return;
        }
        self.changed(cx)
    }
}
