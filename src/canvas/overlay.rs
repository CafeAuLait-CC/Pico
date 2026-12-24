use super::*;

fn handles(r: Rect, scale: f32) -> impl Iterator<Item = (bool, bool, Point<Pixels>)> {
    let compact = r.w.min(r.h) as f32 * scale < 18.;
    [(false, false), (true, false), (false, true), (true, true)]
        .into_iter()
        .filter(move |&(east, south)| !compact || east && south)
        .map(move |(east, south)| {
            let edge = |p: u32, n: u32, end: bool| {
                if end {
                    px((p + n) as f32 * scale + 3.)
                } else {
                    px(p as f32 * scale - 3.)
                }
            };
            (
                east,
                south,
                point(edge(r.x, r.w, east), edge(r.y, r.h, south)),
            )
        })
}

impl Pico {
    pub(super) fn grip_at(
        &self,
        layout: Layout,
        pos: Point<Pixels>,
    ) -> Option<pico::stamp::Resize> {
        let r = self.stamp_bounds()?;
        let local = pos - layout.image.origin;
        for (east, south, p) in handles(r, layout.scale) {
            let d = p - local;
            if f32::from(d.x).abs() <= 6. && f32::from(d.y).abs() <= 6. {
                return pico::stamp::Resize::start(self.size(), &self.settings.stamp, east, south);
            }
        }
        None
    }
    pub(super) fn snap_stamp(&self, x: i32, y: i32, scale: f32) -> (i32, i32) {
        let Some(r) = self.stamp_bounds() else {
            return (x, y);
        };
        let (w, h) = self.size();
        let snap = |n: i32, free: u32| {
            let center = free.div_ceil(2) as i32;
            if (center - n).abs() as f32 * scale <= 5. {
                center
            } else {
                n
            }
        };
        (
            snap(x, w.saturating_sub(r.w)),
            snap(y, h.saturating_sub(r.h)),
        )
    }
}
pub(super) fn paint(
    window: &mut Window,
    image: Bounds<Pixels>,
    scale: f32,
    r: Rect,
    guide: bool,
    dim: (u32, u32),
) {
    if guide {
        let center = image.center();
        if (r.x * 2 + r.w).abs_diff(dim.0) <= 1 {
            window.paint_quad(fill(
                Bounds::new(
                    point(center.x, image.origin.y),
                    size(px(1.), image.size.height),
                ),
                rgb(ui::theme::accent()),
            ));
        }
        if (r.y * 2 + r.h).abs_diff(dim.1) <= 1 {
            window.paint_quad(fill(
                Bounds::new(
                    point(image.origin.x, center.y),
                    size(image.size.width, px(1.)),
                ),
                rgb(ui::theme::accent()),
            ));
        }
    }
    for (_, _, p) in handles(r, scale) {
        for (radius, color) in [(4.5, 0x222225), (3.5, 0xffffff)] {
            let rad = px(radius);
            let box_at = Bounds::new(image.origin + p - point(rad, rad), size(rad * 2., rad * 2.));
            window.paint_quad(fill(box_at, rgb(color)).corner_radii(px(1.5)));
        }
    }
}

pub(super) fn marquee(window: &mut Window, r: Rect, image: Bounds<Pixels>, scale: f32, oval: bool) {
    let origin = image.origin + point(px(r.x as f32 * scale), px(r.y as f32 * scale));
    let b = Bounds::new(origin, size(px(r.w as f32 * scale), px(r.h as f32 * scale)));
    if oval {
        let c = b.center();
        let segments = ((r.w.max(r.h) as f32 * scale).sqrt() * 5.).clamp(32., 512.) as usize;
        let path = (0..=segments)
            .map(|i| {
                let (s, co) = (i as f32 / segments as f32 * std::f32::consts::TAU).sin_cos();
                c + point(b.size.width * (co * 0.5), b.size.height * (s * 0.5))
            })
            .collect::<Vec<_>>();
        correct::lines(window, &path, false);
    } else {
        let path = [
            origin,
            point(b.right(), b.top()),
            point(b.right(), b.bottom()),
            point(b.left(), b.bottom()),
            origin,
        ];
        correct::lines(window, &path, false);
    }
}
