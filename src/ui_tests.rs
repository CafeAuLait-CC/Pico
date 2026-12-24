//! Drive the real editor with GPUI's headless window and simulated clock.
use super::{Command as A, Document, Param, Pico, Source, Tool, menu, tasks};
use gpui::{Entity, TestAppContext, VisualTestContext};
use image::{Rgba, RgbaImage};
use std::{sync::Arc, time::Duration};

fn editor(cx: &mut TestAppContext) -> (Entity<Pico>, &mut VisualTestContext) {
    let (view, cx) = opened_image(cx);
    invoke(cx, A::Tool(Tool::Key));
    (view, cx)
}

fn opened_image(cx: &mut TestAppContext) -> (Entity<Pico>, &mut VisualTestContext) {
    cx.update(menu::install);
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut app = Pico::new(window, cx);
        let mut pixels = RgbaImage::from_pixel(120, 80, Rgba([255; 4]));
        pixels[(60, 40)] = Rgba([90, 60, 30, 255]);
        let tex = tasks::texture(&pixels);
        app.install_file(
            None,
            "page.png".into(),
            Source {
                pixels: Arc::new(pixels),
                svg: None,
            },
            tex,
            cx,
        );
        app
    });
    // Exercise accessibility identity and actions throughout editor workflows.
    cx.simulate_accessibility_activation();
    (view, cx)
}
fn invoke(cx: &mut VisualTestContext, a: A) {
    cx.dispatch_action(menu::Invoke(a));
    cx.run_until_parked();
}
fn settle(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
}
fn position(
    cx: &mut VisualTestContext,
    view: &Entity<Pico>,
    x: f32,
    y: f32,
) -> gpui::Point<gpui::Pixels> {
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        let layout = view.read(cx).layout.get();
        layout.image.origin
            + gpui::point(
                gpui::px((x + 0.5) * layout.scale),
                gpui::px((y + 0.5) * layout.scale),
            )
    })
}

mod annotations;
mod batch;
mod colors;
mod documents;
mod inspection;
mod layout;
mod windows;
mod workflow;
