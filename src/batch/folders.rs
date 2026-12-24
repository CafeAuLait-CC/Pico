//! Directory expansion is shallow unless the user explicitly asks for
//! recursion. Folder metadata follows a queue item through sorting, retries
//! and deduplication and is never deserialized from a batch recipe.
use super::*;
use std::{
    fs, io,
    path::Component,
    sync::atomic::{AtomicBool, Ordering},
};

pub struct Inputs {
    pub files: Vec<PathBuf>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder(PathBuf);
impl Folder {
    pub fn relative(&self) -> &Path {
        &self.0
    }

    /// Create one level at a time. Never follow an existing symlink in
    /// the relative output tree, or reinterpret file names as parent paths.
    pub fn prepare(&self, base: &Path) -> Result<PathBuf> {
        ensure!(base.is_dir(), tr!("无效的输出目录"));
        let mut dir = base.to_path_buf();
        for part in self.0.components() {
            let Component::Normal(name) = part else {
                anyhow::bail!(tr!("无效的相对目录"))
            };
            dir.push(name);
            match fs::create_dir(&dir) {
                Ok(()) => (),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    ensure!(
                        fs::symlink_metadata(&dir)?.is_dir(),
                        trf!("输出路径包含文件或符号链接 · {}", dir.display())
                    );
                }
                Err(e) => {
                    return Err(e).with_context(|| trf!("无法创建目录 · {}", dir.display()));
                }
            }
        }
        Ok(dir)
    }
}

pub struct Tree {
    pub items: Vec<(PathBuf, Folder)>,
    pub errors: Vec<String>,
}

fn supported(path: &Path) -> bool {
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "png"
            | "jpg"
            | "jpeg"
            | "webp"
            | "apng"
            | "gif"
            | "bmp"
            | "ico"
            | "icns"
            | "tiff"
            | "tif"
            | "svg"
            | "svgz"
    ) || cfg!(target_os = "macos") && matches!(ext.as_str(), "heic" | "heif" | "avif")
}
fn package(path: &Path) -> bool {
    cfg!(target_os = "macos")
        && matches!(
            path.extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_ascii_lowercase()
                .as_str(),
            "app"
                | "photoslibrary"
                | "photolibrary"
                | "bundle"
                | "framework"
                | "xcodeproj"
                | "pages"
                | "numbers"
                | "key"
                | "rtfd"
        )
}

#[derive(Default)]
struct Entries {
    files: Vec<PathBuf>,
    dirs: Vec<PathBuf>,
}
fn list(
    path: &Path,
    errors: &mut Vec<String>,
    recurse: bool,
    cancel: &AtomicBool,
) -> Option<Entries> {
    let mut out = Entries::default();
    let entries = match fs::read_dir(path) {
        Ok(entries) => entries,
        Err(err) => {
            errors.push(format!("{} · {err}", path.display()));
            return Some(out);
        }
    };
    for item in entries {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let e = match item {
            Ok(e) => e,
            Err(err) => {
                errors.push(format!("{} · {err}", path.display()));
                continue;
            }
        };
        if e.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let file = e.path();
        match e.file_type() {
            Ok(t) if t.is_file() && supported(&file) => out.files.push(file),
            Ok(t) if recurse && t.is_dir() && !package(&file) => out.dirs.push(file),
            Err(err) => errors.push(format!("{} · {err}", file.display())),
            _ => (),
        }
    }
    for entries in [&mut out.files, &mut out.dirs] {
        entries.sort_by(|a, b| name_order(a, b).then_with(|| a.cmp(b)));
    }
    Some(out)
}

pub fn expand(paths: Vec<PathBuf>) -> Inputs {
    let mut result = Inputs {
        files: vec![],
        errors: vec![],
    };
    for path in paths {
        if !path.is_dir() {
            result.files.push(path);
            continue;
        }
        let children = list(&path, &mut result.errors, false, &AtomicBool::new(false)).unwrap();
        result.files.extend(children.files);
    }
    result
}

/// A pre-order walk with files before child folders. Cancellation discards
/// the temporary list, leaving the original queue untouched.
pub fn scan(
    roots: Vec<PathBuf>,
    cancel: &AtomicBool,
    mut progress: impl FnMut(usize),
) -> Option<Tree> {
    let mut result = Tree {
        items: vec![],
        errors: vec![],
    };
    let mut visited = std::collections::HashSet::new();
    for root in roots {
        let top = root.file_name().map(PathBuf::from).unwrap_or_default();
        let mut stack = vec![(root, top)];
        while let Some((path, relative)) = stack.pop() {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            if !visited.insert(path.clone()) {
                continue;
            }
            match fs::symlink_metadata(&path) {
                Ok(m) if m.is_dir() && !package(&path) => (),
                Ok(_) => {
                    result
                        .errors
                        .push(trf!("{} · 已跳过文件、软件包或符号链接", path.display()));
                    continue;
                }
                Err(e) => {
                    result.errors.push(format!("{} · {e}", path.display()));
                    continue;
                }
            }
            let entries = list(&path, &mut result.errors, true, cancel)?;
            result.items.extend(
                entries
                    .files
                    .into_iter()
                    .map(|file| (file, Folder(relative.clone()))),
            );
            progress(result.items.len());
            for sub in entries.dirs.into_iter().rev() {
                let output = relative.join(sub.file_name().unwrap());
                stack.push((sub, output));
            }
        }
    }
    (!cancel.load(Ordering::Relaxed)).then_some(result)
}
