use super::*;
use gpui::canvas as draw;
mod overlay;
mod polygon;
mod reading;
mod tolerance;
pub(crate) use polygon::Polygon;
pub(crate) use reading::{Fit as ViewFit, Reading};

#[derive(Default, Clone, Copy)]
pub(super) struct Layout {
    pub viewport: Bounds<Pixels>,
    pub image: Bounds<Pixels>,
    pub scale: f32,
    pub device_scale: f32,
}
impl Layout {
    pub(crate) fn crop_grip(self, r: Rect, at: Point<Pixels>) -> Option<pico::crop::Side> {
        use pico::crop::Side;

        let start = at - self.image.origin;
        let (x, y) = (
            f32::from(start.x) - r.x as f32 * self.scale,
            f32::from(start.y) - r.y as f32 * self.scale,
        );
        let (a, b) = (r.w as f32 * self.scale, r.h as f32 * self.scale);
        for (side, u, v, visible) in [
            (Side::Top, a / 2., 0., a >= 48.),
            (Side::Bottom, a / 2., b, a >= 48.),
            (Side::Left, 0., b / 2., b >= 48.),
            (Side::Right, a, b / 2., b >= 48.),
        ] {
            if visible && (x - u).abs() <= 10. && (y - v).abs() <= 10. {
                return Some(side);
            }
        }
        None
    }

    pub(crate) fn edge(self, p: Point<Pixels>, dim: (u32, u32)) -> (u32, u32) {
        let d = p - self.image.origin;
        let x = (f32::from(d.x) / self.scale).round() as u32;
        let y = (f32::from(d.y) / self.scale).round() as u32;
        (x.min(dim.0), y.min(dim.1))
    }
    pub(crate) fn pixel(self, p: Point<Pixels>, (w, h): (u32, u32)) -> (u32, u32) {
        let d = p - self.image.origin;
        (
            ((d.x / self.image.size.width * w as f32) as u32).min(w - 1),
            ((d.y / self.image.size.height * h as f32) as u32).min(h - 1),
        )
    }
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
    Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
}

pub(crate) fn checker(
    window: &mut Window,
    canvas: Bounds<Pixels>,
    image: Bounds<Pixels>,
    mode: Option<u32>,
) {
    let visible = canvas.intersect(&image);
    if visible.size.width <= px(0.) || visible.size.height <= px(0.) {
        return;
    }
    window.paint_quad(fill(
        visible,
        rgb(mode.unwrap_or_else(|| ui::theme::choose(0xfafafa, 0x39393d))),
    ));
    if mode.is_some() {
        return;
    }
    let (x, y) = (f32::from(visible.origin.x), f32::from(visible.origin.y));
    let (w, h) = (
        f32::from(visible.size.width),
        f32::from(visible.size.height),
    );
    let d = 12.;
    for j in 0..(h / d).ceil() as i32 {
        for i in ((j % 2)..(w / d).ceil() as i32).step_by(2) {
            let tile = rect(x + i as f32 * d, y + j as f32 * d, d, d).intersect(&visible);
            window.paint_quad(fill(tile, rgb(ui::theme::choose(0xe5e5e6, 0x2e2e31))));
        }
    }
}

pub(crate) fn selection(window: &mut Window, image: Bounds<Pixels>, r: Rect, s: f32, crop: bool) {
    let x = f32::from(image.origin.x);
    let y = f32::from(image.origin.y);
    let w = f32::from(image.size.width);
    let h = f32::from(image.size.height);
    let l = r.x as f32 * s;
    let t = r.y as f32 * s;
    let a = r.w as f32 * s;
    let b = r.h as f32 * s;
    if crop {
        for area in [
            rect(x, y, w, t),
            rect(x, y + t + b, w, h - t - b),
            rect(x, y + t, l, b),
            rect(x + l + a, y + t, w - l - a, b),
        ] {
            if area.size.width > px(0.) && area.size.height > px(0.) {
                window.paint_quad(fill(area, rgba(0x12121483)));
            }
        }
        if l != 0. || t != 0. || a != w || b != h {
            for f in [1. / 3., 2. / 3.] {
                window.paint_quad(fill(rect(x + l + a * f, y + t, 1., b), rgba(0xffffff88)));
                window.paint_quad(fill(rect(x + l, y + t + b * f, a, 1.), rgba(0xffffff88)));
            }
        }
    }
    for i in [0., 1.] {
        for (offset, color) in [(1., 0x212124), (0., 0xffffff)] {
            window.paint_quad(fill(rect(x + l, y + t + b * i + offset, a, 1.), rgb(color)));
            window.paint_quad(fill(rect(x + l + a * i + offset, y + t, 1., b), rgb(color)));
        }
    }
    if crop {
        for f in [0., 1.] {
            for (z, color) in [(1., 0x232328), (0., 0xffffff)] {
                if a >= 48. {
                    window.paint_quad(
                        fill(
                            rect(
                                x + l + a / 2. - 8. - z,
                                y + t + b * f - 2. - z,
                                16. + 2. * z,
                                4. + 2. * z,
                            ),
                            rgb(color),
                        )
                        .corner_radii(px(2.)),
                    );
                }
                if b >= 48. {
                    window.paint_quad(
                        fill(
                            rect(
                                x + l + a * f - 2. - z,
                                y + t + b / 2. - 8. - z,
                                4. + 2. * z,
                                16. + 2. * z,
                            ),
                            rgb(color),
                        )
                        .corner_radii(px(2.)),
                    );
                }
            }
        }
    }
    for u in [x + l, x + l + a] {
        for v in [y + t, y + t + b] {
            window.paint_quad(
                fill(rect(u - 4., v - 4., 8., 8.), rgb(0x232328)).corner_radii(px(1.5)),
            );
            window
                .paint_quad(fill(rect(u - 3., v - 3., 6., 6.), rgb(0xffffff)).corner_radii(px(1.)));
        }
    }
}

impl Pico {
    pub(super) fn zoom_area(&mut self, area: Rect) {
        let (w, h) = self.size();
        let size = self.layout.get().viewport.size;
        let scale = ((f32::from(size.width) - 72.) / area.w as f32)
            .min((f32::from(size.height) - 72.) / area.h as f32)
            .clamp(0.005, 64.);
        self.read_view = None;
        self.zoom = scale;
        self.pan = point(
            px(((w - area.w) as f32 / 2. - area.x as f32) * scale),
            px(((h - area.h) as f32 / 2. - area.y as f32) * scale),
        );
    }
    pub(super) fn zoom_by(&mut self, n: i32, anchor: Option<Point<Pixels>>) {
        let layout = self.layout.get();
        if n == 0 {
            self.fit();
            return;
        }
        let scale = layout.scale.max(0.0001);
        self.zoom = if n == 100 {
            1. / layout.device_scale.max(1.)
        } else {
            (scale * 1.25f32.powf(n as f32 / 10.)).clamp(0.005, 64.)
        };
        let center = layout.viewport.center();
        let d = anchor.unwrap_or(center) - center;
        let old_pan = if self.read_view.take().is_some() {
            layout.image.center() - center
        } else {
            self.pan
        };
        let pan = d - (d - old_pan) * (self.zoom / scale);
        self.pan = point(
            pan.x.clamp(
                -layout.image.size.width * self.zoom / scale / 2.,
                layout.image.size.width * self.zoom / scale / 2.,
            ),
            pan.y.clamp(
                -layout.image.size.height * self.zoom / scale / 2.,
                layout.image.size.height * self.zoom / scale / 2.,
            ),
        );
    }

