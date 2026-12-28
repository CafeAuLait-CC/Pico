//! Route window commands before dispatching individual tool actions.
use super::*;
mod adjustment;
pub(crate) use adjustment::Copied;
mod color;
mod detect;
mod history;
mod paints;
pub(crate) use paints::PaintHistory;
mod placement;
impl Pico {
    pub(super) fn dispatch(&mut self, a: Command, window: &mut Window, cx: &mut Context<Self>) {
        use Command as A;
        if let A::Language(language) = a {
            self.popup = None;
            self.close_search(cx);
            language.activate(cx);
            ui::search::pins::save(cx);
            menu::rebuild(cx);
            cx.refresh_windows();
            return;
        }
        if self.popup.take().is_some() {
            cx.notify();
            if a == A::Reset {
                return;
            }
        }
        if matches!(self.drag, Some(Drag::Tolerance(..))) {
            self.drag = None;
            cx.notify();
        }
        if let A::Theme(mode) = a {
            self.close_search(cx);
            cx.set_global(mode);
            ui::search::pins::save(cx);
            menu::rebuild(cx);
            cx.refresh_windows();
            return;
        }
        if matches!(self.drag, Some(Drag::Lasso | Drag::Marquee(..))) {
            self.drag = None;
            self.settings.loop_points.clear();
            cx.notify();
            if matches!(a, A::Undo | A::Reset) {
                return;
            }
        }
        if self.backdrop_menu && !matches!(a, A::Focus(Param::PreviewColor)) {
            if matches!(a, A::BackdropMenu | A::Reset | A::PreviewOn(_)) {
                self.dismiss_backdrop(cx);
                if !matches!(a, A::PreviewOn(_)) {
                    return;
                }
            } else if self.commit_field(cx) {
                self.dismiss_backdrop(cx)
            } else {
                return;
            }
        }
        if let Some(search) = &mut self.finder {
            if search.fonts.is_some() {
                if let A::FontPick(i) = a {
                    self.close_search(cx);
                    self.pick_font(i, cx);
                    return;
                }
                if matches!(a, A::Reset | A::Find | A::Guide) {
                    self.close_search(cx);
                    return;
                }
            }
            if let A::SearchMode(guide) = a {
                search.guide = guide;
                search.reset();
                cx.notify();
                return;
            }
            if a == A::Guide && !search.guide {
                search.guide = true;
                search.reset();
                cx.notify();
                return;
            }
            self.close_search(cx);
            if matches!(a, A::Find | A::Guide | A::Reset) {
                return;
            }
        }
        if self.qr.is_none()
            && self.batch.is_none()
            && self.tool == Tool::Read
            && self.settings.reading.editing()
            && !matches!(a, A::Read(_) | A::Find | A::Guide)
            && (!self.finish_recognition_edit(a == A::Reset, cx) || a == A::Reset)
        {
            return;
        }
        if !matches!(a, A::Find | A::Guide) {
            self.entry.blur();
        }
        if matches!(a, A::Reset | A::StopExport)
            && let Some(progress) = &self.progress
        {
            progress.cancel();
            cx.notify();
            return;
        }
        if a == A::StopExport {
            return;
        }
        if self.busy.is_some() {
            #[cfg(target_os = "macos")]
            if let Some(p) = &self.pages
                && a == A::Reset
            {
                p.stop();
                cx.notify()
            }
            return;
        }
        if self.field.is_some() && !matches!(a, A::Reset) && !self.commit_field(cx) {
            return;
        }
        if self.busy.is_some() {
            return;
        }
        if a == A::Quit {
            windows::quit(window, cx);
            return;
        }
        if a == A::ClearRecent {
            menu::recent::clear(cx);
            return;
        }
        if let A::Recent(key) = a {
            let Some(path) = menu::recent::lookup(key, cx) else {
                return;
            };
            #[cfg(target_os = "macos")]
            let picker = self.pages.is_some();
            #[cfg(not(target_os = "macos"))]
            let picker = false;
            if self.batch.is_some() || self.blank.is_some() || picker {
                windows::new_window(vec![path], cx);
            } else {
                self.dropped(&ExternalPaths(vec![path].into()), window, cx);
            }
            return;
        }
        if a == A::NewWindow {
            windows::new_window(vec![], cx);
            return;
        }
        #[cfg(target_os = "macos")]
        if self.pages.is_some() {
            self.pages_action(a, window, cx);
            return;
        }
        if a == A::MakeQr && self.batch.is_none() && self.qr.is_none() {
            self.open_qr(cx);
            return;
        }
        if self.qr.is_some() {
            self.qr_action(a, cx);
            return;
        }
        if self.blank.is_some() {
            self.blank_action(a, cx);
            return;
        }
        if a == A::Blank && self.batch.is_none() {
            self.blank = Some(ui::blank::Blank::new(
                self.doc.as_ref().map(|_| self.size()),
            ));
            self.note.clear();
            self.error = false;
            self.drag = None;
            cx.notify();
            return;
        }
        use ui::batch::BatchCommand as B;
        if a == A::Fonts {
            self.choose_font(cx);
            return;
        }
        if let A::Batch(cmd) = a {
            self.batch_command(cmd, cx);
            return;
        }
        if self.proof_command(a, cx) {
            return;
        }
        if let Some(batch) = &self.batch {
            match a {
                A::Focus(
                    param @ (Param::Batch(_)
                    | Param::BatchInk
                    | Param::BatchCanvas
                    | Param::BatchMatte
                    | Param::BatchStamp),
                ) if !batch.active() => {
                    if let Some(b) = self.batch.as_mut()
                        && b.pause_motion()
                    {
                        self.start_thumbnails(cx)
                    }
                    self.field = Some(Field {
                        param,
                        text: self.value_text(param),
                        selected: true,
                    });
                    cx.notify();
                }
                A::Nudge(x, y) => {
                    if let Some(cmd) = batch.turn_page(x + y > 0) {
                        self.batch_command(cmd, cx)
                    }
                }
                A::Reveal => batch.reveal(cx),
                A::Before => self.batch_command(B::Motion(ui::batch::motion::Action::Toggle), cx),
                A::Open => self.batch_command(B::Add, cx),
                A::Reset => self.batch_command(B::Back, cx),
                A::Close if batch.active() => self.batch_command(B::Stop, cx),
                A::Close => {
                    if self.dirty() {
                        self.confirm(a, window, cx)
                    } else {
                        self.run_file(a, window, cx)
                    }
                }
                A::Save | A::Tool(Tool::Export) => self.batch_command(B::Start, cx),
                _ => {}
            }
            return;
        }
        if matches!(a, A::OpenReduced | A::OpenLongPng) {
            self.run_file(a, window, cx);
            return;
        }
        if self.viewer_command(a, cx) {
            return;
        }
        if matches!(a, A::Open | A::Example | A::Paste | A::Close) {
            if a != A::Open && self.dirty() {
                self.confirm(a, window, cx)
            } else {
                self.run_file(a, window, cx)
            }
            return;
        }
        if self.doc.is_none() {
            if a == A::Guide {
                self.find_tool(true, cx);
            }
            return;
        }
        self.note.clear();
        self.error = false;
        cx.notify();
        if self.info.is_some()
            && !matches!(
                a,
                A::Info
                    | A::CleanCopy(_)
                    | A::RevealCopy
                    | A::ShowOriginal
                    | A::CopyPalette
                    | A::ReadAt(_)
                    | A::Zoom(_)
                    | A::Before
                    | A::Split
                    | A::Backdrop
                    | A::VectorView
                    | A::PixelGrid
                    | A::BackdropMenu
                    | A::CustomPreview
                    | A::PreviewOn(_)
                    | A::Focus(Param::PreviewColor)
            )
        {
            self.info = None;
            if matches!(a, A::Reset | A::Apply | A::DismissInfo) {
                return;
            }
        }
        if self.polygon_command(a, cx) {
            return;
        }
        match a {
            A::Filmstrip if self.viewing() => self.toggle_strip(window, cx),
            A::FilmSelect(index) if self.viewing() => self.browse_index(index, window, cx),
            A::Neighbor(forward) => self.browse(Some(forward), window, cx),
            A::RefreshFolder => self.browse(None, window, cx),
            _ => self.editor_command(a, cx),
        }
    }

