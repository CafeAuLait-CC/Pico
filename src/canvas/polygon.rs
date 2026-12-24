//! Keep unfinished geometry separate from the rendered mask. Only closing
//! the polygon creates a stroke, so cancelling leaves the last preview intact.
use super::*;
type Vertex = (u32, u32);
#[derive(Default)]
pub(crate) struct Polygon {
    pub points: Vec<Vertex>,
    past: Vec<Change>,
    future: Vec<Change>,
}
#[derive(Clone, Copy)]
enum Change {
    Added(Vertex),
    Moved(usize, Vertex, Vertex),
}
impl Polygon {
    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
    fn moved(&mut self, index: usize, from: Vertex) {
        let to = self.points[index];
        if to != from {
            self.past.push(Change::Moved(index, from, to));
            self.future.clear();
        }
    }
    fn step(&mut self, redo: bool) {
        if redo {
            if let Some(op) = self.future.pop() {
                match op {
                    Change::Added(p) => self.points.push(p),
                    Change::Moved(i, _, to) => self.points[i] = to,
                }
                self.past.push(op);
            }
        } else if let Some(op) = self.past.pop() {
            match op {
                Change::Added(_) => {
                    self.points.pop();
                }
                Change::Moved(i, from, _) => self.points[i] = from,
            }
            self.future.push(op);
        }
    }
}
fn snap(origin: Vertex, mut target: Vertex) -> Vertex {
    if origin.0.abs_diff(target.0) > origin.1.abs_diff(target.1) {
        target.1 = origin.1
    } else {
        target.0 = origin.0
    }
    target
}
fn position(image: Bounds<Pixels>, scale: f32, (x, y): Vertex) -> Point<Pixels> {
    image.origin + point(px((x as f32 + 0.5) * scale), px((y as f32 + 0.5) * scale))
}

