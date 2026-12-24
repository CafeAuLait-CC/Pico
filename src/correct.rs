use super::*;
use pico::geometry::{self, Corners as Quad};

#[derive(Clone, Copy)]
pub struct Correction {
    pub angle: i32,
    pub rotate: bool,
    pub turn: i32,
    pub scan: Scan,
    pub mode: BoundsMode,
    pub grid: bool,
    pub quad: Quad,
    pub perspective: bool,
    pub aspect: Aspect,
    pub inset: u8,
    pub show: bool,
    pub selected: usize,
}
impl Correction {
    pub fn new(dim: (u32, u32)) -> Self {
        Self {
            angle: 0,
            rotate: false,
            turn: 0,
            scan: Scan::default(),
            inset: 0,
            mode: BoundsMode::Fill,
            grid: true,
            quad: geometry::full(dim),
            perspective: false,
            aspect: Aspect::Auto,
            show: false,
            selected: 0,
        }
    }
    pub fn scan(self) -> Scan {
        if self.rotate {
            Scan::default()
        } else {
            self.scan
        }
    }
    pub fn warp(self) -> Warp {
        if self.rotate {
            return Warp::Straighten(self.turn, BoundsMode::Expand);
        }
        if self.perspective {
            Warp::Deskew(self.quad, self.aspect, self.inset)
        } else {
            Warp::Straighten(self.angle, self.mode)
        }
    }
    pub fn pending(self, dim: (u32, u32)) -> bool {
        if self.rotate {
            return self.turn != 0;
        }
        if self.scan.mode != Paper::Original {
            return true;
        }
        if self.perspective {
            self.quad != geometry::full(dim) || self.aspect != Aspect::Auto || self.inset != 0
        } else {
            self.angle != 0
        }
    }
    pub fn editing(self) -> bool {
        self.perspective && !self.show
    }
    pub fn nearest(self, x: u32, y: u32) -> usize {
        self.quad
            .iter()
            .enumerate()
            .min_by_key(|(_, p)| p.0.abs_diff(x).pow(2) + p.1.abs_diff(y).pow(2))
            .unwrap()
            .0
    }
}

pub(super) fn lines(window: &mut Window, path: &[Point<Pixels>], thin: bool) {
    for (width, color) in if thin {
        [(1.5, 0x16161955), (0.6, 0xffffff99)]
    } else {
        [(3., 0x161619bb), (1.5, 0xffffffff)]
    } {
        let mut shape = PathBuilder::stroke(px(width));
        shape.move_to(path[0]);
        for &p in &path[1..] {
            shape.line_to(p)
        }
        if let Ok(path) = shape.build() {
            window.paint_path(path, rgba(color))
        }
    }
}
pub fn overlay(
    window: &mut Window,
    image: Bounds<Pixels>,
    scale: f32,
    c: Correction,
    drag: Option<Drag>,
    dim: (u32, u32),
) {
    let to_screen =
        |(x, y): (u32, u32)| image.origin + point(px(x as f32 * scale), px(y as f32 * scale));
    if c.editing() {
        guides(window, image, scale, dim, c.quad, c.inset, Some(c.selected));
    } else if !c.perspective {
        if c.grid && !c.rotate {
            for i in 1..8 {
                let t = i as f32 / 8.;
                let x = image.origin.x + image.size.width * t;
                let y = image.origin.y + image.size.height * t;
                lines(
                    window,
                    &[point(x, image.origin.y), point(x, image.bottom())],
                    true,
                );
                lines(
                    window,
                    &[point(image.origin.x, y), point(image.right(), y)],
                    true,
                )
            }
        }
        if let Some(Drag::Level(a, b)) = drag
            && a != b
        {
            lines(window, &[to_screen(a), to_screen(b)], false)
        }
    }
}

pub(super) fn guides(
    window: &mut Window,
    image: Bounds<Pixels>,
    scale: f32,
    dim: (u32, u32),
    quad: Quad,
    inset: u8,
    selected: Option<usize>,
) {
    let to_screen =
        |(x, y): (u32, u32)| image.origin + point(px(x as f32 * scale), px(y as f32 * scale));
    let [a, b, d, e] = quad.map(to_screen);
    lines(window, &[a, b, d, e, a], false);
    if let Some(map) = geometry::Homography::checked(quad, dim) {
        let f = f64::from(inset) / 1000.;
        let project = |u: f64, v: f64| {
            let (x, y) = map.at(f + (1. - 2. * f) * u, f + (1. - 2. * f) * v);
            image.origin + point(px(x as f32 * scale), px(y as f32 * scale))
        };
        if inset > 0 {
            lines(
                window,
                &[
                    project(0., 0.),
                    project(1., 0.),
                    project(1., 1.),
                    project(0., 1.),
                    project(0., 0.),
                ],
                true,
            )
        }
        for t in [1. / 3., 2. / 3.] {
            lines(window, &[project(t, 0.), project(t, 1.)], true);
            lines(window, &[project(0., t), project(1., t)], true);
        }
    }
    for (i, p) in [a, b, d, e].into_iter().enumerate() {
        for (r, col) in [
            (7., 0x161619),
            (6., 0xffffff),
            (
                3.5,
                if selected == Some(i) {
                    ui::theme::accent()
                } else {
                    0x222225
                },
            ),
        ] {
            let r = px(r);
            window.paint_quad(
                fill(Bounds::new(p - point(r, r), size(r * 2., r * 2.)), rgb(col)).corner_radii(r),
            );
        }
    }
}
