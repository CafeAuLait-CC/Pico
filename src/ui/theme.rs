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
thread_local! {
    static DARK: Cell<bool> = const { Cell::new(false) };
    static INCREASED: Cell<bool> = const { Cell::new(false) };
}

#[cfg(feature = "ui-tests")]
pub(crate) struct FixtureContrast(pub bool);
#[cfg(feature = "ui-tests")]
impl Global for FixtureContrast {}

fn increased(_cx: &App) -> bool {
    #[cfg(feature = "ui-tests")]
    if let Some(pref) = _cx.try_global::<FixtureContrast>() {
        return pref.0;
    }
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn pico_increase_contrast() -> bool;
        }
        // SAFETY: read-only AppKit query guarded by the main thread check.
        unsafe { pico_increase_contrast() }
    }
    #[cfg(not(target_os = "macos"))]
    false
}
pub(super) fn begin(window: &Window, cx: &App) {
    DARK.set(Theme::current(cx).dark(window.appearance()));
    INCREASED.set(increased(cx));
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
    if INCREASED.get() {
        return choose(0x3c3c43, 0xe0e0e7);
    }
    choose(0x626269, 0xb5b5bc)
}
pub(crate) fn line() -> u32 {
    if INCREASED.get() {
        return choose(0x797980, 0x93939a);
    }
    choose(0xe1e1e5, 0x404044)
}
pub(crate) fn panel() -> u32 {
    choose(0xf4f4f6, 0x1c1c1e)
}
pub(crate) fn accent() -> u32 {
    if INCREASED.get() {
        return choose(0x00448c, 0xb1d9ff);
    }
    choose(0x0062c9, 0x6bb5ff)
}
pub(crate) fn action() -> u32 {
    if INCREASED.get() {
        return choose(0x004eaa, 0x0054aa);
    }
    choose(0x006edb, 0x0875dc)
}
pub(crate) fn bar() -> u32 {
    choose(0xf9f9fa, 0x2b2b2e)
}
pub(crate) fn track() -> u32 {
    if INCREASED.get() {
        return choose(0x585860, 0xc5c5cb);
    }
    choose(0x898992, 0x83838d)
}
pub(crate) fn selected() -> u32 {
    choose(0xe1edfc, 0x274260)
}
pub(crate) fn red() -> u32 {
    if INCREASED.get() {
        return choose(0x811910, 0xffb8b0);
    }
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
    choose(0xe6e6eb, 0x3a3a40)
}
pub(crate) fn action_hover() -> u32 {
    if INCREASED.get() {
        return choose(0x003e86, 0x00458b);
    }
    choose(0x005cbe, 0x006ed7)
}
pub(crate) fn action_pressed() -> u32 {
    if INCREASED.get() {
        return choose(0x002f6a, 0x00326c);
    }
    choose(0x004da5, 0x005dbb)
}
/// Pick the stronger of black and white on the actual sample, independent of
/// the chrome appearance. The sum of RGB channels misclassifies bright green.
pub(super) fn swatch_ink(sample: Color) -> u32 {
    use pico::colors::contrast::ratio;
    if ratio(sample, [0; 3]) >= ratio(sample, [255; 3]) {
        0
    } else {
        0xffffff
    }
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
        for (dark, increased) in [(false, false), (true, false), (false, true), (true, true)] {
            INCREASED.set(increased);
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
                if increased {
                    contrast(line(), bg, 3.);
                    contrast(muted(), bg, 7.);
                    contrast(accent(), bg, 7.);
                }
            }
            for bg in [selected(), active(), canvas()] {
                for fg in [muted(), text(), ink(), accent(), red()] {
                    contrast(fg, bg, 4.5);
                }
            }
            contrast(0xffffff, action_pressed(), 4.5);
            contrast(0xffffff, action(), 4.5);
            contrast(0xffffff, action_hover(), 4.5);
        }
        DARK.set(previous);
        INCREASED.set(false);
    }
    #[test]
    fn swatch_marks_contrast_with_the_sample() {
        use super::*;
        for hex in [
            0, 0xffffff, 0xff0000, 0x00ff00, 0x0000ff, 0x777777, 0x767676, 0x8558b4,
        ] {
            let sample = color(hex);
            assert!(pico::colors::contrast::ratio(sample, color(swatch_ink(sample))) >= 4.5);
        }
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