impl Pico {
    pub(crate) fn polygon_tool(&self) -> bool {
        matches!(self.tool, Tool::Key | Tool::Local)
            && self.settings.stroke_tool == StrokeTool::Polygon
            && self.settings.brush != 0
            && self.settings.vector.is_none()
    }
    pub(crate) fn drawing_polygon(&self) -> bool {
        self.polygon_tool() && !self.settings.polygon.points.is_empty()
    }
    pub(super) fn polygon_press(&mut self, p: Vertex, e: &MouseDownEvent, cx: &mut Context<Self>) {
        let layout = self.layout.get();
        let poly = &mut self.settings.polygon;
        let hit = poly
            .points
            .iter()
            .enumerate()
            .filter_map(|(i, &v)| {
                let d = e.position - position(layout.image, layout.scale, v);
                let dist = f32::from(d.x).hypot(f32::from(d.y));
                (v == p || dist <= 6.).then_some((i, dist))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i);
        self.note.clear();
        self.error = false;
        // A double-click on the start vertex can send its second press
        // after the first release already closed the previous contour.
        if e.click_count > 1 && poly.points.is_empty() {
            return;
        }
        if let Some(idx) = hit {
            if e.click_count >= 2 && poly.points.len() >= 3 {
                self.close_polygon(cx);
                return;
            }
            self.drag = Some(Drag::Vertex(idx, Some(poly.points[idx])));
            return;
        }
        let p = if e.modifiers.shift
            && let Some(&start) = poly.points.last()
        {
            snap(start, p)
        } else {
            p
        };
        if poly.points.last() == Some(&p) {
            return;
        }
        poly.points.push(p);
        let idx = poly.points.len() - 1;
        if e.click_count >= 2 && idx >= 2 {
            poly.past.push(Change::Added(p));
            poly.future.clear();
            self.close_polygon(cx);
        } else {
            self.drag = Some(Drag::Vertex(idx, None));
        }
    }
    pub(super) fn move_vertex(
        &mut self,
        index: usize,
        at: Vertex,
        shift: bool,
        cx: &mut Context<Self>,
    ) {
        let points = &mut self.settings.polygon.points;
        let p = if shift && index > 0 {
            snap(points[index - 1], at)
        } else {
            at
        };
        points[index] = p;
        cx.notify();
    }
    pub(super) fn release_vertex(
        &mut self,
        index: usize,
        original: Option<Vertex>,
        cx: &mut Context<Self>,
    ) {
        let poly = &mut self.settings.polygon;
        if let Some(from) = original {
            if index == 0 && poly.points.len() >= 3 && poly.points[0] == from {
                self.close_polygon(cx);
                return;
            }
            poly.moved(index, from)
        } else {
            poly.past.push(Change::Added(poly.points[index]));
            poly.future.clear();
        }
        cx.notify()
    }
    fn close_polygon(&mut self, cx: &mut Context<Self>) -> bool {
        if !pico::refine::valid_lasso(&self.settings.polygon.points) {
            self.message(tr!("需要至少三个不共线的顶点，按 Esc 可取消"), false, cx);
            return false;
        }
        let first = self.settings.polygon.points[0];
        if self.settings.limit_brush
            && self.doc.as_ref().unwrap().current.image.pixels[first][3] == 0
        {
            self.message(
                tr!("请把起点拖到可见颜色上，或关闭「只涂相近色」"),
                false,
                cx,
            );
            return false;
        }
        let points = std::mem::take(&mut self.settings.polygon).points;
        self.add_contour(points, cx);
        true
    }
    pub(super) fn add_contour(&mut self, points: Vec<Vertex>, cx: &mut Context<Self>) {
        let [r, g, b, _] = self.doc.as_ref().unwrap().current.image.pixels[points[0]].0;
        let s = &mut self.settings;
        s.refine.strokes.push(Arc::new(Stroke {
            shape: Footprint::Lasso,
            limit: s.limit_brush.then_some(([r, g, b], s.brush_tol)),
            diameter: 1,
            softness: 0,
            add: s.adds_to_mask(self.tool),
            points,
        }));
        s.redo.clear();
        self.changed(cx)
    }
}
impl Pico {
    pub(crate) fn polygon_command(&mut self, a: Command, cx: &mut Context<Self>) -> bool {
        use Command as A;
        if !self.polygon_tool()
            || self.inspect
            || self.pick_target
            || self.before
            || self.field.is_some()
        {
            return false;
        }
        if let Some(Drag::Vertex(i, old)) = self.drag.take_if(|g| matches!(g, Drag::Vertex(..))) {
            self.release_vertex(i, old, cx);
        }
        let active = self.drawing_polygon();
        if !active && !(a == A::Redo && self.settings.polygon.can_redo()) {
            if matches!(a, A::Undo | A::StrokeTool(_) | A::Brush(_)) {
                self.settings.polygon = Default::default()
            }
            return false;
        }
        let dim = self.size();
        let poly = &mut self.settings.polygon;
        match a {
            A::Reset => *poly = Polygon::default(),
            A::Undo | A::Redo => poly.step(a == A::Redo),
            A::Nudge(dx, dy) => {
                let i = poly.points.len() - 1;
                let (x, y) = poly.points[i];
                poly.points[i] = (
                    x.saturating_add_signed(dx).min(dim.0 - 1),
                    y.saturating_add_signed(dy).min(dim.1 - 1),
                );
                poly.moved(i, (x, y));
            }
            A::Apply => {
                self.close_polygon(cx);
            }
            A::StrokeTool(StrokeTool::Polygon) => {}
            A::Tool(t) if t == self.tool => {}
            A::Brush(n) if n == self.settings.brush => {}
            #[cfg(target_os = "macos")]
            A::Subject => return !self.close_polygon(cx),
            A::Mode(_)
            | A::AutoBackground
            | A::Copy
            | A::Save
            | A::QuickSave
            | A::Duplicate
            | A::Tool(_)
            | A::Quick(..)
            | A::StrokeTool(_)
            | A::Brush(_)
            | A::CopyMask
            | A::CopyCutout(_)
            | A::SaveMask
            | A::TransferMask(_) => return !self.close_polygon(cx),
            _ => return false,
        }
        cx.notify();
        true
    }
}

pub(super) fn overlay(
    window: &mut Window,
    layout: Layout,
    dim: (u32, u32),
    points: &[Vertex],
    dragging: bool,
) {
    if points.is_empty() {
        return;
    }
    let path: Vec<_> = points
        .iter()
        .map(|&p| position(layout.image, layout.scale, p))
        .collect();
    let mouse = window.mouse_position();
    if path.len() > 1 {
        correct::lines(window, &path, false);
    }
    let last = *path.last().unwrap();
    if !dragging && layout.viewport.contains(&mouse) && layout.image.contains(&mouse) {
        let mut target = layout.pixel(mouse, dim);
        if window.modifiers().shift {
            target = snap(*points.last().unwrap(), target)
        }
        let at = position(layout.image, layout.scale, target);
        correct::lines(window, &[last, at], false);
        if path.len() >= 2 {
            correct::lines(window, &[at, path[0]], true)
        }
    } else if path.len() > 2 {
        correct::lines(window, &[last, path[0]], true)
    }
    for (i, &p) in path.iter().enumerate().rev() {
        let radius = if i == 0 { px(5.) } else { px(3.5) };
        let b = Bounds::new(p - point(radius, radius), size(radius * 2., radius * 2.));
        let fill_color = if i == 0 {
            ui::theme::accent()
        } else {
            0xffffff
        };
        window.paint_quad(fill(b.dilate(px(1.5)), rgba(0x15151bd0)).corner_radii(px(7.)));
        window.paint_quad(fill(b, rgb(fill_color)).corner_radii(px(6.)));
        if i == 0 {
            window.paint_quad(fill(b.dilate(px(-2.5)), rgb(0xffffff)).corner_radii(px(3.)));
        }
    }
}
