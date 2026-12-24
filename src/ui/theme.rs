//! Colors for the editor chrome only. Never map an arbitrary RGB value
//! through this palette: it may be a sampled color or part of the image.
use super::*;

#[derive(Copy, Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) enum Theme {
    #[default]
    System,
    Light,
    Dark,
}
impl Global for Theme {}
impl Theme {
    pub(crate) fn current(cx: &App) -> Self {
        cx.try_global::<Self>().copied().unwrap_or_default()
    }
    fn dark(self, appearance: WindowAppearance) -> bool {
        match self {
            Self::System => matches!(
                appearance,
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            ),
            Self::Light => false,
            Self::Dark => true,
        }
    }
}

// Views, list rows and GPUI canvas paint callbacks run on the UI thread.
// All windows share the same preference. Resolve the native appearance at
// the beginning of each window render, including in headless fixtures.
thread_local! {static DARK:Cell<bool>=const{Cell::new(false)};}
pub(super) fn begin(window: &Window, cx: &App) {
    DARK.set(Theme::current(cx).dark(window.appearance()))
}
pub(crate) fn choose(light: u32, dark: u32) -> u32 {
    if DARK.get() { dark } else { light }
}
pub(crate) fn paper() -> u32 {
    choose(0xffffff, 0x252527)
}
pub(crate) fn ink() -> u32 {
    choose(0x1d1d1f, 0xf5f5f7)
}
pub(crate) fn text() -> u32 {
    choose(0x38383c, 0xe1e1e6)
}
pub(crate) fn muted() -> u32 {
    choose(0x68686f, 0xb5b5bc)
}
pub(crate) fn line() -> u32 {
    choose(0xe1e1e5, 0x404044)
}
pub(crate) fn panel() -> u32 {
    choose(0xf4f4f6, 0x1c1c1e)
}
pub(crate) fn accent() -> u32 {
    choose(0x0067ce, 0x6bb5ff)
}
pub(crate) fn action() -> u32 {
    choose(0x006edb, 0x0875dc)
}
pub(crate) fn bar() -> u32 {
    choose(0xf9f9fa, 0x2b2b2e)
}
pub(crate) fn track() -> u32 {
    choose(0x898992, 0x83838d)
}
pub(crate) fn selected() -> u32 {
    choose(0xe1edfc, 0x274260)
}
pub(crate) fn red() -> u32 {
    choose(0xac271b, 0xff9282)
}
pub(crate) fn canvas() -> u32 {
    choose(0xe4e5e8, 0x161618)
}
pub(crate) fn selection() -> u32 {
    choose(0xc9e3ff, 0x30597f)
}
pub(crate) fn landing() -> u32 {
    choose(0xf7f7f8, 0x1b1b1e)
}
pub(crate) fn active() -> u32 {
    choose(0xdedee1, 0x505055)
}
pub(crate) fn action_hover() -> u32 {
    choose(0x005cbe, 0x006ed7)
}
pub(crate) fn swatch_edge() -> u32 {
    choose(0x00000020, 0xffffff35)
}

#[cfg(test)]
mod tests {
    use super::{Theme, WindowAppearance};
    #[test]
    fn chrome_contrast_in_both_appearances() {
        use super::*;
        let previous = DARK.get();
        for dark in [false, true] {
            DARK.set(dark);
            let contrast = |fg, bg, min| {
                let actual = pico::colors::contrast::ratio(color(fg), color(bg));
                assert!(actual >= min, "{fg:06x} on {bg:06x} is {actual:.2}");
            };
            for bg in [paper(), panel(), bar(), landing()] {
                for fg in [text(), muted(), ink(), accent(), red()] {
                    contrast(fg, bg, 4.5);
                }
                contrast(track(), bg, 3.);
            }
            contrast(accent(), selected(), 4.5);
            contrast(0xffffff, action(), 4.5);
            contrast(0xffffff, action_hover(), 4.5);
        }
        DARK.set(previous);
    }
    #[test]
    fn explicit_preferences_override_system_appearance() {
        for a in [
            WindowAppearance::Light,
            WindowAppearance::VibrantLight,
            WindowAppearance::Dark,
            WindowAppearance::VibrantDark,
        ] {
            assert!(Theme::Dark.dark(a));
            assert!(!Theme::Light.dark(a));
        }
        assert!(Theme::System.dark(WindowAppearance::Dark));
        assert!(Theme::System.dark(WindowAppearance::VibrantDark));
        assert!(!Theme::System.dark(WindowAppearance::Light));
    }
}
