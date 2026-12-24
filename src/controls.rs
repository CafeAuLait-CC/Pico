use super::*;
use Param::*;

pub(super) fn hex([r, g, b]: Color) -> String {
    format!("{r:02X}{g:02X}{b:02X}")
}
pub(super) fn color(n: u32) -> Color {
    [(n >> 16) as u8, (n >> 8) as u8, n as u8]
}
pub(super) fn number([r, g, b]: Color) -> u32 {
    u32::from_be_bytes([0, r, g, b])
}

pub(super) fn parse_hex(text: &str) -> Option<Color> {
    let raw = text.trim();
    let raw = raw.strip_prefix('#').unwrap_or(raw);
    if !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(raw, 16).ok()?;
    match raw.len() {
        6 => Some(color(n)),
        3 => Some([
            ((n >> 8) * 17) as u8,
            (((n >> 4) & 15) * 17) as u8,
            ((n & 15) * 17) as u8,
        ]),
        _ => None,
    }
}
impl Param {
    fn format_number(self, n: i32) -> String {
        if matches!(
            self,
            Feather | Angle | Inset | PaintOffset | Ev | BgEv | MmW | MmH
        ) {
            format!("{:.1}", n as f32 / 10.)
        } else {
            n.to_string()
        }
    }
    fn parse(self, s: &str) -> Option<i32> {
        if !matches!(
            self,
            Feather | Angle | Inset | PaintOffset | Ev | BgEv | MmW | MmH
        ) {
            return s.parse().ok();
        }
        if let Some((_, decimal)) = s.split_once('.')
            && decimal.len() > 1
        {
            return None;
        }
        let number = s.parse::<f32>().ok()?;
        number.is_finite().then(|| (10. * number).round() as i32)
    }
    fn adjacent(self, backward: bool, local: bool) -> Option<Self> {
        use ui::batch::Number as N;
        #[cfg(target_os = "macos")]
        use ui::pages::FieldName as F;
        let order = match self {
            #[cfg(target_os = "macos")]
            Page(F::Columns | F::Gap) => &[Page(F::Columns), Page(F::Gap)],
            Page(F::CropW | F::CropH | F::CropX | F::CropY) => &[
                Page(F::CropW),
                Page(F::CropH),
                Page(F::CropX),
                Page(F::CropY),
            ][..],
            Batch(N::Gap | N::Round) => &[Batch(N::Gap), Batch(N::Round)][..],
            Batch(N::FitW | N::FitH) => &[Batch(N::FitW), Batch(N::FitH)][..],
            #[cfg(target_os = "macos")]
            Page(ui::pages::FieldName::First) if !backward => {
                return Some(Page(ui::pages::FieldName::Last));
            }
            #[cfg(target_os = "macos")]
            Page(ui::pages::FieldName::Last) if backward => {
                return Some(Page(ui::pages::FieldName::First));
            }
            DiffX | DiffY => &[DiffX, DiffY][..],
            BlankW | BlankH => &[BlankW, BlankH][..],
            Cols | Rows => &[Cols, Rows][..],
            SliceGap | SliceMargin => &[SliceGap, SliceMargin],
            CutGap | CutThreshold => &[CutGap, CutThreshold][..],
            Width | Height => &[Width, Height][..],
            RatioW | RatioH => &[RatioW, RatioH][..],
            MmW | MmH | PrintDpi => &[MmW, MmH, PrintDpi][..],
            X | Y | CropW | CropH => &[CropW, CropH, X, Y],
            Channel(_) => &[Channel(0), Channel(1), Channel(2)],
            Ev | Contrast | Shadows | Highlights | Saturation | Warmth if local => {
                &[Ev, Contrast, Shadows, Highlights, Saturation, Warmth]
            }
            Ev | Light | Contrast | Gamma | Highlights | Shadows => {
                &[Ev, Light, Contrast, Highlights, Shadows, Gamma]
            }
            Dither | Grain => &[Dither, Grain],
            GradeLight | GradeColor => &[GradeLight, GradeColor],
            BlackPoint | WhitePoint => &[BlackPoint, WhitePoint],
            BandHue | BandLight | BandSat => &[BandHue, BandSat, BandLight],
            Saturation | Warmth | Opacity | Tint | Hue => &[Saturation, Warmth, Tint, Hue, Opacity],
            CenterX | CenterY => &[CenterX, CenterY],
            StampX | StampY => &[StampX, StampY],
            Cutoff | Solid => &[Cutoff, Solid],
            BgBlur | BgDesaturate | BgEv => &[BgBlur, BgDesaturate, BgEv],
            Grow | EdgeAlign | Feather | Radius | Specks | Holes => {
                &[Grow, EdgeAlign, Feather, Radius, Specks, Holes]
            }
            Pad | Round => &[Pad, Round],
            OutlineWidth | OutlineThreshold => &[OutlineWidth, OutlineThreshold],
            Side(_) => &[Side(0), Side(1), Side(2), Side(3)],
            ShadowOpacity | ShadowBlur | ShadowOffset => &[ShadowOpacity, ShadowBlur, ShadowOffset],
            _ => return None,
        };
        let i = order.iter().position(|p| *p == self)?;
        let j = if backward { i.checked_sub(1)? } else { i + 1 };
        order.get(j).copied()
    }
}
impl Pico {
    pub(super) fn target(&self) -> Color {
        if self.tool == Tool::Export {
            if self.export.format.is_svg() && self.export.trace.mode == TraceMode::Mono {
                self.export.trace.ink
            } else {
                self.export.matte
            }
        } else if matches!(self.tool, Tool::Frame | Tool::Key) && self.settings.blend_bg {
            if self.settings.edit_light {
                self.settings.gradient.end
            } else {
                self.settings.gradient.start
            }
        } else if self.tool == Tool::Filter && self.settings.effect == Effect::Poster {
            self.settings.poster.colors[self.settings.ink_index]
        } else if self.tool == Tool::Filter && self.settings.effect == Effect::Duotone {
            if self.settings.edit_light {
                self.settings.duo.light
            } else {
                self.settings.duo.dark
            }
        } else if self.tool == Tool::Extract
            && let Some(bg) = self.settings.line_art.matte
        {
            bg
        } else if self.tool == Tool::Stamp {
            self.settings.stamp.color
        } else if self.tool == Tool::Mark {
            self.settings.mark.color
        } else {
            self.settings.target
        }
    }
    pub(super) fn value_text(&self, p: Param) -> String {
        let s = &self.settings;
        match p {
            Batch(n) => {
                use ui::batch::Number as N;
                match (n, self.range(p).0) {
                    (N::Edge | N::Limit | N::MotionLimit | N::AnimationEdge, 0) => {
                        tr!("不限").into()
                    }
                    (N::Width, 0) => tr!("自动").into(),
                    (_, v) => v.to_string(),
                }
            }
            BlankColor => self
                .blank
                .and_then(|b| b.background)
                .map_or_else(String::new, hex),
            Target => hex(self.target()),
            Sample => hex(s.sample),
            PreviewColor => hex(self.custom_backdrop),
            BatchStamp => hex(self.batch.as_ref().unwrap().stamp_color()),
            BatchCanvas => hex(self.batch.as_ref().unwrap().canvas_color()),
            BatchMatte => hex(self.batch.as_ref().unwrap().matte()),
            BatchInk => hex(self.batch.as_ref().unwrap().trace_ink()),
            Limit => self.export.limit().unwrap_or(200).to_string(),
            Width => s.sizing.size.0.to_string(),
            Height => s.sizing.size.1.to_string(),
            X => s.rect.x.to_string(),
            Y => s.rect.y.to_string(),
            CropW => s.rect.w.to_string(),
            CropH => s.rect.h.to_string(),
            _ => p.format_number(self.range(p).0),
        }
    }
    pub(super) fn range(&self, p: Param) -> (i32, i32, i32) {
        let s = &self.settings;
        let t = &s.tone;
        match p {
            Batch(n) => self.batch.as_ref().map_or((0, 0, 0), |b| b.range(n)),
            #[cfg(target_os = "macos")]
            Page(n) => self.pages.as_ref().map_or((1, 1, 1), |p| p.range(n)),
            BlankW | BlankH => (
                self.blank
                    .map_or(1, |b| if p == BlankW { b.width } else { b.height })
                    as i32,
                1,
                32768,
            ),
            Cols => (s.slices.cols as i32, 1, 400),
            Rows => (s.slices.rows as i32, 1, 400),
            Length => (s.slices.length as i32, 1, 32768),
            MmW | MmH => (
                s.print
                    .map_or(1, |v| if p == MmW { v.width } else { v.height })
                    as i32,
                1,
                99999,
            ),
            PhotoGap => (s.print.map_or(2, |p| p.gap_mm) as i32, 0, 20),
            PrintDpi => (s.print.map_or(300, |v| v.dpi) as i32, 36, 2400),
            ExportDpi => (self.export.dpi.unwrap_or(300) as i32, 1, 2400),
            SliceGap => (s.slices.gap as i32, 0, 32768),
            SliceMargin => (s.slices.margin as i32, 0, 32768),
            SliceLimit => (s.strip.limit_kib.unwrap_or(0) as i32, 0, 262144),
            SliceDelay => (s.strip.spec.delay_ms as i32, 20, 60000),
            SliceQuality => (s.slices.quality as i32, 1, 100),
            CutGap => (s.cuts.gaps.gap as i32, 1, 32768),
            CutThreshold => (s.cuts.gaps.threshold as i32, 0, 254),
            Position => (s.sizing.position as i32, 0, 100),
            PaddingBlur | PaddingShade => s.sizing.padding.range(p == PaddingShade),
            Width => (s.sizing.size.0 as i32, 1, 32768),
            Height => (s.sizing.size.1 as i32, 1, 32768),
            X if self.free_slicing() => (s.rect.x as i32, 0, (self.size().0 - s.rect.w) as i32),
            Y if self.free_slicing() => (s.rect.y as i32, 0, (self.size().1 - s.rect.h) as i32),
            X => (s.rect.x as i32, 0, self.size().0 as i32 - 1),
            Y => (s.rect.y as i32, 0, self.size().1 as i32 - 1),
            TrimThreshold => (s.trim.as_ref().map_or(0, |v| v.threshold as i32), 0, 254),
            TrimMargin => (s.trim.as_ref().map_or(0, |v| v.margin as i32), 0, 512),
            HeadSize => (s.people.as_ref().map_or(78, |p| p.coverage as i32), 35, 100),
            RatioW => (s.ratio.0 as i32, 1, 32768),
            RatioH => (s.ratio.1 as i32, 1, 32768),
            CropW => (s.rect.w as i32, 1, (self.size().0 - s.rect.x) as i32),
            CropH => (s.rect.h as i32, 1, (self.size().1 - s.rect.y) as i32),
            Limit => (self.export.limit().unwrap_or(200) as i32, 1, 99999),
            Channel(i) => (self.target()[i] as i32, 0, 255),
            Threshold => (s.white as i32, 0, 254),
            ProtectTolerance => (
                s.key.protection.unwrap_or_default().tolerance as i32,
                0,
                100,
            ),
            Falloff => (s.key.falloff as i32, 0, 100),
            PairCut => (s.compare.pair.position as i32, 1, 99),
            PairGap => (s.compare.pair.gap as i32, 0, 128),
            DiffX | DiffY => s.compare.range(self.size(), p == DiffX),
            DiffThreshold => (s.compare.threshold as i32, 0, 255),
            MapTolerance => (s.remap.tolerance as i32, 0, 160),
            MapFeather => (s.remap.falloff as i32, 0, 100),
            Tolerance => (s.tol as i32, 0, 160),
            AlphaSpecks => (i32::from(s.alpha.specks), 0, 65535),
            AlphaLow => (s.alpha.low as i32, 0, s.alpha.high as i32 - 1),
            AlphaHigh => (s.alpha.high as i32, s.alpha.low as i32 + 1, 255),
            AlphaOpacity => (s.alpha.opacity as i32, 0, 100),
            AlphaAmount => (s.alpha.amount as i32, 1, 100),
            Cutoff => (s.line_art.cutoff as i32, 0, s.line_art.solid as i32 - 1),
            Solid => (s.line_art.solid as i32, s.line_art.cutoff as i32 + 1, 255),
            BgBlur => (s.key.defocus.unwrap_or_default().blur as i32, 0, 64),
            BgDesaturate => (s.key.defocus.unwrap_or_default().desaturate as i32, 0, 100),
            BgEv => (s.key.defocus.unwrap_or_default().ev as i32, -30, 30),
            PaintOffset => (
                s.vector
                    .as_ref()
                    .and_then(|v| v.stop(s.paint_slot?))
                    .map_or(0, |p| (p.offset * 1000.).round() as i32),
                0,
                1000,
            ),
            PaintOpacity => (
                s.vector.as_ref().map_or(100, |v| {
                    i32::from(v.at(v.colors()[s.swatch].0, s.paint_slot).1)
                }),
                0,
                100,
            ),
            Amount => (s.key.amount as i32, 1, 100),
            Fringe => (s.key.fringe as i32, 1, 4),
            Grow => (s.key.grow as i32, -8, 8),
            Angle if s.correct.rotate => (s.correct.turn, -1800, 1800),
            Angle => (s.correct.angle, -450, 450),
            Inset => (s.correct.inset as i32, 0, 50),
            Density => (s.correct.scan.ink as i32, 0, 100),
            EdgeAlign => (s.key.align as i32, 0, 12),
            Feather => ((s.key.feather * 10.).round() as i32, 0, 80),
            Specks => (i32::from(s.key.specks), 0, 65535),
            Holes => (i32::from(s.key.holes), 0, 65535),
            Radius => (s.key.radius as i32, 0, 6),
            Ev => (t.ev, -30, 30),
            CurveValue => (t.curves.0[s.curve_channel].0[s.curve_point] as i32, 0, 255),
            BlackPoint => (t.points().0 as i32, 0, t.points().1 as i32 - 1),
            WhitePoint => (t.points().1 as i32, t.points().0 as i32 + 1, 255),
            Light => (t.light, -100, 100),
            Contrast => (t.contrast, -100, 100),
            BandHue => (t.mixer.bands[s.band].hue as i32, -60, 60),
            BandSat => (t.mixer.bands[s.band].saturation as i32, -100, 100),
            BandLight => (t.mixer.bands[s.band].light as i32, -100, 100),
            Hue => (t.hue, -180, 180),
            Tint => (t.tint, -100, 100),
            Shadows => (t.shadows, -100, 100),
            Highlights => (t.highlights, -100, 100),
            Saturation => (t.saturation, -100, 100),
            Warmth => (t.warmth, -100, 100),
            Gamma => (t.gamma, -100, 100),
            Opacity => (100 + t.opacity, 0, 100),
            Fade => (s.vignette.strength as i32, 1, 100),
            Inner => (s.vignette.clear as i32, 0, 100),
            Mix => (s.duo.mix as i32, 1, 100),
            Dither => (s.poster.dither as i32, 0, 100),
            Grain => (s.poster.grain as i32, 1, 8),
            GradeLight => (s.grade.map_or(0, |g| g.light as i32), 0, 100),
            GradeColor => (s.grade.map_or(0, |g| g.color as i32), 0, 100),
            Noise => (s.noise as i32, 1, 100),
            Strength => (s.strength as i32, 1, 64),
            OutlineWidth => (s.outline.width as i32, 1, 192),
            OutlineThreshold => (s.outline.threshold as i32, 1, 255),
            Pad => (s.pad[0] as i32, 0, 512),
            Side(i) => (s.pad[i] as i32, 0, 32767),
            ShadowOpacity => (s.shadow.opacity as i32, 0, 100),
            ShadowBlur => (s.shadow.blur as i32, 0, 96),
            CenterX => ((s.gradient.center.0 * 100.).round() as i32, 0, 100),
            CenterY => ((s.gradient.center.1 * 100.).round() as i32, 0, 100),
            GradientAngle => (s.gradient.angle as i32, 0, 359),
            ShadowOffset => (s.shadow.offset, -128, 128),
            PhotoX => (s.photo.as_ref().map_or(50, |p| p.x as i32), 0, 100),
            PhotoY => (s.photo.as_ref().map_or(50, |p| p.y as i32), 0, 100),
            PhotoBlur => (s.photo.as_ref().map_or(0, |p| p.blur as i32), 0, 64),
            Round => (
                s.round as i32,
                0,
                (self.size().0.min(self.size().1) / 2).max(1) as i32,
            ),
            BrushSize => (s.diameter as i32, 1, 512),
            BrushTolerance => (s.brush_tol as i32, 0, 160),
            CloneOpacity => (s.clone_opacity as i32, 1, 100),
            ShapeSoftness => (s.shape_softness as i32, 0, 100),
            Softness => (s.softness as i32, 0, 100),
            PenWidth => (s.mark.width as i32, 1, 48),
            StartNumber => (s.mark.number as i32, 1, 999),
            LensDiameter => (
                s.mark.lens.diameter as i32,
                16,
                self.size().0.min(self.size().1).clamp(24, 1600) as i32,
            ),
            LensFactor => (s.mark.lens.factor as i32, 2, 8),
            MeasureSize => (s.mark.measure_size as i32, 8, 192),
            LabelSize => (s.mark.size as i32, 8, 256),
            InkOpacity => (s.mark.opacity as i32, 1, 100),
            StampX | StampY => {
                let Some(layer) = s.placement(self.size()) else {
                    return (0, 0, 0);
                };
                let r = layer.bounds(&s.stamp);
                let (min, max) = layer.limits(p == StampX);
                (
                    if p == StampX { r.x } else { r.y } as i32,
                    min as i32,
                    max as i32,
                )
            }
            ModulePitch => {
                let side = s.stamp.module_side();
                let limit = (s.stamp.max_width(self.size()) / side).max(1);
                (
                    (s.stamp.width_px.unwrap_or(side) / side).clamp(1, limit) as i32,
                    1,
                    limit as i32,
                )
            }
            OverlayWidth => (
                s.stamp
                    .width_px
                    .unwrap_or(1)
                    .min(s.stamp.max_width(self.size())) as i32,
                1,
                s.stamp.max_width(self.size()) as i32,
            ),
            StampWidth => (s.stamp.width as i32, 3, 95),
            StampAngle if self.tool == Tool::Overlay => (s.stamp.angle, -180, 180),
            StampAngle => (s.stamp.angle, -90, 90),
            StampOpacity => (s.stamp.opacity as i32, 1, 100),
            StampGap => (s.stamp.gap as i32, 5, 200),
            StampMargin => (s.stamp.margin as i32, 0, 25),
            VariantEdge => (
                s.variants.value as i32,
                1,
                if s.variants.plan.kind == pico::variants::Kind::Scale {
                    8
                } else {
                    32768
                },
            ),
            VariantBase => (s.variants.plan.base as i32, 1, 32768),
            VariantQuality => (s.variants.plan.quality as i32, 1, 100),
            Quality => (self.export.quality as i32, 1, 100),
            PaletteSize => (self.export.palette_size as i32, 2, 256),
            Colors => (self.export.trace.colors as i32, 2, 128),
            TraceAlpha => (self.export.trace.alpha as i32, 1, 255),
            Speckle => (self.export.trace.speckle as i32, 0, 24),
            Binary => (self.export.trace.threshold as i32, 1, 255),
            _ => unreachable!(),
        }
    }

