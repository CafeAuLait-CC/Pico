use super::*;
use crate::actions::Copied;
use pico::frames::Still;

impl Page {
    pub(super) fn frame(still: Arc<Still>, effect: Option<&FrameEffect>) -> anyhow::Result<Self> {
        let adjusted;
        let pixels = if let Some(effect) = effect {
            adjusted = effect.apply(&still.image)?;
            &adjusted
        } else {
            &still.image
        };
        Ok(Self {
            gif: Default::default(),
            texture: tasks::texture(pixels),
            size: pixels.dimensions(),
            still: Some(still),
        })
    }
}
impl Pages {
    pub(super) fn active_effect(&self) -> Option<FrameEffect> {
        self.effect.clone().filter(|_| self.mode.adjusted())
    }
    pub(super) fn effect_options(&self, cx: &mut Cx) -> Div {
        let slot = cx.try_global::<Copied>().map(|a| a.0.label());
        col()
            .gap(px(6.))
            .child(
                row()
                    .justify_between()
                    .child(label(tr!("逐帧处理")))
                    .child(spacer())
                    .when(!self.effects.past.is_empty(), |d| {
                        d.child(button(A::Undo, cx).child(icon("undo", 14.)))
                    })
                    .when(!self.effects.future.is_empty(), |d| {
                        d.child(button(A::Redo, cx).child(icon("redo", 14.)))
                    })
                    .when(self.effect.is_some(), |d| {
                        d.child(button(A::Pages(D::ClearEffect), cx).child(tr!("清空")))
                    }),
            )
            .when_some(self.effect.as_ref(), |d, e| {
                d.child(col().children(e.labels().enumerate().map(|(i, t)| {
                    row()
                        .gap(px(8.))
                        .child(hint(format!("{:02}", i + 1)))
                        .child(label(t))
                        .child(spacer())
                        .child(
                            button(A::Pages(D::RemoveEffect(i)), cx)
                                .h(px(26.))
                                .child(tr!("移除")),
                        )
                })))
            })
            .child(
                row()
                    .gap(px(6.))
                    .child(border_button(A::Pages(D::Cutout), tr!("底色抠图"), cx).flex_1())
                    .child(border_button(A::Duplicate, tr!("另窗编辑此帧"), cx).flex_1()),
            )
            .when_some(slot, |d, label| {
                d.child(
                    button(A::PasteAdjustment, cx)
                        .border_1()
                        .border_color(rgb(theme::line()))
                        .child(if self.effect.is_none() {
                            trf!("套用已复制的{label}")
                        } else {
                            trf!("追加{label}")
                        }),
                )
            })
            .when(slot.is_none(), |d| {
                d.child(hint(tr!("在编辑器按 ⌥⌘C 复制调整，回到这里可套用到选段。")))
            })
    }
}

impl Pico {
    pub(super) fn paste_effect(&mut self, cx: &mut Cx) {
        let Some(slot) = cx.try_global::<Copied>() else {
            self.message(tr!("请在编辑器按 ⌥⌘C 复制调整"), false, cx);
            return;
        };
        let op = slot.0.clone();
        let Some(p) = &self.pages else { return };
        self.change_effect(p.mode, Change::Append(Box::new(op)), cx)
    }
    pub(super) fn change_effect(&mut self, mode: Mode, change: Change, cx: &mut Cx) {
        let Some(p) = self.pages.as_ref() else { return };
        let Some(still) = p.page.still.clone() else {
            return;
        };
        let previous = Snapshot {
            effect: p.effect.clone(),
            crop: p.framing.saved,
        };
        let action = match change {
            Change::View => HistoryMove::View,
            Change::Undo => HistoryMove::Undo,
            Change::Redo => HistoryMove::Redo,
            _ => HistoryMove::Push,
        };
        let target = match action {
            HistoryMove::Undo => p.effects.past.last(),
            HistoryMove::Redo => p.effects.future.last(),
            _ => Some(&previous),
        };
        let Some(target) = target.cloned() else {
            return;
        };
        self.job(
            tr!("正在处理当前帧"),
            move || {
                let effect = change.resolve(target.effect, &still.image)?;
                let page = Page::frame(still, effect.as_ref().filter(|_| mode.adjusted()))?;
                Ok((page, effect, target.crop))
            },
            move |app, (page, effect, crop), cx| {
                if let Some(p) = &mut app.pages {
                    // Only record changes after successful rendering. A failed
                    // adjustment must leave the live frame and redo list intact.
                    match action {
                        HistoryMove::View => {}
                        HistoryMove::Undo => {
                            p.effects.past.pop();
                            p.effects.future.push(previous);
                        }
                        HistoryMove::Redo => {
                            p.effects.future.pop();
                            p.effects.past.push(previous);
                        }
                        HistoryMove::Push => {
                            if p.effects.past.len() >= 32 {
                                p.effects.past.remove(0);
                            }
                            p.effects.past.push(previous);
                            p.effects.future.clear();
                        }
                    }
                    p.page.gif.release(cx);
                    cx.drop_image(p.page.texture.data.clone(), None);
                    p.framing.saved = crop;
                    if mode.adjusted() && crop.is_some_and(|r| r.reference() != page.size) {
                        p.framing.saved = None;
                        app.note = tr!("调整改变了画面尺寸，请重新裁剪").into();
                    }
                    p.page = page;
                    p.effect = effect;
                    p.mode = mode;
                }
            },
            cx,
        )
    }
}
#[derive(Clone)]
struct Snapshot {
    effect: Option<FrameEffect>,
    crop: Option<pico::pdf_input::Region>,
}
#[derive(Default)]
pub(super) struct History {
    past: Vec<Snapshot>,
    future: Vec<Snapshot>,
}
enum HistoryMove {
    View,
    Undo,
    Redo,
    Push,
}
pub(super) enum Change {
    Background,
    Append(Box<pico::batch::Adjustment>),
    Remove(usize),
    Clear,
    Undo,
    Redo,
    View,
}
impl Change {
    fn resolve(
        self,
        old: Option<FrameEffect>,
        src: &RgbaImage,
    ) -> anyhow::Result<Option<FrameEffect>> {
        let current = || old.as_ref().map(|s| s.apply(src)).transpose();
        let next = match self {
            Self::View | Self::Undo | Self::Redo => return Ok(old),
            Self::Clear => return Ok(None),
            Self::Remove(i) => return old.map_or(Ok(None), |e| e.without(i)),
            Self::Background => FrameEffect::background(current()?.as_ref().unwrap_or(src))?,
            Self::Append(op) if matches!(op.edit(src.dimensions()), Edit::Grade(_)) => {
                FrameEffect::at_frame(*op, current()?.as_ref().unwrap_or(src))?
            }
            Self::Append(op) => FrameEffect::new(*op)?,
        };
        Ok(Some(if let Some(old) = old {
            old.then(&next)?
        } else {
            next
        }))
    }
}
