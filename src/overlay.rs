use super::*;
use anyhow::{Context as _, Result, bail, ensure};
use pico::stamp::Stamp;

pub(super) fn single_image(item: ClipboardItem) -> Result<Source> {
    let mut markup = None;
    for entry in item.entries {
        match entry {
            ClipboardEntry::Image(i) => {
                return files::decode(i.bytes, i.format == ImageFormat::Svg);
            }
            ClipboardEntry::ExternalPaths(paths) => {
                ensure!(paths.0.len() == 1, tr!("请一次复制一张图片"));
                return files::open(&paths.0[0]);
            }
            ClipboardEntry::String(s) => markup = Some(s.into_text()),
        }
    }
    if let Some(text) = markup {
        return pico::transfer::parse(&text).context(tr!("剪贴板里没有可用的图片"));
    }
    bail!(tr!("请先复制一张图片"))
}

impl Pico {
    pub(super) fn paste_over(&mut self, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else {
            self.message(tr!("请先复制一张图片"), true, cx);
            return;
        };
        self.place_overlay(
            tr!("正在粘贴"),
            move |canvas| {
                let src = single_image(item)?;
                ensure!(
                    src.pixels.pixels().any(|p| p[3] > 0),
                    tr!("剪贴板中的图片完全透明")
                );
                Ok(Stamp::from_source(canvas, src))
            },
            cx,
        )
    }
    /// Resolve both parts off-thread before committing either of them. The
    /// destination can have new dimensions after an uncommitted crop/resize.
    pub(super) fn place_overlay(
        &mut self,
        title: &'static str,
        make: impl FnOnce((u32, u32)) -> Result<Stamp> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(doc) = &self.doc else { return };
        let base = doc.current.image.clone();
        let op = self.pending.clone();
        let ready = self
            .preview
            .as_ref()
            .filter(|p| p.revision == self.revision && p.exported.is_none() && !self.mask)
            .map(|p| (p.image.clone(), p.texture.clone()));
        self.job(
            title,
            move || {
                let commit = if let Some(op) = op {
                    let (image, tex) = if let Some(cached) = ready {
                        cached
                    } else {
                        let image = base.edited(op.clone())?;
                        let tex = tasks::texture(&image.pixels);
                        (image, tex)
                    };
                    Some((op, image, tex))
                } else {
                    None
                };
                let target = commit.as_ref().map_or(&base, |(_, image, _)| image);
                Ok((make(target.pixels.dimensions())?, commit))
            },
            |app, (stamp, commit), cx| {
                app.close_qr();
                app.blank = None;
                let view = (app.size(), app.zoom, app.pan, app.read_view);
                if let Some((op, image, tex)) = commit {
                    if app
                        .preview
                        .as_ref()
                        .is_some_and(|p| Arc::ptr_eq(&p.texture.data, &tex.data))
                    {
                        app.preview = None;
                    }
                    app.doc.as_mut().unwrap().apply_edit(image, &op);
                    app.set_base(tex, cx);
                    if view.0 == app.size() {
                        app.zoom = view.1;
                        app.pan = view.2;
                        app.read_view = view.3
                    }
                } else {
                    app.discard(cx);
                }
                app.enter_tool(Tool::Overlay);
                app.settings.stamp = stamp;
                app.changed(cx);
            },
            cx,
        );
    }
}