    pub(super) fn set_number(&mut self, p: Param, n: i32, cx: &mut Context<Self>) {
        let (w, h) = self.size();
        let s = &mut self.settings;
        let t = &mut s.tone;
        let u = n as u32;
        if self.tool == Tool::Region && matches!(p, X | Y | CropW | CropH) {
            s.regions.active = true;
            s.regions.redo.clear();
        }
        match p {
            #[cfg(target_os = "macos")]
            Page(field) => return self.page_number(field, u, cx),
            BlankW | BlankH => {
                if let Some(b) = &mut self.blank {
                    if p == BlankW {
                        b.width = u
                    } else {
                        b.height = u
                    }
                }
                self.error = false;
                self.note.clear();
                cx.notify();
                return;
            }
            Batch(field) => {
                if let Some(batch) = &mut self.batch {
                    batch.set_number(field, n);
                    if field == crate::ui::batch::Number::BookInk {
                        self.start_thumbnails(cx);
                    }
                }
                cx.notify();
                return;
            }
            Channel(i) => {
                let mut rgb = self.target();
                rgb[i] = n as u8;
                self.set_color(rgb, cx);
                return;
            }
            Cols | Rows | Length => {
                match p {
                    Cols => s.slices.cols = u,
                    Rows => s.slices.rows = u,
                    _ => s.slices.length = u,
                }
                s.slices.breaks.clear();
                s.slices.skipped.clear()
            }
            MmW | MmH | PrintDpi => {
                let Some(print) = &mut s.print else { return };
                if p == MmW {
                    print.width = u
                } else if p == MmH {
                    print.height = u
                } else {
                    print.dpi = u as u16
                }
                s.sizing.size = print.pixels();
            }
            PhotoGap => {
                if let Some(p) = &mut s.print {
                    p.gap_mm = u
                }
            }
            ExportDpi => self.export.dpi = Some(u as u16),
            SliceGap => s.slices.gap = u,
            SliceMargin => s.slices.margin = u,
            SliceLimit => s.strip.limit_kib = (u > 0).then_some(u),
            SliceDelay => s.strip.spec.delay_ms = u as u16,
            SliceQuality => s.slices.quality = n as u8,
            CutGap => s.cuts.gaps.gap = u,
            CutThreshold => s.cuts.gaps.threshold = u as u8,
            Limit => self.export.set_limit(Some(u)),
            Position => s.sizing.position = u as u8,
            PaddingBlur | PaddingShade => s.sizing.padding.set(p == PaddingShade, u as u8),
            Width => {
                s.sizing.size.0 = u;
                if s.sizing.circle {
                    s.sizing.size.1 = u;
                } else if s.sizing.mode == SizeMode::Proportional {
                    s.sizing.size.1 = ((u * h + w / 2) / w).max(1)
                }
            }
            Height => {
                s.sizing.size.1 = u;
                if s.sizing.circle {
                    s.sizing.size.0 = u;
                } else if s.sizing.mode == SizeMode::Proportional {
                    s.sizing.size.0 = ((u * w + h / 2) / h).max(1)
                }
            }
            HeadSize => {
                if let Some(face) = &mut s.people {
                    face.coverage = n as u8;
                    s.rect = face.frame(s.ratio);
                }
            }
            RatioW | RatioH => {
                let (a, b) = s.ratio;
                s.set_ratio((w, h), if p == RatioW { (u, b) } else { (a, u) });
            }
            X | Y if self.tool == Tool::Crop && s.ratio.0 > 0 => {
                if p == X {
                    s.rect.x = u.min(w - s.rect.w)
                } else {
                    s.rect.y = u.min(h - s.rect.h)
                }
            }
            CropW | CropH if self.tool == Tool::Crop && s.ratio.0 > 0 => {
                let (side, edge) = if p == CropW {
                    (pico::crop::Side::Right, u + s.rect.x)
                } else {
                    (pico::crop::Side::Bottom, u + s.rect.y)
                };
                s.rect = s.rect.pull(side, edge, (w, h), s.ratio);
            }
            X => {
                s.rect.x = u.min(w - 1);
                s.rect.w = s.rect.w.min(w - s.rect.x);
                s.ratio = (0, 0)
            }
            Y => {
                s.rect.y = u.min(h - 1);
                s.rect.h = s.rect.h.min(h - s.rect.y);
                s.ratio = (0, 0)
            }
            TrimThreshold | TrimMargin => {
                if let Some(t) = &mut s.trim {
                    if p == TrimThreshold {
                        t.threshold = u as u8;
                    } else {
                        t.margin = u;
                    }
                    self.update_trim(cx);
                }
                return;
            }
            CropW => {
                s.rect.w = u.min(w - s.rect.x);
                s.ratio = (0, 0)
            }
            CropH => {
                s.rect.h = u.min(h - s.rect.y);
                s.ratio = (0, 0)
            }
            Threshold => {
                s.white = n as u8;
                s.key.mode = Match::White(s.white)
            }
            AlphaSpecks => s.alpha.specks = n as u16,
            AlphaLow => s.alpha.low = n as u8,
            AlphaHigh => s.alpha.high = n as u8,
            AlphaAmount => s.alpha.amount = n as u8,
            AlphaOpacity => s.alpha.opacity = n as u8,
            Cutoff => s.line_art.cutoff = n as u8,
            Solid => s.line_art.solid = n as u8,
            BgBlur | BgDesaturate | BgEv => {
                let Some(v) = s.key.defocus.as_mut() else {
                    return;
                };
                match p {
                    BgBlur => v.blur = n as u8,
                    BgEv => v.ev = n as i8,
                    _ => v.desaturate = n as u8,
                }
            }
            PaintOffset => {
                self.offset_paint(Some(n as f32 / 1000.), cx);
                return;
            }
            PaintOpacity => {
                if let Some(v) = &mut s.vector {
                    let c = v.colors()[s.swatch].0;
                    let color = v.at(c, s.paint_slot).0;
                    self.edit_paint(color, n as u8, cx);
                    return;
                }
            }
            Amount => s.key.amount = n as u8,
            ProtectTolerance => {
                if let Some(p) = &mut s.key.protection {
                    p.tolerance = n as u8
                }
            }
            Falloff => s.key.falloff = n as u8,
            PairCut => s.compare.pair.position = u as u8,
            PairGap => s.compare.pair.gap = u as u8,
            DiffX | DiffY => {
                s.compare.adjust_axis(p == DiffX, n);
                self.refresh(cx);
                return;
            }
            DiffThreshold => s.compare.set_threshold(n as u8),
            MapTolerance => s.remap.tolerance = n as u8,
            MapFeather => s.remap.falloff = n as u8,
            Tolerance => {
                s.tol = n as u8;
                s.key.mode = Match::Sample(s.sample, s.tol)
            }
            Fringe => s.key.fringe = u as u8,
            Grow => s.key.grow = n as i8,
            Angle if s.correct.rotate => s.correct.turn = n,
            Angle => s.correct.angle = n,
            Inset => s.correct.inset = n as u8,
            Density => s.correct.scan.ink = n as u8,
            EdgeAlign => s.key.align = u as u8,
            Feather => s.key.feather = n as f32 / 10.,
            Specks => s.key.specks = n as u16,
            Holes => s.key.holes = n as u16,
            Radius => s.key.radius = n as u8,
            Ev => t.ev = n,
            CurveValue => t.curves.0[s.curve_channel].0[s.curve_point] = n as u8,
            BlackPoint | WhitePoint => {
                let (lo, hi) = t.points();
                if p == BlackPoint {
                    t.set_points(n.clamp(0, hi as i32 - 1) as u8, hi)
                } else {
                    t.set_points(lo, n.clamp(lo as i32 + 1, 255) as u8)
                }
            }
            Light => t.light = n,
            Contrast => t.contrast = n,
            BandHue => t.mixer.bands[s.band].hue = n as i8,
            BandSat => t.mixer.bands[s.band].saturation = n as i8,
            BandLight => t.mixer.bands[s.band].light = n as i8,
            Hue => t.hue = n,
            Tint => t.tint = n,
            Highlights => t.highlights = n,
            Shadows => t.shadows = n,
            Saturation => t.saturation = n,
            Warmth => t.warmth = n,
            Gamma => t.gamma = n,
            Opacity => t.opacity = n - 100,
            Fade => s.vignette.strength = n as u8,
            Inner => s.vignette.clear = n as u8,
            Mix => s.duo.mix = n as u8,
            Dither => s.poster.dither = n as u8,
            Grain => s.poster.grain = n as u8,
            GradeLight => {
                if let Some(g) = &mut s.grade {
                    g.light = n as u8
                }
            }
            GradeColor => {
                if let Some(g) = &mut s.grade {
                    g.color = n as u8
                }
            }
            Noise => s.noise = n as u8,
            Strength => s.strength = u,
            OutlineWidth => s.outline.width = u as u8,
            OutlineThreshold => s.outline.threshold = u as u8,
            Pad => s.pad = [u; 4],
            Side(i) => s.pad[i] = u,
            ShadowOpacity => s.shadow.opacity = u as u8,
            ShadowBlur => s.shadow.blur = u as u8,
            CenterX => s.gradient.center.0 = u as f32 / 100.,
            CenterY => s.gradient.center.1 = u as f32 / 100.,
            GradientAngle => s.gradient.angle = u as u16,
            ShadowOffset => s.shadow.offset = n,
            PhotoX | PhotoY | PhotoBlur => {
                let Some(photo) = &mut s.photo else { return };
                match p {
                    PhotoX => photo.x = u as u8,
                    PhotoY => photo.y = u as u8,
                    _ => photo.blur = u as u8,
                }
            }
            Round => s.round = u,
            BrushSize => {
                s.diameter = u;
                cx.notify();
                return;
            }
            BrushTolerance => {
                s.brush_tol = n as u8;
                if s.live_wand
                    && s.stroke_tool == crate::StrokeTool::Wand
                    && let Some(last) = s.refine.strokes.last_mut()
                    && let Footprint::Wand(area) = &last.shape
                    && area.tolerance() != s.brush_tol
                    && let Some(doc) = &self.doc
                    && let Ok(updated) = Stroke::deferred_wand(
                        doc.current.image.pixels.clone(),
                        last.points[0],
                        s.brush_tol,
                        last.add,
                    )
                {
                    *last = Arc::new(updated);
                    s.redo.clear();
                    self.changed(cx);
                    return;
                }
                cx.notify();
                return;
            }
            CloneOpacity => s.clone_opacity = n as u8,
            ShapeSoftness => {
                s.shape_softness = n as u8;
                if s.live_shape
                    && s.last_shape(self.tool)
                        .is_some_and(|last| last.softness != s.shape_softness)
                {
                    Arc::make_mut(s.refine.strokes.last_mut().unwrap()).softness = s.shape_softness;
                    s.redo.clear();
                    self.changed(cx);
                    return;
                }
                cx.notify();
                return;
            }
            Softness => {
                s.softness = n as u8;
                cx.notify();
                return;
            }
            PenWidth => s.mark.width = u,
            StartNumber => s.mark.number = u,
            LensDiameter => s.mark.lens.diameter = u,
            LensFactor => s.mark.lens.factor = u as u8,
            MeasureSize => s.mark.measure_size = u,
            LabelSize => s.mark.size = u,
            InkOpacity => s.mark.opacity = n as u8,
            StampX | StampY => {
                if let Some(layer) = s.placement((w, h)) {
                    let r = layer.bounds(&s.stamp);
                    let (x, y) = if p == StampX {
                        (n, r.y as i32)
                    } else {
                        (r.x as i32, n)
                    };
                    layer.place(&mut s.stamp, x, y);
                }
            }
            StampWidth => s.stamp.width = n as u8,
            ModulePitch => s.stamp.width_px = Some(u * s.stamp.module_side()),
            OverlayWidth => s.stamp.width_px = Some(u),
            StampAngle => s.stamp.angle = n,
            StampOpacity => s.stamp.opacity = n as u8,
            StampGap => s.stamp.gap = n as u8,
            StampMargin => s.stamp.margin = n as u8,
            VariantEdge => {
                s.variants.value = u;
                cx.notify();
                return;
            }
            VariantBase => s.variants.plan.base = u,
            VariantQuality => s.variants.plan.quality = n as u8,
            Quality => self.export.quality = n as u8,
            PaletteSize => self.export.palette_size = n as usize,
            Colors => self.export.trace.colors = n as usize,
            TraceAlpha => self.export.trace.alpha = n as u8,
            Speckle => self.export.trace.speckle = n as u8,
            Binary => self.export.trace.threshold = n as u8,
            _ => return,
        }
        if self.tool == Tool::Slices && matches!(p, X | Y | CropW | CropH) {
            s.cut_change();
            cx.notify();
            return;
        }
        self.changed(cx)
    }
    pub(super) fn typed_preview(&self) -> Option<Color> {
        let f = self.field.as_ref().filter(|f| f.param == PreviewColor)?;
        parse_hex(&f.text)
    }

