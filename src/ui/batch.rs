use super::*;
use pico::batch::{Axis, Background, Crop, Output, Placement, Plan};
use pico::collage::{Collage, Layout, Legend, Sheet};
use std::sync::atomic::{AtomicBool, Ordering};
mod book;
mod collection;
mod crop;
mod document;
mod duplicates;
pub(crate) use duplicates::Duplicates;
mod framing;
mod join;
pub(crate) mod motion;
mod naming;
mod number;
mod order;
mod proof;
pub(crate) use proof::View;
mod recipe;
mod scan;
mod size;
use scan::ScanKind;
mod stamp_preview;
mod stitch;
mod watermark;
pub(crate) use number::Number;
pub(crate) use watermark::Watermark;

#[derive(Copy, Clone, PartialEq, Debug, Default)]
pub(crate) enum Mode {
    #[default]
    Convert,
    Join,
    Book,
    Motion,
}

use join::Thumb;
use pico::scan::Correction;

#[derive(Copy, Clone, PartialEq, Debug)]
pub(crate) enum BatchCommand {
    Open,
    Vector,
    FixedCover,
    Add,
    Folders,
    Flatten,
    Back,
    Mode(Mode),
    Motion(motion::Action),
    Book(pico::pdf::Book),
    SinglePdf(pico::pdf::Book),
    Page(usize),
    RevealBook,
    Layout(Layout),
    Legend(Legend),
    Stitch(bool),
    Across(bool),
    Detect,
    Seam(usize),
    Inspect(bool),
    Columns(u32),
    Fill(bool),
    Edge(Option<u32>),
    Gap(u32),
    Round(u8),
    Margin,
    CenterTiles,
    Canvas(Option<Color>),
    Shift(usize, bool),
    Move(usize, usize),
    Reverse,
    Sort,
    Clear,
    Remove(usize),
    Reveal(usize),
    Start,
    Resume,
    CopyErrors,
    Duplicates(Duplicates),
    UseStamp,
    Watermark(Watermark),
    Proof(usize),
    View(View),
    Step(usize),
    ExpandSteps,
    Document,
    Direction,
    Orient(pico::scan::Direction),
    LevelText,
    Paper(Paper),
    Rename,
    Insert(&'static str),
    Fit(Option<Sizing>),
    Matte(Option<Color>),
    SaveRecipe,
    LoadRecipe,
    UnloadRecipe,
    Crop(Option<Placement>),
    RetainVectors,
    CurrentColor,
    WebpLossy(bool),
    Stop,
    Background(Background),
    Side(Option<u32>),
    Axis(Axis),
    Enlarge,
    Density(Option<u16>),
    Format(Format),
    Trace(TraceMode),
    Mono(MonoSource),
    Ink(Color),
    Contour(files::Contour),
    LayerAlpha,
    Quality(u8),
    Png(PngMode),
    ClearHidden,
    Clean(bool),
    PaletteSize(usize),
    Limit(Option<u32>),
    Shrink,
    Trim(Option<bool>),
    TrimVector,
    TrimSample,
}

enum Status {
    Waiting,
    Working,
    Done(Output),
    Failed(String),
}
struct Row {
    delay: Option<u16>,
    offset: Option<(u32, u32)>,
    thumb: Option<Result<Thumb, String>>,
    input: PathBuf,
    folder: Option<pico::batch::folders::Folder>,
    status: Status,
    parked_status: Status,
}
#[derive(Default)]
pub(crate) struct BatchView {
    pub(super) options_scroll: ScrollHandle,
    rows: Vec<Row>,
    mode: Mode,
    motion: motion::State,
    book: pico::pdf::Book,
    correction: Correction,
    cached_correction: Correction,
    book_path: Option<PathBuf>,
    book_page: Option<(PathBuf, Result<Thumb, String>)>,
    page: usize,
    design: Collage,
    framing: framing::Framing,
    other_width: Option<u32>,
    scroll: stitch::ScrollShots,
    cancel: Arc<AtomicBool>,
    current: usize,
    plan: Plan,
    clean: bool,
    parked_dir: Option<PathBuf>,
    loaded: Option<Box<recipe::Loaded>>,
    custom: Option<Background>,
    stamp: Option<pico::stamp::Stamp>,
    use_stamp: bool,
    pub(crate) watermark_open: bool,
    own_watermark: bool,
    mark_preview: stamp_preview::Live,
    steps: Vec<proof::Choice>,
    show_steps: bool,
    document_open: bool,
    direction_open: bool,
    names: naming::Names,
    proof: Option<proof::Proof>,
    review: Option<duplicates::Review>,
    undo_duplicates: Option<duplicates::Removed>,
    scanning: Option<ScanKind>,
    flatten: bool,
    sizing: Option<Sizing>,
    crop: Option<(Rect, (u32, u32))>,
    running: bool,
    stop: bool,
    dir: Option<PathBuf>,
    message: String,
}

impl BatchView {
    fn append(
        &mut self,
        paths: impl IntoIterator<Item = (PathBuf, Option<pico::batch::folders::Folder>)>,
    ) {
        if self.running {
            return;
        }
        self.motion.stop();
        let mut known: std::collections::HashMap<_, _> = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, r)| (r.input.clone(), i))
            .collect();
        for (path, folder) in paths {
            if let Some(&i) = known.get(&path) {
                if self.rows[i].folder.is_none() {
                    self.rows[i].folder = folder;
                }
            } else {
                known.insert(path.clone(), self.rows.len());
                self.undo_duplicates = None;
                self.scroll.reset();
                self.rows.push(Row {
                    input: path,
                    delay: None,
                    offset: None,
                    folder,
                    thumb: None,
                    status: Status::Waiting,
                    parked_status: Status::Waiting,
                })
            }
        }
        self.message.clear();
    }
    fn finished(&self) -> (usize, usize) {
        let ok = self
            .rows
            .iter()
            .filter(|r| matches!(r.status, Status::Done(_)))
            .count();
        let failed = self
            .rows
            .iter()
            .filter(|r| matches!(r.status, Status::Failed(_)))
            .count();
        (ok, failed)
    }
}

