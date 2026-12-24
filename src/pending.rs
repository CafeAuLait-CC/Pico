//! Translate tool settings to the current pending edit and preview.
use super::*;

impl Pico {
    pub(super) fn changed(&mut self, cx: &mut Context<Self>) {
        #[cfg(target_os = "macos")]
        if !matches!(self.settings.refine.seed, Seed::Subject(_)) {
            self.settings.subjects = None;
        }
        if self.tool == Tool::Key {
            let s = &mut self.settings;
            s.blend_bg &= s.key.target.is_some() && s.key.defocus.is_none();
            s.key.gradient = s.blend_bg.then_some(s.gradient);
        }
        if self.tool == Tool::Overlay {
            let s = &mut self.settings;
            let dragging = matches!(
                self.drag,
                Some(
                    Drag::Stamp(..)
                        | Drag::ResizeStamp(..)
                        | Drag::ProjectCorner(..)
                        | Drag::Slider(..)
                )
            );
            s.overlay_history.record(&s.stamp, s.vector_marks, dragging);
        }
        if self.tool == Tool::Crop
            && self.settings.trim.as_ref().is_some_and(|t| {
                t.selection().unwrap_or_else(|| Rect::full(self.size())) != self.settings.rect
            })
        {
            self.settings.trim = None;
        }
        if self.tool == Tool::Mark && self.settings.mark.shape == Shape::Text {
            self.settings.mark.label.clone_from(&self.entry.text)
        } else if self.tool == Tool::Stamp {
            self.settings.stamp.text.clone_from(&self.entry.text)
        }
        if self.tool == Tool::Region {
            // Cycling the active rectangle must never change the source offset.
            let regions = &mut self.settings.regions;
            if !regions.active || (regions.others.is_empty() && regions.redo.is_empty()) {
                regions.clone_anchor = None;
            } else if let Some(first) = regions.others.first() {
                regions.clone_anchor.get_or_insert(*first);
            }
        }
        let s = &self.settings;
        let size = self.size();
        let full = Rect::full(size);
        let op = match self.tool {
            Tool::Alpha => {
                let a = s.alpha.normalized();
                if let Some(stencil) = s.stencil.clone() {
                    Some(Edit::Stencil(a, stencil))
                } else {
                    (a != Default::default()).then_some(Edit::Alpha(a))
                }
            }
            Tool::Remap => (!s.remap.pairs().is_empty()).then(|| Edit::Remap(s.remap.clone())),
            Tool::Extract => Some(Edit::LineArt(s.line_art)),
            Tool::Key if s.vector.is_some() => s
                .vector
                .as_ref()
                .filter(|p| p.adjusted())
                .cloned()
                .map(Edit::Repaint),
            Tool::Key if s.key.target.is_none() && s.key.defocus.is_none() && s.photo.is_some() => {
                Some(Edit::ReplaceBackground(
                    s.key,
                    s.refine.clone(),
                    s.photo.clone().unwrap(),
                ))
            }
            Tool::Key => (!s.refine.empty() || s.key.invert).then(|| s.selection()),
            Tool::Crop if matches!(s.ratio_choice, RatioChoice::Pixels(_)) => {
                (s.rect != full || s.ratio != size).then_some(Edit::CropTo {
                    rect: s.rect,
                    size: s.ratio,
                    vector: s.vector_crop,
                })
            }
            Tool::Crop => (s.rect != full).then_some(if s.vector_crop {
                Edit::VectorCrop(s.rect)
            } else {
                Edit::Crop(s.rect)
            }),
            Tool::Size => {
                let z = s.sizing;
                if let Some(sheet) = s.print.and_then(|p| p.sheet(z)) {
                    Some(Edit::Sheet(sheet))
                } else if z.size == size
                    && !z.circle
                    && !(z.mode == SizeMode::Contain && z.padding.solid().is_some())
                {
                    None
                } else if matches!(z.mode, SizeMode::Cover | SizeMode::Contain) || z.circle {
                    Some(Edit::Fit(z))
                } else {
                    Some(Edit::Resize(z.size, z.nearest))
                }
            }
            Tool::Tone => (s.tone != Tone::default()).then_some(Edit::Tone(s.tone)),
            Tool::Region | Tool::Local
                if s.paint == Treatment::Adjust && s.tone == Tone::default() =>
            {
                None
            }
            Tool::Local | Tool::Region
                if s.paint == Treatment::Sample
                    && s.clone_sample().is_none_or(|v| (v.dx, v.dy) == (0, 0)) =>
            {
                None
            }
            Tool::Region => s.region_edit(),
            Tool::Local => (!s.refine.strokes.is_empty()).then(|| s.brush_edit()),
            Tool::Outline => Some(Edit::Outline(pico::outline::Outline {
                color: s.target,
                ..s.outline
            })),
            Tool::Frame => {
                let frame = pico::frame::Frame {
                    pad: s.pad,
                    radius: s.round,
                    vector_clip: s.vector_crop && s.round > 0 && !s.cast && s.photo.is_none(),
                    background: s.key.target,
                    photo: s.photo.clone(),
                    gradient: (s.blend_bg && s.photo.is_none()).then_some(s.gradient),
                    shadow: s.cast.then_some(s.shadow),
                };
                (frame != Default::default()).then_some(Edit::Frame(frame))
            }
            Tool::Filter => match s.effect {
                Effect::Sharpen => Some(Edit::Sharpen(s.strength * 3)),
                Effect::Blur => Some(Edit::Region(full, Paint::Blur(s.strength))),
                Effect::Mosaic => Some(Edit::Region(full, Paint::Mosaic(s.strength))),
                Effect::Denoise => Some(Edit::Denoise(s.noise)),
                Effect::Vignette => Some(Edit::Vignette(s.vignette)),
                Effect::Duotone => Some(Edit::Duotone(s.duo)),
                Effect::Poster => Some(Edit::Poster(s.poster.clone())),
                Effect::Grade => s
                    .grade
                    .filter(|g| g.light != 0 || g.color != 0)
                    .map(Edit::Grade),
            },
            Tool::Overlay
                if s.vector_marks
                    && s.stamp.svg.is_some()
                    && s.stamp.quad.is_none()
                    && s.stamp.blend == pico::stamp::Blend::Normal =>
            {
                Some(Edit::VectorStamp(s.stamp.clone()))
            }
            Tool::Stamp | Tool::Overlay => s.stamp.ready().then(|| Edit::Stamp(s.stamp.clone())),
            Tool::Mark => {
                let marks = s.ink.snapshot(&s.mark);
                if let Some(group) = &s.revising {
                    group.changed(marks, s.vector_marks)
                } else {
                    (!marks.is_empty()).then_some(if s.vector_marks {
                        Edit::VectorMarks(marks)
                    } else {
                        Edit::Marks(marks)
                    })
                }
            }
            Tool::Correct => s
                .correct
                .pending(size)
                .then(|| Edit::Warp(s.correct.warp(), s.correct.scan())),
            Tool::Read => {
                self.settings.reading.clear();
                None
            }
            Tool::Browse
            | Tool::History
            | Tool::Compare
            | Tool::Variants
            | Tool::Slices
            | Tool::Export => None,
        };
        self.pending = op;
        self.refresh(cx);
    }