    pub(super) fn commit_field(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(field) = self.field.take() else {
            return true;
        };
        cx.notify();
        let Field { param, text, .. } = &field;
        if *param != PreviewColor && *text == self.value_text(*param) {
            return true;
        }
        if matches!(
            param,
            Target
                | Sample
                | BlankColor
                | PreviewColor
                | BatchInk
                | BatchCanvas
                | BatchMatte
                | BatchStamp
        ) {
            if let Some(c) = parse_hex(text) {
                if *param == PreviewColor {
                    self.custom_backdrop = c;
                    self.backdrop = Some(number(c));
                    self.dismiss_backdrop(cx);
                } else if *param == BatchStamp {
                    self.batch_command(
                        ui::batch::BatchCommand::Watermark(ui::batch::Watermark::Color(c)),
                        cx,
                    )
                } else if *param == BatchCanvas {
                    self.batch_command(ui::batch::BatchCommand::Canvas(Some(c)), cx)
                } else if *param == BatchMatte {
                    self.batch_command(ui::batch::BatchCommand::Matte(Some(c)), cx)
                } else if *param == BatchInk {
                    self.batch_command(ui::batch::BatchCommand::Ink(c), cx)
                } else if *param == BlankColor {
                    if let Some(b) = &mut self.blank {
                        b.background = Some(c)
                    }
                    self.error = false;
                    self.note.clear()
                } else if *param == Sample && self.tool == Tool::Remap {
                    self.select_mapping(c, cx)
                } else if *param == Sample {
                    self.settings.sample = c;
                    self.settings.key.ramp = None;
                    self.settings.key.mode = Match::Sample(c, self.settings.tol);
                    self.changed(cx);
                } else {
                    self.set_color(c, cx);
                }
                return true;
            }
            self.message(tr!("请输入 3 或 6 位十六进制颜色"), true, cx);
        } else {
            let (_, min, max) = self.range(*param);
            if let Some(value) = param.parse(text)
                && (min..=max).contains(&value)
            {
                self.set_number(*param, value, cx);
                return true;
            }
            let (min, max) = (param.format_number(min), param.format_number(max));
            self.message(trf!("请输入 {min} 到 {max} 之间的数值"), true, cx)
        }
        self.field = Some(field);
        false
    }

