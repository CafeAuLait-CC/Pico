use super::*;

impl Pico {
    pub(super) fn nudge_selection(&mut self, x: i32, y: i32, cx: &mut Context<Self>) {
        let (w, h) = self.size();
        let s = &mut self.settings;

        if self.tool == Tool::Slices && s.slices.method == pico::slices::Method::Free {
            s.rect = s.rect.moved(x, y, (w, h));
            s.cut_change();
            cx.notify();
        } else if self.tool == Tool::Correct && s.correct.rotate {
            s.correct.turn = (s.correct.turn + x - y).clamp(-1800, 1800);
            self.changed(cx);
        } else if self.tool == Tool::Correct && s.correct.editing() {
            let p = &mut s.correct.quad[s.correct.selected];
            p.0 = p.0.saturating_add_signed(x).min(w);
            p.1 = p.1.saturating_add_signed(y).min(h);
            self.changed(cx)
        } else if matches!(self.tool, Tool::Stamp | Tool::Overlay)
            && let Some(layer) = s.placement((w, h))
        {
            let r = layer.bounds(&s.stamp);
            layer.place(&mut s.stamp, r.x as i32 + x, r.y as i32 + y);
            self.changed(cx);
        } else if self.tool == Tool::Mark && s.mark.ready() {
            s.mark.nudge(x, y, (w, h));
            self.changed(cx)
        } else if matches!(self.tool, Tool::Crop | Tool::Region | Tool::Read)
            && s.rect != Rect::full((w, h))
        {
            s.rect = s.rect.moved(x, y, (w, h));
            s.regions.redo.clear();
            self.changed(cx)
        }
    }
    pub(super) fn caption_space(&mut self, cx: &mut Context<Self>) {
        let (w, h) = self.size();
        let s = &mut self.settings;

        let small = w.min(h).div_ceil(24);
        s.split_sides = true;
        s.pad = [small, small, small, small * 4];
        if s.photo.is_none() && !s.blend_bg && s.key.target.is_none() {
            self.set_color([255; 3], cx)
        } else {
            self.changed(cx)
        }
    }
    pub(super) fn screenshot_style(&mut self, cx: &mut Context<Self>) {
        let (w, h) = self.size();
        let s = &mut self.settings;

        let short = w.min(h);
        let blur = short.div_ceil(40).clamp(1, 96);
        s.pad = [blur * 4; 4];
        s.split_sides = false;
        s.round = short.div_ceil(32).min(short / 2);
        s.shadow = pico::frame::Shadow {
            opacity: 24,
            blur: blur as u8,
            offset: (blur / 2) as i32,
        };
        s.cast = true;
        s.photo = None;
        s.blend_bg = false;
        self.set_color([238, 238, 242], cx);
    }
    pub(super) fn print_mode(&mut self, on: bool, cx: &mut Context<Self>) {
        let s = &mut self.settings;

        if s.print.is_some() == on {
            return;
        }
        if on {
            let print = ui::print::Print::new(s.sizing.size, self.export.dpi.unwrap_or(300));
            s.print = Some(print);
            s.sizing.padding = Default::default();
            s.sizing.circle = false;
            if s.sizing.mode != SizeMode::Cover {
                s.sizing.mode = SizeMode::Contain;
            }
        } else {
            s.print = None;
        }
        self.changed(cx)
    }
    pub(super) fn sheet_layout(&mut self, a: Command, cx: &mut Context<Self>) {
        let s = &mut self.settings;
        use Command as A;

        let Some(print) = &mut s.print else { return };
        match a {
            A::SheetSize(x, y) => {
                (print.width, print.height) = if x == 1016 && print.width > print.height {
                    (y, x)
                } else {
                    (x, y)
                };
                s.sizing.mode = SizeMode::Cover;
                s.sizing.position = 50;
            }
            A::Portrait => std::mem::swap(&mut print.width, &mut print.height),
            A::Resolution(dpi) => print.dpi = dpi,
            _ => unreachable!(),
        }
        s.sizing.size = print.pixels();
        self.changed(cx)
    }
    pub(super) fn size_mode(&mut self, mode: SizeMode, cx: &mut Context<Self>) {
        let (w, h) = self.size();
        let s = &mut self.settings;

        let z = &mut s.sizing;
        z.mode = mode;
        z.position = 50;
        if mode == SizeMode::Proportional {
            z.circle = false;
            let width = z.size.0.min(32768);
            z.size = (width, ((width * h + w / 2) / w).max(1));
        }
        if mode == SizeMode::Stretch {
            z.circle = false;
        }
        self.changed(cx)
    }
    pub(super) fn circle_crop(&mut self, cx: &mut Context<Self>) {
        let s = &mut self.settings;

        let z = &mut s.sizing;
        z.circle = !z.circle;
        if z.circle {
            if z.mode != SizeMode::Contain {
                z.mode = SizeMode::Cover;
            }
            let n = z.size.0.min(z.size.1).min(8000);
            z.size = (n, n);
        }
        self.changed(cx)
    }
    pub(super) fn flip_ratio(&mut self, cx: &mut Context<Self>) {
        let (w, h) = self.size();
        let s = &mut self.settings;

        let (x, y) = if s.ratio.0 == 0 {
            pico::crop::reduced((s.rect.w, s.rect.h))
        } else {
            s.ratio
        };
        s.set_ratio((w, h), (y, x));
        if !matches!(s.ratio_choice, RatioChoice::Pixels(_)) {
            s.ratio_choice = RatioChoice::Custom;
        }
        self.changed(cx)
    }
}
