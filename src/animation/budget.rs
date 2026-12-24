//! Only publish a complete, measured file. For capped output cache the
//! processed frames once so retries do not decode the entire source again
//! or recursively resize the result of a previous attempt.
use super::*;
use crate::{edit::resize, frames::Replay};
use image::RgbaImage;
use tempfile::NamedTempFile;

#[derive(Clone, Copy)]
pub struct Target<'a> {
    pub path: &'a Path,
    pub overwrite: bool,
    pub limit_kib: Option<u32>,
}
#[derive(Debug, Clone, Copy)]
pub struct Report {
    pub bytes: u64,
    pub size: (u32, u32),
    pub passes: usize,
}
struct Candidate {
    file: NamedTempFile,
    size: (u32, u32),
    bytes: u64,
}
impl Candidate {
    fn commit(self, target: Target<'_>, passes: usize) -> Result<Report> {
        self.file.as_file().sync_all()?;
        if target.overwrite {
            self.file.persist(target.path)?;
        } else {
            self.file.persist_noclobber(target.path)?;
        }
        Ok(Report {
            bytes: self.bytes,
            size: self.size,
            passes,
        })
    }
}

impl Animation {
    /// Progress is expressed in frames across all encoding passes. Pass
    /// boundaries are exact multiples of the requested output frame count.
    pub(crate) fn write(
        self,
        inputs: &[PathBuf],
        total: usize,
        target: Target<'_>,
        progress: &mut dyn FnMut(usize) -> bool,
        mut next: impl FnMut(usize, &mut dyn FnMut(usize) -> bool) -> Result<(RgbaImage, f64)>,
    ) -> Result<Report> {
        let ext = self.format.ext();
        let dest = target.path;
        ensure!(
            dest.extension()
                .is_some_and(|v| v.eq_ignore_ascii_case(ext)),
            trf!("请使用 .{ext} 扩展名")
        );
        if let Ok(path) = dest.canonicalize() {
            ensure!(
                !inputs
                    .iter()
                    .any(|p| p.canonicalize().as_ref().ok() == Some(&path)),
                tr!("不能覆盖输入图片")
            );
            ensure!(target.overwrite, tr!("目标文件已存在"));
        }
        let limit = target.limit_kib.map_or(u64::MAX, |n| u64::from(n) * 1024);
        ensure!(limit > 0, tr!("文件大小上限必须大于零"));
        let tmp = || NamedTempFile::new_in(dest.parent().unwrap_or(Path::new(".")));
        ensure!(progress(0), tr!("已停止导出"));
        let mut cache = target.limit_kib.map(|_| Replay::new());
        let mut cache_failure = None;
        let mut file = tmp()?;
        let size = self.encode(file.as_file_mut(), total, progress, |i, p| {
            let (frame, ms) = next(i, p)?;
            if let Some(store) = &mut cache
                && let Err(error) = store.push(&frame, ms, ms)
            {
                cache_failure = Some(error);
                cache = None;
            }
            Ok((frame, ms))
        })?;
        drop(next);
        let mut bytes = file.as_file().metadata()?.len();
        ensure!(progress(total), tr!("已停止导出"));
        if bytes <= limit {
            return Candidate { file, size, bytes }.commit(target, 1);
        }
        drop(file);
        if let Some(error) = cache_failure {
            return Err(error.context(tr!("需要再次压缩，但无法缓存动图，请先减小长边")));
        }
        let mut cache = cache.context(tr!("未能缓存动图"))?;
        let long = size.0.max(size.1);
        let mut lower = 0;
        let mut upper = long;
        let mut best = None;
        let mut passes = 1;
        // Use the file/area ratio to approach the budget, then probe a
        // little above the largest known fit. Size need not be monotone.
        while upper > lower + 1 && passes < 8 {
            let estimated = (upper as f64 * (limit as f64 / bytes as f64).sqrt() * 0.96) as u32;
            let edge = if lower == 0 {
                estimated.min(upper * 9 / 10).max(1)
            } else {
                let guard = ((upper - lower) / 4).max(1);
                estimated.clamp(lower + guard, upper - guard)
            };
            let dim = (scaled(size.0, edge, long), scaled(size.1, edge, long));
            let mut trial = tmp()?;
            let scaled_size = self.encode(
                trial.as_file_mut(),
                total,
                &mut |i| progress(passes * total + i),
                |i, _| {
                    let (still, ms) = cache.get(i)?;
                    Ok((resize(&still.image, dim, false)?, ms))
                },
            )?;
            passes += 1;
            ensure!(progress(passes * total), tr!("已停止导出"));
            let measured = trial.as_file().metadata()?.len();
            if measured <= limit {
                lower = edge;
                best = Some(Candidate {
                    file: trial,
                    size: scaled_size,
                    bytes: measured,
                });
                if measured * 100 >= limit * 96 || upper - lower <= upper / 50 {
                    break;
                }
            } else {
                bytes = measured;
                upper = edge;
            }
        }
        best.context(tr!(
            "无法在保留帧数的情况下满足大小限制，请提高上限或缩短选段"
        ))?
        .commit(target, passes)
    }
}
