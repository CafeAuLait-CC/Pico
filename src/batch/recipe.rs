//! The file stores settings only. No paths, inputs, output destinations,
//! image bytes or actions that start the queue are part of this format.
use super::{Adjustment, Naming, Plan};
use crate::{
    edit::{Edit, Paint, check_size},
    geometry::Warp,
    mask::{Key, Match, Scope},
    sizing::{Mode, Sizing},
    stamp::Stamp,
};
use anyhow::{Context, Result, ensure};
use std::{io::Read, path::Path};

const LIMIT: usize = 256 * 1024;

#[derive(Debug, Default, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub plan: Plan,
    pub steps: Vec<Adjustment>,
    pub naming: Option<Naming>,
    pub stamp: Option<Stamp>,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    pico_batch: u32,
    settings: Recipe,
}

fn valid_key(k: Key) -> bool {
    !matches!(k.scope, Scope::Point(..))
        && (k.ramp.is_none()
            || (matches!(k.mode, Match::Sample(..)) && k.extra.iter().all(Option::is_none)))
        && k.gradient
            .is_none_or(|g| g.valid() && k.target.is_some() && k.defocus.is_none())
        && k.align <= 12
        && k.radius <= 6
        && (1..=4).contains(&k.fringe)
        && (-8..=8).contains(&k.grow)
        && (0.0..=8.).contains(&k.feather)
        && (1..=100).contains(&k.amount)
        && k.protection.is_none_or(|p| p.valid())
        && k.falloff <= 100
        && k.defocus
            .is_none_or(|d| d.blur <= 64 && d.desaturate <= 100 && (-30..=30).contains(&d.ev))
        && !matches!(k.mode, Match::Sample(_, 161..))
}
fn valid_size(cfg: Sizing) -> bool {
    cfg.padding.valid()
        && cfg.position <= 100
        && check_size(cfg.size).is_ok()
        && (!cfg.circle || cfg.size.0 == cfg.size.1)
}
fn valid_step(edit: Edit) -> bool {
    match edit {
        Edit::FixedCover(c) => c.check(c.size).is_ok(),
        Edit::Key(k) => valid_key(k),
        Edit::Tone(t) => {
            t.mixer.valid()
                && t.levels.is_none_or(|(lo, hi)| lo < hi)
                && (!t.fixed_levels || t.levels.is_some())
                && (-30..=30).contains(&t.ev)
                && (-100..=0).contains(&t.opacity)
                && (-180..=180).contains(&t.hue)
                && [
                    t.light,
                    t.contrast,
                    t.saturation,
                    t.warmth,
                    t.gamma,
                    t.shadows,
                    t.highlights,
                    t.tint,
                ]
                .iter()
                .all(|n| (-100..=100).contains(n))
        }
        Edit::Alpha(v) => v.high > v.low && v.opacity <= 100 && (1..=100).contains(&v.amount),
        Edit::LineArt(v) => {
            v.solid > v.cutoff && (v.matte.is_none() || (!v.shadow && v.tint.is_none()))
        }
        Edit::Region(_, Paint::Blur(n) | Paint::Mosaic(n)) => (1..=64).contains(&n),
        Edit::Duotone(v) => v.mix <= 100,
        Edit::Grade(g) => g.valid(),
        Edit::Poster(p) => p.valid(),
        Edit::Vignette(v) => {
            v.strength <= 100
                && v.clear <= 100
                && [v.center.0, v.center.1]
                    .iter()
                    .all(|n| (0.0..=1.).contains(n))
        }
        Edit::Transform(_) => true,
        Edit::Warp(Warp::Straighten(angle, mode), scan) => {
            let limit = if mode == crate::geometry::BoundsMode::Expand {
                1800
            } else {
                450
            };
            (-limit..=limit).contains(&angle) && scan.ink <= 100
        }
        Edit::Sharpen(n) => n <= 192,
        Edit::Denoise(n) => n <= 100,
        Edit::Outline(v) => (1..=192).contains(&v.width) && v.threshold > 0,
        Edit::Fit(v) => valid_size(v),
        Edit::Sheet(v) => valid_size(v.photo) && v.layout().is_ok(),
        Edit::VectorRules(rules) => rules.valid(),
        Edit::Remap(v) => {
            let pairs = v.pairs();
            v.tolerance <= 160
                && v.falloff <= 100
                && (1..=12).contains(&pairs.len())
                && pairs.iter().enumerate().all(|(i, p)| {
                    Some(p.from) != p.to && pairs[..i].iter().all(|q| q.from != p.from)
                })
        }
        Edit::Frame(v) => {
            v.photo.is_none()
                && v.gradient.is_none_or(|g| g.valid())
                && v.radius <= 16384
                && v.pad.iter().all(|p| *p <= 32767)
                && v.shadow.is_none_or(|s| {
                    s.opacity <= 100 && s.blur <= 96 && (-128..=128).contains(&s.offset)
                })
        }
        _ => false,
    }
}
impl Recipe {
    fn validate(&self) -> Result<()> {
        ensure!(self.steps.len() <= 64, tr!("方案最多包含 64 步"));
        for (i, step) in self.steps.iter().enumerate() {
            ensure!(
                valid_step(step.edit((1, 1))),
                trf!("第 {} 步「{}」参数无效", i + 1, step.label())
            );
        }
        let plan = self.plan;
        let cfg = plan.export;
        plan.margins.validate()?;
        ensure!(plan.scan.ink <= 100, tr!("文稿墨色深度无效"));
        ensure!(
            plan.max_side.is_none_or(|n| (1..=32768).contains(&n)),
            tr!("无效的等比缩放尺寸")
        );
        if let Some(f) = plan.fit {
            ensure!(
                valid_size(f) && matches!(f.mode, Mode::Contain | Mode::Cover),
                tr!("无效的尺寸设置")
            );
        }
        if let Some(c) = plan.crop {
            c.resolve(c.template)?;
        }
        if let Some(key) = plan.background.parameters() {
            ensure!(valid_key(key), tr!("换色参数无效或使用了单图取样区"));
        }
        ensure!(
            (1..=100).contains(&cfg.quality)
                && cfg.dpi.is_none_or(|n| (1..=2400).contains(&n))
                && cfg.png_limit_kib.is_none_or(|n| (1..=99999).contains(&n))
                && cfg.limit_kib.is_none_or(|n| (1..=99999).contains(&n)),
            tr!("无效的质量、分辨率或文件大小限制")
        );
        ensure!(
            (2..=256).contains(&cfg.palette_size)
                && cfg.trace.threshold > 0
                && cfg.trace.alpha > 0
                && cfg.trace.speckle <= 24
                && (2..=128).contains(&cfg.trace.colors),
            tr!("无效的索引色或描摹参数")
        );
        ensure!(
            cfg.pdf.margin_mm <= 40 && cfg.pdf.quality.is_none_or(|n| (1..=100).contains(&n)),
            tr!("无效的 PDF 设置")
        );
        if let Some(names) = &self.naming {
            ensure!(
                names.pattern.len() <= 1024 && names.first <= 99999999,
                tr!("命名参数无效")
            );
            names.stem(Path::new("a/b.png"), 0)?;
        }
        if let Some(s) = &self.stamp {
            if s.fields {
                self.naming
                    .clone()
                    .unwrap_or_default()
                    .watermark(s, Path::new("a/b.png"), 0)?;
            }
            ensure!(
                s.logo.is_none(),
                tr!("方案不嵌入图片，请先取消勾选图片水印")
            );
            ensure!(
                s.width_px.is_none()
                    && s.quad.is_none()
                    && crate::markup::fonts::valid(&s.family)
                    && s.ready()
                    && s.text.chars().count() <= 256
                    && (3..=95).contains(&s.width)
                    && (-90..=90).contains(&s.angle)
                    && (1..=100).contains(&s.opacity)
                    && s.margin <= 25
                    && (5..=200).contains(&s.gap)
                    && s.anchor.0 <= 1_000_000
                    && s.anchor.1 <= 1_000_000,
                tr!("文字水印参数无效")
            );
        }
        Ok(())
    }
    pub fn encode(&self) -> Result<Vec<u8>> {
        self.validate()?;
        let bytes = serde_json::to_vec_pretty(&File {
            pico_batch: 1,
            settings: self.clone(),
        })?;
        ensure!(bytes.len() <= LIMIT, tr!("方案超过 256 KB"));
        Ok(bytes)
    }
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        ensure!(bytes.len() <= LIMIT, tr!("方案超过 256 KB"));
        let file: File = serde_json::from_slice(bytes).context(tr!("无法解析 Pico 批量方案"))?;
        ensure!(file.pico_batch == 1, tr!("此方案版本暂不支持"));
        file.settings.validate()?;
        Ok(file.settings)
    }
    pub fn open(path: &Path) -> Result<Self> {
        let file = std::fs::File::open(path)?;
        ensure!(file.metadata()?.is_file(), tr!("请选择批量方案文件"));
        let mut bytes = Vec::new();
        file.take(LIMIT as u64 + 1).read_to_end(&mut bytes)?;
        Self::decode(&bytes)
    }
}
