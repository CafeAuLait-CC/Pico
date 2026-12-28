//! Process-local file history. Entries have stable keys because another
//! window may finish loading a document while a menu action is queued.
use super::*;
use std::path::Path;

#[derive(Default)]
struct Recent {
    files: Vec<(u64, PathBuf)>,
    serial: u64,
}
impl Global for Recent {}

impl Recent {
    fn push(&mut self, path: PathBuf) {
        let key = if let Some(i) = self.files.iter().position(|(_, p)| p == &path) {
            self.files.remove(i).0
        } else {
            self.serial += 1;
            self.serial
        };
        self.files.insert(0, (key, path));
        self.files.truncate(10);
    }

    // Only include parent components when names collide.
    fn label(&self, path: &Path) -> String {
        let mut count = 1;
        let mut relative = path.file_name().map(PathBuf::from).unwrap_or_default();
        for dir in path.ancestors().skip(1) {
            if !self
                .files
                .iter()
                .any(|(_, p)| p != path && p.ends_with(&relative))
            {
                break;
            }
            relative = dir
                .file_name()
                .map(|name| Path::new(name).join(&relative))
                .unwrap_or_else(|| path.to_owned());
            count += 1;
        }
        let label = if count == 1 {
            relative.to_string_lossy().to_string()
        } else {
            format!(
                "{}    —    {}",
                path.file_name().unwrap_or_default().to_string_lossy(),
                relative.parent().unwrap_or(path).display()
            )
        };
        label.replace(char::is_control, " ")
    }
}

/// Match the File menu, including its collision handling and session lifetime.
pub(crate) fn shortcuts(cx: &App) -> Vec<(u64, String)> {
    let Some(list) = cx.try_global::<Recent>() else {
        return Vec::new();
    };
    list.files
        .iter()
        .take(3)
        .map(|(id, path)| (*id, list.label(path)))
        .collect()
}

pub(super) fn submenu(cx: &App) -> MenuItem {
    let recents = cx.try_global::<Recent>();
    let mut items = Vec::new();
    if let Some(list) = recents {
        for (id, path) in &list.files {
            items.push(MenuItem::action(
                list.label(path),
                Invoke(Command::Recent(*id)),
            ));
        }
    }
    let empty = items.is_empty();
    if !empty {
        items.push(MenuItem::separator());
        items.push(MenuItem::action(
            tr!("清空最近打开记录"),
            Invoke(Command::ClearRecent),
        ));
    }
    MenuItem::submenu(Menu::new(tr!("最近打开")).disabled(empty).items(items))
}

pub(crate) fn remember(path: &Path, cx: &mut App) {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    let list = cx.default_global::<Recent>();
    if list.files.first().is_some_and(|(_, p)| *p == path) {
        return;
    }
    list.push(path);
    rebuild(cx);
    cx.refresh_windows();
}

pub(crate) fn clear(cx: &mut App) {
    cx.default_global::<Recent>().files.clear();
    rebuild(cx);
    cx.refresh_windows();
}

pub(crate) fn lookup(id: u64, cx: &App) -> Option<PathBuf> {
    cx.try_global::<Recent>()?
        .files
        .iter()
        .find(|(key, _)| *key == id)
        .map(|(_, p)| p.clone())
}

#[cfg(test)]
mod tests {
    use super::{PathBuf, Recent};
    #[test]
    fn disambiguate_collisions_limit_and_keep_keys() {
        let mut list = Recent::default();
        let a = PathBuf::from("/A/docs/demo.png");
        let b = PathBuf::from("/B/docs/demo.png");
        list.push(a.clone());
        list.push(b.clone());
        assert_eq!(list.label(&a), "demo.png    —    A/docs");
        assert_eq!(list.label(&b), "demo.png    —    B/docs");
        list.push(a.clone());
        assert_eq!(list.files[0].0, 1);
        for n in 0..9 {
            list.push(PathBuf::from(format!("/C/{n}.png")))
        }
        assert_eq!(list.files.len(), 10);
        assert_eq!(list.label(&a), "demo.png");
        assert!(!list.files.iter().any(|(_, p)| *p == b));
        list.files.clear();
        list.push(b);
        assert_ne!(list.files[0].0, 1);
    }
}
