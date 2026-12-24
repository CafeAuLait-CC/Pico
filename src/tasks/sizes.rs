//! Compare real full-resolution encodes. Keep one decoded candidate at a
//! time and a bounded cache of compressed bytes. Dropping the table stops
//! the worker between codecs and makes outstanding results obsolete.
use super::*;

pub(crate) struct Table {
    token: Rc<()>,
    pub rows: Vec<Row>,
    pub selected: Option<usize>,
    pub transparent: bool,
    pub capped: Option<u32>,
    pub dpi: bool,
}
pub(crate) struct Row {
    pub label: &'static str,
    config: Export,
    pub result: Option<Result<Measurement, String>>,
}
pub(crate) struct Measurement {
    pub size: usize,
    pub changed: f64,
    loss: pico::compare::Loss,
    pub setting: Option<pico::compress::Setting>,
    cached: Option<Arc<files::Encoded>>,
}

impl Table {
    fn new(base: Export, transparent: bool, (w, h): (u32, u32)) -> Self {
        let mut rows = vec![];
        let capped = base.limit();
        let mut add = |label, mut config: Export| {
            if config.supports_limit() {
                config.set_limit(capped);
                if config.may_shrink() {
                    config.toggle_shrink();
                }
            } else if capped.is_some() {
                return;
            }
            rows.push(Row {
                label,
                config,
                result: None,
            });
        };
        add(
            tr!("PNG 无损"),
            Export {
                format: Format::Png,
                png: PngMode::Optimize,
                ..base
            },
        );
        let web = w.max(h) <= 16383;
        if web {
            add(
                tr!("WebP 无损"),
                Export {
                    format: Format::WebP,
                    lossy_webp: false,
                    ..base
                },
            );
        }
        add(
            tr!("PNG 索引"),
            Export {
                format: Format::Png,
                png: PngMode::Indexed,
                ..base
            },
        );
        if !transparent {
            add(
                "JPEG",
                Export {
                    format: Format::Jpeg,
                    ..base
                },
            );
        }
        if web {
            add(
                tr!("WebP 有损"),
                Export {
                    format: Format::WebP,
                    lossy_webp: true,
                    ..base
                },
            );
        }
        Self {
            token: Rc::new(()),
            rows,
            selected: None,
            transparent,
            capped,
            dpi: web && base.dpi.is_some(),
        }
    }
}

fn measure(src: &Source, config: Export, room: usize) -> Result<Measurement> {
    let (encoded, preview) = config.preview(src)?;
    let loss = pico::compare::Loss::measure(&src.pixels, &preview.pixels, 5)?;
    let size = encoded.data.len();
    Ok(Measurement {
        size,
        setting: encoded.compression.map(|info| info.setting),
        changed: loss.changed as f64 * 100. / (src.pixels.len() / 4) as f64,
        loss,
        cached: (size <= room).then(|| Arc::new(encoded)),
    })
}

impl Pico {
    pub(crate) fn compare_sizes(&mut self, cx: &mut Context<Self>) {
        if self.settings.sizes.take().is_some() {
            cx.notify();
            return;
        }
        let Some(doc) = &self.doc else { return };
        let source = doc.current.image.clone();
        let table = Table::new(
            self.export,
            !self.base.as_ref().unwrap().opaque,
            self.size(),
        );
        let token = Rc::downgrade(&table.token);
        let configs: Vec<_> = table.rows.iter().map(|r| r.config).collect();
        self.settings.sizes = Some(table);
        self.inspector_scroll.set_offset(Point::default());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let mut room = 48 << 20;
            for (idx, config) in configs.into_iter().enumerate() {
                if token.upgrade().is_none() {
                    break;
                }
                let src = source.clone();
                let result = cx
                    .background_spawn(async move {
                        guarded(|| measure(&src, config, room)).map_err(|err| err.to_string())
                    })
                    .await;
                if let Ok(m) = &result
                    && m.cached.is_some()
                {
                    room -= m.size;
                }
                if token.upgrade().is_none() {
                    break;
                }
                if this
                    .update(cx, |app, cx| {
                        if let Some(t) = &mut app.settings.sizes {
                            t.rows[idx].result = Some(result);
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    pub(crate) fn use_encoding(&mut self, idx: usize, cx: &mut Context<Self>) {
        let Some(table) = &self.settings.sizes else {
            return;
        };
        let Some(row) = table.rows.get(idx) else {
            return;
        };
        let Some(result) = &row.result else { return };
        let m = match result {
            Ok(m) => m,
            Err(err) => return self.message(err.clone(), true, cx),
        };
        let loss = m.loss.clone();
        let bytes = m.cached.clone();
        let config = row.config;
        let src = self.doc.as_ref().unwrap().current.image.clone();
        let revision = self.revision;
        self.job(
            tr!("正在读取压缩结果"),
            move || {
                let encoded = match bytes {
                    Some(v) => v,
                    None => Arc::new(config.encode_source(&src)?),
                };
                let image = files::decode(encoded.data.clone(), false)?;
                let texture = texture(&image.pixels);
                Ok(Preview {
                    image,
                    texture,
                    revision: revision + 1,
                    exported: Some(encoded),
                })
            },
            move |app, p, cx| {
                if app.revision != revision {
                    return;
                }
                let Some(t) = &mut app.settings.sizes else {
                    return;
                };
                t.selected = Some(idx);
                app.settings.loss = Some(loss);
                app.settings.proof.spot = None;
                app.export = config;
                app.revision = p.revision;
                app.pick_target = false;
                app.settings.picker = None;
                app.settings.trace_cache = Default::default();
                app.error = false;
                app.note.clear();
                app.install_export_preview(p, cx);
            },
            cx,
        );
    }
}

impl Pico {
    pub(crate) fn locate_loss(&mut self, back: bool, cx: &mut Context<Self>) {
        if !self.detail_available() || self.encoded_preview().is_none() {
            return;
        }
        let result = &self.preview.as_ref().unwrap().image.pixels;
        let dim = result.dimensions();
        if let Some(report) = &self.settings.loss {
            let centers = &report.centers;
            if centers.is_empty() {
                self.message(tr!("解码后没有可见像素差异"), false, cx);
                return;
            }
            let proof = &mut self.settings.proof;
            let n = centers.len();
            let i = proof
                .spot
                .map_or(0, |j| (j + if back { n - 1 } else { 1 }) % n);
            let (x, y) = centers[i];
            proof.center = (
                (x as f32 + 0.5) / dim.0 as f32,
                (y as f32 + 0.5) / dim.1 as f32,
            );
            proof.spot = Some(i);
            if proof.scale == 0 {
                proof.scale = 2;
            }
            self.before = false;
            self.split = None;
            self.pick_target = false;
            self.inspect = false;
            self.fit();
            cx.notify();
            return;
        }
        let out = result.clone();
        let src = self.doc.as_ref().unwrap().current.image.pixels.clone();
        let revision = self.revision;
        self.job(
            tr!("正在定位差异"),
            move || {
                let smaller;
                let reference = if src.dimensions() == dim {
                    &*src
                } else {
                    smaller = pico::edit::resize(&src, dim, false)?;
                    &smaller
                };
                pico::compare::Loss::measure(reference, &out, 5)
            },
            move |app, report, cx| {
                if app.revision == revision {
                    app.settings.loss = Some(report);
                    app.locate_loss(back, cx)
                }
            },
            cx,
        )
    }
}
