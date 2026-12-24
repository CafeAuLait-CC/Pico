//! Persist only explicit interface choices. Never store queries,
//! parameter shortcuts, image content, file names, or clipboard data.
use super::*;

#[derive(Default)]
struct Pins {
    items: Vec<usize>,
    persistent: bool,
}
impl Global for Pins {}

#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Saved {
    language: Language,
    theme: theme::Theme,
    tools: Vec<String>,
}

fn restore(saved: Saved, persistent: bool, cx: &mut App) {
    let mut items = vec![];
    for name in saved.tools {
        if let Some(i) = ITEMS.iter().position(|e| e.0 == name)
            && !items.contains(&i)
        {
            items.push(i);
        }
    }
    if persistent {
        saved.language.activate(cx);
    } else {
        cx.set_global(saved.language);
    }
    cx.set_global(saved.theme);
    cx.set_global(Pins { items, persistent });
}
pub(crate) fn init(cx: &mut App) {
    #[cfg(target_os = "macos")]
    let saved = mac::load().unwrap_or_default();
    #[cfg(not(target_os = "macos"))]
    let saved = Saved::default();
    restore(saved, true, cx);
}
fn choices(cx: &App) -> Saved {
    Saved {
        language: Language::current(cx),
        theme: theme::Theme::current(cx),
        tools: items(cx).iter().map(|&i| ITEMS[i].0.to_string()).collect(),
    }
}
pub(crate) fn save(cx: &App) {
    if cx.try_global::<Pins>().is_some_and(|p| p.persistent) {
        let prefs = choices(cx);
        #[cfg(target_os = "macos")]
        mac::save(&prefs);
        #[cfg(not(target_os = "macos"))]
        let _ = prefs;
    }
}
#[cfg(feature = "ui-tests")]
pub(crate) fn clear_fixture(cx: &mut App) {
    cx.set_global(Pins::default());
}
pub(super) fn items(cx: &App) -> &[usize] {
    cx.try_global::<Pins>().map_or(&[], |p| &p.items)
}
pub(super) fn toggle(i: usize, cx: &mut App) {
    let items = &mut cx.default_global::<Pins>().items;
    if let Some(index) = items.iter().position(|&k| k == i) {
        items.remove(index);
    } else if i < ITEMS.len() {
        items.insert(0, i);
    }
    save(cx);
    cx.refresh_windows();
}

#[cfg(target_os = "macos")]
mod mac {
    use super::Saved;
    use objc2_core_foundation::{CFPreferencesCopyAppValue, CFPreferencesSetAppValue, CFString};
    const KEY: &str = "EditorInterface.v1";
    const DOMAIN: &str = "io.github.cafeaulait-cc.pico";

    pub(super) fn load() -> Option<Saved> {
        let raw = CFPreferencesCopyAppValue(&CFString::from_str(KEY), &CFString::from_str(DOMAIN))?;
        let string = raw.downcast_ref::<CFString>()?.to_string();
        if string.len() > 16384 {
            return None;
        }
        serde_json::from_str(&string).ok()
    }
    pub(super) fn save(prefs: &Saved) {
        let Ok(s) = serde_json::to_string(prefs) else {
            return;
        };
        let value = CFString::from_str(&s);
        // SAFETY: CFString is an immutable property list value.
        unsafe {
            CFPreferencesSetAppValue(
                &CFString::from_str(KEY),
                Some(&value),
                &CFString::from_str(DOMAIN),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ITEMS, Saved, choices, items, restore, theme, toggle};

    #[gpui::test]
    fn interface_choices_roundtrip_known_names_only(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            let old: Saved = serde_json::from_str(r#"{"tools":[]}"#).unwrap();
            assert_eq!(old.language, crate::Language::System);
            let name = "比较体积";
            let i = ITEMS.iter().position(|e| e.0 == name).unwrap();
            restore(
                Saved {
                    language: crate::Language::Chinese,
                    theme: theme::Theme::Dark,
                    tools: vec!["old command".into(), name.into(), name.into()],
                },
                false,
                cx,
            );
            assert_eq!(items(cx), [i]);
            assert_eq!(theme::Theme::current(cx), theme::Theme::Dark);
            toggle(0, cx);
            let saved = serde_json::to_string(&choices(cx)).unwrap();
            assert!(!saved.contains("old command"));
            toggle(0, cx);
            restore(serde_json::from_str(&saved).unwrap(), false, cx);
            assert_eq!(items(cx), [0, i]);
            assert_eq!(crate::Language::current(cx), crate::Language::Chinese);
            assert_eq!(super::super::options("", cx).len(), ITEMS.len());
            assert_eq!(super::super::options("", cx)[0].0, ITEMS[0].0);
            assert!(super::super::options("300x200", cx)[0].4.is_none());
        })
    }
}
