use super::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Number {
    TrimAlpha,
    TrimColor,
    TrimMargin,
    StampWidth,
    StampAngle,
    StampOpacity,
    StampGap,
    StampMargin,
    FitW,
    FitH,
    Anchor,
    PaddingBlur,
    PaddingShade,
    Edge,
    Delay,
    FrameDelay,
    AnimationEdge,
    MotionLimit,
    Quality,
    InkDepth,
    BookInk,
    Limit,
    Palette,
    Threshold,
    Colors,
    Speckle,
    TraceAlpha,
    Width,
    Gap,
    Round,
    Columns,
    First,
    Density,
    Digits,
    Header,
    Footer,
    Overlap,
}
use Number as N;
impl BatchView {
    pub(crate) fn range(&self, n: Number) -> (i32, i32, i32) {
        let cfg = self.plan.export;
        let d = self.design;
        let stamp = self.stamp.as_ref();
        match n {
            N::TrimAlpha => (self.plan.margins.alpha as i32, 0, 254),
            N::TrimColor => (self.plan.margins.tolerance as i32, 0, 254),
            N::TrimMargin => (self.plan.margins.margin as i32, 0, 4096),
            N::StampWidth => (stamp.map_or(24, |s| s.width) as i32, 3, 95),
            N::StampAngle => (stamp.map_or(0, |s| s.angle), -90, 90),
            N::StampOpacity => (stamp.map_or(55, |s| s.opacity) as i32, 1, 100),
            N::StampMargin => (stamp.map_or(4, |s| s.margin) as i32, 0, 25),
            N::StampGap => (stamp.map_or(40, |s| s.gap) as i32, 5, 200),
            N::Delay => (self.motion.spec.delay_ms as i32, 20, 60000),
            N::FrameDelay => (
                self.rows
                    .get(self.page)
                    .and_then(|r| r.delay)
                    .unwrap_or(self.motion.spec.delay_ms) as i32,
                20,
                60000,
            ),
            N::MotionLimit => (self.motion.limit_kib.unwrap_or(0) as i32, 0, 262144),
            N::AnimationEdge => (self.motion.spec.edge.unwrap_or(0) as i32, 0, 32768),
            N::FitW => (self.fit().size.0 as i32, 1, 32768),
            N::FitH => (self.fit().size.1 as i32, 1, 32768),
            N::Anchor => (self.fit().position as i32, 0, 100),
            N::PaddingBlur | N::PaddingShade => self.fit().padding.range(n == N::PaddingShade),
            N::Edge => (self.plan.max_side.unwrap_or(0) as i32, 0, 32768),
            N::BookInk => (self.correction.scan.ink as i32, 0, 100),
            N::InkDepth => (self.plan.scan.ink as i32, 0, 100),
            N::Quality => (cfg.quality as i32, 1, 100),
            N::Limit => (cfg.limit().unwrap_or(0) as i32, 0, 99999),
            N::Palette => (cfg.palette_size as i32, 2, 256),
            N::Threshold => (cfg.trace.threshold as i32, 1, 255),
            N::Colors => (cfg.trace.colors as i32, 2, 128),
            N::TraceAlpha => (cfg.trace.alpha as i32, 1, 255),
            N::Speckle => (cfg.trace.speckle as i32, 0, 24),
            N::Width => (d.edge.unwrap_or(0) as i32, 0, 32768),
            N::Gap => (d.gap as i32, 0, 1024),
            N::Round => (d.rounding as i32, 0, 50),
            N::Header => (self.scroll.spec.header as i32, 0, 32767),
            N::Footer => (self.scroll.spec.footer as i32, 0, 32767),
            N::Overlap => (
                self.scroll
                    .spec
                    .overlaps
                    .get(self.scroll.seam)
                    .copied()
                    .unwrap_or(0) as i32,
                0,
                32767,
            ),
            N::Density => (cfg.dpi.unwrap_or(300) as i32, 1, 2400),
            N::First => (self.names.config.first as i32, 0, 99999999),
            N::Digits => (self.names.config.digits as i32, 1, 8),
            N::Columns => (d.columns as i32, 1, 12),
        }
    }
    pub(crate) fn set_number(&mut self, n: Number, signed: i32) {
        if self.running {
            return;
        }
        let cfg = &mut self.plan.export;
        let value = signed.max(0) as u32;
        let opt = (value > 0).then_some(value);
        match n {
            N::TrimAlpha => self.plan.margins.alpha = value as u8,
            N::TrimColor => self.plan.margins.tolerance = value as u8,
            N::TrimMargin => self.plan.margins.margin = value,
            N::StampWidth => self.edit_stamp().width = value as u8,
            N::StampAngle => self.edit_stamp().angle = signed,
            N::StampOpacity => self.edit_stamp().opacity = value as u8,
            N::StampMargin => self.edit_stamp().margin = value as u8,
            N::StampGap => self.edit_stamp().gap = value as u8,
            N::Delay => self.motion.spec.delay_ms = value as u16,
            N::FrameDelay => {
                if let Some(r) = self.rows.get_mut(self.page) {
                    r.delay = Some(value as u16)
                }
            }
            N::MotionLimit => self.motion.limit_kib = opt,
            N::AnimationEdge => self.motion.spec.edge = opt,
            N::PaddingBlur | N::PaddingShade => {
                if let Some(z) = &mut self.plan.fit {
                    z.padding.set(n == N::PaddingShade, value as u8);
                }
            }
            N::FitW | N::FitH | N::Anchor => {
                if let Some(z) = &mut self.plan.fit {
                    if n == N::Anchor {
                        z.position = value as u8
                    } else {
                        if n == N::FitW {
                            z.size.0 = value
                        } else {
                            z.size.1 = value
                        }
                        if z.circle {
                            z.size = (value, value)
                        }
                    }
                }
            }
            N::Edge => self.plan.max_side = opt,
            N::Limit => cfg.set_limit(opt),
            N::BookInk => self.correction.scan.ink = value as u8,
            N::InkDepth => self.plan.scan.ink = value as u8,
            N::Quality => cfg.quality = value as u8,
            N::Palette => cfg.palette_size = value as usize,
            N::Threshold => cfg.trace.threshold = value as u8,
            N::Colors => cfg.trace.colors = value as usize,
            N::TraceAlpha => cfg.trace.alpha = value as u8,
            N::Speckle => cfg.trace.speckle = value as u8,
            N::Width => self.design.edge = opt,
            N::Gap => self.design.gap = value,
            N::Round => self.design.rounding = value as u8,
            N::Header | N::Footer => {
                let bar = if n == N::Header {
                    &mut self.scroll.spec.header
                } else {
                    &mut self.scroll.spec.footer
                };
                if *bar != value {
                    *bar = value;
                    self.scroll.reset();
                }
            }
            N::Overlap => {
                self.scroll
                    .spec
                    .overlaps
                    .resize(self.rows.len().saturating_sub(1), 0);
                if let Some(t) = self.scroll.spec.overlaps.get_mut(self.scroll.seam) {
                    *t = value;
                }
            }
            N::Density => cfg.dpi = Some(value as u16),
            N::First => self.names.config.first = value,
            N::Digits => self.names.config.digits = value as u8,
            N::Columns => self.design.columns = value,
        }
        self.message.clear()
    }
}

impl Pico {
    pub(super) fn batch_number(&self, title: &'static str, n: Number, cx: &mut Cx) -> Div {
        row().justify_between().child(label(title)).child(
            row()
                .w(px(86.))
                .child(self.field("", P::Batch(n), cx).h(px(28.))),
        )
    }
}
