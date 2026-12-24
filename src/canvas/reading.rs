//! A viewport-relative scale with one scrollable axis. Remember progress
//! instead of pixels so resizing the window preserves the reading position.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Fit {
    Width,
    Height,
}
#[derive(Clone, Copy)]
pub(crate) struct Reading {
    fit: Fit,
    fraction: f32,
}

const PAD: f32 = 24.;

impl Reading {
    pub(super) fn scale(self, area: Bounds<Pixels>, (w, h): (u32, u32)) -> f32 {
        let (available, dim) = match self.fit {
            Fit::Width => (area.size.width, w),
            Fit::Height => (area.size.height, h),
        };
        ((f32::from(available) - PAD * 2.) / dim as f32).clamp(0.0001, 64.)
    }
    fn length(self, s: Size<Pixels>) -> f32 {
        f32::from(match self.fit {
            Fit::Width => s.height,
            Fit::Height => s.width,
        })
    }
    pub(super) fn pan(self, area: Bounds<Pixels>, size: Size<Pixels>) -> Point<Pixels> {
        let range = (self.length(size) - self.length(area.size) + PAD * 2.).max(0.);
        let d = px((0.5 - self.fraction) * range);
        match self.fit {
            Fit::Width => point(px(0.), d),
            Fit::Height => point(d, px(0.)),
        }
    }
    fn range(self, layout: Layout) -> f32 {
        (self.length(layout.image.size) - self.length(layout.viewport.size) + PAD * 2.).max(1.)
    }
    fn delta(self, d: Point<Pixels>) -> f32 {
        f32::from(if self.fit == Fit::Width { d.y } else { d.x })
    }
    pub(super) fn wheel(&mut self, d: Point<Pixels>, layout: Layout) {
        let dist = if self.fit == Fit::Height && d.y.abs() > d.x.abs() {
            f32::from(d.y)
        } else {
            self.delta(d)
        };
        self.fraction = (self.fraction - dist / self.range(layout)).clamp(0., 1.);
    }
    pub(super) fn drag(&mut self, d: Point<Pixels>, from: f32, layout: Layout, thumb: bool) {
        let travel = if thumb {
            self.track(layout).1
        } else {
            -self.range(layout)
        };
        if travel.abs() > 0.1 {
            self.fraction = (from + self.delta(d) / travel).clamp(0., 1.)
        }
    }
    fn track(self, l: Layout) -> (Bounds<Pixels>, f32) {
        let available = self.length(l.viewport.size);
        let track = (available - 12.).max(0.);
        let len = (track * available / (self.length(l.image.size) + PAD * 2.))
            .max(30.)
            .min(track);
        let travel = track - len;
        let pos = px(6. + self.fraction * travel);
        let v = l.viewport;
        let bounds = match self.fit {
            Fit::Width => Bounds::new(
                point(v.right() - px(9.), v.top() + pos),
                size(px(5.), px(len)),
            ),
            Fit::Height => Bounds::new(
                point(v.left() + pos, v.bottom() - px(9.)),
                size(px(len), px(5.)),
            ),
        };
        (bounds, travel)
    }
    pub(super) fn paint(self, l: Layout, window: &mut Window) {
        let (thumb, travel) = self.track(l);
        if travel > 0.5 {
            window.paint_quad(
                fill(thumb, rgba(ui::theme::choose(0x26272b72, 0xffffff72))).corner_radii(px(3.)),
            );
        }
    }
    pub(crate) fn label(self) -> &'static str {
        match self.fit {
            Fit::Width => tr!("适宽"),
            Fit::Height => tr!("适高"),
        }
    }
}

impl Pico {
    pub(crate) fn read_at(&mut self, fit: Fit) {
        self.fit();
        self.read_view = Some(Reading { fit, fraction: 0. });
    }
    pub(crate) fn reveal_start(&mut self, r: Rect) {
        if let Some(view) = &mut self.read_view {
            let l = self.layout.get();
            let start = match view.fit {
                Fit::Width => r.y,
                Fit::Height => r.x,
            };
            view.fraction = (start as f32 * l.scale / view.range(l)).clamp(0., 1.);
        }
    }
    pub(crate) fn scroll_key(&mut self, key: &str) -> bool {
        let Some(view) = &mut self.read_view else {
            return false;
        };
        let layout = self.layout.get();
        let step = view.length(layout.viewport.size) * 0.88 / view.range(layout);
        view.fraction = match key {
            "home" => 0.,
            "end" => 1.,
            "pageup" => (view.fraction - step).max(0.),
            "pagedown" => (view.fraction + step).min(1.),
            _ => return false,
        };
        true
    }
    pub(super) fn read_thumb(&mut self, p: Point<Pixels>) -> bool {
        let Some(view) = self.read_view else {
            return false;
        };
        let (thumb, travel) = view.track(self.layout.get());
        if travel < 1. || !thumb.dilate(px(5.)).contains(&p) {
            return false;
        }
        self.drag = Some(Drag::Reading(p, view.fraction, true));
        true
    }
    pub(super) fn pan_drag(&self, p: Point<Pixels>) -> Drag {
        if let Some(view) = self.read_view {
            Drag::Reading(p, view.fraction, false)
        } else {
            Drag::Pan(p, self.pan)
        }
    }
    pub(crate) fn fit_action(&self) -> (Command, &'static str) {
        let (w, h) = self.display_size();
        if self.read_view.is_none() && self.zoom == 0. {
            if h >= w * 2 {
                return (Command::ReadAt(Fit::Width), tr!("适应宽度"));
            }
            if w >= h * 3 {
                return (Command::ReadAt(Fit::Height), tr!("适应高度"));
            }
        }
        (Command::Zoom(0), tr!("适应窗口"))
    }
}
