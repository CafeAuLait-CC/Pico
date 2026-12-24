//! Use a single viewport in normalized coordinates to inspect the same
//! region in the edited source and exported pixels, even after downscaling.
use super::*;

const HEIGHT: f32 = 132.;

#[derive(Clone, Copy)]
pub(crate) struct Proof {
    pub scale: u8,
    pub spot: Option<usize>,
    pub center: (f32, f32),
}
impl Default for Proof {
    fn default() -> Self {
        Self {
            scale: 0,
            spot: None,
            center: (0.5, 0.5),
        }
    }
}

#[derive(Clone, Copy)]
struct Region {
    size: Size<Pixels>,
    focus: Point<f32>,
}

impl Proof {
    pub(crate) fn height() -> Pixels {
        px(HEIGHT)
    }
    fn region(self, panel: Size<Pixels>, (w, h): (u32, u32), device: f32) -> Region {
        let scale = self.scale.max(1) as f32 / device;
        let exact = size(px(w as f32 * scale), px(h as f32 * scale));
        let bound = |v: f32, span: Pixels, image: Pixels| {
            let half = (span / image / 2.).min(0.5);
            v.clamp(half, 1. - half)
        };
        Region {
            size: exact,
            focus: point(
                bound(self.center.0, panel.width, exact.width),
                bound(self.center.1, panel.height, exact.height),
            ),
        }
    }
    pub(crate) fn guide(
        self,
        area: Bounds<Pixels>,
        image: Bounds<Pixels>,
        dim: (u32, u32),
        window: &mut Window,
    ) {
        let panel = size(area.size.width / 2., Self::height());
        let r = self.region(panel, dim, window.scale_factor());
        let center =
            image.origin + point(image.size.width * r.focus.x, image.size.height * r.focus.y);
        let extent = size(
            image.size.width * (panel.width / r.size.width).min(1.),
            image.size.height * (panel.height / r.size.height).min(1.),
        );
        let b = Bounds::new(center - point(extent.width, extent.height) / 2., extent);
        window.paint_quad(outline(b.dilate(px(1.)), rgb(0x222225), BorderStyle::Solid));
        window.paint_quad(outline(b, rgb(0xffffff), BorderStyle::Solid));
    }
    pub(crate) fn paint(
        self,
        area: Bounds<Pixels>,
        layers: [Layer; 2],
        tiles: &mut Tiles,
        backdrop: Option<u32>,
        window: &mut Window,
    ) {
        let panel = size(area.size.width / 2., area.size.height);
        let device = window.scale_factor();
        let r = self.region(panel, layers[1].pixels.dimensions(), device);
        let snap = |p: Pixels| px((f32::from(p) * device).round() / device);
        for (i, layer) in layers.into_iter().enumerate() {
            let bounds = Bounds::new(area.origin + point(panel.width * i as f32, px(0.)), panel);
            let center = bounds.center();
            let origin = point(
                snap(center.x - r.size.width * r.focus.x),
                snap(center.y - r.size.height * r.focus.y),
            );
            let image = Bounds::new(origin, r.size);
            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                if !layer.tex.opaque {
                    crate::canvas::checker(window, bounds, image, backdrop)
                }
                tiles.paint(window, bounds, image, layer, false);
            })
        }
        let divider = Bounds::new(
            point(area.center().x - px(1.), area.top()),
            size(px(2.), area.size.height),
        );
        window.paint_quad(fill(divider, rgb(0xffffff)));
        tiles.finish(window);
    }
}