use pico::stamp::Cutout;
#[derive(Clone)]
pub(super) struct OverlayInput {
    source: Source,
    pub mode: Cutout,
    pub trim: bool,
    vector: bool,
}
impl Pico {
    pub(super) fn copy_overlay(&mut self, cx: &mut Context<Self>) {
        if self.tool != Tool::Overlay || self.settings.stamp.logo.is_none() {
            return;
        }
        let canvas = self.size();
        let config = self.settings.stamp.clone();
        let cached = self
            .settings
            .layer
            .clone()
            .filter(|layer| layer.matches(canvas, &config));
        self.job(
            tr!("正在复制贴图"),
            move || {
                let layer = match cached {
                    Some(layer) => layer,
                    None => Arc::new(config.layer(canvas)?),
                };
                Export {
                    clear_hidden: true,
                    ..Default::default()
                }
                .encode(layer.pixels())
            },
            |app, bytes, cx| {
                cx.write_to_clipboard(ClipboardItem::new_image(&Image::from_bytes(
                    ImageFormat::Png,
                    bytes,
                )));
                app.message(tr!("已复制贴图 PNG，不含底图"), false, cx);
            },
            cx,
        )
    }
    pub(super) fn prepare_overlay(&mut self, mode: Cutout, trim: bool, cx: &mut Context<Self>) {
        let settings = &self.settings;
        let stamp = &settings.stamp;
        if self.tool != Tool::Overlay || stamp.modules || stamp.lift.is_some() {
            return;
        }
        let Some(pixels) = stamp.logo.clone() else {
            return;
        };
        let mut input = settings
            .overlay_input
            .clone()
            .unwrap_or_else(|| OverlayInput {
                source: Source {
                    pixels,
                    svg: stamp.svg.clone(),
                },
                mode: Cutout::Keep,
                trim: false,
                vector: settings.vector_marks,
            });
        if input.mode == mode && input.trim == trim {
            return;
        }
        if stamp.svg.is_some() {
            input.vector = settings.vector_marks;
        }
        input.mode = mode;
        input.trim = trim;
        let source = input.source.clone();
        self.job(
            tr!("正在处理贴图"),
            move || mode.apply(source, trim),
            move |app, updated, cx| {
                let canvas = app.size();
                let settings = &mut app.settings;
                let stamp = &mut settings.stamp;
                stamp.logo = Some(updated.pixels);
                stamp.svg = updated.svg;
                settings.vector_marks = input.vector && stamp.svg.is_some();
                settings.overlay_input = Some(input);
                settings.overlay_history = History::default();
                settings.layer = None;
                if let Some(width) = stamp.width_px {
                    stamp.width_px = Some(width.min(stamp.max_width(canvas)));
                }
                app.changed(cx);
            },
            cx,
        );
    }
}

// Only placement state travels in the undo stack. Changing the source image
// or extracting a new cutout starts a fresh stack without retaining pixels.
#[derive(Clone, Copy, PartialEq)]
struct Pose {
    anchor: (u32, u32),
    width: Option<u32>,
    angle: i32,
    quad: Option<pico::geometry::Corners>,
    opacity: u8,
    blend: pico::stamp::Blend,
    flip: bool,
    lift: Option<pico::stamp::Lift>,
    vector: bool,
}
#[derive(Default)]
pub(super) struct History {
    previous: Vec<Pose>,
    next: Vec<Pose>,
    current: Option<Pose>,
    dragging: bool,
}
impl History {
    pub(crate) fn can_redo(&self) -> bool {
        !self.next.is_empty()
    }
    pub(crate) fn end_drag(&mut self) {
        if self.dragging && self.previous.last() == self.current.as_ref() {
            self.previous.pop();
        }
        self.dragging = false;
    }
    pub(super) fn record(&mut self, s: &Stamp, vector: bool, dragging: bool) {
        if s.logo.is_none() {
            *self = Self::default();
            return;
        }
        let pose = Pose {
            anchor: s.anchor,
            width: s.width_px,
            angle: s.angle,
            quad: s.quad,
            opacity: s.opacity,
            blend: s.blend,
            flip: s.flip,
            lift: s.lift,
            vector,
        };
        if let Some(last) = self.current.replace(pose)
            && last != pose
        {
            if !dragging || !self.dragging {
                if self.previous.len() >= 64 {
                    self.previous.remove(0);
                }
                self.previous.push(last);
            }
            self.next.clear();
            self.dragging = dragging;
        }
    }
    pub(super) fn step(&mut self, redo: bool, s: &mut Stamp, vector: &mut bool) -> bool {
        self.end_drag();
        let (from, to) = if redo {
            (&mut self.next, &mut self.previous)
        } else {
            (&mut self.previous, &mut self.next)
        };
        let (Some(pose), Some(previous)) = (from.pop(), self.current) else {
            return false;
        };
        self.current = Some(pose);
        to.push(previous);
        s.anchor = pose.anchor;
        s.width_px = pose.width;
        s.angle = pose.angle;
        s.quad = pose.quad;
        s.opacity = pose.opacity;
        s.blend = pose.blend;
        s.flip = pose.flip;
        s.lift = pose.lift;
        *vector = pose.vector;
        true
    }
}
