//! Transfer only reusable parameters between editor windows. Clipboard bytes,
//! document pixels, selection masks and file paths stay out of this slot.
use super::*;
use pico::{batch::Adjustment, mask::Match};

pub(crate) struct Copied(pub Adjustment);
impl Global for Copied {}

impl Pico {
    pub(super) fn copy_adjustment(
        &self,
        index: Option<usize>,
        cx: &mut Context<Self>,
    ) -> Option<Adjustment> {
        let doc = self.doc.as_ref()?;
        let operation = match index {
            Some(i) => doc.steps().nth(i)?.adjustment.clone(),
            None => match &self.pending {
                Some(op) => Adjustment::capture(op, self.size()),
                None => doc.current.adjustment.clone(),
            },
        }?;
        cx.set_global(Copied(operation.clone()));
        cx.refresh_windows();
        Some(operation)
    }
    pub(super) fn paste_adjustment(&mut self, cx: &mut Context<Self>) {
        let Some(slot) = cx.try_global::<Copied>() else {
            self.message(tr!("请先在编辑历史中复制一项调整"), false, cx);
            return;
        };
        if self.pending.is_some() {
            self.message(tr!("请先应用或重置当前调整，再粘贴"), false, cx);
            return;
        }
        let size = self.size();
        let op = slot.0.edit(size);
        let label = op.label();
        let tool = match &op {
            Edit::VectorRules(rules) => {
                let source = self.doc.as_ref().unwrap().current.image.clone();
                let rules = rules.clone();
                let total = rules.items().len();
                self.job(
                    tr!("正在匹配 SVG 原色"),
                    move || rules.resolve(&source),
                    move |app, (colors, n), cx| {
                        let index = colors
                            .colors()
                            .iter()
                            .position(|&(c, _)| colors.at(c, None) != (c, 100))
                            .unwrap_or(0);
                        app.discard(cx);
                        app.enter_tool(Tool::Key);
                        app.settings.vector = Some(colors);
                        app.select_paint(index);
                        app.changed(cx);
                        app.message(trf!("矢量换色已匹配 {n} / {total} 个原色"), false, cx)
                    },
                    cx,
                );
                return;
            }
            Edit::FixedCover(c) => {
                if let Err(e) = c.check(size) {
                    return self.message(e.to_string(), true, cx);
                }
                Tool::Region
            }
            Edit::Key(_) => Tool::Key,
            Edit::Tone(_) => Tool::Tone,
            Edit::Poster(_)
            | Edit::Grade(_)
            | Edit::Duotone(_)
            | Edit::Vignette(_)
            | Edit::Region(..)
            | Edit::Sharpen(_)
            | Edit::Denoise(_) => Tool::Filter,
            Edit::Alpha(_) => Tool::Alpha,
            Edit::LineArt(_) => Tool::Extract,
            Edit::Remap(_) => Tool::Remap,
            Edit::Fit(_) | Edit::Sheet(_) => Tool::Size,
            Edit::Frame(_) => Tool::Frame,
            Edit::Outline(_) => Tool::Outline,
            Edit::Warp(..) => Tool::Correct,
            Edit::Transform(_) => {
                self.discard(cx);
                self.enter_tool(Tool::Crop);
                self.pending = Some(op);
                self.apply(None, cx);
                return;
            }
            _ => return,
        };
        self.discard(cx);
        self.enter_tool(tool);
        let s = &mut self.settings;
        match op {
            Edit::Tone(mut t) => {
                if t.automatic_levels() {
                    t.levels = self.base.as_ref().unwrap().histogram.levels()
                }
                if let Some(channel) = t.curves.first_change() {
                    s.curve_channel = channel;
                    s.tone_tab = ToneTab::Curve;
                } else if !t.mixer.blank() {
                    s.tone_tab = ToneTab::Mixer;
                    s.band = t
                        .mixer
                        .solo
                        .map(usize::from)
                        .or_else(|| t.mixer.bands.iter().position(|b| *b != Default::default()))
                        .unwrap_or(0);
                } else if t.balance.is_some()
                    || [t.hue, t.saturation, t.tint, t.warmth, t.opacity]
                        .iter()
                        .any(|&v| v != 0)
                {
                    s.tone_tab = ToneTab::Color
                }
                s.level_controls = t.fixed_levels;
                s.tone = t
            }
            Edit::Key(k) => {
                match k.mode {
                    Match::Sample(c, tol) => {
                        s.tol = tol;
                        s.sample = c
                    }
                    Match::White(v) if v != 255 => s.white = v,
                    _ => {}
                }
                s.target = k.target.unwrap_or(s.target);
                s.blend_bg = k.gradient.is_some();
                s.gradient = k.gradient.unwrap_or_default();
                if k.adjusted_edges() {
                    s.expanded.insert(Section::Edges);
                }
                s.key = k;
            }
            Edit::Remap(p) => {
                if let Some(item) = p.pairs().first() {
                    s.sample = item.from;
                    s.target = item.to.unwrap_or(item.from);
                }
                s.remap = p;
            }
            Edit::LineArt(a) => {
                s.target = a.tint.unwrap_or(s.target);
                if a.matte.is_some() {
                    s.alternate_art = Default::default();
                }
                s.line_art = a;
            }
            Edit::Alpha(a) => {
                s.target = a.matte.unwrap_or(s.target);
                s.alpha = a;
            }
            Edit::Outline(o) => {
                s.target = o.color;
                s.outline = o
            }
            Edit::Fit(z) => s.sizing = z,
            Edit::Sheet(cfg) => {
                s.sizing = cfg.photo;
                s.print = Some(ui::print::Print {
                    stock: Some(cfg.paper),
                    marks: cfg.marks,
                    gap_mm: cfg.gap_mm,
                    ..ui::print::Print::new(cfg.photo.size, cfg.dpi)
                });
            }
            Edit::Frame(f) => {
                s.pad = f.pad;
                s.vector_crop = f.vector_clip;
                s.split_sides = f.pad != [f.pad[0]; 4] || f.pad[0] > 512;
                s.round = f.radius.min((size.0.min(size.1) / 2).max(1));
                s.key.target = f.background;
                s.target = f.background.unwrap_or(s.target);
                s.cast = f.shadow.is_some();
                s.shadow = f.shadow.unwrap_or_default();
                s.blend_bg = f.gradient.is_some();
                s.gradient = f.gradient.unwrap_or_default();
            }
            Edit::Warp(Warp::Straighten(a, m), scan) => {
                if m == BoundsMode::Expand && scan.mode == Paper::Original {
                    s.correct.rotate = true;
                    s.correct.turn = a;
                } else {
                    s.correct.angle = a;
                }
                s.correct.mode = m;
                s.correct.scan = scan;
            }
            Edit::Poster(p) => {
                s.effect = Effect::Poster;
                s.poster = p;
                s.ink_index = 0;
            }
            Edit::FixedCover(c) => {
                s.paint = Treatment::Cover;
                s.target = c.color;
                for area in c.areas {
                    s.new_region(area);
                }
            }
            Edit::Grade(g) => {
                s.effect = Effect::Grade;
                s.grade = Some(g);
            }
            Edit::Duotone(d) => {
                s.effect = Effect::Duotone;
                s.duo = d;
            }
            Edit::Vignette(v) => {
                s.effect = Effect::Vignette;
                s.vignette = v;
            }
            Edit::Denoise(d) => {
                s.effect = Effect::Denoise;
                s.noise = d;
            }
            Edit::Sharpen(n) => {
                s.effect = Effect::Sharpen;
                s.strength = n / 3;
            }
            Edit::Region(_, Paint::Mosaic(n)) => {
                s.effect = Effect::Mosaic;
                s.strength = n;
            }
            Edit::Region(_, Paint::Blur(n)) => {
                s.effect = Effect::Blur;
                s.strength = n;
            }
            _ => unreachable!(),
        }
        self.changed(cx);
        if self.pending.is_some() {
            self.message(trf!("已粘贴{label}，可继续调整"), false, cx)
        } else {
            self.message(tr!("当前图片已符合这些设置"), false, cx)
        }
    }
}
