//! The current region shares its numeric fields with crop and OCR. Other
//! rectangles stay editable until the entire set is committed as one step.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Treatment {
    Mosaic,
    Blur,
    Cover,
    Erase,
    Repair,
    Sample,
    Adjust,
}

#[derive(Default)]
pub(super) struct Regions {
    pub others: Vec<Rect>,
    pub active: bool,
    pub redo: Vec<Rect>,
    pub clone_anchor: Option<Rect>,
}
impl Settings {
    pub(super) fn set_ratio(&mut self, (w, h): (u32, u32), ratio: (u32, u32)) {
        self.trim = None;
        let previous = self.ratio;
        self.ratio = ratio;
        if let Some(people) = &self.people {
            self.rect = people.frame(ratio);
            return;
        }
        if ratio.0 == 0 || ratio.1 == 0 {
            return;
        }
        if let RatioChoice::Pixels(reference) = self.ratio_choice {
            // Both numeric fields are committed independently. Refit against
            // the same reference frame until the user actually moves a handle.
            let contained = |base: Rect, ratio| {
                let r = Rect::between((0, 0), (base.w - 1, base.h - 1), pico::crop::reduced(ratio));
                Rect {
                    x: base.x + (base.w - r.w) / 2,
                    y: base.y + (base.h - r.h) / 2,
                    ..r
                }
            };
            let base = if contained(reference, previous) == self.rect {
                reference
            } else {
                self.rect
            };
            self.ratio_choice = RatioChoice::Pixels(base);
            self.rect = contained(base, ratio);
            return;
        }
        let r = Rect::between((0, 0), (w - 1, h - 1), pico::crop::reduced(ratio));
        self.rect = Rect {
            x: (w - r.w) / 2,
            y: (h - r.h) / 2,
            ..r
        };
    }
    pub(super) fn region_edit(&self) -> Option<Edit> {
        if !self.regions.active {
            return None;
        }
        let mut rects = self.regions.others.clone();
        rects.push(self.rect);
        let paint = self.paint_mode();
        Some(if self.outside {
            Edit::Outside(pico::brush::Outside::Boxes(rects, paint))
        } else {
            Edit::Regions(rects, paint)
        })
    }
    pub(super) fn brush_edit(&self) -> Edit {
        let brush = pico::brush::Brush {
            effect: self.paint_mode(),
            strokes: self.refine.strokes.clone(),
        };
        if self.outside {
            Edit::Outside(pico::brush::Outside::Strokes(brush))
        } else {
            Edit::Brush(brush)
        }
    }
    pub(crate) fn spotlight(&mut self) {
        self.paint = Treatment::Adjust;
        self.outside = true;
        self.tone = Tone {
            ev: -15,
            saturation: -30,
            ..Default::default()
        };
    }
    pub(super) fn clone_sample(&self) -> Option<pico::repair::Sample> {
        let (u, v) = self.donor?;
        let center = |r: Rect| (r.x + r.w / 2, r.y + r.h / 2);
        let (x, y) = if self.regions.active {
            center(self.regions.clone_anchor.unwrap_or(self.rect))
        } else {
            let stroke = self.refine.strokes.first()?;
            match &stroke.shape {
                Footprint::Mask(patch) => center(patch.bounds()),
                Footprint::Marquee { .. } => center(Rect::between(
                    *stroke.points.first()?,
                    *stroke.points.last()?,
                    (0, 0),
                )),
                _ => *stroke.points.first()?,
            }
        };
        Some(pico::repair::Sample {
            dx: u as i32 - x as i32,
            dy: v as i32 - y as i32,
            opacity: self.clone_opacity,
        })
    }
    fn paint_mode(&self) -> Paint {
        match self.paint {
            Treatment::Mosaic => Paint::Mosaic(self.strength),
            Treatment::Blur => Paint::Blur(self.strength),
            Treatment::Cover => Paint::Cover(Some(self.target)),
            Treatment::Repair => Paint::Repair,
            // No donor yet when rendering the selection mask on its own.
            Treatment::Sample => {
                Paint::Clone(self.clone_sample().unwrap_or(pico::repair::Sample {
                    dx: 0,
                    dy: 0,
                    opacity: 0,
                }))
            }
            Treatment::Erase => Paint::Cover(None),
            Treatment::Adjust => Paint::Tone(self.tone),
        }
    }
    pub(super) fn new_region(&mut self, rect: Rect) {
        if self.regions.active {
            self.regions.others.push(self.rect);
        }
        self.rect = rect;
        self.regions.active = true;
        self.regions.redo.clear();
    }
    pub(super) fn region_step(&mut self, redo: bool) -> bool {
        let areas = &mut self.regions;
        if redo {
            let Some(next) = areas.redo.pop() else {
                return false;
            };
            if areas.active {
                areas.others.push(self.rect);
            }
            areas.active = true;
            self.rect = next;
        } else if areas.active {
            areas.redo.push(self.rect);
            if let Some(prev) = areas.others.pop() {
                self.rect = prev;
            } else {
                self.rect = Rect::full(self.sizing.size);
                areas.active = false;
            }
        } else {
            return false;
        }
        true
    }
    pub(super) fn focus_region(&mut self, index: usize) {
        let selected = self.regions.others.remove(index);
        self.regions.others.push(self.rect);
        self.rect = selected;
    }
}

impl Pico {
    #[cfg(target_os = "macos")]
    pub(super) fn locate_regions(&mut self, kind: pico::privacy::Kind, cx: &mut Context<Self>) {
        let pixels = self.doc.as_ref().unwrap().current.image.pixels.clone();
        self.job(
            tr!("正在本机检测"),
            move || pico::privacy::locate(&pixels, kind),
            move |app, areas, cx| app.append_detections(areas, kind, cx),
            cx,
        );
    }

    #[cfg(target_os = "macos")]
    pub(super) fn append_detections(
        &mut self,
        areas: Vec<Rect>,
        kind: pico::privacy::Kind,
        cx: &mut Context<Self>,
    ) {
        if areas.is_empty() {
            self.message(trf!("未检测到{}，可手动拖动框选", kind.name()), false, cx);
            return;
        }
        let s = &mut self.settings;
        let mut n = 0;
        if !s.regions.active {
            s.outside = false;
            s.paint = Treatment::Cover; // Solid cover by default, user can change this before applying.
        }
        for area in areas {
            if s.regions.active && (s.rect == area || s.regions.others.contains(&area)) {
                continue;
            }
            s.new_region(area);
            n += 1;
        }
        if n > 0 {
            self.fit();
            self.changed(cx);
        }
        self.message(
            if n == 0 {
                tr!("检测区域已在选区中").into()
            } else {
                trf!("新增 {n} 处{}，请检查有无遗漏", kind.name())
            },
            false,
            cx,
        )
    }
    pub(super) fn cycle_region(&mut self, prev: bool, cx: &mut Context<Self>) {
        let areas = &mut self.settings.regions.others;
        if areas.is_empty() {
            return;
        }
        if prev {
            areas.rotate_right(1);
        }
        std::mem::swap(&mut self.settings.rect, &mut areas[0]);
        if !prev {
            areas.rotate_left(1);
        }
        if self.zoom > 0. {
            let (w, h) = self.size();
            let r = self.settings.rect;
            self.pan = point(
                px(((w - r.w) as f32 / 2. - r.x as f32) * self.zoom),
                px(((h - r.h) as f32 / 2. - r.y as f32) * self.zoom),
            );
        }
        cx.notify()
    }
}