impl Pico {
    pub(crate) fn add_batch(&mut self, paths: Vec<PathBuf>, cx: &mut Cx) {
        if self.batch.is_none() {
            let custom = self.pending.as_ref().and_then(Background::capture);
            let mut state = self.parked_batch.take().unwrap_or_else(|| BatchView {
                plan: Plan {
                    export: self.export,
                    ..Default::default()
                },
                ..Default::default()
            });
            if state.loaded.is_none() {
                if state.plan.background.parameters().is_some() {
                    state.plan.background = custom.unwrap_or_default();
                }
                let sample_fit = match self.pending.as_ref() {
                    Some(Edit::Fit(z)) => Some(*z),
                    Some(Edit::CropTo { size, .. }) => Some(Sizing {
                        mode: SizeMode::Cover,
                        ..Sizing::new(*size)
                    }),
                    _ => None,
                };
                if let Some(z) = sample_fit {
                    state.sizing = Some(z);
                    state.plan.fit = Some(z);
                }
                let template = match self.pending {
                    Some(Edit::Crop(rect) | Edit::VectorCrop(rect) | Edit::CropTo { rect, .. }) => {
                        Some((rect, self.size()))
                    }
                    _ => None,
                };
                if state.crop != template {
                    state.plan.crop = None;
                }
                state.crop = template;
                if let Some(p) = self.settings.print
                    && (sample_fit.is_some() || matches!(self.pending, Some(Edit::Sheet(_))))
                {
                    state.plan.export.dpi = Some(p.dpi)
                }
                state.custom = custom;
                if let Some(Edit::Stamp(stamp)) = self.pending.as_ref()
                    && stamp.width_px.is_none()
                {
                    state.stamp = Some(stamp.clone());
                    state.own_watermark = false;
                    state.use_stamp = true;
                } else if !state.own_watermark {
                    state.stamp = None;
                    state.use_stamp = false;
                }
                state.collect_steps(self.doc.as_ref(), self.pending.as_ref());
            }
            self.entry.blur();
            std::mem::swap(&mut self.entry, &mut state.names.parked);
            self.batch = Some(state);
            self.drag = None;
        }
        if self
            .batch
            .as_ref()
            .is_some_and(|s| s.running || s.review.is_some())
        {
            return;
        }
        if let Some(state) = &mut self.batch {
            state.close_proof(cx)
        }
        if paths.is_empty() {
            self.start_thumbnails(cx);
        } else {
            self.job(
                tr!("正在添加图片"),
                move || Ok(pico::batch::expand(paths)),
                |app, inputs, cx| {
                    let Some(state) = &mut app.batch else { return };
                    let before = state.rows.len();
                    let empty = inputs.files.is_empty();
                    state.append(inputs.files.into_iter().map(|input| (input, None)));
                    if let Some(error) = inputs.errors.first() {
                        state.message = trf!("有 {} 项无法读取 · {error}", inputs.errors.len());
                    } else if empty {
                        state.message = tr!("文件夹中未找到支持的图片").into();
                    } else if state.rows.len() == before {
                        state.message = tr!("所选图片已在列表中").into();
                    }
                    app.start_thumbnails(cx);
                },
                cx,
            )
        }
        cx.notify();
    }
    pub(crate) fn batch_command(&mut self, cmd: BatchCommand, cx: &mut Cx) {
        use BatchCommand as B;
        if matches!(cmd, B::Vector | B::FixedCover)
            && self.batch.is_none()
            && let Some(op) = &self.pending
            && matches!(
                (cmd, op),
                (B::Vector, Edit::Repaint(_))
                    | (B::FixedCover, Edit::Regions(_, Paint::Cover(Some(_))))
            )
            && let Some(step) = pico::batch::Adjustment::capture(op, self.size())
        {
            self.add_batch(vec![], cx);
            self.batch_command(B::Clean(false), cx);
            if let Some(state) = self.batch.as_mut() {
                state.load_step(step, &mut self.entry)
            }
            return;
        }
        if self.batch.is_none() && matches!(cmd, B::Trim(Some(_)) | B::TrimSample) {
            let margins = if let B::Trim(Some(solid)) = cmd {
                pico::batch::Margins {
                    solid,
                    ..Default::default()
                }
            } else if let Some(t) = &self.settings.trim {
                let mut m = pico::batch::Margins {
                    solid: t.color.is_some(),
                    margin: t.margin,
                    vector_clip: self.settings.vector_crop,
                    ..Default::default()
                };
                if m.solid {
                    m.tolerance = t.threshold
                } else {
                    m.alpha = t.threshold
                }
                m
            } else {
                return;
            };
            self.add_batch(vec![], cx);
            self.batch_command(B::Clean(false), cx);
            if let Some(state) = self.batch.as_mut() {
                state.plan.crop = None;
                state.plan.trim = true;
                state.plan.margins = margins;
                state.options_scroll.set_offset(Point::default());
            }
            return;
        }
        if cmd == B::Open
            || self.batch.is_none() && matches!(cmd, B::Folders | B::Mode(_) | B::Clean(_))
        {
            self.add_batch(vec![], cx);
            if cmd == B::Open {
                return;
            }
        }
        let Some(state) = &mut self.batch else { return };
        cx.notify();
        if state.running {
            if cmd == B::Stop || cmd == B::Back {
                state.stop = true;
                state.cancel.store(true, Ordering::Relaxed);
            }
            return;
        }
        if let B::Duplicates(action) = cmd {
            if state.mode == Mode::Convert && state.proof.is_none() {
                self.duplicates(action, cx)
            }
            return;
        }
        if state.review.is_some() {
            if cmd == B::Back {
                state.review = None
            }
            return;
        }
        if state.watermark_open
            && matches!(cmd, B::Back | B::Rename | B::Mode(_) | B::Clean(_))
            && state.proof.is_none()
        {
            state.close_watermark(&mut self.entry);
            if cmd == B::Back {
                return;
            }
        }
        if matches!(
            cmd,
            B::Clear | B::Remove(_) | B::Sort | B::Reverse | B::Move(..) | B::Shift(..)
        ) {
            state.undo_duplicates = None;
        }
        if let B::Motion(action) = cmd {
            if state.mode == Mode::Motion {
                state.motion_action(action, cx);
                if state.motion.paused() {
                    self.start_thumbnails(cx);
                }
            }
            return;
        }
        state.motion.stop();
        if matches!(cmd, B::Clean(_)) {
            state.mode = Mode::Convert;
        }
        if let B::View(mode) = cmd {
            if let Some(proof) = &mut state.proof
                && proof.original.is_some()
            {
                proof.mode = mode;
            }
            return;
        }
        if state.proof.is_some() && !matches!(cmd, B::Proof(_)) {
            state.close_proof(cx);
            if cmd == B::Back {
                return;
            }
        }
        if matches!(cmd, B::Clear | B::Remove(_) | B::Reverse | B::Sort) {
            state.scroll.reset();
            state.message.clear();
        }
        match cmd {
            B::Stitch(on) => {
                state.scroll.enabled = on;
                state.set_layout(if on {
                    state.scroll.spec.layout()
                } else {
                    Layout::Vertical
                });
                state.message.clear();
                self.start_thumbnails(cx)
            }
            B::Across(horizontal) => {
                if state.scroll.spec.horizontal != horizontal {
                    state.scroll.reset();
                    state.scroll.spec = pico::stitch::Stitch {
                        horizontal,
                        ..Default::default()
                    };
                    state.set_layout(state.scroll.spec.layout());
                    state.message.clear();
                }
            }
            B::Detect => self.detect_seams(cx),
            B::SaveRecipe => self.save_recipe(cx),
            B::LoadRecipe => self.load_recipe(cx),
            B::UnloadRecipe => state.unload(&mut self.entry),
            B::Seam(i) => {
                state.scroll.seam = i.min(state.rows.len().saturating_sub(2));
                self.start_thumbnails(cx);
            }
            B::Inspect(on) => {
                state.scroll.inspect = on;
                self.start_thumbnails(cx)
            }
            B::View(_) => (),
            B::Proof(i) => self.proof(i, cx),
            B::Clean(on) if state.clean != on => {
                // Each output mode can have an unfinished run. Move the
                // result together with its source row during reordering.
                state.clean = on;
                state.message.clear();
                state.options_scroll.set_offset(Point::default());
                std::mem::swap(&mut state.dir, &mut state.parked_dir);
                for row in &mut state.rows {
                    std::mem::swap(&mut row.status, &mut row.parked_status)
                }
            }
            B::Direction => state.direction_open = !state.direction_open,
            B::Orient(direction) => {
                state.message.clear();
                if state.mode == Mode::Book {
                    state.correction.direction = direction;
                    self.start_thumbnails(cx)
                } else {
                    state.plan.direction = direction;
                }
            }
            B::Document => state.document_open = !state.document_open,
            B::LevelText | B::Paper(_) if state.mode == Mode::Book => {
                if let B::Paper(mode) = cmd {
                    state.correction.scan.mode = mode;
                } else {
                    state.correction.level_text = !state.correction.level_text;
                }
                state.message.clear();
                self.start_thumbnails(cx);
            }
            B::LevelText => state.plan.level_text = !state.plan.level_text,
            B::Paper(mode) => state.plan.scan.mode = mode,
            B::ExpandSteps => state.show_steps = !state.show_steps,
            B::Step(i) => {
                if let Some(op) = state.steps.get_mut(i) {
                    op.enabled = !op.enabled;
                }
            }
            B::Rename => {
                state.options_scroll.set_offset(Point::default());
                state.names.custom = !state.names.custom;
                state.message.clear();
                if state.names.custom {
                    self.entry.load(&state.names.config.pattern);
                    self.entry.active = true;
                }
            }
            B::Insert(token) => {
                self.entry.insert(token);
                state.names.config.pattern.clone_from(&self.entry.text);
                state.message.clear();
            }
            B::Back => {
                if state.loaded.as_ref().is_some_and(|v| v.temporary) {
                    state.unload(&mut self.entry);
                }
                self.entry.blur();
                std::mem::swap(&mut self.entry, &mut state.names.parked);
                self.parked_batch = self.batch.take()
            }
            B::Page(i) => {
                state.page = i.min(state.rows.len().saturating_sub(1));
                self.start_thumbnails(cx);
            }
            B::SinglePdf(b) => state.plan.export.pdf = b,
            B::Density(dpi) => state.plan.export.dpi = dpi,
            B::Book(cfg) => {
                state.book = cfg;
                state.message.clear()
            }
            B::RevealBook => {
                if let Some(path) = &state.book_path {
                    cx.reveal_path(path);
                }
            }
            B::Mode(mode) => {
                state.options_scroll.set_offset(Point::default());
                state.mode = mode;
                state.message.clear();
                self.start_thumbnails(cx);
            }
            B::Layout(l) => {
                state.scroll.enabled = false;
                state.set_layout(l);
                state.message.clear()
            }
            B::Columns(n) => state.design.columns = n,
            B::Fill(f) => state.design.fill = f,
            B::Legend(l) => state.design.legend = l,
            B::Edge(e) => state.design.edge = e,
            B::Gap(g) => state.design.gap = g,
            B::Round(p) => state.design.rounding = p.min(50),
            B::CenterTiles => state.rows.iter_mut().for_each(|r| r.offset = None),
            B::Margin => state.design.margin = !state.design.margin,
            B::Canvas(c) => state.design.background = c,
            B::Shift(i, down) => {
                let j = if down {
                    i.saturating_add(1)
                } else {
                    i.saturating_sub(1)
                };
                state.reorder(i, j);
                self.start_thumbnails(cx);
            }
            B::Move(from, to) => {
                state.reorder(from, to);
                self.start_thumbnails(cx);
            }
            B::Sort => {
                let current = state.rows.get(state.page).map(|r| r.input.clone());
                state
                    .rows
                    .sort_by(|a, b| pico::batch::name_order(&a.input, &b.input));
                if let Some(path) = current {
                    state.page = state.rows.iter().position(|r| r.input == path).unwrap_or(0)
                }
                self.start_thumbnails(cx)
            }
            B::CopyErrors => {
                let lines = state
                    .rows
                    .iter()
                    .filter_map(|r| {
                        let Status::Failed(message) = &r.status else {
                            return None;
                        };
                        Some(format!("{}  ·  {message}", r.input.display()))
                    })
                    .collect::<Vec<_>>();
                if !lines.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(lines.join("\n")));
                    state.message = trf!("已复制 {} 条失败原因", lines.len());
                }
            }
            B::Resume => {
                if let Some(dir) = state.dir.clone() {
                    self.run_batch(dir, true, cx)
                }
            }
            B::Reverse => {
                state.rows.reverse();
                state.page = state.rows.len().saturating_sub(state.page + 1);
                self.start_thumbnails(cx);
            }
            B::Start if matches!(state.mode, Mode::Book | Mode::Motion) => {
                self.choose_collection(cx)
            }
            B::Start if state.mode == Mode::Join => self.run_join(cx),
            B::Clear => {
                state.dir = None;
                state.parked_dir = None;
                state.page = 0;
                if let Some((_, Ok(thumb))) = state.scroll.other.take() {
                    thumb.release(cx);
                }
                if let Some((_, Ok(thumb))) = state.book_page.take() {
                    thumb.release(cx);
                }
                for row in state.rows.drain(..) {
                    row.release(cx)
                }
                state.message.clear()
            }
            B::Remove(i) => {
                if i < state.rows.len() {
                    let removed = state.rows.remove(i);
                    for cached in [&mut state.book_page, &mut state.scroll.other] {
                        if cached
                            .as_ref()
                            .is_some_and(|(path, _)| *path == removed.input)
                            && let Some((_, Ok(t))) = cached.take()
                        {
                            t.release(cx)
                        }
                    }
                    removed.release(cx);
                    if state.page > i {
                        state.page -= 1;
                    }
                    state.page = state.page.min(state.rows.len().saturating_sub(1));
                    state.message.clear();
                    if state.rows.is_empty() {
                        state.dir = None;
                        state.parked_dir = None;
                    }
                    self.start_thumbnails(cx);
                    return;
                }
                state.message.clear()
            }
            B::Reveal(i) => {
                if let Some(row) = state.rows.get(i) {
                    cx.reveal_path(if let Status::Done(o) = &row.status {
                        &o.path
                    } else {
                        &row.input
                    })
                }
            }
            B::Background(b) => state.plan.background = b,
            B::Mono(source) => state.plan.export.trace.source = source,
            B::Ink(c) => state.plan.export.trace.ink = c,
            B::LayerAlpha => state.plan.export.trace.layered = !state.plan.export.trace.layered,
            B::Contour(m) => state.plan.export.trace.contour = m,
            B::Trace(mode) => state.plan.export.trace.mode = mode,
            B::Format(f) => {
                state.plan.export.format = f;
                state.plan.export.icon_set = true
            }
            B::Axis(axis) => state.plan.axis = axis,
            B::Enlarge => state.plan.enlarge = !state.plan.enlarge,
            B::Side(max) => state.plan.max_side = max,
            B::ClearHidden => state.plan.export.clear_hidden = !state.plan.export.clear_hidden,
            B::Png(mode) => state.plan.export.png = mode,
            B::PaletteSize(n) => state.plan.export.palette_size = n,
            B::CurrentColor => state.plan.export.current_color = !state.plan.export.current_color,
            B::RetainVectors => {
                state.plan.export.retain_vectors = !state.plan.export.retain_vectors
            }
            B::WebpLossy(on) => state.plan.export.lossy_webp = on,
            B::Quality(q) => state.plan.export.quality = q,
            B::Shrink => state.plan.export.toggle_shrink(),
            B::Limit(kib) => state.plan.export.set_limit(kib),
            B::Crop(mode) => {
                state.plan.crop = state.crop.zip(mode).map(|((rect, template), mode)| Crop {
                    rect,
                    template,
                    mode,
                });
            }
            B::Fit(next) => {
                if next.is_none() {
                    state.sizing = state.plan.fit.or(state.sizing);
                }
                state.plan.fit = next;
                state.message.clear();
            }
            B::Matte(color) => state.plan.matte = color,
            B::UseStamp => {
                state.use_stamp = !state.use_stamp;
                state.message.clear();
            }
            B::Watermark(w) => self.watermark(w, cx),
            B::TrimSample => (),
            B::Trim(solid) => {
                if let Some(solid) = solid {
                    state.plan.margins.solid = solid;
                }
                state.plan.trim = solid.is_some();
            }
            B::TrimVector => state.plan.margins.vector_clip = !state.plan.margins.vector_clip,
            B::Flatten => {
                state.flatten = !state.flatten;
                state.message.clear();
            }
            B::Add | B::Start | B::Folders => {
                let add = cmd != B::Start;
                let recursive = cmd == B::Folders;
                if recursive {
                    state.mode = Mode::Convert;
                }
                if !add && state.rows.is_empty() {
                    state.message = tr!("请先添加图片").into();
                    return;
                }
                if !add && !state.valid_output() {
                    return;
                }
                let dialog = cx.prompt_for_paths(PathPromptOptions {
                    files: add && !recursive,
                    directories: true,
                    multiple: add,
                    prompt: Some(
                        if recursive {
                            tr!("添加文件夹及子目录")
                        } else if add {
                            tr!("添加图片")
                        } else {
                            tr!("选择输出文件夹")
                        }
                        .into(),
                    ),
                });
                self.busy = Some(tr!("选择路径"));
                cx.spawn(async move |this, cx| {
                    let result = dialog.await;
                    _ = this.update(cx, |app, cx| {
                        app.busy = None;
                        cx.notify();
                        let Some(state) = &mut app.batch else { return };
                        match result {
                            Ok(Ok(Some(paths))) if recursive => app.add_folders(paths, cx),
                            Ok(Ok(Some(paths))) if add => app.add_batch(paths, cx),
                            Ok(Ok(Some(paths))) => {
                                if let Some(dir) = paths.into_iter().next() {
                                    app.run_batch(dir, false, cx)
                                }
                            }
                            Ok(Err(e)) => state.message = e.to_string(),
                            _ => {}
                        }
                    });
                })
                .detach()
            }
            _ => {}
        }
    }

    pub(crate) fn run_batch(&mut self, dir: PathBuf, resume: bool, cx: &mut Cx) {
        let Some(state) = &mut self.batch else { return };
        if !state.valid_output() {
            cx.notify();
            return;
        }
        self.entry.blur();
        state.undo_duplicates = None;
        let naming = Arc::new(state.names.current());
        state.stop = false;
        state.running = true;
        state.message.clear();
        state.dir = Some(dir.clone());
        let plan = state.plan;
        let clean = state.clean;
        let edits = Arc::new(state.enabled_steps());
        let stamp = state
            .stamp
            .as_ref()
            .filter(|_| !clean && state.use_stamp)
            .cloned();
        let mut queue = Vec::new();
        for (i, row) in state.rows.iter_mut().enumerate() {
            if resume && matches!(row.status, Status::Done(_)) {
                continue;
            }
            row.status = Status::Waiting;
            if row.thumb.as_ref().is_some_and(Result::is_err) {
                row.thumb = None;
            }
            queue.push(i);
        }
        let len = state.rows.len();
        self.start_thumbnails(cx);
        cx.spawn(async move |this, cx| {
            let stamp = cx
                .background_spawn(async move {
                    std::panic::catch_unwind(|| stamp.map(pico::stamp::Stamp::prepared).transpose())
                        .unwrap_or_else(|_| Err(anyhow::anyhow!(tr!("水印渲染失败"))))
                })
                .await;
            let stamp = match stamp {
                Ok(value) => value,
                Err(err) => {
                    _ = this.update(cx, |app, cx| {
                        if let Some(state) = &mut app.batch {
                            state.running = false;
                            state.message = err.to_string();
                            cx.notify()
                        }
                    });
                    return;
                }
            };
            for i in queue {
                let Ok(Some((input, folder))) = this.update(cx, |app, cx| {
                    let s = app.batch.as_mut()?;
                    if s.stop {
                        return None;
                    }
                    let row = s.rows.get_mut(i)?;
                    row.status = Status::Working;
                    cx.notify();
                    Some((row.input.clone(), row.folder.clone().filter(|_| !s.flatten)))
                }) else {
                    break;
                };
                let output = dir.clone();
                let naming = naming.clone();
                let edits = edits.clone();
                let stamp = stamp.clone();
                let status = cx
                    .background_spawn(async move {
                        match std::panic::catch_unwind(|| {
                            let output = if let Some(folder) = folder {
                                folder.prepare(&output)?
                            } else {
                                output
                            };
                            if clean {
                                pico::batch::clean_named(&input, &output, &naming, i)
                            } else {
                                plan.run_named(&input, &output, &edits, stamp.as_ref(), &naming, i)
                            }
                        }) {
                            Ok(Ok(done)) => Status::Done(done),
                            Ok(Err(err)) => Status::Failed(format!("{err:#}")),
                            Err(_) => Status::Failed(tr!("处理失败").into()),
                        }
                    })
                    .await;
                if this
                    .update(cx, |app, cx| {
                        if let Some(s) = &mut app.batch {
                            s.rows[i].status = status;
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
            _ = this.update(cx, |app, cx| {
                if let Some(s) = &mut app.batch {
                    s.running = false;
                    let (ok, bad) = s.finished();
                    let prefix = if s.stop && ok + bad < len {
                        tr!("已停止")
                    } else {
                        tr!("已完成")
                    };
                    s.message = trf!("{prefix}   成功 {ok} 张，失败 {bad} 张");
                    if clean && ok > 0 {
                        let removed: usize = s
                            .rows
                            .iter()
                            .filter_map(|r| {
                                if let Status::Done(out) = &r.status {
                                    out.removed
                                } else {
                                    None
                                }
                            })
                            .sum();
                        s.message.push_str(&trf!(" · 减少 {removed} 字节"));
                    }
                }
                cx.notify()
            });
        })
        .detach()
    }
}

impl BatchView {
    pub(super) fn render(&self, editor: &Pico, header: Div, cx: &mut Cx) -> Div {
        use Number as N;
        let field = |label, n, cx: &mut Cx| editor.batch_number(label, n, cx);
        use BatchCommand as B;
        if let Some(review) = &self.review {
            return review.view(self, header, cx);
        }
        if let Some(view) = &self.proof {
            return view.view(self.rows.len(), header, cx);
        }
        if self.mode != Mode::Convert {
            return self.render_join(editor, header, cx);
        }
        let running = self.running;
        let tab = |t: &'static str, c: B, on: bool| (t, A::Batch(c), on);
        let cfg = self.plan.export;
        let mut backgrounds = vec![
            tab(
                tr!("保留"),
                B::Background(Background::Keep),
                self.plan.background == Background::Keep,
            ),
            tab(
                tr!("底色抠图"),
                B::Background(Background::Auto),
                self.plan.background == Background::Auto,
            ),
        ];
        #[cfg(target_os = "macos")]
        backgrounds.push(tab(
            tr!("主体抠图"),
            B::Background(Background::Subject),
            self.plan.background == Background::Subject,
        ));
        if let Some(option) = self.custom
            && let Some(k) = option.parameters()
        {
            backgrounds.push(tab(
                if k.defocus.is_some() {
                    tr!("背景调整")
                } else if k.gradient.is_some() {
                    tr!("渐变换色")
                } else if k.target.is_none() {
                    tr!("当前抠图")
                } else {
                    tr!("当前换色")
                },
                B::Background(option),
                self.plan.background == option,
            ))
        }
        let (done, failed) = self.finished();
        let count = self.rows.len();
        let can_resume = self.dir.is_some() && done < count;
        let status = if self.scanning == Some(ScanKind::Folders) {
            if self.stop {
                tr!("正在取消导入").into()
            } else {
                trf!("正在扫描文件夹 · 已找到 {} 张图片", self.current)
            }
        } else if self.scanning.is_some() {
            format!(
                "{}   {} / {count}",
                if self.stop {
                    tr!("正在停止")
                } else if self.scanning == Some(ScanKind::Similar) {
                    tr!("正在查找相似图片")
                } else {
                    tr!("正在检查重复文件")
                },
                self.current
            )
        } else if running {
            format!(
                "{}   {} / {count}",
                if self.stop {
                    tr!("正在停止")
                } else {
                    tr!("处理中")
                },
                done + failed
            )
        } else if !self.message.is_empty() {
            self.message.clone()
        } else {
            String::new()
        };
        let list = if self.watermark_open && count > 0 {
            self.stamp_preview(cx)
        } else {
            col()
                .flex_1()
                .min_w_0()
                .h_full()
                .child(
                    row()
                        .px(px(20.))
                        .h(px(56.))
                        .flex_none()
                        .child(label(trf!("共 {count} 张图片")))
                        .child(spacer())
                        .when(count > 1, |d| {
                            d.child(text_button(A::Batch(B::Sort), tr!("按名称"), cx))
                                .child(text_button(A::Batch(B::Reverse), tr!("倒序"), cx))
                        })
                        .when(count > 0, |d| {
                            d.child(text_button(A::Batch(B::Clear), tr!("清空"), cx))
                                .child(separator())
                        })
                        .child(border_button(A::Batch(B::Add), tr!("添加图片…"), cx).px(px(7.)))
                        .child(div().w(px(5.)))
                        .child(
                            border_button(A::Batch(B::Folders), tr!("含子目录…"), cx)
                                .px(px(7.))
                                .tooltip(|_, cx| {
                                    cx.new(|_| Tip(tr!("添加文件夹和所有子目录中的图片").into()))
                                        .into()
                                }),
                        ),
                )
                .child(line())
                .child(
                    col()
                        .flex_1()
                        .min_h_0()
                        .when(count == 0, |d| {
                            d.justify_center()
                                .items_center()
                                .gap(px(10.))
                                .child(
                                    div()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_size(px(18.))
                                        .child(tr!("拖入图片或文件夹")),
                                )
                                .child(hint(if self.clean {
                                    tr!("可混合选择静态 JPEG、PNG 和 WebP")
                                } else {
                                    tr!("可混合选择 SVG 和位图，只读取文件夹当前层级")
                                }))
                        })
                        .when(count > 0, |d| {
                            d.child(
                                uniform_list(
                                    "batch-queue",
                                    count,
                                    cx.processor(|app, range: std::ops::Range<usize>, _, cx| {
                                        let Some(state) = &app.batch else {
                                            return Vec::new();
                                        };
                                        range
                                            .filter_map(|i| state.rows.get(i).map(|r| (i, r)))
                                            .map(|(i, r)| r.item(i, state, cx))
                                            .collect()
                                    }),
                                )
                                .size_full(),
                            )
                        }),
                )
        };
        let list = list.child(line()).child(
            row()
                .h(px(48.))
                .px(px(20.))
                .justify_between()
                .child(status_text(&status))
                .when(
                    !self.watermark_open && !running && self.undo_duplicates.is_some(),
                    |d| {
                        d.child(text_button(
                            A::Batch(B::Duplicates(Duplicates::Undo)),
                            tr!("撤销去重"),
                            cx,
                        ))
                    },
                )
                .when(!self.watermark_open && !running && count > 1, |d| {
                    d.child(text_button(
                        A::Batch(B::Duplicates(Duplicates::Scan)),
                        tr!("检查重复"),
                        cx,
                    ))
                    .child(
                        button(A::Batch(B::Duplicates(Duplicates::Similar)), cx)
                            .aria_label(tr!("查找相似图片"))
                            .child(tr!("查找相似")),
                    )
                })
                .when(failed > 0 && !running, |d| {
                    d.child(text_button(A::Batch(B::CopyErrors), tr!("复制错误"), cx))
                })
                .when(done > 0, |d| {
                    d.child(text_button(A::Reveal, tr!("输出目录"), cx))
                }),
        );
        let options = col()
            .gap(px(11.))
            .flex_none()
            .p(px(20.))
            .when(running, |d| d.opacity(0.65))
            .child(tabs(
                [
                    tab(tr!("转换图片"), B::Clean(false), !self.clean),
                    tab(tr!("仅清理标签"), B::Clean(true), self.clean),
                ],
                cx,
            ))
            .when(self.rows.iter().any(|r| r.folder.is_some()), |d| {
                d.child(check(
                    tr!("导出时保留文件夹结构"),
                    A::Batch(B::Flatten),
                    !self.flatten,
                    cx,
                ))
            })
            .when_some(self.loaded.as_ref().filter(|_| !self.clean), |d, loaded| {
                let name = loaded.name.clone();
                d.child(
                    row()
                        .gap(px(6.))
                        .child(
                            div()
                                .id("preset-name")
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_ellipsis_middle()
                                .child(name.clone())
                                .tooltip(move |_, cx| cx.new(|_| Tip(name.clone().into())).into()),
                        )
                        .child(
                            border_button(A::Batch(B::UnloadRecipe), tr!("退出方案"), cx)
                                .flex_none(),
                        ),
                )
            })
            .child(check(
                tr!("自定义文件名"),
                A::Batch(B::Rename),
                self.names.custom,
                cx,
            ))
            .when(self.names.custom && !self.watermark_open, |d| {
                d.child(self.name_options(editor, cx))
            })
            .child(line());
        let options = if self.watermark_open {
            self.watermark_panel(editor, cx)
        } else if self.clean {
            options
                .gap(px(13.))
                .child(label(tr!("另存原图副本")))
                .when(
                    self.steps
                        .iter()
                        .any(|s| s.enabled && s.edit.cover().is_some()),
                    |d| {
                        d.child(
                            hint(tr!(
                                "此模式不会遮盖内容。要应用定点遮盖，请切回「转换图片」。"
                            ))
                            .text_color(rgb(theme::red())),
                        )
                    },
                )
                .child(hint(tr!(
                    "支持静态 JPEG、PNG 和 WebP。按原格式保存，直接复制压缩的图像数据。"
                )))
                .child(line())
                .child(label(tr!("移除")))
                .child(hint(tr!(
                    "常见 EXIF 拍摄和定位标签、XMP、备注与内嵌缩略图。"
                )))
                .child(label(tr!("保留")))
                .child(hint(tr!(
                    "画面内容、必要的方向和 ICC 色彩配置。文件名和画面仍可能含有个人信息。"
                )))
                .child(line())
                .child(
                    hint(tr!("仅读取磁盘原图，不包含打码、水印或其他编辑。"))
                        .text_color(rgb(theme::text())),
                )
                .when(!self.names.custom, |d| {
                    d.child(hint(tr!("另存为「原名-Pico」，重名自动编号。")))
                })
        } else {
            options
                .when(!self.steps.is_empty(), |d| d.child(self.steps_panel(cx)))
                .when_some(self.crop, |d, (r, size)| {
                    d.child(self.crop_options(r, size, cx)).child(line())
                })
                .child(self.document_panel(editor, cx))
                .child(line())
                .child(label(tr!("自动裁边")))
                .child(radios(
                    [
                        (tr!("关闭"), None),
                        (tr!("透明边缘"), Some(false)),
                        (tr!("纯色边缘"), Some(true)),
                    ]
                    .map(|(title, mode)| {
                        tab(
                            title,
                            B::Trim(mode),
                            self.plan.trim.then_some(self.plan.margins.solid) == mode,
                        )
                    }),
                    cx,
                ))
                .when(self.plan.trim, |d| {
                    let m = self.plan.margins;
                    d.child(if m.solid {
                        field(tr!("颜色容差"), N::TrimColor, cx)
                    } else {
                        field(tr!("透明阈值"), N::TrimAlpha, cx)
                    })
                    .child(field(tr!("保留边距 · px"), N::TrimMargin, cx))
                    .child(hint(if m.solid {
                        tr!("逐张取边缘色。底色不明或裁后空白时跳过。")
                    } else {
                        tr!("先处理背景，再裁边、缩放。全透明图会跳过。")
                    }))
                    .when(cfg.format.is_svg() && cfg.retain_vectors, |d| {
                        d.child(crate::ui::crop::clip_option(
                            A::Batch(B::TrimVector),
                            m.vector_clip,
                            cx,
                        ))
                    })
                })
                .child(line())
                .child(self.watermark_summary(cx))
                .child(line())
                .child(super::export::format_picker(
                    cfg.format,
                    |f| A::Batch(B::Format(f)),
                    cx,
                ))
                .when(cfg.format.is_svg(), |d| {
                    let compressed = cfg.format == Format::Svgz;
                    d.child(check(
                        tr!("压缩为 SVGZ"),
                        A::Batch(B::Format(if compressed {
                            Format::Svg
                        } else {
                            Format::Svgz
                        })),
                        compressed,
                        cx,
                    ))
                    .child(check(
                        tr!("优先保留原 SVG 矢量"),
                        A::Batch(B::RetainVectors),
                        cfg.retain_vectors,
                        cx,
                    ))
                    .when(
                        cfg.retain_vectors || cfg.trace.mode == TraceMode::Mono,
                        |d| {
                            d.child(check(
                                tr!("跟随文字颜色"),
                                A::Batch(B::CurrentColor),
                                cfg.current_color,
                                cx,
                            ))
                            .when(cfg.current_color, |d| {
                                d.child(hint(tr!("保留的矢量图和单色描摹将使用 currentColor。")))
                            })
                        },
                    )
                    .child(hint(tr!("位图描摹方式")))
                    .child(tabs(
                        [
                            (tr!("彩色"), TraceMode::Color),
                            (tr!("单色"), TraceMode::Mono),
                            (tr!("像素原色"), TraceMode::Exact),
                        ]
                        .map(|(t, m)| tab(t, B::Trace(m), cfg.trace.mode == m)),
                        cx,
                    ))
                    .when(cfg.trace.mode == TraceMode::Mono, |d| {
                        d.child(super::export::mono_sources(
                            cfg.trace.source,
                            |v| A::Batch(B::Mono(v)),
                            cx,
                        ))
                        .when(cfg.trace.source != MonoSource::Coverage, |d| {
                            d.child(field(
                                super::export::cutoff(cfg.trace.source),
                                N::Threshold,
                                cx,
                            ))
                        })
                        .when(cfg.trace.source == MonoSource::Coverage, |d| {
                            d.child(hint(tr!("忽略原色，按透明度分层保留半透明区域。")))
                        })
                        .when(!cfg.current_color, |d| {
                            d.child(
                                row()
                                    .gap(px(9.))
                                    .child(
                                        div()
                                            .size(px(22.))
                                            .bg(rgb(number(cfg.trace.ink)))
                                            .rounded(px(4.))
                                            .border_1()
                                            .border_color(rgb(theme::line())),
                                    )
                                    .child(editor.field(tr!("路径色  #"), P::BatchInk, cx)),
                            )
                        })
                    })
                    .when(cfg.trace.mode == TraceMode::Color, |d| {
                        d.child(field(tr!("颜色数量"), N::Colors, cx))
                            .child(check(
                                tr!("分层保留半透明"),
                                A::Batch(B::LayerAlpha),
                                cfg.trace.layered,
                                cx,
                            ))
                            .when(!cfg.trace.layered, |d| {
                                d.child(field(tr!("透明度阈值"), N::TraceAlpha, cx))
                            })
                    })
                    .when(cfg.trace.mode != TraceMode::Exact, |d| {
                        d.child(field(tr!("去除杂点"), N::Speckle, cx)).child(
                            super::export::contours(
                                cfg.trace.contour,
                                |v| A::Batch(B::Contour(v)),
                                cx,
                            ),
                        )
                    })
                })
                .when(cfg.format == Format::Pdf, |d| {
                    d.child(hint(tr!(
                        "每张图片单独生成一份 PDF。要合并多页，请切换到合成 PDF。"
                    )))
                    .child(super::export::pdf_options(
                        cfg.pdf,
                        |b| A::Batch(B::SinglePdf(b)),
                        cx,
                    ))
                })
                .when(cfg.format == Format::Png, |d| {
                    d.child(label(tr!("PNG 压缩")))
                        .child(radios(
                            [
                                (tr!("快速无损"), PngMode::Fast),
                                (tr!("优化无损"), PngMode::Optimize),
                                (tr!("索引色"), PngMode::Indexed),
                            ]
                            .map(|(t, m)| tab(t, B::Png(m), cfg.png == m)),
                            cx,
                        ))
                        .when(cfg.png == PngMode::Indexed, |d| {
                            d.child(field(tr!("颜色上限"), N::Palette, cx)).child(tabs(
                                [
                                    ("16", 16),
                                    ("32", 32),
                                    ("64", 64),
                                    ("128", 128),
                                    ("256", 256),
                                ]
                                .map(|(t, n)| tab(t, B::PaletteSize(n), cfg.palette_size == n)),
                                cx,
                            ))
                        })
                })
                .when(cfg.format == Format::WebP, |d| {
                    d.child(tabs(
                        [
                            tab(tr!("无损"), B::WebpLossy(false), !cfg.lossy_webp),
                            tab(tr!("有损压缩"), B::WebpLossy(true), cfg.lossy_webp),
                        ],
                        cx,
                    ))
                })
                .when(cfg.quality_control(), |d| {
                    d.child(field(
                        if cfg.limit().is_some() {
                            tr!("最高质量 · %")
                        } else {
                            tr!("图像质量 · %")
                        },
                        N::Quality,
                        cx,
                    ))
                    .child(tabs(
                        [("70%", 70), ("80%", 80), ("90%", 90), ("95%", 95)]
                            .map(|(t, q)| tab(t, B::Quality(q), cfg.quality == q)),
                        cx,
                    ))
                })
                .when(cfg.supports_limit(), |d| {
                    d.child(field(tr!("单张上限 · KB"), N::Limit, cx))
                        .when(cfg.format == Format::Png && cfg.limit().is_some(), |d| {
                            d.child(hint(tr!("自动限色至 16 色或所设上限。")))
                        })
                        .child(tabs(
                            [
                                (tr!("不限"), None),
                                ("200 KB", Some(200)),
                                ("500 KB", Some(500)),
                                ("1 MB", Some(1024)),
                            ]
                            .map(|(t, k)| tab(t, B::Limit(k), k == cfg.limit())),
                            cx,
                        ))
                        .when(cfg.limit().is_some(), |d| {
                            d.child(check(
                                tr!("必要时等比缩小"),
                                A::Batch(B::Shrink),
                                cfg.may_shrink(),
                                cx,
                            ))
                        })
                })
                .child(line())
                .when(cfg.supports_cleanup(), |d| {
                    d.child(check(
                        tr!("清除全透明像素的颜色"),
                        A::Batch(B::ClearHidden),
                        cfg.clear_hidden,
                        cx,
                    ))
                })
                .when(cfg.format.supports_density(), |d| {
                    d.child(editor.density_options(cfg, true, cx))
                })
                .child(self.size_options(editor, cx))
                .child(line())
                .child(label(tr!("背景处理")))
                .child(tabs(backgrounds, cx))
                .when(
                    cfg.format.is_svg() || self.plan.background == Background::Vector,
                    |d| {
                        d.child(check(
                            tr!("只去除 SVG 的独立底色"),
                            A::Batch(B::Background(
                                if self.plan.background == Background::Vector {
                                    Background::Keep
                                } else {
                                    Background::Vector
                                },
                            )),
                            self.plan.background == Background::Vector,
                            cx,
                        ))
                        .when(
                            self.plan.background == Background::Vector,
                            |d| {
                                d.child(hint(tr!("保留同色前景。位图或没有独立底色的图片将跳过。")))
                            },
                        )
                    },
                )
                .when(self.plan.background == Background::Auto, |d| {
                    d.child(hint(tr!(
                        "适合纯色和简单渐变。逐张估算底色，无法识别时跳过。"
                    )))
                })
                .map(|d| {
                    #[cfg(target_os = "macos")]
                    let d = d.when(matches!(self.plan.background, Background::Detect(_)), |d| {
                        d.child(hint(tr!(
                            "逐张识别全部主体并套用当前参数，不复用单图编号和笔迹。无法识别时跳过。"
                        )))
                    });
                    #[cfg(target_os = "macos")]
                    let d = d.when(self.plan.background == Background::Subject, |d| {
                        d.child(hint(tr!(
                            "需要 macOS 14 或更高版本。无法识别主体时保留原文件并跳过。"
                        )))
                    });
                    d
                })
                .when_some(
                    self.plan.background.parameters().and_then(|k| k.defocus),
                    |d, v| {
                        d.child(hint(trf!(
                            "虚化 {} · 褪色 {}% · 曝光 {:.1} EV",
                            v.blur,
                            v.desaturate,
                            f32::from(v.ev) / 10.
                        )))
                    },
                )
                .when(cfg.format.uses_matte() && self.plan.matte.is_none(), |d| {
                    d.child(hint(trf!("透明区域将填充为 #{}", controls::hex(cfg.matte))))
                })
                .when(!self.names.custom, |d| {
                    d.child(line())
                        .child(hint(tr!("另存为「原名-Pico」，重名自动编号。")))
                })
        };
        let sidebar = col()
            .w(px(312.))
            .h_full()
            .flex_none()
            .border_l_1()
            .border_color(rgb(theme::line()))
            .child(editor.scroll_panel("batch-options", options, cx))
            .child(line())
            .when(can_resume && !running, |d| {
                d.child(row().px(px(16.)).pt(px(14.)).child(
                    border_button(A::Batch(B::Resume), tr!("在原目录继续未完成项"), cx).flex_1(),
                ))
            })
            .child(row().p(px(16.)).child(if running {
                border_button(
                    A::Batch(B::Stop),
                    if self.scanning == Some(ScanKind::Folders) {
                        tr!("取消导入")
                    } else if self.scanning.is_some() {
                        tr!("停止检查")
                    } else {
                        tr!("完成当前图片后停止")
                    },
                    cx,
                )
                .flex_1()
            } else {
                primary(
                    A::Batch(B::Start),
                    if self.clean {
                        tr!("选择文件夹并另存副本…")
                    } else if self.dir.is_some() {
                        tr!("重新导出全部…")
                    } else {
                        tr!("选择文件夹并导出…")
                    },
                    cx,
                )
                .flex_1()
            }));
        col()
            .size_full()
            .child(
                header
                    .child(text_button(
                        A::Batch(B::Back),
                        if self.watermark_open {
                            tr!("返回设置")
                        } else {
                            tr!("返回编辑器")
                        },
                        cx,
                    ))
                    .child(separator())
                    .child(self.mode_tabs(cx))
                    .when(!self.clean, |d| d.child(self.recipe_bar(cx))),
            )
            .child(row().flex_1().min_h_0().child(list).child(
                if let Some(search) = editor.finder.as_ref().filter(|f| f.fonts.is_some()) {
                    editor.search_panel(search, cx)
                } else {
                    sidebar
                },
            ))
    }
    pub(crate) fn status(&mut self, msg: String) {
        self.message = msg;
    }
    pub(crate) fn active(&self) -> bool {
        self.running
    }
    pub(crate) fn reveal(&self, cx: &mut Cx) {
        if let Some(dir) = &self.dir {
            cx.open_with_system(dir)
        }
    }
}

impl Row {
    fn item(&self, i: usize, state: &BatchView, cx: &mut Cx) -> Stateful<Div> {
        let running = state.running;
        let filename = state.output_label(i, self);
        let filename = match (&self.folder, filename) {
            (Some(dir), Some(name)) => Some(format!("{}  {name}", dir.relative().display())),
            (Some(dir), None) => Some(dir.relative().display().to_string()),
            (None, name) => name,
        };
        use BatchCommand as B;
        let name = self
            .input
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let (result, color) = match &self.status {
            Status::Waiting => match self.thumb.as_ref() {
                Some(Ok(t)) => {
                    let (w, h) = t.size;
                    let src = format!("{w} × {h}");
                    if state.clean {
                        (format!("{src} px"), theme::muted())
                    } else {
                        match state.plan.projected_size(
                            t.size,
                            state.steps.iter().filter(|s| s.enabled).map(|s| &s.edit),
                        ) {
                            Ok(Some((a, b))) if (a, b) != t.size => {
                                (format!("{src} → {a} × {b}"), theme::text())
                            }
                            Ok(_) => (format!("{src} px"), theme::muted()),
                            Err(e) => (format!("{e}"), theme::red()),
                        }
                    }
                }
                Some(Err(_)) => (tr!("未能读取缩略图").into(), theme::red()),
                None => (tr!("等待").into(), theme::muted()),
            },
            Status::Working => (tr!("处理中…").into(), theme::accent()),
            Status::Done(o) => {
                let dim = o
                    .dimensions
                    .map(|(w, h)| format!("{w} × {h}  ·  "))
                    .or_else(|| {
                        o.removed.map(|n| {
                            if n == 0 {
                                tr!("大小未变  ·  ").into()
                            } else {
                                trf!("减少 {n} 字节  ·  ")
                            }
                        })
                    })
                    .unwrap_or_default();
                (
                    format!("{dim}{:.1} KB", o.size as f64 / 1024.),
                    theme::text(),
                )
            }
            Status::Failed(e) => (e.clone(), theme::red()),
        };
        row()
            .w_full()
            .h(px(52.))
            .flex_none()
            .border_b_1()
            .border_color(rgb(theme::line()))
            .px(px(16.))
            .gap(px(12.))
            .child(hint(format!("{:02}", i + 1)))
            .when(i < 32, |d| d.child(self.thumbnail()))
            .when(i >= 32, |d| d.child(div().w(px(39.)).flex_none()))
            .child(
                button(A::Batch(B::Reveal(i)), cx)
                    .aria_label(trf!("在访达中显示 {name}"))
                    .aria_value(result.clone())
                    .flex_1()
                    .min_w_0()
                    .justify_start()
                    .h(px(46.))
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().child(name))
                            .when_some(filename, |d, n| d.child(hint(n).truncate())),
                    ),
            )
            .child(
                div()
                    .id(("queue-detail", i))
                    .max_w(px(245.))
                    .truncate()
                    .text_size(px(12.))
                    .text_color(rgb(color))
                    .child(result.clone())
                    .when(color == theme::red(), |d| {
                        d.tooltip(move |_, cx| cx.new(|_| Tip(result.clone().into())).into())
                    }),
            )
            .when(!running, |d| {
                d.child(text_button(A::Batch(B::Proof(i)), tr!("预览"), cx))
                    .child(text_button(A::Batch(B::Remove(i)), tr!("移除"), cx))
            })
            .map(|d| self.orderable(d, i, running, cx))
    }
}

impl BatchView {
    pub(crate) fn trace_ink(&self) -> Color {
        self.plan.export.trace.ink
    }
}
