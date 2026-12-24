use super::*;
use std::{cell::Cell, rc::Rc};

type Projection = Option<(Point<Pixels>, f32)>;
#[derive(Default)]
pub(super) struct Framing {
    pub canvas: Rc<Cell<Projection>>,
    drag: Option<Drag>,
}
struct Drag {
    path: PathBuf,
    start: Point<Pixels>,
    original: Rect,
    scale: f32,
    size: (u32, u32),
}
impl BatchView {
    #[cfg(all(test, feature = "ui-tests"))]
    pub(crate) fn grid_projection(&self) -> Projection {
        self.framing.canvas.get()
    }
    pub(super) fn adjust_grid(&self) -> bool {
        self.mode == Mode::Join
            && self.design.layout == Layout::Grid
            && self.design.fill
            && !self.running
    }
    pub(super) fn frame_tiles(&self, sheet: &mut Sheet) {
        if self.design.layout != Layout::Grid {
            return;
        }
        for (row, tile) in self.rows.iter().zip(&mut sheet.tiles) {
            if let Some(crop) = &mut tile.crop
                && let Some((x, y)) = row.offset
            {
                crop.x = x.min(tile.input.0 - crop.w);
                crop.y = y.min(tile.input.1 - crop.h);
            }
        }
    }
    pub(super) fn frame_events(&self, ui: Div, cx: &mut Cx) -> Div {
        if !self.adjust_grid() {
            return ui;
        }
        ui.on_mouse_down(
            MouseButton::Left,
            cx.listener(|app, e: &MouseDownEvent, _, cx| {
                let Some(s) = &mut app.batch else { return };
                s.framing.drag = None;
                if !app.commit_field(cx) {
                    return;
                }
                let Some(s) = &mut app.batch else { return };
                let Some((origin, scale)) = s.framing.canvas.get() else {
                    return;
                };
                let Ok(sheet) = s.sheet() else { return };
                for (row, tile) in s.rows.iter_mut().zip(sheet.tiles) {
                    let Some(crop) = tile.crop else { continue };
                    let Rect { x, y, w, h } = tile.dest;
                    let at = origin + point(px(x as f32 * scale), px(y as f32 * scale));
                    let bounds = Bounds::new(at, size(px(w as f32 * scale), px(h as f32 * scale)));
                    if bounds.contains(&e.position) {
                        if e.click_count == 2 {
                            row.offset = None;
                        } else {
                            s.framing.drag = Some(Drag {
                                path: row.input.clone(),
                                start: e.position,
                                original: crop,
                                scale: scale * w as f32 / crop.w as f32,
                                size: tile.input,
                            });
                        }
                        cx.notify();
                        break;
                    }
                }
            }),
        )
    }
    pub(super) fn frame_move(&mut self, e: &MouseMoveEvent, cx: &mut Cx) {
        if !e.dragging() || !self.adjust_grid() {
            self.framing.drag = None;
            return;
        }
        let Some(d) = &self.framing.drag else { return };
        let Some(row) = self.rows.iter_mut().find(|r| r.input == d.path) else {
            return;
        };
        let delta = (e.position - d.start) / d.scale;
        let r = d.original;
        let offset = |a: u32, shift: Pixels, max: u32| {
            (a as f32 - f32::from(shift)).round().clamp(0., max as f32) as u32
        };
        row.offset = Some((
            offset(r.x, delta.x, d.size.0 - r.w),
            offset(r.y, delta.y, d.size.1 - r.h),
        ));
        cx.notify();
    }
    pub(super) fn frame_end(&mut self, cx: &mut Cx) {
        if self.framing.drag.take().is_some() {
            cx.notify();
        }
    }
    pub(super) fn frame_cursor(&self) -> CursorStyle {
        if self.framing.drag.is_some() {
            CursorStyle::ClosedHand
        } else {
            CursorStyle::OpenHand
        }
    }
}
