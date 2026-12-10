//! The colours, fonts and sizes every component uses: the Oreyard look, orange ore on slate.

use gpui::{App, Global, Hsla, Pixels, SharedString, px, rgb, rgba};

/// The look of the app. Stored once as a GPUI "global" (one value the whole app can read).
#[derive(Clone)]
pub struct Theme {
    /// The window behind everything.
    pub background: Hsla,
    /// The sidebar, a little darker than the background.
    pub sidebar: Hsla,
    /// Behind the console's text, darker still.
    pub console: Hsla,
    /// Cards and fields.
    pub surface: Hsla,
    /// Plain buttons, and a card or row under the mouse.
    pub surface_raised: Hsla,
    pub border: Hsla,
    pub text: Hsla,
    /// Less important text: hints, labels, times.
    pub text_muted: Hsla,
    /// Text that should almost fade away.
    pub text_faint: Hsla,
    /// Oreyard orange: the one main button per screen, progress, focus.
    pub accent: Hsla,
    pub accent_hover: Hsla,
    /// Text on top of the accent colour.
    pub accent_text: Hsla,
    /// Selected text in a field.
    pub selection: Hsla,
    /// Good news: running, joined.
    pub success: Hsla,
    /// Something is happening, or a warning: starting, stopping, lagging.
    pub busy: Hsla,
    /// Bad news: a crash or an error.
    pub danger: Hsla,
    /// Two more colours, to tell things apart: kinds of backups, lines of a chart.
    pub blue: Hsla,
    pub purple: Hsla,
    /// The font for everything except the console (Inter, packed into the app).
    pub font: SharedString,
    /// The console's font, every letter equally wide (JetBrains Mono, packed into the app).
    pub mono_font: SharedString,
    /// Corners of cards.
    pub radius: Pixels,
    /// Corners of buttons and fields.
    pub radius_small: Pixels,
}

impl Global for Theme {}

impl Theme {
    /// The dark theme, in the colours of the Oreyard logo.
    pub fn dark() -> Theme {
        Theme {
            background: rgb(0x1e222b).into(),
            sidebar: rgb(0x191c24).into(),
            console: rgb(0x15181f).into(),
            surface: rgb(0x2a303c).into(),
            surface_raised: rgb(0x343b49).into(),
            border: rgb(0x3a4150).into(),
            text: rgb(0xe8eaee).into(),
            text_muted: rgb(0x9aa1ae).into(),
            text_faint: rgb(0x6b7280).into(),
            accent: rgb(0xf0752b).into(),
            accent_hover: rgb(0xf7a23e).into(),
            accent_text: rgb(0x1e222b).into(),
            selection: rgba(0xf0752b55).into(),
            success: rgb(0x5cc46b).into(),
            busy: rgb(0xffc24b).into(),
            danger: rgb(0xe5534b).into(),
            blue: rgb(0x6db1ec).into(),
            purple: rgb(0xb98aef).into(),
            font: "Inter".into(),
            mono_font: "JetBrains Mono".into(),
            radius: px(12.),
            radius_small: px(8.),
        }
    }

    /// The theme in use. `cx` is GPUI's handle to the app.
    pub fn of(cx: &App) -> &Theme {
        cx.global::<Theme>()
    }
}