    pub(super) fn preview_op(&self) -> Option<Edit> {
        if self.tool == Tool::Compare {
            return self.settings.compare.preview();
        }
        if self.mask {
            return Some(if self.tool == Tool::Remap {
                Edit::Remap(self.settings.remap.clone())
            } else if self.tool == Tool::Alpha {
                let mode = if self.settings.alpha.output == pico::alpha::Output::Inverted {
                    pico::alpha::Output::Inverted
                } else {
                    pico::alpha::Output::Mask
                };
                let alpha = pico::alpha::Alpha {
                    output: mode,
                    ..self.settings.alpha
                };
                if let Some(stencil) = self.settings.stencil.clone() {
                    Edit::Stencil(alpha, stencil)
                } else {
                    Edit::Alpha(alpha)
                }
            } else if self.tool == Tool::Local {
                self.settings.brush_edit()
            } else {
                self.settings.selection()
            });
        }
        if self.tool == Tool::Correct && self.settings.correct.editing() {
            return None;
        }
        match &self.pending {
            Some(Edit::Crop(_) | Edit::VectorCrop(_) | Edit::CropTo { .. }) | None => None,
            op => op.clone(),
        }
    }
    pub(super) fn refresh(&mut self, cx: &mut Context<Self>) {
        self.note.clear();
        self.error = false;
        self.settings.pieces = None;
        self.settings.sizes = None;
        self.settings.loss = None;
        self.settings.proof.spot = None;
        self.revision += 1;
        self.preview_drag(cx);
        if self.live_export() {
            self.queue_export(cx);
            cx.notify();
            return;
        }
        self.before = false;
        self.split = None;
        if self.preview_op().is_none() {
            if let Some(p) = self.preview.take() {
                cx.drop_image(p.texture.data, None);
            }
        } else {
            self.schedule(cx);
        }
        cx.notify();
    }
}