    pub(super) fn key_down(
        &mut self,
        e: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy.is_some() {
            #[cfg(target_os = "macos")]
            if let Some(p) = &self.pages
                && e.keystroke.key == "escape"
            {
                p.stop();
                cx.notify();
            }
            return;
        }
        let k = &e.keystroke;
        if self.popup.is_some() && self.popup_key(k, window, cx) {
            return;
        }
        // Preserve existing canvas Tab shortcuts and text editing. Option-Tab
        // can always enter the controls from an object selection on the canvas.
        let child_focus = !self.focus.is_focused(window) && window.focused(cx).is_some();
        if child_focus && !k.modifiers.modified() {
            match k.key.as_str() {
                "enter" | "space" => return, // GPUI activates the focused button on key-up.
                "escape" => {
                    window.focus(&self.focus, cx);
                    cx.notify();
                    return;
                }
                _ => {}
            }
        }
        let object_tab = self.viewing()
            || self.free_slicing()
            || matches!(self.tool, self::Tool::Region | self::Tool::Mark)
            || self.tool == self::Tool::Compare && !self.settings.compare.sharing;
        if k.key == "tab"
            && !k.modifiers.platform
            && !k.modifiers.control
            && self.field.is_none()
            && !self.entry.active
            && !self.backdrop_menu
            && (child_focus
                || k.modifiers.alt
                || !object_tab
                || self.batch.is_some()
                || self.blank.is_some())
        {
            if k.modifiers.shift {
                window.focus_prev(cx);
            } else {
                window.focus_next(cx);
            }
            window.dispatch_action(Box::<ui::RevealFocus>::default(), cx);
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if self.entry.active {
            self.entry_key(k, window, cx);
            return;
        }
        let cmd = k.modifiers.platform || k.modifiers.control;
        let key = k.key.as_str();
        if let Some(f) = &mut self.field {
            match (cmd, key) {
                (false, "escape") if f.param == PreviewColor => self.dismiss_backdrop(cx),
                (false, "escape") => {
                    self.field = None;
                    if let Some(b) = &mut self.batch {
                        b.status(String::new());
                    }
                    self.note.clear()
                }
                (false, "enter" | "tab") => {
                    let next = f
                        .param
                        .adjacent(k.modifiers.shift, self.settings.paint == Treatment::Adjust);
                    if self.commit_field(cx)
                        && key == "tab"
                        && let Some(p) = next
                    {
                        self.dispatch(Command::Focus(p), window, cx);
                    }
                }
                (false, "up" | "down")
                    if !matches!(
                        f.param,
                        Sample
                            | Target
                            | BlankColor
                            | PreviewColor
                            | BatchInk
                            | BatchCanvas
                            | BatchMatte
                            | BatchStamp
                    ) =>
                {
                    let p = f.param;
                    let n = p.parse(&f.text);
                    let (current, min, max) = self.range(p);
                    let step = if k.modifiers.shift { 10 } else { 1 };
                    let delta = if key == "up" { step } else { -step };
                    self.field = None;
                    self.set_number(
                        p,
                        n.unwrap_or(current).saturating_add(delta).clamp(min, max),
                        cx,
                    );
                    self.dispatch(Command::Focus(p), window, cx);
                }
                (true, "a") => f.selected = true,
                (true, "c") => cx.write_to_clipboard(ClipboardItem::new_string(f.text.clone())),
                (false, "backspace" | "delete") => {
                    if f.selected {
                        f.text.clear();
                        f.selected = false
                    } else {
                        f.text.pop();
                    }
                }
                _ => {
                    let text = if cmd && key == "v" {
                        cx.read_from_clipboard()
                            .and_then(|c| c.text())
                            .unwrap_or_default()
                    } else if !cmd && key.len() == 1 {
                        key.into()
                    } else {
                        return;
                    };
                    let hex = matches!(
                        f.param,
                        Target
                            | Sample
                            | BlankColor
                            | PreviewColor
                            | BatchInk
                            | BatchCanvas
                            | BatchMatte
                            | BatchStamp
                    );
                    let value = text.trim().trim_start_matches('#');
                    let mut next = if f.selected {
                        String::new()
                    } else {
                        f.text.clone()
                    };
                    next.push_str(&value.to_ascii_uppercase());
                    let allowed = if hex {
                        next.bytes().all(|c| c.is_ascii_hexdigit())
                    } else {
                        let digits = next.strip_prefix('-').unwrap_or(&next);
                        digits.bytes().all(|c| {
                            c.is_ascii_digit()
                                || c == b'.'
                                    && matches!(
                                        f.param,
                                        Feather
                                            | Angle
                                            | Inset
                                            | PaintOffset
                                            | Ev
                                            | BgEv
                                            | MmW
                                            | MmH
                                    )
                        }) && digits.matches('.').count() <= 1
                    };
                    let max_len = if matches!(f.param, Param::Batch(ui::batch::Number::First)) {
                        8
                    } else {
                        6
                    };
                    if next.len() <= max_len && allowed && !value.is_empty() {
                        f.text = next;
                        f.selected = false;
                    }
                }
            }
            cx.notify();
            return;
        }
        if self.backdrop_menu {
            if matches!(key, "escape" | "enter") {
                self.dismiss_backdrop(cx);
            }
            return;
        }
        use Command::*;
        if !cmd
            && self.batch.is_none()
            && self.blank.is_none()
            && self.qr.is_none()
            && self.finder.is_none()
            && self.scroll_key(key)
        {
            cx.notify();
            return;
        }
        if self.viewing()
            && !cmd
            && !matches!(
                key,
                "enter"
                    | "escape"
                    | "f"
                    | "g"
                    | "i"
                    | "left"
                    | "right"
                    | "space"
                    | "+"
                    | "="
                    | "-"
                    | "tab"
            )
        {
            return;
        }
        let step = if k.modifiers.shift { 10 } else { 1 };
        let a = match (cmd, key) {
            (false, "tab") if self.viewing() && !e.is_held => Filmstrip,
            (false, "f") if !e.is_held => Viewer,
            (false, "enter" | "escape") if self.viewing() => Viewer,
            (false, "left" | "right") if self.viewing() => Neighbor(key == "right"),
            (false, "tab")
                if self.tool == self::Tool::Compare && !self.settings.compare.sharing =>
            {
                Compare(ui::compare::Action::Locate(k.modifiers.shift))
            }
            (false, "tab") if self.free_slicing() => {
                Slices(ui::slices::SliceCommand::Next(k.modifiers.shift))
            }
            (false, "delete" | "backspace") if self.drawing_polygon() => Undo,
            (false, "delete" | "backspace") if self.free_slicing() => {
                Slices(ui::slices::SliceCommand::Remove)
            }
            (false, "tab") if self.tool == self::Tool::Region => CycleRegion(k.modifiers.shift),
            (false, "tab") if self.tool == self::Tool::Mark => CycleMark(k.modifiers.shift),
            (false, "v") if self.tool == self::Tool::Mark => MoveMark(!self.settings.moving_mark),
            (false, "backspace" | "delete") if self.tool == self::Tool::Mark => DeleteMark,
            (false, "up") => Nudge(0, -step),
            (false, "down") => Nudge(0, step),
            (false, "left") => Nudge(-step, 0),
            (false, "right") => Nudge(step, 0),
            (true, "f")
                if self.tool == self::Tool::Read && !self.settings.reading.lines.is_empty() =>
            {
                self.settings.reading.search = false;
                Read(ui::read::ReadCommand::Search)
            }
            (true, "k") => Find,
            (true, "/") => Guide,
            (true, "o") => Open,
            (true, "v") if k.modifiers.shift => PasteOver,
            (true, "v") => Paste,
            (true, "c") => Copy,
            (true, "s") if k.modifiers.alt => QuickSave,
            (true, "s") => {
                if k.modifiers.shift
                    || matches!(self.tool, self::Tool::Export | self::Tool::Variants)
                {
                    Save
                } else {
                    Tool(self::Tool::Export)
                }
            }
            (true, "z") if k.modifiers.shift => Redo,
            (true, "z") => Undo,
            (true, "y") => Redo,
            (true, "w") => Close,
            (true, "q") => Quit,
            (true, "n") if k.modifiers.shift => Blank,
            (true, "n") => NewWindow,
            (true, "0") => Zoom(0),
            (true, "1") => Zoom(100),
            (_, "=" | "+") => Zoom(10),
            (_, "-") => Zoom(-10),
            (false, "escape") => Reset,
            (false, "enter") => {
                #[cfg(target_os = "macos")]
                if self.pages.is_some() {
                    self.dispatch(Apply, window, cx);
                    return;
                }
                if self.tool == self::Tool::Export && self.blank.is_none() {
                    Save
                } else {
                    Apply
                }
            }
            (false, "space") if !e.is_held => Before,
            (false, "i") => Inspect,
            (false, "t") if cfg!(target_os = "macos") => Tool(self::Tool::Read),
            #[cfg(target_os = "macos")]
            (false, "[" | "]") if self.pages.is_some() => {
                Pages(ui::pages::Action::Mark(key == "["))
            }
            (false, "w")
                if matches!(self.tool, self::Tool::Key | self::Tool::Local)
                    && self.settings.vector.is_none() =>
            {
                StrokeTool(crate::StrokeTool::Wand)
            }
            (false, "g") => PixelGrid,
            (false, "[" | "]")
                if self.can_sample_area() && self.batch.is_none() && self.blank.is_none() =>
            {
                SampleArea(key == "]")
            }
            (false, "m")
                if matches!(
                    self.tool,
                    self::Tool::Key | self::Tool::Local | self::Tool::Alpha | self::Tool::Remap
                ) =>
            {
                Mask
            }
            (false, "[" | "]")
                if matches!(self.tool, self::Tool::Key | self::Tool::Local)
                    && self.settings.brush != 0
                    && self.settings.stroke_tool == crate::StrokeTool::Brush
                    && self.batch.is_none()
                    && self.blank.is_none() =>
            {
                let d = self.settings.diameter as i32;
                let step = (d / 8).max(1);
                self.set_number(
                    BrushSize,
                    if key == "[" { d - step } else { d + step }.clamp(1, 512),
                    cx,
                );
                return;
            }
            (false, "b") => Tool(self::Tool::Local),
            (false, "1") => Tool(self::Tool::Key),
            (false, "2") => Tool(self::Tool::Crop),
            (false, "3") => Tool(self::Tool::Size),
            (false, "4") => Tool(self::Tool::Tone),
            (false, "5") => Tool(self::Tool::Region),
            (false, "6") => Tool(self::Tool::Frame),
            (false, "7") => Tool(self::Tool::Filter),
            (false, "8") => Tool(self::Tool::Mark),
            (false, "0") => Tool(self::Tool::Stamp),
            (false, "9") => Tool(self::Tool::Correct),
            _ => return,
        };
        self.dispatch(a, window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::{Param::*, parse_hex};
    #[test]
    fn accepted_number_formats() {
        assert_eq!(Feather.parse("2.8"), Some(28));
        assert_eq!(Feather.parse(".3"), Some(3));
        assert_eq!(Feather.parse("0.04"), None);
        assert_eq!(Grow.parse("-3"), Some(-3));
        assert_eq!(Width.parse("4.2"), None);
        assert_eq!(parse_hex("#f2c"), Some([255, 34, 204]));
        assert_eq!(parse_hex("123456"), Some([18, 52, 86]));
        assert_eq!(parse_hex("fffg"), None);
        assert_eq!(parse_hex("abcdef10"), None);
        assert_eq!(Width.adjacent(false, false), Some(Height));
        assert_eq!(Channel(2).adjacent(true, false), Some(Channel(1)));
    }
}
