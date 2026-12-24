#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
#[macro_use]
extern crate pico_i18n;
mod language;
use language::Language;
mod actions;
mod canvas;
mod commands;
mod controls;
mod correct;
mod detail;
mod entry;
mod menu;
mod overlay;
mod pending;
mod regions;
use regions::Treatment;
mod tasks;
mod ui;
mod windows;

use gpui::{prelude::*, *};
use image::RgbaImage;
use pico::{
    backdrop::{Fit, Photo},
    colors::Hsv,
    document::Document,
    edit::{Edit, Paint, Rect, Tone, Transform},
    files::{self, Export, Format, MonoSource, Source, TraceMode},
    geometry::{Aspect, BoundsMode, Corner, Warp},
    indexed::PngMode,
    markup::{Mark, Shape},
    mask::{Color, Key, Match, Scope},
    refine::{Footprint, Refinement, Seed, Stroke},
    scan::{Paper, Scan},
    sizing::{Mode as SizeMode, Sizing},
};
use std::{cell::Cell, path::PathBuf, rc::Rc, sync::Arc};

const EXAMPLE: &[u8] = include_bytes!("../assets/summit.svg");

use commands::{Command, Effect, MaskView, Param, Section, StrokeTool, ToneTab, Tool};
#[derive(Clone, Copy)]
enum Drag {
    BatchStamp(i32, i32),
    Tolerance(Param, Point<Pixels>, u8),
    Slider(Param, f32, f32, i32, i32),
    Curve(Bounds<Pixels>, f32),
    Pan(Point<Pixels>, Point<Pixels>),
    Reading(Point<Pixels>, f32, bool),
    Position(Point<Pixels>, u8, bool, f32),
    Ink,
    MoveInk(u32, u32),
    AdjustInk(pico::markup::Grip),
    Center,
    Stamp(i32, i32),
    ProjectCorner(usize),
    ResizeStamp(pico::stamp::Resize, Point<Pixels>),
    Divider,
    ProofCenter,
    PairCut,
    SliceBorder(usize),
    FreeSlice(ui::slices::Gesture),
    Scroll(Pixels, Pixels, f32),
    Handle(usize),
    Level(Corner, Corner),
    Rotate(Point<Pixels>, f32),
    Stroke,
    Lasso,
    Marquee((u32, u32), Rect, bool),
    Vertex(usize, Option<(u32, u32)>),
    ColorMap(bool, Bounds<Pixels>),
    Select(u32, u32, bool),
    MoveRect(Rect, u32, u32),
    Pull(Rect, pico::crop::Side),
}
struct Field {
    param: Param,
    text: String,
    selected: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum RatioChoice {
    Preset,
    Original,
    Custom,
    Pixels(Rect),
}
struct Settings {
    vector: Option<pico::vector::Repaint>,
    swatch: usize,
    paint_history: actions::PaintHistory,
    paint_slot: Option<pico::vector::PaintId>,
    vector_crop: bool,
    vector_marks: bool,
    people: Option<pico::crop::Portrait>,
    picker: Option<Hsv>,
    expanded: std::collections::HashSet<Section>,
    mark: Mark,
    stamp: pico::stamp::Stamp,
    overlay_input: Option<overlay::OverlayInput>,
    overlay_history: overlay::History,
    layer: Option<Arc<pico::stamp::Layer>>,
    reading: ui::read::Reading,
    correct: correct::Correction,
    #[cfg(target_os = "macos")]
    subjects: Option<(Arc<pico::subject::Subjects>, u16)>,
    #[cfg(target_os = "macos")]
    subject_folder: Option<PathBuf>,
    refine: Refinement,
    selection_cache: pico::brush::SelectionCache,
    redo: Vec<Arc<Stroke>>,
    brush: u8,
    diameter: u32,
    softness: u8,
    shape_softness: u8,
    mask_view: MaskView,
    stroke_tool: StrokeTool,
    loop_points: Vec<(u32, u32)>,
    polygon: canvas::Polygon,
    limit_brush: bool,
    brush_tol: u8,
    live_wand: bool,
    live_shape: bool,
    ink: pico::markup::Ink,
    revising: Option<Arc<pico::markup::Annotations>>,
    moving_mark: bool,
    alpha: pico::alpha::Alpha,
    pieces: Option<ui::pieces::Sheet>,
    stencil: Option<pico::alpha::Stencil>,
    line_art: pico::scan::LineArt,
    alternate_art: pico::scan::LineArt,
    remap: pico::remap::Palette,
    compare: ui::compare::State,
    outline: pico::outline::Outline,
    key: Key,
    background_adjust: pico::mask::Defocus,
    target: Color,
    sample: Color,
    point: Option<(u32, u32)>,
    tol: u8,
    white: u8,
    tone: Tone,
    proof: detail::Proof,
    sizes: Option<tasks::sizes::Table>,
    loss: Option<pico::compare::Loss>,
    live_export: bool,
    live_svg: bool,
    trace_cache: files::TraceCache,
    tone_tab: ToneTab,
    curve_channel: usize,
    curve_point: usize,
    curve_bounds: Rc<Cell<Bounds<Pixels>>>,
    level_controls: bool,
    band: usize,
    variants: ui::variants::State,
    cuts: ui::slices::Cuts,
    slices: pico::slices::Slices,
    slice_folder: Option<PathBuf>,
    slice_pdf: ui::slices::DocumentPages,
    strip: ui::slices::State,
    trim: Option<pico::trim::Trim>,
    rect: Rect,
    ratio: (u32, u32),
    ratio_choice: RatioChoice,
    sizing: Sizing,
    print: Option<ui::print::Print>,
    regions: regions::Regions,
    outside: bool,
    paint: Treatment,
    donor: Option<(u32, u32)>,
    resample: bool,
    clone_opacity: u8,
    effect: Effect,
    noise: u8,
    vignette: pico::filters::Vignette,
    duo: pico::filters::Duotone,
    poster: pico::poster::Poster,
    ink_index: usize,
    grade: Option<pico::grade::Grade>,
    grade_thumb: Option<Arc<RenderImage>>,
    grade_input: Option<pico::grade::Profile>,
    edit_light: bool,
    strength: u32,
    pad: [u32; 4],
    split_sides: bool,
    photo: Option<Photo>,
    gradient: pico::frame::Gradient,
    blend_bg: bool,
    round: u32,
    cast: bool,
    shadow: pico::frame::Shadow,
}
impl Settings {
    fn last_shape(&self, tool: Tool) -> Option<&Stroke> {
        let StrokeTool::Marquee(oval) = self.stroke_tool else {
            return None;
        };
        let last = self.refine.strokes.last()?;
        (last.add == self.adds_to_mask(tool) && last.shape == (Footprint::Marquee { oval }))
            .then_some(last)
    }
    fn sync_stroke(&mut self, tool: Tool) {
        if self.live_shape
            && let Some(stroke) = self.last_shape(tool)
        {
            self.shape_softness = stroke.softness;
        }
        if self.live_wand
            && self.stroke_tool == StrokeTool::Wand
            && let Some(Footprint::Wand(region)) = self.refine.strokes.last().map(|s| &s.shape)
        {
            self.brush_tol = region.tolerance()
        }
    }
    fn placement(&self, size: (u32, u32)) -> Option<pico::stamp::Placement> {
        self.stamp.placement(size, self.layer.as_deref())
    }
    // Store strokes in the non-inverted mask so that toggling inversion
    // also flips the strokes. Drawing always edits the displayed side.
    fn adds_to_mask(&self, tool: Tool) -> bool {
        (self.brush == 1) ^ (tool == Tool::Key && self.key.invert)
    }
    fn selection(&self) -> Edit {
        if self.refine.simple() {
            Edit::Key(self.key)
        } else {
            Edit::Refine(self.key, self.refine.clone())
        }
    }
    fn new(size: (u32, u32)) -> Self {
        Self {
            vector: None,
            swatch: 0,
            paint_history: Default::default(),
            paint_slot: None,
            vector_crop: false,
            vector_marks: false,
            people: None,
            picker: None,
            expanded: Default::default(),
            mark: Mark::new(size),
            stamp: Default::default(),
            overlay_input: None,
            overlay_history: Default::default(),
            layer: None,
            reading: Default::default(),
            correct: correct::Correction::new(size),
            #[cfg(target_os = "macos")]
            subjects: None,
            #[cfg(target_os = "macos")]
            subject_folder: None,
            refine: Default::default(),
            selection_cache: Default::default(),
            redo: vec![],
            brush: 0,
            diameter: (size.0.min(size.1) / 24).clamp(3, 180),
            softness: 20,
            shape_softness: 0,
            mask_view: MaskView::Gray,
            stroke_tool: StrokeTool::Brush,
            loop_points: vec![],
            polygon: Default::default(),
            limit_brush: false,
            brush_tol: 28,
            live_wand: true,
            live_shape: true,
            ink: Default::default(),
            revising: None,
            moving_mark: false,
            alpha: Default::default(),
            stencil: None,
            pieces: None,
            line_art: Default::default(),
            alternate_art: pico::scan::LineArt::color_to_alpha([0; 3]),
            remap: Default::default(),
            compare: Default::default(),
            outline: Default::default(),
            key: Key::default(),
            background_adjust: Default::default(),
            target: [63; 3],
            sample: [255; 3],
            point: None,
            tol: 20,
            white: 250,
            tone: Tone::default(),
            proof: Default::default(),
            sizes: None,
            loss: None,
            live_export: false,
            live_svg: false,
            trace_cache: Default::default(),
            tone_tab: ToneTab::Light,
            curve_channel: 0,
            curve_point: 2,
            curve_bounds: Default::default(),
            level_controls: false,
            band: 0,
            variants: Default::default(),
            cuts: Default::default(),
            slices: pico::slices::Slices {
                cols: size.0.min(3),
                rows: size.1.min(3),
                ..Default::default()
            },
            slice_folder: None,
            slice_pdf: Default::default(),
            strip: Default::default(),
            trim: None,
            rect: Rect::full(size),
            ratio: (0, 0),
            ratio_choice: RatioChoice::Preset,
            sizing: Sizing::new(size),
            print: None,
            regions: Default::default(),
            outside: false,
            paint: Treatment::Mosaic,
            donor: None,
            resample: false,
            clone_opacity: 100,
            effect: Effect::Sharpen,
            noise: 40,
            vignette: Default::default(),
            duo: Default::default(),
            poster: Default::default(),
            ink_index: 0,
            grade: None,
            grade_input: None,
            grade_thumb: None,
            edit_light: false,
            strength: 16,
            pad: [0; 4],
            split_sides: false,
            photo: None,
            gradient: Default::default(),
            blend_bg: false,
            round: 0,
            cast: false,
            shadow: Default::default(),
        }
    }
}

#[derive(Clone)]
struct Texture {
    mask_stats: Option<pico::trim::MaskStats>,
    data: Arc<RenderImage>,
    opaque: bool,
    histogram: Arc<pico::tone::Histogram>,
    swatches: Arc<std::sync::OnceLock<Vec<pico::mask::Pin>>>,
}
struct Preview {
    image: Source,
    texture: Texture,
    revision: u64,
    exported: Option<Arc<files::Encoded>>,
}
struct Pico {
    focus: FocusHandle,
    doc: Option<Document>,
    sheet_layout: Option<pico::frames::SheetLayout>,
    blank: Option<ui::blank::Blank>,
    qr: Option<ui::qr::Maker>,
    #[cfg(target_os = "macos")]
    pages: Option<ui::pages::Pages>,
    batch: Option<ui::batch::BatchView>,
    parked_batch: Option<ui::batch::BatchView>,
    thumbs_loading: bool,
    base: Option<Texture>,
    info: Option<ui::info::Info>,
    finder: Option<ui::search::Search>,
    original: Option<Texture>,
    preview: Option<Preview>,
    pending: Option<Edit>,
    revision: u64,
    rendering: bool,
    export_running: bool,
    apply_after_preview: Option<Command>,
    progress: Option<Arc<tasks::Progress>>,
    busy: Option<&'static str>,
    tool: Tool,
    previous_tool: Tool,
    window_title: String,
    inspector_scroll: ScrollHandle,
    settings: Settings,
    mask_origin: Option<Box<(Tool, Settings)>>,
    export: Export,
    before: bool,
    split: Option<f32>,
    mask: bool,
    pick_target: bool,
    viewer: Option<ui::viewer::Viewer>,
    zoom: f32,
    read_view: Option<canvas::Reading>,
    pan: Point<Pixels>,
    backdrop: Option<u32>,
    popup: Option<ui::popup::Popup>,
    backdrop_menu: bool,
    custom_backdrop: Color,
    vector_view: detail::vector::View,
    draft: tasks::Draft,
    pixel_grid: bool,
    contrast: ui::swatches::Pair,
    inspect: bool,
    sample_radius: u8,
    tiles: Rc<std::cell::RefCell<detail::Tiles>>,
    layout: Rc<Cell<canvas::Layout>>,
    drag: Option<Drag>,
    field: Option<Field>,
    entry: entry::Entry,
    note: String,
    error: bool,
    saved: Option<PathBuf>,
    folder: Option<tasks::browse::Folder>,
    browse_next: Option<tasks::browse::Folder>,
    landing: Texture,
}

impl Pico {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_window_appearance(window, |_, _, cx| cx.notify())
            .detach();
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let weak = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            weak.update(cx, |this, cx| {
                if this.busy.is_some() {
                    return false;
                }
                if this.batch.as_ref().is_some_and(|b| b.active()) {
                    this.batch_command(ui::batch::BatchCommand::Stop, cx);
                    return false;
                }
                if !this.dirty() {
                    return true;
                }
                this.confirm(Command::Close, window, cx);
                false
            })
            .unwrap_or(true)
        });
        Self {
            focus,
            doc: None,
            sheet_layout: None,
            blank: None,
            qr: None,
            #[cfg(target_os = "macos")]
            pages: None,
            batch: None,
            parked_batch: None,
            thumbs_loading: false,
            base: None,
            info: None,
            finder: None,
            original: None,
            preview: None,
            pending: None,
            revision: 0,
            rendering: false,
            export_running: false,
            apply_after_preview: None,
            progress: None,
            busy: None,
            tool: Tool::Browse,
            previous_tool: Tool::Browse,
            window_title: "Pico".into(),
            inspector_scroll: ScrollHandle::new(),
            settings: Settings::new((1, 1)),
            mask_origin: None,
            export: Export::default(),
            before: false,
            split: None,
            mask: false,
            pick_target: false,
            viewer: None,
            zoom: 0.,
            read_view: None,
            pan: Point::default(),
            backdrop: None,
            popup: None,
            backdrop_menu: false,
            custom_backdrop: [0x80; 3],
            vector_view: Default::default(),
            draft: Default::default(),
            pixel_grid: false,
            contrast: Default::default(),
            inspect: false,
            sample_radius: 0,
            tiles: Default::default(),
            layout: Rc::default(),
            drag: None,
            field: None,
            entry: entry::Entry::default(),
            note: String::new(),
            error: false,
            saved: None,
            folder: None,
            browse_next: None,
            landing: tasks::texture(
                &files::raster(EXAMPLE, Some((656, 492))).expect(tr!("内置示例")),
            ),
        }
    }
    fn size(&self) -> (u32, u32) {
        self.doc
            .as_ref()
            .map_or((1, 1), |d| d.current.image.pixels.dimensions())
    }
    fn dirty(&self) -> bool {
        self.pending.is_some() || self.doc.as_ref().is_some_and(Document::modified)
    }
    fn message(&mut self, msg: impl Into<String>, error: bool, cx: &mut Context<Self>) {
        let msg = msg.into();
        if let Some(batch) = &mut self.batch {
            batch.status(msg);
            cx.notify();
            return;
        }
        self.note = msg;
        self.error = error;
        cx.notify();
    }
    fn fit(&mut self) {
        self.read_view = None;
        self.zoom = 0.;
        self.pan = Point::default();
    }
    fn enter_tool(&mut self, tool: Tool) {
        if matches!(tool, Tool::History | Tool::Compare)
            && !matches!(self.tool, Tool::History | Tool::Compare)
        {
            self.previous_tool = self.tool;
        }
        self.settings.strip.pause();
        self.tool = tool;
        if let Some(r) = self.selected_cut() {
            self.settings.rect = r;
        }
        if tool == Tool::Outline {
            self.settings.outline.width =
                self.size().0.min(self.size().1).div_ceil(48).clamp(1, 96) as u8;
            self.settings.target = [255; 3];
        }
        if tool == Tool::Remap {
            self.settings.target = self.settings.sample;
        }
        if tool == Tool::Local {
            self.settings.brush = 1;
            self.settings.softness = 0;
            self.settings.diameter = (self.size().0.min(self.size().1) / 12).clamp(5, 300);
        }
        self.inspector_scroll.set_offset(Point::default());
        self.settings.key.target = (tool != Tool::Frame).then_some(self.settings.target);
    }
    fn switch_tool(&mut self, tool: Tool, cx: &mut Context<Self>) {
        self.enter_tool(tool);
        if matches!(tool, Tool::Extract | Tool::Outline) {
            self.changed(cx);
        }
    }
    fn discard(&mut self, cx: &mut Context<Self>) {
        self.reset_tools(true, cx)
    }
    fn reset_tools(&mut self, keep_slices: bool, cx: &mut Context<Self>) {
        self.popup = None;
        self.mask_origin = None;
        self.draft.reset(cx);
        self.revision += 1;
        if let Some(p) = self.preview.take() {
            cx.drop_image(p.texture.data, None);
        }
        self.pending = None;
        self.info = None;
        self.inspect = false;
        self.before = false;
        self.split = None;
        self.mask = false;
        self.pick_target = false;
        self.field = None;
        self.drag = None;
        self.entry = entry::Entry::default();
        let mut next = Settings::new(self.size());
        self.settings.strip.release(cx);
        if keep_slices {
            next.strip = std::mem::take(&mut self.settings.strip);
            next.cuts = std::mem::take(&mut self.settings.cuts);
            next.slices = std::mem::take(&mut self.settings.slices);
            next.slice_folder = self.settings.slice_folder.take();
            next.slice_pdf = std::mem::take(&mut self.settings.slice_pdf);
        } else if let Some(layout) = &self.sheet_layout
            && let Some(plan) = layout.slices(self.size())
        {
            next.slices = plan;
            next.strip.active = layout.delays.len() >= 2;
            if !layout.looping {
                next.strip.spec.play = pico::animation::Play::Once;
            }
        }
        if let Some(thumb) = self.settings.grade_thumb.take() {
            cx.drop_image(thumb, None);
        }
        self.settings = next;
        self.enter_tool(if self.tool == Tool::Extract {
            Tool::Key
        } else if self.tool == Tool::Outline {
            Tool::Frame
        } else {
            self.tool
        });
        self.note.clear();
        self.error = false;
        cx.notify();
    }
    fn dominant(&self) -> &[pico::mask::Pin] {
        let (Some(tex), Some(doc)) = (&self.base, &self.doc) else {
            return &[];
        };
        tex.swatches
            .get_or_init(|| pico::colors::dominant(&doc.current.image.pixels))
    }
    fn set_base(&mut self, tex: Texture, cx: &mut Context<Self>) {
        if let Some(prev) = self.base.replace(tex)
            && !self
                .original
                .as_ref()
                .is_some_and(|o| Arc::ptr_eq(&prev.data, &o.data))
        {
            cx.drop_image(prev.data, None)
        }
        self.reset_tools(false, cx);
        self.fit();
    }

    fn update_trim(&mut self, cx: &mut Context<Self>) {
        let full = Rect::full(self.size());
        let selected = self.settings.trim.as_ref().and_then(|t| t.selection());
        self.settings.rect = selected.unwrap_or(full);
        self.settings.ratio = (0, 0);
        self.settings.ratio_choice = RatioChoice::Preset;
        self.changed(cx);
        if selected.is_none() {
            self.message(tr!("未检测到内容，请调低阈值"), true, cx);
        } else if selected == Some(full) {
            self.message(tr!("当前范围已覆盖整张图片"), false, cx)
        }
    }
}

