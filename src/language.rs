use gpui::{App, Global};

#[derive(Clone, Copy, Default, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) enum Language {
    #[default]
    System,
    Chinese,
    English,
}
impl Global for Language {}

fn is_chinese(tag: &str) -> bool {
    tag.split(['-', '_', '.'])
        .next()
        .is_some_and(|s| s.eq_ignore_ascii_case("zh"))
}

#[cfg(target_os = "macos")]
fn system_chinese() -> bool {
    unsafe extern "C" {
        fn pico_primary_language(buf: *mut u8, size: usize) -> bool;
    }
    let mut buf = [0; 128];
    // SAFETY: the bridge writes at most buf.len() bytes and retains no pointer.
    if !unsafe { pico_primary_language(buf.as_mut_ptr(), buf.len()) } {
        return false;
    }
    std::ffi::CStr::from_bytes_until_nul(&buf)
        .ok()
        .and_then(|s| s.to_str().ok())
        .is_some_and(is_chinese)
}

#[cfg(not(target_os = "macos"))]
fn system_chinese() -> bool {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(|k| std::env::var(k).ok())
        .find(|s| !s.is_empty())
        .is_some_and(|tag| is_chinese(&tag))
}

impl Language {
    pub(crate) fn current(cx: &App) -> Self {
        cx.try_global::<Self>().copied().unwrap_or_default()
    }
    pub(crate) fn activate(self, cx: &mut App) {
        let english = match self {
            Self::English => true,
            Self::Chinese => false,
            Self::System => !system_chinese(),
        };
        pico::i18n::set_english(english);
        cx.set_global(self);
    }
}

#[test]
fn only_chinese_primary_locales_default_to_chinese() {
    for tag in ["zh", "zh-Hans-CN", "zh-Hant-TW", "ZH_hk", "zh_CN.UTF-8"] {
        assert!(is_chinese(tag), "{tag}");
    }
    for tag in [
        "", "C", "en", "fr-CA", "de", "es", "ko-KR", "ja", "en-CN", "zhx",
    ] {
        assert!(!is_chinese(tag), "{tag}");
    }
}