    pub(crate) fn quick_tool(
        &mut self,
        tool: Tool,
        action: &'static Command,
        cx: &mut Context<Self>,
    ) {
        let tool = if matches!(action, Command::StrokeTool(_)) && self.tool == Tool::Local {
            Tool::Local
        } else {
            tool
        };
        let switch =
            self.tool != tool || self.settings.vector.is_some() || self.settings.pieces.is_some();
        if switch {
            if self.pending.is_some() {
                self.apply(Some(Command::Quick(tool, action)), cx);
                return;
            }
            self.discard(cx);
            self.switch_tool(tool, cx)
        }
        self.inspector_scroll.set_offset(Point::default());
        self.editor_command(*action, cx);
        cx.notify();
    }

    fn editor_command(&mut self, a: Command, cx: &mut Context<Self>) {
        use Command as A;
        let (w, h) = self.size();
        let s = &mut self.settings;
        match a {
            A::Direct(request) => self.direct_preview(request, cx),
            A::Quick(tool, action) => self.quick_tool(tool, action, cx),
            A::Find | A::Guide => self.find_tool(a == A::Guide, cx),
            A::Info => self.toggle_info(cx),
            A::DismissInfo => self.info = None,
            A::Compare(action) => self.compare_action(action, cx),
            A::QuickSave
                if matches!(self.tool, Tool::Variants | Tool::Slices) || s.pieces.is_some() =>
            {
                self.editor_command(A::Save, cx)
            }
            A::Save | A::QuickSave | A::Tool(Tool::Export) if self.tool == Tool::Compare => {
                self.save(a == A::QuickSave, cx)
            }
            A::Apply | A::ReturnToEditor if self.tool == Tool::Compare => {
                self.discard(cx);
                self.enter_tool(self.previous_tool)
            }
            A::CleanCopy(format) => self.clean_copy(format, cx),
            A::RevealCopy => {
                if let Some(path) = self.info.as_ref().and_then(|v| v.cleaned.as_ref()) {
                    cx.reveal_path(path)
                }
            }
            A::ShowOriginal => {
                if let Some(p) = self.doc.as_ref().and_then(|d| d.path.as_ref()) {
                    cx.reveal_path(p)
                }
            }
            A::SourceDpi(n) => {
                self.export.dpi = Some(n);
                if self.tool == Tool::Export {
                    self.changed(cx)
                }
                self.message(trf!("导出 PNG、JPEG 和 TIFF 时将写入 {n} DPI"), false, cx);
            }
            A::Apply | A::ReturnToEditor | A::Tool(Tool::History) if self.tool == Tool::History => {
                self.enter_tool(self.previous_tool)
            }
            A::Reset if self.tool == Tool::History && !self.before && !self.inspect => {
                self.enter_tool(self.previous_tool)
            }
            A::CopyAdjustment(index) => {
                if let Some(op) = self.copy_adjustment(index, cx) {
                    self.message(trf!("已复制{}参数", op.label()), false, cx);
                } else {
                    self.message(tr!("这一步无法复用，可在编辑历史中选择其他调整"), false, cx);
                }
            }
            A::PasteAdjustment => self.paste_adjustment(cx),
            A::Duplicate => self.duplicate(cx),
            A::Jump(i) if self.tool == Tool::History => self.jump(i, cx),
            A::Tool(Tool::Slices) if self.tool == Tool::Crop && self.pending.is_some() => {
                if s.slices.areas.len() >= 400 {
                    self.message(tr!("切片已达 400 张，请先删除部分选区"), true, cx);
                    return;
                }
                let r = s.rect;
                self.discard(cx);
                self.switch_tool(Tool::Slices, cx);
                self.start_cuts(r);
            }
            A::Tool(Tool::Export) if self.tool == Tool::Slices => {
                self.slices_action(ui::slices::SliceCommand::Save, cx)
            }
            A::Apply | A::Save | A::Tool(Tool::Export) if s.pieces.is_some() => {
                self.piece_action(ui::pieces::Action::Save, cx)
            }
            A::Undo | A::Redo if s.pieces.is_some() => {
                self.piece_action(ui::pieces::Action::History(a == A::Redo), cx)
            }
            A::Tool(tool) => {
                if self.tool == tool {
                    return;
                }
                if self.pending.is_some() {
                    self.apply(Some(a), cx);
                    return;
                }
                self.discard(cx);
                self.switch_tool(tool, cx);
            }
            A::Pieces(action) => self.piece_action(action, cx),
            A::Reset if s.pieces.is_some() && !self.before && !self.inspect => {
                self.piece_action(ui::pieces::Action::Close, cx)
            }
            A::Nudge(x, y) if self.tool == Tool::Compare => {
                self.compare_action(ui::compare::Action::Nudge(x, y), cx)
            }
            A::Nudge(x, y) if s.pieces.is_some() => {
                self.piece_action(ui::pieces::Action::Next(x + y > 0), cx)
            }
            A::AlphaOutput(mode) => {
                self.pick_target = false;
                self.mask = false;
                s.alpha.output = mode;
                self.changed(cx)
            }
            A::Matte(c) => {
                self.pick_target = false;
                s.alpha.matte = c;
                if let Some(color) = c {
                    self.set_color(color, cx)
                } else {
                    self.changed(cx)
                }
            }
            A::PasteMask if self.tool == Tool::Alpha => self.paste_mask(cx),
            A::LoadMask => self.choose_mask(cx),
            A::DropMask => {
                s.stencil = None;
                self.mask = false;
                self.changed(cx);
            }
            A::MaskAlpha(alpha) => {
                if let Some(mask) = &mut s.stencil {
                    mask.alpha = alpha;
                }
                self.changed(cx)
            }
            A::MaskInverse => {
                if let Some(mask) = &mut s.stencil {
                    mask.invert = !mask.invert;
                }
                self.changed(cx)
            }
            A::Scrub => {
                s.alpha.clean = !s.alpha.clean;
                self.changed(cx)
            }
            A::ArtMatte(enabled) => {
                if enabled != s.line_art.matte.is_some() {
                    std::mem::swap(&mut s.line_art, &mut s.alternate_art);
                    self.pick_target = false;
                    s.picker = None;
                    if let Some(tint) = s.line_art.tint {
                        s.target = tint;
                    }
                    self.changed(cx);
                }
            }
            A::RemoveShadows => {
                s.line_art.shadow = !s.line_art.shadow;
                self.changed(cx)
            }
            A::TintArt(tint) => {
                self.pick_target = false;
                s.line_art.tint = tint.then_some(s.target);
                self.changed(cx)
            }
            A::Undo | A::Redo if self.tool == Tool::Read && s.reading.has_history() => {
                s.reading.step(a == A::Redo);
                self.note.clear();
                cx.notify();
            }
            A::Copy if self.tool == Tool::Read && s.reading.table.is_some() => {
                self.reading_action(ui::read::ReadCommand::Copy, cx)
            }
            A::Reset
                if self.tool == Tool::Read
                    && s.reading.table.is_some()
                    && !self.before
                    && !self.inspect =>
            {
                self.reading_action(ui::read::ReadCommand::Table(false), cx)
            }
            A::Undo | A::Redo => self.history_step(a == A::Redo, cx),
            A::Restore => self.restore_original(cx),
            A::Reset if self.inspect || self.pick_target => {
                self.inspect = false;
                self.pick_target = false;
            }
            A::Reset if self.before => {
                self.before = false;
                self.split = None;
            }
            A::Reset
                if self.tool == Tool::Region
                    && s.reading.returning.is_some()
                    && self.field.is_none() =>
            {
                self.reading_action(ui::read::ReadCommand::Back, cx)
            }
            A::Reset if self.tool == Tool::Compare => {
                self.discard(cx);
                self.enter_tool(self.previous_tool)
            }
            A::Reset if self.tool == Tool::Variants && self.preview.is_some() => {
                self.fit();
                self.refresh(cx);
            }
            A::Reset if self.tool == Tool::Slices && self.field.is_none() && s.strip.playing() => {
                s.strip.pause()
            }
            A::Reset if self.tool == Tool::Slices && self.field.is_none() => {
                if self.selected_cut().is_some() {
                    self.replace_cuts(vec![]);
                    self.message(tr!("已清空切片，可用 ⌘Z 撤销"), false, cx);
                } else {
                    self.reset_tools(false, cx)
                }
            }
            A::Reset if self.mask_origin.is_some() => self.return_mask(cx),
            A::Reset => self.discard(cx),
            A::Variants(v) => self.variants_action(v, cx),
            A::Apply | A::Save if self.tool == Tool::Variants => {
                self.variants_action(ui::variants::Action::Start, cx)
            }
            A::Slices(cmd) => self.slices_action(cmd, cx),
            A::Apply | A::Save if self.tool == Tool::Slices => {
                self.slices_action(ui::slices::SliceCommand::Save, cx)
            }
            A::Read(action) => self.reading_action(action, cx),
            A::Apply if self.tool == Tool::Read => {
                use ui::read::ReadCommand as R;
                let next = if s.reading.lines.is_empty() {
                    R::Recognize
                } else {
                    R::Copy
                };
                self.reading_action(next, cx);
            }
            A::Apply => self.apply(None, cx),
            A::Before | A::Split => self.toggle_comparison(a == A::Split, cx),
            A::MaskView(view) if self.mask => {
                s.mask_view = view;
                self.refresh(cx);
            }
            A::TransferMask(Tool::Overlay) if self.tool == Tool::Crop && self.pending.is_some() => {
                self.lift_crop(cx)
            }
            A::CopyMask | A::SaveMask | A::CopyCutout(_) | A::TransferMask(_) if self.mask => {
                self.output_mask(a, cx)
            }
            A::Mask
                if s.vector.is_none()
                    && matches!(
                        self.tool,
                        Tool::Key | Tool::Remap | Tool::Local | Tool::Alpha
                    ) =>
            {
                self.mask = !self.mask;
                self.refresh(cx)
            }
            A::ZoomMask(outside) if self.mask => {
                if let Some(stats) = self.mask_stats() {
                    if let Some(area) = if outside { stats.outside } else { stats.inside } {
                        self.zoom_area(area);
                        self.message(trf!("{} × {} px · ⌘0 适应窗口", area.w, area.h), false, cx);
                    } else {
                        self.message(
                            if outside {
                                tr!("已经选中全图")
                            } else {
                                tr!("选区为空")
                            },
                            false,
                            cx,
                        )
                    }
                }
            }
            A::Zoom(n) => self.zoom_by(n, None),
            A::ReadAt(edge) => self.read_at(edge),
            A::Nudge(_, y) if self.tool == Tool::Variants && y != 0 => {
                self.variant_step(y.signum(), cx)
            }
            A::Nudge(x, y) => self.nudge_selection(x, y, cx),
            A::Rotate => {
                s.correct.perspective = false;
                s.correct.rotate = true;
                s.correct.show = false;
                self.changed(cx)
            }
            A::Turn(n) => self.set_number(Param::Angle, n, cx),
            A::DetectSkew => self.detect_skew(cx),
            A::Correct(page) => {
                s.correct.rotate = false;
                s.correct.perspective = page;
                s.correct.show = false;
                self.changed(cx)
            }
            A::Paper(mode) => {
                s.correct.scan.mode = mode;
                self.changed(cx);
            }
            A::Aspect(a) => {
                s.correct.aspect = a;
                self.changed(cx)
            }
            #[cfg(target_os = "macos")]
            A::DetectPage => self.detect_page(cx),
            A::CheckPage => {
                if !s.correct.show && !s.correct.pending((w, h)) {
                    return;
                }
                if let Err(e) = s.correct.warp().size((w, h)) {
                    self.message(e.to_string(), true, cx);
                    return;
                }
                s.correct.show = !s.correct.show;
                self.fit();
                self.refresh(cx)
            }
            A::SampleArea(next) => {
                self.sample_radius = match (self.sample_radius, next) {
                    (0, true) | (2, false) => 1,
                    (1, true) | (4, false) => 2,
                    (2, true) | (0, false) => 4,
                    _ => 0,
                }
            }
            A::Inspect => {
                self.contrast.active = false;
                self.inspect = !self.inspect;
                self.pick_target = false;
                self.drag = None;
            }
            A::PixelGrid => self.pixel_grid = !self.pixel_grid,
            A::VectorView => {
                self.vector_view.pixels = !(self.pixel_grid || self.vector_view.pixels);
                self.pixel_grid = false;
                self.inspect = false;
                self.pick_target = false;
            }
            A::Grid => s.correct.grid = !s.correct.grid,
            A::Bound(mode) => {
                s.correct.mode = mode;
                self.changed(cx)
            }
            A::PasteOver => self.paste_over(cx),
            A::CopyOverlay => self.copy_overlay(cx),
            A::LiftCut(cut) => {
                if let Some(lift) = &mut s.stamp.lift {
                    lift.cut = cut;
                    self.changed(cx)
                }
            }
            A::LiftOrigin => {
                if let Some(lift) = s.stamp.lift
                    && let Some(placement) = s.placement((w, h))
                {
                    placement.place(&mut s.stamp, lift.origin.0 as i32, lift.origin.1 as i32);
                    self.changed(cx);
                }
            }
            A::PrepareOverlay(mode, trim) => self.prepare_overlay(mode, trim, cx),
            A::FlipOverlay => {
                s.stamp.flip = !s.stamp.flip;
                self.changed(cx)
            }
            A::StampBlend(mode) => {
                s.stamp.blend = mode;
                self.changed(cx)
            }
            A::ProjectOverlay(enabled) => {
                if self.tool != Tool::Overlay {
                    return;
                }
                if enabled {
                    if let Err(e) = s.stamp.begin_projection((w, h)) {
                        self.message(e.to_string(), true, cx);
                        return;
                    }
                } else {
                    s.stamp.quad = None;
                }
                self.drag = None;
                self.changed(cx);
            }
            A::OverlaySize(fit) => {
                if let Some(logo) = &s.stamp.logo {
                    let limit = s.stamp.max_width((w, h));
                    s.stamp.width_px = Some(if fit { limit } else { logo.width().min(limit) });
                    self.changed(cx)
                }
            }
            A::PastePhoto => self.paste_photo(cx),
            A::LoadPhoto | A::LoadLogo => self.load_photo(a == A::LoadLogo, cx),
            A::UseText => {
                s.stamp.logo = None;
                s.stamp.svg = None;
                self.entry.active = true;
                self.changed(cx)
            }
            A::RepeatStamp(tile) => {
                s.stamp.tile = tile;
                self.changed(cx)
            }
            A::AlignStamp(horizontal, value) => {
                if horizontal {
                    s.stamp.anchor.0 = value
                } else {
                    s.stamp.anchor.1 = value
                }
                self.changed(cx)
            }
            A::OutlineExpand => {
                s.outline.expand = !s.outline.expand;
                self.changed(cx)
            }
            A::OutlineOuter => {
                s.outline.exterior = !s.outline.exterior;
                self.changed(cx)
            }
            A::SplitSides => {
                s.split_sides = !s.split_sides;
                if !s.split_sides {
                    s.pad = [s.pad[0].min(512); 4];
                    self.changed(cx);
                }
            }
            A::CaptionSpace => self.caption_space(cx),
            A::Screenshot => self.screenshot_style(cx),
            A::ToggleShadow => {
                s.cast = !s.cast;
                self.changed(cx)
            }
            A::RemovePhoto => {
                s.photo = None;
                self.changed(cx)
            }
            A::Place(fit) => {
                if let Some(photo) = &mut s.photo {
                    photo.fit = fit;
                    self.changed(cx)
                }
            }
            A::Backdrop => {
                self.backdrop = match self.backdrop {
                    None => Some(0xffffff),
                    Some(0xffffff) => Some(0x27272a),
                    _ => None,
                }
            }
            A::BackdropMenu => self.backdrop_menu = true,
            A::CustomPreview => self.backdrop = Some(controls::number(self.custom_backdrop)),
            A::PreviewOn(c) => self.backdrop = c,
            A::Copy => self.copy(cx),
            A::Save | A::QuickSave if self.pending.is_some() => self.apply(Some(a), cx),
            A::Save | A::QuickSave => self.save(a == A::QuickSave, cx),
            A::Reveal => {
                if let Some(path) = &self.saved {
                    cx.reveal_path(path)
                } else {
                    self.message(tr!("当前窗口还未导出文件"), false, cx)
                }
            }
            A::EditOutput if self.tool == Tool::Export => self.edit_output(cx),
            A::CompareSizes if self.tool == Tool::Export => self.compare_sizes(cx),
            A::UseEncoding(i) if self.tool == Tool::Export => self.use_encoding(i, cx),
            A::PreviewFile => self.preview_file(cx),
            A::PreviewIcon(n) => self.preview_icon(n, cx),
            A::CheckLoss(back) => self.locate_loss(back, cx),
            A::ProofScale(scale) => {
                if scale == 0 {
                    s.proof.spot = None;
                }
                self.before = false;
                self.split = None;
                self.pick_target = false;
                self.note.clear();
                self.error = false;
                s.proof.scale = scale;
            }
            A::LiveExport => {
                if self.export.format.is_svg() {
                    s.live_svg = !s.live_svg;
                    if !s.live_svg {
                        s.trace_cache = Default::default()
                    }
                } else {
                    s.live_export = !s.live_export;
                }
                self.changed(cx)
            }
            A::CopyText(as_url) => self.copy_text(as_url, cx),
            A::Shrink => {
                self.export.toggle_shrink();
                self.changed(cx)
            }
            A::VectorMarks => {
                s.vector_marks = !s.vector_marks;
                self.changed(cx)
            }
            A::VectorCrop => {
                if self.tool == Tool::Size {
                    s.sizing.vector_clip = !s.sizing.vector_clip;
                } else {
                    s.vector_crop = !s.vector_crop;
                }
                self.changed(cx);
            }
            A::VectorBackground => self.hide_vector_background(cx),
            A::VectorAt(x, y) => self.pick_vector_at((x, y), cx),
            A::VectorMode if self.tool == Tool::Key && self.pending.is_none() => {
                self.vector_mode(cx)
            }
            A::HidePaint => {
                if let Some(v) = &mut s.vector {
                    let c = v.colors()[s.swatch].0;
                    let (rgb, p) = v.at(c, s.paint_slot);
                    self.edit_paint(rgb, if p == 0 { 100 } else { 0 }, cx);
                }
            }
            A::RestorePaint => {
                if let Some(v) = &mut s.vector {
                    let c = v.colors()[s.swatch].0;
                    self.edit_paint(c, 100, cx)
                }
            }
            A::Swatch(i) => self.select_paint(i),
            A::ColorStop(group, index) => {
                if let Some(v) = &s.vector
                    && let Some(id) = v.gradients().get(group).and_then(|g| g.id(index))
                    && let Some(stop) = v.stop(id)
                {
                    let idx = v.nearest(stop.original);
                    self.select_slot(idx, Some(id))
                }
            }
            A::ResetOffsets => self.offset_paint(None, cx),
            A::CurrentColor => {
                self.pick_target = false;
                s.picker = None;
                self.export.current_color = !self.export.current_color;
                self.changed(cx)
            }
            A::RetainVectors => {
                self.pick_target = false;
                s.picker = None;
                self.export.retain_vectors = !self.export.retain_vectors;
                self.changed(cx)
            }
            A::WebpLossy(on) => {
                self.export.lossy_webp = on;
                self.changed(cx)
            }
            A::ToggleLimit => {
                self.export
                    .set_limit(self.export.limit().is_none().then_some(200));
                self.changed(cx)
            }
            A::IconSet => {
                self.export.icon_set = !self.export.icon_set;
                self.changed(cx)
            }
            A::Focus(param) => {
                let text = self.value_text(param);
                self.field = Some(Field {
                    param,
                    text,
                    selected: true,
                });
            }
            A::StrokeTool(tool) => {
                if s.brush == 0 {
                    self.select_brush(1, cx);
                }
                self.settings.stroke_tool = tool;
                self.settings.sync_stroke(self.tool);
            }
            A::LiveShape => {
                s.live_shape = !s.live_shape;
                s.sync_stroke(self.tool)
            }
            A::LiveWand => {
                s.live_wand = !s.live_wand;
                s.sync_stroke(self.tool)
            }
            A::LimitBrush => s.limit_brush = !s.limit_brush,
            A::Brush(n) => self.select_brush(n, cx),
            #[cfg(target_os = "macos")]
            A::Subject => self.extract_subject(cx),
            #[cfg(target_os = "macos")]
            A::RevealSubjects => {
                if let Some(dir) = &s.subject_folder {
                    cx.open_with_system(dir)
                }
            }
            #[cfg(target_os = "macos")]
            A::SaveSubjects => self.choose_folder(tr!("选择主体存放位置"), Self::save_subjects, cx),
            #[cfg(target_os = "macos")]
            A::KeepSubjects(ids) => self.keep_subjects(ids, cx),
            #[cfg(target_os = "macos")]
            A::ToggleSubject(i) => {
                if let Some((parts, ids)) = &s.subjects
                    && i < parts.count()
                {
                    let next = ids ^ (1 << i);
                    self.keep_subjects(next, cx)
                }
            }
            A::AutoBackground => self.automatic_background(cx),
            A::CycleMark(backward) if self.tool == Tool::Mark => {
                if s.ink.cycle(&mut s.mark, backward) {
                    self.sync_annotation_selection();
                }
                self.changed(cx);
            }
            A::ReopenMarks => self.reopen_marks(cx),
            A::MoveMark(moving) => {
                if moving {
                    s.ink.commit_selection(&mut s.mark);
                }
                if !moving && s.moving_mark {
                    s.ink.finish(&mut s.mark);
                }
                s.moving_mark = moving;
                self.changed(cx);
            }
            A::DuplicateMark => {
                if s.ink.duplicate(&mut s.mark, (w, h)) {
                    s.moving_mark = true;
                    self.changed(cx)
                }
            }
            A::MarkOrder(front) => {
                if s.ink.reorder(&mut s.mark, front) {
                    self.changed(cx)
                }
            }
            A::DeleteMark => {
                if s.ink.delete(&mut s.mark) {
                    self.changed(cx);
                }
            }
            A::Shape(shape) => {
                if s.mark.shape != shape || s.moving_mark {
                    s.moving_mark = false;
                    s.ink.finish(&mut s.mark);
                    s.mark.shape = shape;
                    s.mark.filled = false;
                    if shape == Shape::Text {
                        self.entry.multiline = true;
                        self.entry.active = true
                    }
                    self.changed(cx)
                }
            }
            A::AlignCaption(align) => {
                s.mark.align = align;
                self.changed(cx)
            }
            A::PlaceCaption(bottom) => {
                if s.mark.label.trim().is_empty() {
                    self.entry.active = true;
                    self.message(tr!("请先输入文字"), false, cx)
                } else {
                    let previous = s.mark.size;
                    if s.mark.place_caption((w, h), bottom) {
                        let new = s.mark.size;
                        self.changed(cx);
                        if new < previous {
                            self.message(trf!("字号已缩小至 {new} px"), false, cx)
                        }
                    } else {
                        self.message(tr!("画布放不下全部文字，请换行或缩短内容"), true, cx)
                    }
                }
            }
            A::CaptionStyle(i) => {
                s.mark.caption_style(i, (w, h));
                self.changed(cx)
            }
            A::Bold => {
                s.mark.bold = !s.mark.bold;
                self.changed(cx)
            }
            A::Pattern(pattern) => {
                s.mark.pattern = pattern;
                self.changed(cx)
            }
            A::Ends(ends) => {
                s.mark.ends = ends;
                self.changed(cx)
            }
            A::Measure => {
                s.mark.measure = s.mark.measure.is_none().then_some((w, h));
                self.changed(cx)
            }
            A::Connector => {
                s.mark.lens.connector = !s.mark.lens.connector;
                self.changed(cx)
            }
            A::Filled => {
                s.mark.filled = !s.mark.filled;
                self.changed(cx)
            }
            A::MatchBy(metric) => {
                s.key.metric = metric;
                self.changed(cx);
            }
            A::Mode(mode) => self.match_mode(mode, cx),
            A::Scope(scope) => self.select_scope(scope, cx),
            A::ToggleSection(section) => {
                if !s.expanded.remove(&section) {
                    s.expanded.insert(section);
                }
            }
            A::ProtectColor(c) => self.protect_color(c, cx),
            A::RemovePin(i) => {
                s.key.extra[i] = None;
                self.changed(cx)
            }
            A::MapSelect(c) => self.select_mapping(c, cx),
            A::MapErase => {
                let to = s
                    .remap
                    .find(s.sample)
                    .filter(|p| p.to.is_none())
                    .map(|_| s.target);
                self.update_mapping(to, cx)
            }
            A::MapShade => {
                s.remap.shade = !s.remap.shade;
                self.changed(cx)
            }
            A::MapRemove => {
                let source = s.sample;
                self.update_mapping(Some(source), cx)
            }
            A::MapSwap => {
                if let Err(e) = s.remap.exchange(s.sample) {
                    self.message(e.to_string(), true, cx)
                } else {
                    self.changed(cx)
                }
            }
            A::SkipHidden => {
                s.key.skip_hidden = !s.key.skip_hidden;
                self.changed(cx)
            }
            A::Shade => {
                s.key.preserve_tones = !s.key.preserve_tones;
                self.changed(cx)
            }
            A::Defringe => {
                s.key.decontaminate = !s.key.decontaminate;
                self.changed(cx)
            }
            A::Invert => {
                s.key.invert = !s.key.invert;
                s.sync_stroke(self.tool);
                self.changed(cx)
            }
            A::ToggleFill => {
                s.blend_bg = !s.blend_bg;
                s.picker = None;
                self.pick_target = false;
                self.changed(cx)
            }
            A::Gradient(radial) => {
                if self.tool == Tool::Key {
                    s.key.target = Some(s.target);
                    if let Some(v) = s.key.defocus.take() {
                        s.background_adjust = v
                    }
                }
                s.gradient.radial = radial;
                s.blend_bg = true;
                s.picker = None;
                self.pick_target = false;
                self.changed(cx);
            }
            A::Defocus => {
                s.key.defocus.get_or_insert(s.background_adjust);
                self.pick_target = false;
                self.changed(cx)
            }
            A::Transparent(clear) => {
                if let Some(settings) = s.key.defocus.take() {
                    s.background_adjust = settings
                }
                if matches!(self.tool, Tool::Frame | Tool::Key) {
                    s.blend_bg = false;
                    s.picker = None;
                }
                s.key.target = if clear { None } else { Some(s.target) };
                self.pick_target = false;
                self.changed(cx)
            }
            A::Color(color) => self.set_color(color, cx),
            A::PickTarget => {
                self.inspect = false;
                self.before = false;
                self.split = None;
                self.pick_target = !self.pick_target
            }
            A::Details => {
                self.settings.picker = if s.picker.is_some() {
                    None
                } else {
                    Some(Hsv::from_rgb(self.target(), 0.))
                }
            }
            A::Dominant(i, target) => self.use_swatch(i, target, cx),
            A::Swatches(action) => self.swatch_action(action, cx),
            A::CopyPalette => self.copy_palette(cx),
            A::CopyHex => {
                let text = format!("#{}", controls::hex(self.target()));
                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                self.message(trf!("已复制 {text}"), false, cx)
            }
            A::Transform(op) => {
                if self.pending.is_some() {
                    self.apply(Some(a), cx);
                    return;
                }
                self.pending = Some(Edit::Transform(op));
                self.apply(None, cx)
            }
            #[cfg(target_os = "macos")]
            A::FindFaces if self.tool == Tool::Crop => self.detect_portrait(cx),
            A::FrameFaces(delta) => {
                if let Some(people) = &mut s.people {
                    people.step(delta);
                    s.rect = people.frame(s.ratio);
                    self.changed(cx);
                }
            }
            A::PhotoRatio => {
                s.ratio_choice = RatioChoice::Custom;
                s.set_ratio((w, h), (5, 7));
                self.changed(cx);
            }
            A::StopFraming => {
                s.people = None;
            }
            A::AutoTrim(solid) => self.automatic_trim(solid, cx),
            A::Ratio(x, y) => {
                s.ratio_choice = RatioChoice::Preset;
                s.set_ratio((w, h), (x, y));
                self.changed(cx)
            }
            A::OriginalRatio => {
                s.ratio_choice = RatioChoice::Original;
                s.set_ratio((w, h), pico::crop::reduced((w, h)));
                self.changed(cx)
            }
            A::CropMode(fixed) => {
                if fixed != matches!(s.ratio_choice, RatioChoice::Pixels(_)) {
                    if fixed {
                        s.ratio_choice = RatioChoice::Pixels(s.rect);
                        s.ratio = (s.rect.w, s.rect.h);
                    } else {
                        s.ratio_choice = RatioChoice::Preset;
                        s.ratio = (0, 0);
                    }
                    self.changed(cx);
                }
            }
            A::CropPixels(x, y) => {
                if !matches!(s.ratio_choice, RatioChoice::Pixels(_)) {
                    s.ratio_choice = RatioChoice::Pixels(s.rect);
                }
                s.set_ratio((w, h), (x, y));
                self.changed(cx)
            }
            A::CustomRatio => {
                s.ratio_choice = RatioChoice::Custom;
                if s.ratio.0 == 0 {
                    s.ratio = pico::crop::reduced((s.rect.w, s.rect.h));
                }
                self.changed(cx);
            }
            A::FlipRatio => self.flip_ratio(cx),
            A::Density(v) => {
                self.export.dpi = v;
                self.changed(cx)
            }
            A::ExportPrint => {
                if let Some(p) = s.print {
                    self.export.dpi = Some(p.dpi);
                    if !self.export.format.supports_density() {
                        self.export.format = Format::Png;
                    }
                    self.editor_command(A::Tool(Tool::Export), cx);
                }
            }
            A::Stock(v) => {
                if let Some(p) = &mut s.print {
                    p.stock = v;
                    self.changed(cx)
                }
            }
            A::Guides => {
                if let Some(p) = &mut s.print {
                    p.marks = !p.marks;
                    self.changed(cx)
                }
            }
            A::Print(on) => self.print_mode(on, cx),
            A::SheetSize(..) | A::Portrait | A::Resolution(_) => self.sheet_layout(a, cx),
            A::Scale(n) => {
                s.sizing = Sizing {
                    nearest: s.sizing.nearest,
                    ..Sizing::new(((w * n / 100).max(1), (h * n / 100).max(1)))
                };
                self.changed(cx)
            }
            A::Padding(pad) => {
                s.sizing.padding = pad;
                self.changed(cx)
            }
            A::SizeMode(mode) => self.size_mode(mode, cx),
            A::Preset(a, b, circle) => {
                s.sizing = Sizing {
                    mode: if !circle && s.sizing.mode == SizeMode::Contain {
                        SizeMode::Contain
                    } else {
                        SizeMode::Cover
                    },
                    circle,
                    padding: s.sizing.padding,
                    nearest: s.sizing.nearest,
                    ..Sizing::new((a, b))
                };
                self.changed(cx)
            }
            A::Circle => self.circle_crop(cx),
            A::Nearest => {
                s.sizing.nearest = !s.sizing.nearest;
                self.changed(cx)
            }
            A::AutoNeutral => self.automatic_balance(cx),
            A::ClearNeutral => {
                self.pick_target = false;
                s.tone.balance = None;
                self.changed(cx)
            }
            A::Levels => self.auto_levels(cx),
            A::ManualLevels => s.level_controls = !s.level_controls,
            A::ResetLevels => {
                s.tone.set_points(0, 255);
                self.changed(cx)
            }
            A::Mono => {
                s.tone.mono = !s.tone.mono;
                s.tone.mixer.solo = None;
                self.changed(cx)
            }
            A::ToneTab(tab) => {
                self.pick_target = false;
                s.tone_tab = tab;
            }
            A::CurveChannel(i) => s.curve_channel = i,
            A::CurveShape(curve) => {
                s.tone.curves.0[s.curve_channel] = curve;
                self.changed(cx);
            }
            A::ResetCurves => {
                s.tone.curves = Default::default();
                self.changed(cx)
            }
            A::Band(i) => self.choose_band(i, cx),
            A::Solo => {
                s.tone.mono = false;
                s.tone.mixer.solo = s.tone.mixer.solo.is_none().then_some(s.band as u8);
                self.changed(cx);
            }
            A::ResetBand(all) => {
                self.pick_target = false;
                if all {
                    s.tone.mixer = Default::default()
                } else {
                    s.tone.mixer.bands[s.band] = Default::default()
                }
                self.changed(cx)
            }
            A::Negative => {
                s.tone.invert = !s.tone.invert;
                self.changed(cx)
            }
            #[cfg(target_os = "macos")]
            A::Locate(kind) if self.tool == Tool::Region => self.locate_regions(kind, cx),
            A::CycleRegion(prev) if self.tool == Tool::Region => self.cycle_region(prev, cx),
            A::LocalPreset(ev, saturation) => {
                s.tone = Tone {
                    ev,
                    saturation,
                    ..Default::default()
                };
                self.changed(cx)
            }
            A::Spotlight => {
                s.spotlight();
                self.changed(cx)
            }
            A::Outside => {
                s.outside = !s.outside && !matches!(s.paint, Treatment::Repair | Treatment::Sample);
                self.changed(cx)
            }
            A::ClonePick => {
                s.resample = !s.resample;
                self.pick_target = false;
                self.inspect = false;
                self.before = false;
                self.split = None;
                cx.notify()
            }
            A::Paint(p) => {
                self.pick_target = false;
                s.resample = false;
                if matches!(p, Treatment::Repair | Treatment::Sample) {
                    s.outside = false;
                }
                if p == Treatment::Adjust && s.paint != p && s.tone == Tone::default() {
                    s.tone.ev = 5;
                }
                s.paint = p;
                self.changed(cx)
            }
            A::BrightEdge(bright) => {
                s.vignette.brighten = bright;
                self.changed(cx)
            }
            A::Recenter => {
                if matches!(self.tool, Tool::Frame | Tool::Key) {
                    s.gradient.center = (0.5, 0.5)
                } else {
                    s.vignette.center = (0.5, 0.5);
                }
                self.changed(cx)
            }
            A::DuoEnd(light) => {
                s.edit_light = light;
                s.picker = None;
                self.pick_target = false;
            }
            A::Pair(..) | A::SwapPair => {
                let (left, right) = if matches!(self.tool, Tool::Frame | Tool::Key) {
                    (&mut s.gradient.start, &mut s.gradient.end)
                } else {
                    (&mut s.duo.dark, &mut s.duo.light)
                };
                if let A::Pair(a, b) = a {
                    *left = a;
                    *right = b;
                } else {
                    std::mem::swap(left, right)
                }
                s.picker = None;
                self.pick_target = false;
                self.changed(cx);
            }
            A::InkSet(action) => self.poster_action(action, cx),
            A::GradeRef(paste) => self.grade_reference(paste, cx),
            A::GradeMix(light, color) => {
                if let Some(g) = &mut s.grade {
                    g.light = light;
                    g.color = color;
                    self.changed(cx)
                }
            }
            A::Effect(p) => {
                self.pick_target = false;
                s.picker = None;
                s.effect = p;
                self.changed(cx)
            }
            A::ClearHidden => {
                self.export.clear_hidden = !self.export.clear_hidden;
                self.changed(cx)
            }
            A::Png(mode) => {
                self.export.png = mode;
                self.changed(cx)
            }
            #[cfg(target_os = "macos")]
            A::SearchablePdf => {
                self.export.format = Format::Pdf;
                self.export.pdf.searchable = Some(pico::ocr::Language::Chinese);
                self.export.pdf.quality = None;
                self.changed(cx)
            }
            A::Pdf(b) => {
                self.export.pdf = b;
                self.changed(cx)
            }
            A::Format(f) => {
                self.pick_target = false;
                s.picker = None;
                if !f.is_svg() {
                    s.trace_cache = Default::default()
                }
                self.export.format = f;
                self.changed(cx)
            }
            A::TraceSource(source) => {
                self.export.trace.source = source;
                self.changed(cx)
            }
            A::Trace(n) => {
                self.pick_target = false;
                s.picker = None;
                self.export.trace.mode = n;
                self.changed(cx)
            }
            A::LayerAlpha => {
                self.export.trace.layered = !self.export.trace.layered;
                self.changed(cx)
            }
            A::Contour(mode) => {
                self.export.trace.contour = mode;
                self.changed(cx)
            }
            _ => {}
        }
    }
}