    fn prior_size(&self) -> (u32, u32) {
        if self.preview.is_some() {
            self.size()
        } else {
            self.doc.as_ref().unwrap().original.pixels.dimensions()
        }
    }
    fn current_size(&self) -> (u32, u32) {
        self.preview
            .as_ref()
            .map_or_else(|| self.size(), |p| p.image.pixels.dimensions())
    }
    pub(super) fn display_size(&self) -> (u32, u32) {
        if self.before {
            self.prior_size()
        } else {
            self.current_size()
        }
    }
    pub(super) fn toggle_comparison(&mut self, split: bool, cx: &mut Context<Self>) {
        self.drag = None;
        self.pick_target = false;
        self.split = None;
        if self.before {
            self.before = false;
            return;
        }
        if self.preview.is_none() {
            let doc = self.doc.as_ref().unwrap();
            if Arc::ptr_eq(&doc.current.image.pixels, &doc.original.pixels)
                && self.pending.is_none()
            {
                self.message(tr!("调整图片后可对比效果"), false, cx);
                return;
            }
        }
        self.before = true;
        if split
            && self.prior_size() == self.current_size()
            && (self.preview.is_some() || self.pending.is_none())
        {
            self.split = Some(0.5);
        }
    }
    fn locate_proof(&mut self, p: Point<Pixels>, cx: &mut Context<Self>) {
        let area = self.layout.get().image;
        let f = p - area.origin;
        self.settings.proof.spot = None;
        self.settings.proof.center = (
            (f.x / area.size.width.max(px(1.))).clamp(0., 1.),
            (f.y / area.size.height.max(px(1.))).clamp(0., 1.),
        );
        cx.notify()
    }
    fn place_cut(&mut self, p: Point<Pixels>, cx: &mut Context<Self>) {
        let area = self.layout.get().image;
        let t = if self.settings.compare.pair.stacked {
            (p.y - area.origin.y) / area.size.height.max(px(1.))
        } else {
            (p.x - area.origin.x) / area.size.width.max(px(1.))
        };
        let percent = (t * 100.).round().clamp(1., 99.) as u8;
        if percent != self.settings.compare.pair.position {
            self.settings.compare.pair.position = percent;
            self.refresh(cx)
        }
    }
    fn move_divider(&mut self, p: Point<Pixels>) {
        let l = self.layout.get();
        let b = l.image.intersect(&l.viewport);
        self.split = Some(((p.x - b.origin.x) / b.size.width.max(px(1.))).clamp(0., 1.));
    }

    // Match the loupe and click to the same pixel, including new margins.
    fn sample_source<'a>(&'a self, doc: &'a Document) -> &'a Source {
        if self.pick_target
            && matches!(self.tool, Tool::Frame | Tool::Outline)
            && let Some(p) = &self.preview
        {
            &p.image
        } else {
            &doc.current.image
        }
    }
    pub(super) fn can_sample_area(&self) -> bool {
        self.inspect
            || if self.pick_target {
                self.tool != Tool::Tone
            } else {
                self.tool == Tool::Remap
                    || (self.tool == Tool::Key
                        && self.settings.vector.is_none()
                        && self.settings.brush == 0)
            }
    }

    fn sampling_radius(&self) -> u8 {
        if self.can_sample_area() {
            self.sample_radius
        } else {
            0
        }
    }
    pub(super) fn probe(&self, position: Point<Pixels>) -> Option<detail::Probe> {
        if !self.inspect && !self.pick_target {
            return None;
        }
        self.probe_at(position, self.pick_target, self.sampling_radius())
    }
    pub(crate) fn probe_at(
        &self,
        position: Point<Pixels>,
        picking: bool,
        radius: u8,
    ) -> Option<detail::Probe> {
        let l = self.layout.get();
        let visible = l.viewport.intersect(&l.image);
        if !visible.contains(&position) || l.scale <= 0. {
            return None;
        }
        let doc = self.doc.as_ref()?;
        let before = self.before
            && self
                .split
                .is_none_or(|f| position.x < visible.origin.x + visible.size.width * f);
        let src = if picking {
            self.sample_source(doc)
        } else if before {
            if self.preview.is_some() {
                &doc.current.image
            } else {
                &doc.original
            }
        } else {
            self.preview
                .as_ref()
                .map_or(&doc.current.image, |p| &p.image)
        };
        let (x, y) = l.pixel(position, src.pixels.dimensions());
        let (sample, area) = pico::colors::sample(&src.pixels, (x, y), radius);
        Some(detail::Probe {
            sample,
            area,
            position,
            x,
            y,
            source: src.pixels.clone(),
        })
    }