#[cfg(feature = "ui-tests")]
mod fixtures;

fn main() {
    #[cfg(feature = "ui-tests")]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--render-fixtures")) {
        fixtures::render().expect("render fixtures");
        return;
    }
    let paths: Vec<_> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let application = gpui_platform::application();
    let (send, requests) = async_channel::unbounded();
    application.on_open_urls(move |urls| {
        let paths: Vec<_> = urls
            .into_iter()
            .filter_map(|url| url::Url::parse(&url).ok()?.to_file_path().ok())
            .collect();
        if !paths.is_empty() {
            _ = send.try_send(paths);
        }
    });
    application.run(move |cx| {
        #[cfg(target_os = "macos")]
        {
            unsafe extern "C" {
                fn pico_load_app_icon();
            }
            // SAFETY: application.run runs on the main AppKit thread.
            unsafe { pico_load_app_icon() };
        }
        ui::search::pins::init(cx);
        menu::install(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        let first = open_editor(cx, paths, None);
        cx.spawn(async move |cx| {
            first.await?;
            while let Ok(paths) = requests.recv().await {
                cx.update(|cx| {
                    let target = cx
                        .active_window()
                        .into_iter()
                        .chain(cx.windows())
                        .find_map(|w| w.downcast::<Pico>());
                    if let Some(handle) = target
                        && let Ok(app) = handle.read(cx)
                        && app.busy.is_none()
                        && !app.dirty()
                        && app.batch.is_none()
                    {
                        _ = handle.update(cx, |this, window, cx| {
                            this.dropped(&ExternalPaths(paths.into()), window, cx)
                        });
                    } else {
                        windows::new_window(paths, cx);
                    }
                });
            }
            anyhow::Ok(())
        })
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}

fn open_editor(
    cx: &mut App,
    paths: Vec<PathBuf>,
    composite: Option<(String, Source, Texture)>,
) -> Task<anyhow::Result<WindowHandle<Pico>>> {
    let bounds = Bounds::centered(None, size(px(1160.), px(780.)), cx);
    cx.open_window(
        WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some("Pico".into()),
                // A full-size content view retains AppKit window controls and native
                // dragging, while the document title is drawn only by our toolbar.
                appears_transparent: cfg!(target_os = "macos"),
                traffic_light_position: cfg!(target_os = "macos").then(|| point(px(14.), px(18.))),
            }),
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(850.), px(620.))),
            ..Default::default()
        },
        move |window, cx| {
            cx.new(|cx| {
                let mut app = Pico::new(window, cx);
                if let Some((name, source, tex)) = composite {
                    app.doc = Some(Document::generated(name, source));
                    app.set_base_and_original(tex, cx);
                } else if paths.len() > 1 {
                    app.add_batch(paths, cx);
                } else if let Some(path) = paths.into_iter().next() {
                    app.open(path, cx)
                }
                app
            })
        },
    )
}

#[cfg(all(test, feature = "ui-tests"))]
mod ui_tests;
