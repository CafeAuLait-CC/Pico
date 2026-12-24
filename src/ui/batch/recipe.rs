//! A loaded recipe replaces just the conversion controls. The queue,
//! results, parked editor text and other multi-image modes remain untouched.
use super::*;
use pico::batch::{Naming, Recipe};

pub(super) struct Loaded {
    previous: Option<Box<Loaded>>,
    pub(super) temporary: bool,
    pub name: String,
    plan: Plan,
    steps: Vec<proof::Choice>,
    expanded: bool,
    naming: Naming,
    custom_name: bool,
    stamp: Option<pico::stamp::Stamp>,
    use_stamp: bool,
    own: bool,
    key: Option<Background>,
    fit: Option<Sizing>,
    crop: Option<(Rect, (u32, u32))>,
}

impl BatchView {
    fn recipe(&self) -> Recipe {
        Recipe {
            plan: self.plan,
            steps: self.enabled_steps(),
            naming: self.names.custom.then(|| self.names.config.clone()),
            stamp: self.stamp.clone().filter(|_| self.use_stamp),
        }
    }
    pub(super) fn load_step(&mut self, step: pico::batch::Adjustment, entry: &mut entry::Entry) {
        let previous = self.loaded.take();
        let mut settings = Recipe::default();
        let name = step.label();
        if step.vector_rules().is_some() {
            settings.plan.export.format = Format::Svg;
            settings.plan.export.retain_vectors = true;
        } else {
            settings.plan.export.format = Format::Png;
        }
        settings.steps.push(step);
        self.load(name.into(), settings, entry);
        if let Some(loaded) = self.loaded.as_mut() {
            loaded.previous = previous;
            loaded.temporary = true;
        }
    }
    pub(crate) fn load(&mut self, name: String, recipe: Recipe, entry: &mut entry::Entry) {
        if let Some(active) = self.loaded.as_mut() {
            active.name = name;
            active.temporary = false;
        } else {
            self.loaded = Some(Box::new(Loaded {
                previous: None,
                temporary: false,
                name,
                plan: self.plan,
                steps: std::mem::take(&mut self.steps),
                expanded: self.show_steps,
                naming: self.names.config.clone(),
                custom_name: self.names.custom,
                stamp: self.stamp.take(),
                use_stamp: self.use_stamp,
                own: self.own_watermark,
                key: self.custom,
                fit: self.sizing,
                crop: self.crop,
            }));
        }
        self.plan = recipe.plan;
        self.custom = self
            .plan
            .background
            .parameters()
            .map(|_| self.plan.background);
        self.crop = self.plan.crop.map(|c| (c.rect, c.template));
        self.sizing = self.plan.fit;
        self.watermark_open = false;
        self.stamp = recipe.stamp;
        self.use_stamp = self.stamp.is_some();
        self.steps = recipe
            .steps
            .into_iter()
            .map(|edit| proof::Choice {
                edit,
                enabled: true,
                index: None,
            })
            .collect();
        self.show_steps = true;
        self.names.custom = recipe.naming.is_some();
        self.names.config = recipe
            .naming
            .unwrap_or_else(|| naming::Names::default().config);
        entry.load(&self.names.config.pattern);
        self.options_scroll.set_offset(Point::default());
        self.message = tr!("已载入方案，可先预览再导出").into();
    }
    pub(super) fn unload(&mut self, entry: &mut entry::Entry) {
        let Some(old) = self.loaded.take() else {
            return;
        };
        self.loaded = old.previous;
        self.plan = old.plan;
        self.steps = old.steps;
        self.show_steps = old.expanded;
        self.names.config = old.naming;
        self.names.custom = old.custom_name;
        self.use_stamp = old.use_stamp;
        self.watermark_open = false;
        self.own_watermark = old.own;
        self.stamp = old.stamp;
        self.custom = old.key;
        self.sizing = old.fit;
        self.crop = old.crop;
        entry.load(&self.names.config.pattern);
        self.options_scroll.set_offset(Point::default());
        self.message = tr!("已恢复载入前的设置").into();
    }
    pub(super) fn recipe_bar(&self, cx: &mut Cx) -> Div {
        use BatchCommand as B;
        row()
            .ml(px(14.))
            .gap(px(5.))
            .min_w_0()
            .flex_1()
            .justify_end()
            .when_some(self.loaded.as_ref(), |d, loaded| {
                d.child(hint(loaded.name.clone()).min_w_0().truncate())
                    .child(text_button(A::Batch(B::UnloadRecipe), tr!("退出方案"), cx))
                    .child(separator())
            })
            .child(text_button(A::Batch(B::LoadRecipe), tr!("载入方案…"), cx))
            .child(text_button(A::Batch(B::SaveRecipe), tr!("保存方案…"), cx))
    }
}

impl Pico {
    pub(super) fn load_recipe(&mut self, cx: &mut Cx) {
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr!("载入批量方案").into()),
        });
        self.busy = Some(tr!("选择方案"));
        cx.spawn(async move |this, cx| {
            let reply = prompt.await;
            _ = this.update(cx, |app, cx| {
                app.busy = None;
                cx.notify();
                match reply {
                    Ok(Ok(Some(paths))) => {
                        let Some(path) = paths.into_iter().next() else {
                            return;
                        };
                        let name = path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned();
                        app.job(
                            tr!("正在读取方案"),
                            move || Recipe::open(&path),
                            move |app, recipe, _| {
                                if let Some(state) = app.batch.as_mut() {
                                    state.load(name, recipe, &mut app.entry);
                                }
                            },
                            cx,
                        );
                    }
                    Ok(Err(e)) => app.message(e.to_string(), true, cx),
                    _ => {}
                }
            });
        })
        .detach();
    }
    pub(super) fn save_recipe(&mut self, cx: &mut Cx) {
        let Some(state) = &mut self.batch else {
            return;
        };
        let data = match state.recipe().encode() {
            Ok(bytes) => bytes,
            Err(e) => {
                self.message(e.to_string(), true, cx);
                return;
            }
        };
        let dir = std::env::current_dir().unwrap_or_default();
        let prompt = cx.prompt_for_new_path(&dir, Some(tr!("Pico 批量方案.json")));
        self.busy = Some(tr!("保存批量方案"));
        cx.spawn(async move |this, cx| {
            let reply = prompt.await;
            _ = this.update(cx, move |app, cx| {
                app.busy = None;
                cx.notify();
                match reply {
                    Ok(Ok(Some(mut path))) => {
                        let overwrite = path.extension().is_some();
                        if !overwrite {
                            path.set_extension("json");
                        }
                        if path
                            .extension()
                            .is_none_or(|s| !s.eq_ignore_ascii_case("json"))
                        {
                            app.message(tr!("请使用 .json 后缀"), true, cx);
                            return;
                        }
                        app.job(
                            tr!("正在保存方案"),
                            move || files::save(&path, &data, overwrite),
                            |app, _, cx| app.message(tr!("已保存批量方案"), false, cx),
                            cx,
                        )
                    }
                    Ok(Err(e)) => app.message(e.to_string(), true, cx),
                    _ => {}
                }
            });
        })
        .detach();
    }
}