    pub(super) fn stamp_bounds(&self) -> Option<Rect> {
        let s = &self.settings;
        s.placement(self.size()).map(|layer| layer.bounds(&s.stamp))
    }
    fn position_stamp(&mut self, x: i32, y: i32, cx: &mut Context<Self>) {
        let dim = self.size();
        let s = &mut self.settings;
        if let Some(layer) = s.placement(dim) {
            let old = (s.stamp.anchor, s.stamp.quad);
            layer.place(&mut s.stamp, x, y);
            if old != (s.stamp.anchor, s.stamp.quad) {
                self.changed(cx);
            }
        }
    }
    pub(super) fn can_set_center(&self) -> bool {
        let s = &self.settings;
        (self.tool == Tool::Filter && s.effect == Effect::Vignette)
            || (self.tool == Tool::Frame && s.photo.is_none() && s.blend_bg && s.gradient.radial)
    }
    fn move_center(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        let l = self.layout.get();
        let dim = self.display_size();
        let (x, y) = l.pixel(pos, dim);
        let center = if self.tool == Tool::Frame {
            &mut self.settings.gradient.center
        } else {
            &mut self.settings.vignette.center
        };
        *center = (
            x as f32 / (dim.0 - 1).max(1) as f32,
            y as f32 / (dim.1 - 1).max(1) as f32,
        );
        self.changed(cx)
    }
    fn press(&mut self, e: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.finder.is_some() {
            self.close_search(cx);
            return;
        }
        if self.busy.is_some() || !self.commit_field(cx) {
            return;
        }
        if !self.finish_recognition_edit(false, cx) {
            return;
        }
        self.entry.blur();
        cx.notify();
        if self.info.take().is_some() {
            return;
        }
        let layout = self.layout.get();
        if self.read_thumb(e.position) {
            return;
        }
        if self.inspect && !e.modifiers.alt {
            if let Some(probe) = self.probe(e.position) {
                if e.modifiers.shift {
                    self.remember(probe.sample, cx);
                    return;
                }
                if self.contrast.active {
                    self.contrast.take(probe.sample);
                    self.note.clear();
                    self.error = false;
                    return;
                }
                let code = probe.code();
                cx.write_to_clipboard(ClipboardItem::new_string(code.clone()));
                self.inspect = false;
                self.message(trf!("已复制 {code}"), false, cx);
            }
            return;
        }
        if self.split.is_some() && !e.modifiers.alt {
            self.drag = Some(Drag::Divider);
            self.move_divider(e.position);
            return;
        }
        // No pixel picking or edits on a freshly opened image, including
        // clicks with modifiers. Keep the same pan and zoom gestures as F.
        if self.viewer.is_some() || self.tool == Tool::Browse {
            if e.click_count == 2 {
                self.zoom_by(if self.zoom == 0. { 100 } else { 0 }, Some(e.position));
                self.drag = None;
            } else {
                self.drag = Some(self.pan_drag(e.position));
            }
            return;
        }
        if self.proof_active()
            && !self.before
            && !self.pick_target
            && !e.modifiers.alt
            && layout.image.contains(&e.position)
        {
            self.drag = Some(Drag::ProofCenter);
            self.locate_proof(e.position, cx);
            return;
        }
        if self.pair_cut() && !e.modifiers.alt && layout.image.contains(&e.position) {
            self.drag = Some(Drag::PairCut);
            self.place_cut(e.position, cx);
            return;
        }
        if self.tool == Tool::Slices
            && !self.before
            && !e.modifiers.alt
            && layout.image.contains(&e.position)
        {
            let dim = self.size();
            let (x, y) = layout.pixel(e.position, dim);
            if self.free_slicing() {
                self.start_cut_drag(
                    (x, y),
                    e.modifiers.platform || e.modifiers.control,
                    layout.scale,
                    cx,
                );
                return;
            }
            let plan = &mut self.settings.slices;
            let at = if plan.method == pico::slices::Method::Width {
                x
            } else {
                y
            };
            if plan.method != pico::slices::Method::Grid
                && let Ok(cuts) = plan.borders(dim)
                && let Some((i, &p)) = cuts
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, p)| at.abs_diff(**p))
                && at.abs_diff(p) as f32 * layout.scale <= 5.
            {
                self.drag = Some(Drag::SliceBorder(i));
                return;
            }
            if let Ok(tiles) = plan.tiles(dim)
                && let Some(i) = tiles.iter().position(|r| r.contains(x, y))
            {
                if !plan.skipped.insert(i) {
                    plan.skipped.remove(&i);
                }
                self.note.clear();
            }
            return;
        }
        if self.tool == Tool::Size
            && !self.before
            && !e.modifiers.alt
            && layout.image.contains(&e.position)
            && (self.display_size() == self.settings.sizing.size
                || self
                    .settings
                    .print
                    .and_then(|p| p.sheet(self.settings.sizing))
                    .and_then(|s| s.layout().ok())
                    .is_some_and(|p| p.size == self.display_size()))
            && let Some((horizontal, distance)) = self.settings.sizing.travel(self.size())
        {
            self.drag = Some(Drag::Position(
                e.position,
                self.settings.sizing.position,
                horizontal,
                distance * layout.scale,
            ));
            return;
        }
        if self.tool == Tool::Overlay
            && !self.before
            && self.split.is_none()
            && !e.modifiers.alt
            && !self.pick_target
            && !self.inspect
        {
            if let Some(q) = self.settings.stamp.quad {
                let hit = q
                    .iter()
                    .enumerate()
                    .map(|(i, &(x, y))| {
                        let d = e.position
                            - layout.image.origin
                            - point(px(x as f32 * layout.scale), px(y as f32 * layout.scale));
                        (i, f32::from(d.x).hypot(f32::from(d.y)))
                    })
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                if let Some((i, d)) = hit
                    && d <= 10.
                {
                    self.drag = Some(Drag::ProjectCorner(i));
                    cx.notify();
                    return;
                }
            } else if let Some(grip) = self.grip_at(layout, e.position) {
                self.drag = Some(Drag::ResizeStamp(grip, e.position));
                cx.notify();
                return;
            }
        }
        if matches!(self.tool, Tool::Stamp | Tool::Overlay)
            && !self.before
            && !e.modifiers.alt
            && !self.pick_target
            && layout.image.contains(&e.position)
            && let Some(r) = self.stamp_bounds()
        {
            let (x, y) = layout.pixel(e.position, self.size());
            let (dx, dy) = if r.contains(x, y) {
                (x - r.x, y - r.y)
            } else {
                (r.w / 2, r.h / 2)
            };
            self.drag = Some(Drag::Stamp(dx as i32, dy as i32));
            self.position_stamp(x as i32 - dx as i32, y as i32 - dy as i32, cx);
            return;
        }
        if self.can_set_center()
            && !self.pick_target
            && !self.before
            && !e.modifiers.alt
            && layout.image.contains(&e.position)
        {
            self.drag = Some(Drag::Center);
            self.move_center(e.position, cx);
            return;
        }
        if self.tool == Tool::Correct && !self.before && !e.modifiers.alt {
            let dim = self.display_size();
            let p = layout.edge(e.position, dim);
            let c = &mut self.settings.correct;
            if c.rotate {
                let center = layout.image.center();
                let delta = e.position - center;
                let (x, y) = (f32::from(delta.x), f32::from(delta.y));
                if x.hypot(y) > 4. {
                    self.drag = Some(Drag::Rotate(
                        center,
                        c.turn as f32 - y.atan2(x).to_degrees() * 10.,
                    ));
                }
            } else if c.editing() {
                c.selected = c.nearest(p.0, p.1);
                self.drag = Some(Drag::Handle(c.selected))
            } else if !c.perspective {
                self.drag = Some(Drag::Level(p, p))
            } else {
                self.drag = Some(self.pan_drag(e.position))
            }
            return;
        }
        if e.modifiers.alt
            || self.before
            || (!self.pick_target
                && self.settings.pieces.is_none()
                && !matches!(
                    self.tool,
                    Tool::Key
                        | Tool::Remap
                        | Tool::Crop
                        | Tool::Region
                        | Tool::Local
                        | Tool::Mark
                        | Tool::Read
                ))
        {
            self.drag = Some(self.pan_drag(e.position));
            return;
        }
        if self.tool == Tool::Mark && self.settings.moving_mark && !self.pick_target {
            let at = e.position - layout.image.origin;
            let grip = self
                .settings
                .mark
                .grips()
                .into_iter()
                .map(|g| {
                    let dx = f32::from(at.x) - g.position.0 as f32 * layout.scale;
                    let dy = f32::from(at.y) - g.position.1 as f32 * layout.scale;
                    (g, dx.hypot(dy))
                })
                .filter(|(_, d)| *d <= 9.)
                .min_by(|(_, a), (_, b)| a.total_cmp(b));
            if let Some((g, _)) = grip {
                self.settings.ink.commit_selection(&mut self.settings.mark);
                self.drag = Some(Drag::AdjustInk(g));
                return;
            }
        }
        if self.tool == Tool::Crop
            && !self.pick_target
            && let Some(side) = layout.crop_grip(self.settings.rect, e.position)
        {
            self.drag = Some(Drag::Pull(self.settings.rect, side));
            return;
        }
        if !layout.image.contains(&e.position) {
            return;
        }
        let img = &self.sample_source(self.doc.as_ref().unwrap()).pixels;
        let (x, y) = layout.pixel(e.position, img.dimensions());
        let ([r, g, b, a], _) = pico::colors::sample(img, (x, y), self.sampling_radius());
        if self.pick_target && self.tool == Tool::Tone {
            if self.settings.tone_tab == ToneTab::Mixer {
                if img[(x, y)][3] != 0
                    && let Some(i) = pico::tone::Mixer::nearest([r, g, b])
                {
                    self.choose_band(i, cx);
                } else {
                    self.message(tr!("请选取有颜色的不透明区域"), false, cx)
                }
            } else if let Some(c) = pico::tone::neutral_at(img, (x, y)) {
                self.correct_balance(c, cx);
            } else {
                self.message(tr!("请选取未过曝且有细节的灰白区域"), true, cx);
            }
            return;
        }
        if self.pick_target {
            self.set_color([r, g, b], cx);
            return;
        }
        if matches!(self.tool, Tool::Local | Tool::Region)
            && self.settings.paint == Treatment::Sample
            && (self.settings.donor.is_none() || self.settings.resample || e.modifiers.platform)
        {
            if a == 0 {
                self.message(tr!("请选择有可见纹理的位置"), false, cx);
                return;
            }
            self.settings.donor = Some((x, y));
            self.settings.resample = false;
            self.mask = false;
            self.changed(cx);
            return;
        }
        match self.tool {
            Tool::Alpha if self.settings.pieces.is_some() && !self.before => {
                if let Some(sheet) = &mut self.settings.pieces
                    && let Some(i) = sheet.selection.items.hit(x, y)
                {
                    sheet.pick(i, e.modifiers.shift);
                    self.note.clear();
                    cx.notify()
                }
            }
            Tool::Remap => {
                if a > 0 {
                    self.select_mapping([r, g, b], cx)
                } else {
                    self.message(tr!("透明像素没有可见原色"), false, cx)
                }
            }
            Tool::Key if self.settings.vector.is_some() => {
                if let Some(v) = &self.settings.vector {
                    if e.modifiers.platform {
                        let local = e.position - layout.image.origin;
                        let at = (
                            local.x / layout.image.size.width,
                            local.y / layout.image.size.height,
                        );
                        self.pick_vector_at(at, cx);
                        return;
                    }
                    let preview = self
                        .preview
                        .as_ref()
                        .filter(|p| p.revision == self.revision);
                    let layer = preview.map_or_else(|| self.base.as_ref().unwrap(), |p| &p.texture);
                    let choice = match self.vector_view.sample(layout, layer.data.id.0, e.position)
                    {
                        Some([_, _, _, 0]) => None,
                        Some([u, vv, w, _]) if preview.is_some() => {
                            Some(v.nearest_displayed([u, vv, w], [r, g, b]))
                        }
                        Some([u, vv, w, _]) => Some(v.nearest([u, vv, w])),
                        None => (img[(x, y)][3] != 0).then(|| v.nearest([r, g, b])),
                    };
                    if let Some(i) = choice {
                        self.select_paint(i)
                    }
                }
            }
            #[cfg(target_os = "macos")]
            Tool::Key if e.modifiers.platform && self.settings.subjects.is_some() => {
                let (parts, selected) = self.settings.subjects.as_ref().unwrap();
                if let Some(i) = parts.hit(x, y) {
                    self.keep_subjects(
                        if e.modifiers.shift {
                            selected ^ (1 << i)
                        } else {
                            1 << i
                        },
                        cx,
                    );
                } else {
                    self.message(tr!("请点击已识别的主体，或使用右侧编号"), false, cx)
                }
            }
            Tool::Key | Tool::Local if self.settings.brush != 0 => {
                if self.tool == Tool::Local
                    && self.settings.brush == 2
                    && self.settings.refine.strokes.is_empty()
                {
                    self.message(tr!("请先用涂选画出需要处理的位置"), false, cx);
                    return;
                }
                if self.settings.stroke_tool == StrokeTool::Wand {
                    let src = self.doc.as_ref().unwrap().current.image.pixels.clone();
                    let tol = self.settings.brush_tol;
                    let add = self.settings.adds_to_mask(self.tool) ^ e.modifiers.shift;
                    match Stroke::deferred_wand(src, (x, y), tol, add) {
                        Ok(stroke) => {
                            let s = &mut self.settings;
                            self.drag =
                                Some(Drag::Tolerance(Param::BrushTolerance, e.position, tol));
                            s.live_wand = true;
                            s.redo.clear();
                            s.refine.strokes.push(Arc::new(stroke));
                            self.changed(cx);
                        }
                        Err(e) => self.message(e.to_string(), false, cx),
                    }
                    return;
                }
                if self.settings.stroke_tool == StrokeTool::Polygon
                    && (self.drawing_polygon() || !self.settings.limit_brush || a != 0)
                {
                    self.polygon_press((x, y), e, cx);
                    return;
                }
                if self.settings.limit_brush && a == 0 {
                    self.message(tr!("请从可见颜色上开始这一笔"), false, cx);
                    return;
                }
                let s = &mut self.settings;
                if let StrokeTool::Marquee(oval) = s.stroke_tool {
                    self.drag = Some(Drag::Marquee((x, y), Rect { x, y, w: 1, h: 1 }, oval));
                    return;
                }
                if s.stroke_tool == StrokeTool::Lasso {
                    s.loop_points = vec![(x, y)];
                    self.drag = Some(Drag::Lasso);
                    return;
                }
                s.redo.clear();
                s.refine.strokes.push(Arc::new(Stroke {
                    shape: Footprint::Brush,
                    limit: s.limit_brush.then_some(([r, g, b], s.brush_tol)),
                    diameter: s.diameter,
                    softness: s.softness,
                    add: s.adds_to_mask(self.tool),
                    points: vec![(x, y)],
                }));
                self.drag = Some(Drag::Stroke);
                self.changed(cx);
            }
            Tool::Key
                if e.modifiers.platform && matches!(self.settings.refine.seed, Seed::Color) =>
            {
                if a > 0 {
                    self.protect_color([r, g, b], cx);
                } else {
                    self.message(tr!("请点击原图里可见的颜色"), false, cx);
                }
            }
            Tool::Key => {
                let s = &mut self.settings;
                s.refine.seed = Seed::Color;
                if e.modifiers.shift
                    && s.key.ramp.is_none()
                    && matches!(s.key.mode, Match::Sample(..))
                {
                    let pin = pico::mask::Pin {
                        color: [r, g, b],
                        point: (x as u16, y as u16),
                    };
                    if s.key.extra.contains(&Some(pin)) || s.point == Some((x, y)) {
                        return;
                    }
                    let Some(slot) = s.key.extra.iter_mut().find(|p| p.is_none()) else {
                        self.message(tr!("最多同时取 6 个样本，点击附加色块可移除"), false, cx);
                        return;
                    };
                    *slot = Some(pin);
                } else {
                    s.key.ramp = None;
                    s.key.extra = [None; 5];
                    s.sample = [r, g, b];
                    s.point = Some((x, y));
                    s.key.mode = Match::Sample(s.sample, s.tol);
                    if matches!(s.key.scope, Scope::Point(..)) {
                        s.key.scope = Scope::Point(x, y)
                    }
                }
                self.drag = Some(Drag::Tolerance(Param::Tolerance, e.position, s.tol));
                self.changed(cx);
            }
            Tool::Mark => {
                let dim = self.size();
                let s = &mut self.settings;
                if s.moving_mark || e.modifiers.platform {
                    s.moving_mark = true;
                    if s.ink.select(&mut s.mark, (x, y), 4. / layout.scale) {
                        self.drag = Some(Drag::MoveInk(x, y));
                        self.sync_annotation_selection();
                    }
                    self.changed(cx);
                    return;
                }
                self.drag = Some(Drag::Ink);
                s.ink.start(&mut s.mark);
                s.mark.points.push((x, y));
                s.mark.start_callout(dim);
                self.changed(cx)
            }
            Tool::Crop | Tool::Region | Tool::Read => {
                let scan = &mut self.settings.reading;
                if self.tool == Tool::Read
                    && let Some(t) = &mut scan.table
                {
                    match t.click(x, y, layout.scale) {
                        Ok(()) => {
                            self.note.clear();
                            self.error = false;
                            cx.notify();
                        }
                        Err(e) => self.message(e.to_string(), true, cx),
                    }
                    return;
                }
                if self.tool == Tool::Read
                    && let Some(i) = scan.lines.iter().position(|l| l.area.contains(x, y))
                {
                    scan.toggle(i);
                    self.note.clear();
                    return;
                }
                let multi = self.tool == Tool::Region;
                if multi
                    && !self.settings.rect.contains(x, y)
                    && let Some(i) = self
                        .settings
                        .regions
                        .others
                        .iter()
                        .rposition(|area| area.contains(x, y))
                {
                    self.settings.focus_region(i);
                    self.changed(cx);
                }
                let r = self.settings.rect;
                self.drag = Some(Drag::Select(x, y, multi));
                if (if multi {
                    self.settings.regions.active
                } else {
                    r != Rect::full(self.size())
                }) && !self.before
                {
                    let corners = r.corners();
                    let tolerance = (8. / layout.scale).ceil() as u32;
                    if let Some(i) = corners.iter().position(|&(u, v)| {
                        x.abs_diff(u) <= tolerance && y.abs_diff(v) <= tolerance
                    }) {
                        let (a, b) = corners[(i + 2) % 4];
                        self.drag = Some(Drag::Select(a, b, false));
                    } else if r.contains(x, y) {
                        self.drag = Some(Drag::MoveRect(r, x, y));
                    }
                }
            }
            _ => {}
        }
    }
    pub(super) fn mouse_move(
        &mut self,
        e: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !e.dragging() {
            if let Some(Drag::Vertex(i, old)) = self.drag.take_if(|g| matches!(g, Drag::Vertex(..)))
            {
                self.release_vertex(i, old, cx);
            }
            if self.inspect
                || matches!(self.drag, Some(Drag::Tolerance(..)))
                || self.pick_target
                || matches!(self.tool, Tool::Key | Tool::Local) && self.settings.brush != 0
            {
                cx.notify()
            }
            self.drag = None;
            return;
        }
        if self.busy.is_some() {
            return;
        }
        #[cfg(target_os = "macos")]
        if let Some(p) = &mut self.pages
            && p.drag_crop(self.drag, e, cx)
        {
            return;
        }
        let dim = self.size();
        let layout = self.layout.get();
        match self.drag {
            Some(Drag::Position(start, initial, horizontal, distance)) => {
                let d = e.position - start;
                let p = (initial as f32
                    + f32::from(if horizontal { d.x } else { d.y }) * 100. / distance)
                    .round()
                    .clamp(0., 100.) as u8;
                if p != self.settings.sizing.position {
                    self.settings.sizing.position = p;
                    self.changed(cx)
                }
            }
            Some(Drag::Scroll(start, offset, ratio)) => {
                let y = (offset - (e.position.y - start) * ratio)
                    .clamp(-self.active_scroll().max_offset().y, px(0.));
                self.active_scroll().set_offset(point(px(0.), y));
                cx.notify()
            }
            Some(Drag::Rotate(center, initial)) => {
                let delta = e.position - center;
                let (x, y) = (f32::from(delta.x), f32::from(delta.y));
                if x.hypot(y) > 4. {
                    let step = if e.modifiers.shift { 150. } else { 1. };
                    let angle = ((initial + y.atan2(x).to_degrees() * 10.) / step).round() * step;
                    let mut turn = (angle as i32).rem_euclid(3600);
                    if turn > 1800 {
                        turn -= 3600;
                    }
                    if self.settings.correct.turn != turn {
                        self.set_number(Param::Angle, turn, cx);
                    }
                }
            }
            Some(Drag::Level(start, _)) => {
                self.drag = Some(Drag::Level(
                    start,
                    layout.edge(e.position, self.display_size()),
                ));
                cx.notify()
            }
            Some(Drag::FreeSlice(g)) => {
                self.drag_cut(g, layout.pixel(e.position, dim), e.modifiers.shift, cx)
            }
            Some(Drag::SliceBorder(i)) => {
                let (x, y) = layout.edge(e.position, dim);
                if self.free_slicing() {
                    self.start_cut_drag(
                        (x, y),
                        e.modifiers.platform || e.modifiers.control,
                        layout.scale,
                        cx,
                    );
                    return;
                }
                let plan = &mut self.settings.slices;
                let p = if plan.method == pico::slices::Method::Width {
                    x
                } else {
                    y
                };
                plan.move_border(dim, i, p);
                self.note.clear();
                cx.notify()
            }
            Some(Drag::Handle(i)) => {
                let p = layout.edge(e.position, dim);
                self.settings.correct.quad[i] = p;
                self.changed(cx)
            }
            Some(Drag::Reading(origin, from, thumb)) => {
                if let Some(view) = &mut self.read_view {
                    view.drag(e.position - origin, from, layout, thumb);
                    cx.notify();
                }
            }
            Some(Drag::Pan(origin, start)) => {
                let delta = start + (e.position - origin);
                self.pan = point(
                    delta
                        .x
                        .clamp(-layout.image.size.width / 2., layout.image.size.width / 2.),
                    delta.y.clamp(
                        -layout.image.size.height / 2.,
                        layout.image.size.height / 2.,
                    ),
                );
                cx.notify()
            }
            Some(Drag::Curve(bounds, offset)) => self.curve_move(bounds, e.position.y, offset, cx),
            Some(Drag::Tolerance(p, start, original)) => {
                self.drag_tolerance(p, start, original, e.position.x, cx)
            }
            Some(Drag::Slider(param, x, len, min, max)) => {
                let t = ((f32::from(e.position.x) - x) / len).clamp(0., 1.);
                self.set_number(param, min + ((max - min) as f32 * t).round() as i32, cx);
            }
            Some(Drag::ColorMap(hue, b)) => self.pick_hsv(hue, b, e.position, cx),
            Some(Drag::Vertex(i, _)) => {
                self.move_vertex(i, layout.pixel(e.position, dim), e.modifiers.shift, cx)
            }
            Some(Drag::Marquee(start, _, oval)) => {
                let end = layout.pixel(e.position, dim);
                let r = Rect::between(start, end, if e.modifiers.shift { (1, 1) } else { (0, 0) });
                self.drag = Some(Drag::Marquee(start, r, oval));
                cx.notify()
            }
            Some(Drag::Lasso) => {
                let p = layout.pixel(e.position, dim);
                let points = &mut self.settings.loop_points;
                if points.last() != Some(&p) {
                    points.push(p);
                    cx.notify()
                }
            }
            Some(Drag::Stroke) => {
                if self.settings.refine.extend(layout.pixel(e.position, dim)) {
                    self.changed(cx)
                }
            }
            Some(Drag::ProofCenter) => self.locate_proof(e.position, cx),
            Some(Drag::PairCut) => self.place_cut(e.position, cx),
            Some(Drag::Divider) => {
                self.move_divider(e.position);
                cx.notify()
            }
            Some(Drag::Center) => self.move_center(e.position, cx),
            Some(Drag::ProjectCorner(i)) => {
                if self
                    .settings
                    .stamp
                    .adjust_corner(dim, i, layout.edge(e.position, dim))
                {
                    self.changed(cx)
                }
            }
            Some(Drag::ResizeStamp(grip, start)) => {
                let d = e.position - start;
                let scale = layout.scale.max(0.0001);
                if grip.update(
                    dim,
                    &mut self.settings.stamp,
                    (f32::from(d.x) / scale, f32::from(d.y) / scale),
                ) {
                    self.changed(cx);
                }
            }
            Some(Drag::BatchStamp(dx, dy)) => {
                self.position_batch_stamp(e.position, Some((dx, dy)), cx)
            }
            Some(Drag::Stamp(dx, dy)) => {
                let (x, y) = layout.pixel(e.position, dim);
                let (x, y) = (x as i32 - dx, y as i32 - dy);
                let (x, y) = if self.tool == Tool::Overlay && !e.modifiers.shift {
                    self.snap_stamp(x, y, layout.scale)
                } else {
                    (x, y)
                };
                self.position_stamp(x, y, cx);
            }
            Some(Drag::AdjustInk(grip)) => {
                let p = layout.pixel(e.position, dim);
                self.settings.mark.adjust(grip, p, dim, e.modifiers.shift);
                self.changed(cx);
            }
            Some(Drag::MoveInk(x, y)) => {
                let (a, b) = layout.pixel(e.position, dim);
                self.settings
                    .mark
                    .nudge(a as i32 - x as i32, b as i32 - y as i32, dim);
                self.drag = Some(Drag::MoveInk(a, b));
                self.changed(cx);
            }
            Some(Drag::Ink) => {
                let mut p = layout.pixel(e.position, dim);
                let mark = &mut self.settings.mark;
                if e.modifiers.shift {
                    p = mark.constrained(p, dim)
                }
                if mark.shape == Shape::Text && mark.leader {
                    if let Some(&(x, y)) = mark.points.get(1)
                        && x.abs_diff(p.0).max(y.abs_diff(p.1)) as f32 * layout.scale <= 4.
                    {
                        return;
                    }
                    if !mark.points.is_empty() && mark.points[0] != p {
                        mark.points[0] = p;
                        self.changed(cx);
                    }
                    return;
                }
                if mark.points.last() == Some(&p) {
                    return;
                }
                match mark.shape {
                    Shape::Number | Shape::Text => mark.points = vec![p],
                    Shape::Pen | Shape::Marker => mark.points.push(p),
                    _ => {
                        mark.points.truncate(1);
                        mark.points.push(p)
                    }
                }
                self.changed(cx)
            }
            Some(Drag::Select(x, y, add)) => {
                let (u, v) = layout.pixel(e.position, dim);
                let ratio = if e.modifiers.shift && self.settings.ratio == (0, 0) {
                    (1, 1)
                } else {
                    pico::crop::reduced(self.settings.ratio)
                };
                if add && (x, y) == (u, v) {
                    return;
                }
                let rect = Rect::between((x, y), (u, v), ratio);
                if add {
                    self.settings.new_region(rect);
                    self.drag = Some(Drag::Select(x, y, false));
                    self.changed(cx);
                    return;
                }
                if self.settings.rect != rect {
                    self.settings.regions.redo.clear();
                    self.settings.rect = rect;
                    self.changed(cx)
                }
            }
            Some(Drag::Pull(r, side)) => {
                let (x, y) = layout.edge(e.position, dim);
                let edge = if matches!(side, pico::crop::Side::Left | pico::crop::Side::Right) {
                    x
                } else {
                    y
                };
                let next = r.pull(side, edge, dim, self.settings.ratio);
                if self.settings.rect != next {
                    self.settings.rect = next;
                    self.changed(cx)
                }
            }
            Some(Drag::MoveRect(r, x, y)) => {
                let (u, v) = layout.pixel(e.position, dim);
                let rect = r.moved(u as i32 - x as i32, v as i32 - y as i32, dim);
                if self.settings.rect != rect {
                    self.settings.regions.redo.clear();
                    self.settings.rect = rect;
                    self.changed(cx)
                }
            }
            _ => {}
        }
    }

    pub(super) fn workspace(
        &self,
        probe: Option<detail::Probe>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let doc = self.doc.as_ref().unwrap();
        let mut vector = self.vector_pass(cx);
        let draft = self.draft.data.clone().filter(|_| {
            !self.before
                && self.split.is_none()
                && !self.inspect
                && !self.pick_target
                && !self.pixel_grid
        });
        let preview_svg = !self.vector_view.pixels
            && !self.pixel_grid
            && !self.inspect
            && !self.pick_target
            && !self.proof_active();
        let layer = |tex: &Texture, img: &Source| detail::Layer {
            svg: img.svg.clone().filter(|_| preview_svg),
            tex: tex.clone(),
            pixels: img.pixels.clone(),
        };
        let base = layer(self.base.as_ref().unwrap(), &doc.current.image);
        let (right, prior) = if let Some(p) = &self.preview {
            (layer(&p.texture, &p.image), base)
        } else {
            (base, layer(self.original.as_ref().unwrap(), &doc.original))
        };
        let split = self.split.map(|p| (p, prior.clone()));
        let tex = if self.before && split.is_none() {
            prior
        } else {
            right
        };
        let viewing = self.viewer.is_some();
        let grid = self.pixel_grid;
        let proof = self.proof_active().then_some(self.settings.proof);
        let cache = self.tiles.clone();
        let (w, h) = self.display_size();
        let layout = self.layout.clone();
        let read = self.read_view;
        let (zoom, pan, mode) = (self.zoom, self.pan, self.backdrop);
        let polygon = (self.drawing_polygon()
            && !viewing
            && !self.inspect
            && !self.before
            && !self.pick_target)
            .then(|| {
                (
                    self.settings.polygon.points.clone(),
                    self.drag.is_some(),
                    self.layout.clone(),
                )
            });
        let marquee = self.drag;
        let outline_points =
            matches!(self.drag, Some(Drag::Lasso)).then(|| self.settings.loop_points.clone());
        let cloning = matches!(self.tool, Tool::Local | Tool::Region)
            && self.settings.paint == Treatment::Sample
            && !self.before
            && !self.mask
            && !self.pick_target
            && !self.inspect;
        let sampling = cloning && (self.settings.donor.is_none() || self.settings.resample);
        let donor = if cloning && !sampling {
            self.settings.donor
        } else {
            None
        };
        let offset = if cloning && self.tool == Tool::Local && self.settings.brush == 1 {
            self.settings.clone_sample()
        } else {
            None
        };
        let brush = (!sampling
            && matches!(self.tool, Tool::Key | Tool::Local)
            && self.settings.brush != 0
            && self.settings.stroke_tool == StrokeTool::Brush
            && !self.pick_target
            && !self.inspect
            && !self.before)
            .then_some(self.settings.diameter);
        let correction = (self.tool == Tool::Correct && !self.before)
            .then_some((self.settings.correct, self.drag));
        let slicing =
            (self.tool == Tool::Slices && !self.before).then(|| self.settings.slices.clone());
        let cut_active = self.settings.cuts.active;
        let section = self.highlighted_section();
        let move_mark = self.tool == Tool::Mark && self.settings.moving_mark && !self.before;
        let stamp = self.stamp_bounds();
        let grips = if move_mark {
            self.settings.mark.grips()
        } else {
            vec![]
        };
        let stamp_drag = matches!(self.drag, Some(Drag::Stamp(..)));
        let overlay = stamp.filter(|_| {
            self.tool == Tool::Overlay
                && !self.before
                && self.split.is_none()
                && !self.inspect
                && !self.pick_target
        });
        let projection = overlay.and(self.settings.stamp.quad);
        let selected_corner = if let Some(Drag::ProjectCorner(i)) = self.drag {
            Some(i)
        } else {
            None
        };
        let mark_bounds = if let Some(r) = stamp
            && projection.is_none()
            && (overlay.is_some() || stamp_drag)
        {
            Some([
                r.x as f32,
                r.y as f32,
                (r.x + r.w) as f32,
                (r.y + r.h) as f32,
            ])
        } else if move_mark
            && self.settings.mark.ready()
            && !matches!(
                self.settings.mark.shape,
                Shape::Arrow | Shape::Line | Shape::Lens
            )
        {
            self.settings.mark.bounds()
        } else {
            None
        };
        let crop = self.tool == Tool::Crop;
        let r = self.settings.rect;
        let pieces = self
            .settings
            .pieces
            .as_ref()
            .filter(|_| !self.before)
            .map(|s| s.selection.clone());
        let reading =
            (self.tool == Tool::Read && !self.before).then(|| self.settings.reading.clone());
        let select = !self.before
            && (crop
                || (self.tool == Tool::Read && r != Rect::full((w, h)))
                || (self.tool == Tool::Region && self.settings.regions.active));
        let others = if self.tool == Tool::Region && !self.before {
            self.settings.regions.others.clone()
        } else {
            vec![]
        };
        div()
            .id("workspace")
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .bg(rgb(ui::theme::canvas()))
            .cursor(if viewing && self.split.is_none() {
                CursorStyle::OpenHand
            } else if self.inspect {
                CursorStyle::Crosshair
            } else if self.pair_cut() && self.settings.compare.pair.stacked {
                CursorStyle::ResizeUpDown
            } else if self.split.is_some() || self.pair_cut() {
                CursorStyle::ResizeLeftRight
            } else if self.before || ((move_mark || stamp.is_some()) && !self.pick_target) {
                CursorStyle::OpenHand
            } else if self.free_slicing() {
                CursorStyle::Crosshair
            } else if self.tool == Tool::Slices || self.settings.pieces.is_some() {
                CursorStyle::PointingHand
            } else if proof.is_some()
                || self.can_set_center()
                || correction.is_some_and(|(c, _)| !c.show)
                || self.pick_target
                || matches!(
                    self.tool,
                    Tool::Key
                        | Tool::Remap
                        | Tool::Crop
                        | Tool::Region
                        | Tool::Local
                        | Tool::Mark
                        | Tool::Read
                )
            {
                CursorStyle::Crosshair
            } else {
                CursorStyle::OpenHand
            })
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::show_popup))
            .on_scroll(cx.listener(|app, e: &ScrollEvent, _, cx| {
                if let Some(view) = &mut app.read_view
                    && !e.modifiers.platform
                    && !e.modifiers.control
                {
                    view.wheel(e.delta.pixel_delta(px(32.)), app.layout.get());
                    cx.notify();
                    return;
                }
                let delta = f32::from(e.delta.pixel_delta(px(28.)).y);
                if delta.abs() > 0.1 {
                    let n = (delta * 0.27).round().clamp(-18., 18.) as i32;
                    app.zoom_by(
                        if n == 0 { delta.signum() as i32 } else { n },
                        Some(e.position),
                    );
                    cx.notify()
                }
            }))
            .on_pinch(cx.listener(|app, e: &PinchEvent, _, cx| {
                let n = (e.delta * 46.).round() as i32;
                if n != 0 {
                    app.zoom_by(n.clamp(-30, 30), Some(e.position));
                    cx.notify()
                }
            }))
            .child(
                draw(
                    move |area, window, _| {
                        let gap = if viewing { 24. } else { 72. };
                        let available = (
                            f32::from(area.size.width) - gap,
                            f32::from(area.size.height) - gap,
                        );
                        let fit = (available.0 / w as f32)
                            .min(available.1 / h as f32)
                            .max(0.0001);
                        // Small icons should use whole logical pixels at fit,
                        // leaving the device grid and sampled colors aligned.
                        let s = if let Some(view) = read {
                            view.scale(area, (w, h))
                        } else if zoom != 0. {
                            zoom
                        } else if w.max(h) <= 128 && fit >= 2. {
                            fit.floor().min(32.)
                        } else {
                            fit.min(4.)
                        };
                        let sz = size(px(w as f32 * s), px(h as f32 * s));
                        let pan = read.map_or(pan, |view| view.pan(area, sz));
                        let image =
                            Bounds::new(area.center() - point(sz.width, sz.height) / 2. + pan, sz);
                        // Fit depends on the measured viewport. Refresh the percentage
                        // once after layout, also when moving between Retina and 1×.
                        let previous = layout.get();
                        if (zoom == 0. && previous.scale != s)
                            || previous.device_scale != window.scale_factor()
                        {
                            window.on_next_frame(|window, _| window.refresh());
                        }
                        layout.set(Layout {
                            viewport: area,
                            image,
                            scale: s,
                            device_scale: window.scale_factor(),
                        });
                        (image, s)
                    },
                    move |area, (image, s), window, cx| {
                        if image.size.width < area.size.width
                            && image.size.height < area.size.height
                        {
                            window.paint_drop_shadows(
                                image,
                                Corners::default(),
                                &[BoxShadow {
                                    color: rgba(0x00000026).into(),
                                    offset: point(px(0.), px(2.)),
                                    blur_radius: px(7.),
                                    spread_radius: px(0.),
                                    inset: false,
                                }],
                            );
                        }
                        let mut tiles = cache.borrow_mut();
                        let draft = draft.and_then(|d| d.bounds(area, image).map(|b| (d.data, b)));
                        if draft.is_some()
                            || !tex.tex.opaque
                            || split.as_ref().is_some_and(|(_, prior)| !prior.tex.opaque)
                        {
                            checker(window, area, image, mode);
                        }
                        if let Some((fraction, prior)) = split {
                            let visible = area.intersect(&image);
                            let x = visible.origin.x + visible.size.width * fraction;
                            let left = Bounds::new(
                                visible.origin,
                                size(x - visible.origin.x, visible.size.height),
                            );
                            let right = Bounds::new(
                                point(x, visible.origin.y),
                                size(visible.right() - x, visible.size.height),
                            );
                            for (bounds, t) in [(left, prior), (right, tex)] {
                                if bounds.size.width > px(0.) {
                                    window.with_content_mask(Some(ContentMask { bounds }), |w| {
                                        if !vector.paint(w, bounds, image, &t) {
                                            tiles.paint(w, bounds, image, t, grid);
                                        }
                                    });
                                }
                            }
                            let x = f32::from(x);
                            let y = f32::from(visible.origin.y);
                            let h = f32::from(visible.size.height);
                            let mid = y + h / 2.;
                            window.paint_quad(fill(rect(x - 1.5, y, 3., h), rgba(0x11111488)));
                            window.paint_quad(fill(rect(x - 0.5, y, 1., h), rgb(0xffffff)));
                            window.paint_quad(
                                fill(rect(x - 7., mid - 16., 14., 32.), rgb(0xffffff))
                                    .corner_radii(px(6.)),
                            );
                            for dx in [-2., 1.] {
                                window.paint_quad(fill(
                                    rect(x + dx, mid - 7., 1., 14.),
                                    rgb(0x434346),
                                ));
                            }
                        } else if let Some((display, region)) = draft {
                            _ = window.paint_image(
                                region,
                                region,
                                Corners::default(),
                                display,
                                0,
                                false,
                            );
                        } else if !vector.paint(window, area, image, &tex) {
                            tiles.paint(window, area, image, tex, grid);
                        }
                        vector.finish(cx);
                        if let Some(view) = read {
                            view.paint(
                                Layout {
                                    viewport: area,
                                    image,
                                    scale: s,
                                    device_scale: window.scale_factor(),
                                },
                                window,
                            );
                        }
                        if viewing {
                            tiles.finish(window);
                            return;
                        }
                        if let Some(proof) = proof {
                            proof.guide(area, image, (w, h), window)
                        } else {
                            tiles.finish(window);
                        }
                        if let Some((c, drag)) = correction {
                            correct::overlay(window, image, s, c, drag, (w, h));
                        }
                        if let Some(Drag::Marquee(_, rect, oval)) = marquee {
                            overlay::marquee(window, rect, image, s, oval);
                        }
                        if let Some((points, dragging, layout)) = polygon {
                            polygon::overlay(window, layout.get(), (w, h), &points, dragging);
                        }
                        if let Some(points) = outline_points
                            && points.len() > 1
                        {
                            let path: Vec<_> = points
                                .into_iter()
                                .map(|(x, y)| {
                                    image.origin
                                        + point(px((x as f32 + 0.5) * s), px((y as f32 + 0.5) * s))
                                })
                                .collect();
                            correct::lines(window, &path, false);
                            correct::lines(window, &[*path.last().unwrap(), path[0]], true);
                        }
                        if let Some((x, y)) = donor {
                            let mouse = window.mouse_position();
                            let at = if let Some(delta) = offset
                                && area.contains(&mouse)
                                && image.contains(&mouse)
                            {
                                mouse + point(px(delta.dx as f32 * s), px(delta.dy as f32 * s))
                            } else {
                                image.origin
                                    + point(px((x as f32 + 0.5) * s), px((y as f32 + 0.5) * s))
                            };
                            if image.contains(&at) && area.contains(&at) {
                                for (thick, span, c) in
                                    [(3., 18., 0x171717cf), (1., 16., 0xffffffff)]
                                {
                                    for (a, b) in [(thick, span), (span, thick)] {
                                        window.paint_quad(fill(
                                            Bounds::new(
                                                at - point(px(a / 2.), px(b / 2.)),
                                                size(px(a), px(b)),
                                            ),
                                            rgba(c),
                                        ));
                                    }
                                }
                            }
                        }
                        if let Some(d) = brush {
                            let p = window.mouse_position();
                            if area.contains(&p) && image.contains(&p) {
                                for (pad, color) in [(1., 0x18181bbb), (0., 0xffffffef)] {
                                    let radius = px((d as f32 * s * 0.5).max(2.) + pad);
                                    let b = Bounds::new(
                                        p - point(radius, radius),
                                        size(radius * 2., radius * 2.),
                                    );
                                    window.paint_quad(
                                        outline(b, rgba(color), BorderStyle::Solid)
                                            .corner_radii(radius),
                                    )
                                }
                            }
                        }
                        if let Some([l, t, r, b]) = mark_bounds {
                            for (inset, color) in [(4., 0x202022a0), (3., 0xffffffff)] {
                                let frame = Bounds::new(
                                    image.origin + point(px(l * s - inset), px(t * s - inset)),
                                    size(
                                        px((r - l) * s + 2. * inset),
                                        px((b - t) * s + 2. * inset),
                                    ),
                                );
                                window.paint_quad(outline(frame, rgba(color), BorderStyle::Solid));
                            }
                        }
                        if let Some(q) = projection {
                            correct::guides(window, image, s, (w, h), q, 0, selected_corner);
                        } else if let Some(r) = overlay {
                            overlay::paint(window, image, s, r, stamp_drag, (w, h));
                        }
                        for grip in grips {
                            let center = image.origin
                                + point(
                                    px(grip.position.0 as f32 * s),
                                    px(grip.position.1 as f32 * s),
                                );
                            for (r, tint) in [(4.5, 0x222225), (3.5, 0xffffff)] {
                                window.paint_quad(
                                    fill(
                                        Bounds::new(
                                            center - point(px(r), px(r)),
                                            size(px(2. * r), px(2. * r)),
                                        ),
                                        rgb(tint),
                                    )
                                    .corner_radii(px(1.5)),
                                );
                            }
                        }
                        for r in others {
                            let b = Bounds::new(
                                image.origin + point(px(r.x as f32 * s), px(r.y as f32 * s)),
                                size(px(r.w as f32 * s), px(r.h as f32 * s)),
                            );
                            window.paint_quad(outline(b, rgba(0xffffff99), BorderStyle::Solid));
                        }
                        if select {
                            selection(window, image, r, s, crop)
                        }
                        if let Some(plan) = slicing {
                            ui::slices::overlay(
                                (&plan, cut_active, section),
                                area,
                                (w, h),
                                image,
                                s,
                                window,
                                cx,
                            );
                        }
                        if let Some(sheet) = pieces {
                            sheet.overlay(window, image.origin, s);
                        }
                        if let Some(scan) = reading {
                            scan.overlay(window, image.origin, s);
                        }
                        if let Some(p) = probe {
                            p.paint(window, area);
                        }
                    },
                )
                .size_full(),
            )
            .children(self.tolerance_label())
    }
}

