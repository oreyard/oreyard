//! The colours, fonts and sizes every component uses.

use gpui::{App, Global, Hsla, Pixels, SharedString, px, rgb, rgba};

/// The look of the app. Stored once as a GPUI "global" (one value the whole app can read).
#[derive(Clone)]
pub struct Theme {
    /// The window behind everything.
    pub background: Hsla,
    /// Cards, fields and plain buttons.
    pub surface: Hsla,
    pub surface_hover: Hsla,
    pub border: Hsla,
    pub text: Hsla,
    /// Less important text: hints, placeholders, labels.
    pub text_muted: Hsla,
    /// Oreyard orange: the main button, progress, the text cursor.
    pub accent: Hsla,
    pub accent_hover: Hsla,
    /// Text on top of the accent colour.
    pub accent_text: Hsla,
    /// Selected text in a field.
    pub selection: Hsla,
    /// The font for everything except the console.
    pub font: SharedString,
    /// A font where every letter is equally wide, for the console.
    pub mono_font: SharedString,
    /// How round the corners are.
    pub radius: Pixels,
}

impl Global for Theme {}

impl Theme {
    /// The dark theme, in the colours of the Oreyard logo: orange ore on slate.
    pub fn dark() -> Theme {
        Theme {
            background: rgb(0x1e222b).into(),
            surface: rgb(0x2a303c).into(),
            surface_hover: rgb(0x343b49).into(),
            border: rgb(0x3a4150).into(),
            text: rgb(0xe8eaee).into(),
            text_muted: rgb(0x9aa1ae).into(),
            accent: rgb(0xf0752b).into(),
            accent_hover: rgb(0xf7a23e).into(),
            accent_text: rgb(0x1e222b).into(),
            selection: rgba(0xf0752b55).into(),
            font: ".SystemUIFont".into(),
            mono_font: MONO_FONT.into(),
            radius: px(6.),
        }
    }

    /// The theme in use. `cx` is GPUI's handle to the app.
    pub fn of(cx: &App) -> &Theme {
        cx.global::<Theme>()
    }
}

// GPUI finds fonts by their exact name, so each system gets one it always has.
// Later the app will carry its own font, so it looks the same everywhere.
#[cfg(target_os = "windows")]
const MONO_FONT: &str = "Consolas";
#[cfg(target_os = "macos")]
const MONO_FONT: &str = "Menlo";
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
const MONO_FONT: &str = "Noto Sans Mono";