impl Pico {
    pub fn finish_drag(&mut self, e: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.settings.paint_history.end_drag();
        self.settings.overlay_history.end_drag();
        let drag = self.drag.take();
        if let Some(Drag::Tolerance(p, start, original)) = drag {
            self.drag_tolerance(p, start, original, e.position.x, cx);
            cx.notify();
        }
        if matches!(
            drag,
            Some(Drag::Stamp(..) | Drag::ResizeStamp(..) | Drag::ProjectCorner(_))
        ) {
            cx.notify()
        }
        if let Some(Drag::Vertex(i, old)) = drag {
            self.release_vertex(i, old, cx);
        }
        if let Some(Drag::Marquee(start, _, oval)) = drag {
            let end = self.layout.get().pixel(e.position, self.size());
            let r = Rect::between(start, end, if e.modifiers.shift { (1, 1) } else { (0, 0) });
            let [a, _, b, _] = r.corners();
            let [r, g, b0, _] = self.doc.as_ref().unwrap().current.image.pixels[start].0;
            let s = &mut self.settings;
            s.refine.strokes.push(Arc::new(Stroke {
                shape: Footprint::Marquee { oval },
                limit: s.limit_brush.then_some(([r, g, b0], s.brush_tol)),
                diameter: 1,
                softness: s.shape_softness,
                add: s.adds_to_mask(self.tool),
                points: vec![a, b],
            }));
            s.redo.clear();
            self.changed(cx);
        }
        if matches!(drag, Some(Drag::Lasso)) {
            let p = self.layout.get().pixel(e.position, self.size());
            let s = &mut self.settings;
            let mut points = std::mem::take(&mut s.loop_points);
            if points.last() != Some(&p) {
                points.push(p)
            }
            if !pico::refine::valid_lasso(&points) {
                self.message(tr!("请拖动围出一块区域"), false, cx);
                return;
            }
            self.add_contour(points, cx);
        }
        if matches!(drag, Some(Drag::Ink)) && self.settings.mark.finish_caption(self.size()) {
            self.changed(cx)
        }
        if let Some(Drag::Level(a, b)) = drag {
            if a.0.abs_diff(b.0).max(a.1.abs_diff(b.1)) >= 3 {
                let c = &mut self.settings.correct;
                c.angle = (c.angle + pico::geometry::correction(a, b)).clamp(-450, 450);
                self.changed(cx);
            }
            cx.notify();
        }
    }
}
