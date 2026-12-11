//! The colours, fonts and sizes every component uses.
//!
//! Colours are named after what they're *for* (`card`, `primary`, `danger`), never after what
//! they look like. So a theme is one row of numbers in [`ThemeId::row`], and no screen has to
//! know which one is on.

use std::time::{Duration, Instant};

use gpui::{App, Global, Hsla, Pixels, Rgba, SharedString, Task, black, px, rgb, white};

/// The themes, each named after something you dig up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThemeId {
    #[default]
    Emerald,
    Diamond,
    Amethyst,
    Copper,
    Quartz,
}

/// What makes one theme different from another; everything else follows from it.
struct Row {
    light: bool,
    /// The page, what's beside it, what lies on it, what floats over it.
    background: u32,
    rail: u32,
    card: u32,
    popover: u32,
    /// Text, and quieter text.
    foreground: u32,
    muted: u32,
    /// The one colour, and text on top of it.
    primary: u32,
    on_primary: u32,
    /// The boxes that lie on the land's sky.
    sky_panel: u32,
}

impl ThemeId {
    pub const ALL: [ThemeId; 5] = [
        ThemeId::Emerald,
        ThemeId::Diamond,
        ThemeId::Amethyst,
        ThemeId::Copper,
        ThemeId::Quartz,
    ];

    /// What's saved when someone picks it. Never changes, whatever the name becomes.
    pub fn id(self) -> &'static str {
        match self {
            ThemeId::Emerald => "emerald",
            ThemeId::Diamond => "diamond",
            ThemeId::Amethyst => "amethyst",
            ThemeId::Copper => "copper",
            ThemeId::Quartz => "quartz",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            ThemeId::Emerald => "Emerald",
            ThemeId::Diamond => "Diamond",
            ThemeId::Amethyst => "Amethyst",
            ThemeId::Copper => "Copper",
            ThemeId::Quartz => "Quartz",
        }
    }

    /// The theme with this id; `None` for one this Oreyard doesn't know.
    pub fn from_id(id: &str) -> Option<ThemeId> {
        ThemeId::ALL.into_iter().find(|theme| theme.id() == id)
    }

    fn row(self) -> Row {
        // The dark ones share their text colours' lightness; only the tint differs.
        match self {
            ThemeId::Emerald => Row {
                light: false,
                background: 0x0e1110,
                rail: 0x090c0b,
                card: 0x151918,
                popover: 0x1b201e,
                foreground: 0xf2f5f2,
                muted: 0xa2aca6,
                primary: 0x5fc655,
                on_primary: 0x08190a,
                sky_panel: 0x10191b,
            },
            ThemeId::Diamond => Row {
                light: false,
                background: 0x0d1116,
                rail: 0x080b10,
                card: 0x141a21,
                popover: 0x1a222b,
                foreground: 0xf1f5f9,
                muted: 0x9fabb9,
                primary: 0x58c7ea,
                on_primary: 0x04202b,
                sky_panel: 0x0e1832,
            },
            ThemeId::Amethyst => Row {
                light: false,
                background: 0x110f16,
                rail: 0x0b0910,
                card: 0x191620,
                popover: 0x211d2a,
                foreground: 0xf5f2f9,
                muted: 0xaca5b8,
                primary: 0xb794f6,
                on_primary: 0x1a0b36,
                sky_panel: 0x191231,
            },
            ThemeId::Copper => Row {
                light: false,
                background: 0x131010,
                rail: 0x0c0a0a,
                card: 0x1b1716,
                popover: 0x231e1c,
                foreground: 0xf8f4f1,
                muted: 0xb3a8a1,
                primary: 0xf08a4b,
                on_primary: 0x2a1002,
                sky_panel: 0x221626,
            },
            ThemeId::Quartz => Row {
                light: true,
                background: 0xf6f7f4,
                rail: 0xe9ece7,
                card: 0xffffff,
                popover: 0xffffff,
                foreground: 0x141a16,
                muted: 0x5a655e,
                primary: 0x2b7d2a,
                on_primary: 0xffffff,
                sky_panel: 0xffffff,
            },
        }
    }

    /// Everything the app needs to wear this theme.
    pub fn theme(self) -> Theme {
        let row = self.row();
        let color = |hex: u32| -> Hsla { rgb(hex).into() };
        let foreground = color(row.foreground);
        let card = color(row.card);
        // Light themes need a little less ink for the same effect.
        let ink = |dark: f32, light: f32| foreground.opacity(if row.light { light } else { dark });
        let pick = |dark: u32, light: u32| color(if row.light { light } else { dark });
        Theme {
            id: self,
            light: row.light,
            background: color(row.background),
            rail: color(row.rail),
            card,
            popover: color(row.popover),
            secondary: blend(card, foreground, if row.light { 0.06 } else { 0.07 }),
            secondary_hover: blend(card, foreground, if row.light { 0.10 } else { 0.12 }),
            foreground,
            muted_foreground: color(row.muted),
            primary: color(row.primary),
            primary_hover: blend(
                color(row.primary),
                if row.light { black() } else { white() },
                0.12,
            ),
            primary_foreground: color(row.on_primary),
            hover: ink(0.06, 0.05),
            selected: ink(0.10, 0.09),
            border: ink(0.09, 0.11),
            input: ink(0.14, 0.18),
            ring: ink(0.50, 0.45),
            selection: color(row.primary).opacity(0.32),
            overlay: black().opacity(if row.light { 0.35 } else { 0.6 }),
            live: pick(0x5fc655, 0x277326),
            busy: pick(0xf2b84b, 0x8a5a00),
            danger: pick(0xff7a70, 0xc22f26),
            danger_foreground: pick(0x2b0704, 0xffffff),
            chart_1: color(row.muted),
            chart_2: pick(0x6db1ec, 0x1f6fb0),
            chart_3: pick(0xb98aef, 0x7440b5),
            console: blend(
                color(row.background),
                black(),
                if row.light { 0.0 } else { 0.25 },
            ),
            sky: if row.light {
                Sky::light()
            } else {
                Sky::dark(row.sky_panel)
            },
            // While a world sleeps its sky is dark in every theme.
            night: Sky::dark(if row.light { 0x10191b } else { row.sky_panel }),
            font: "Inter",
            mono_font: "JetBrains Mono",
            radius_panel: px(16.),
            radius: px(14.),
            radius_small: px(10.),
            radius_inner: px(8.),
        }
    }
}

/// The look of the app. Stored once as a GPUI "global" (one value the whole app can read).
/// Read it while drawing and don't keep it: the theme can change at any moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub id: ThemeId,
    pub light: bool,
    /// The page.
    pub background: Hsla,
    /// The strip with your worlds, on the left.
    pub rail: Hsla,
    /// Boxes on the page.
    pub card: Hsla,
    /// Things that float over it: menus, questions, messages.
    pub popover: Hsla,
    /// Plain buttons, and the same under the mouse.
    pub secondary: Hsla,
    pub secondary_hover: Hsla,
    pub foreground: Hsla,
    /// Less important text: hints, labels, times. Nothing is ever fainter than this.
    pub muted_foreground: Hsla,
    /// The one colour: the one main button of a page, and progress.
    pub primary: Hsla,
    pub primary_hover: Hsla,
    pub primary_foreground: Hsla,
    /// Laid over something under the mouse…
    pub hover: Hsla,
    /// …and over the one that's picked. Picked things are grey, never green.
    pub selected: Hsla,
    /// Lines around and between things.
    pub border: Hsla,
    /// The line around a text field.
    pub input: Hsla,
    /// Around whatever the keyboard is on.
    pub ring: Hsla,
    /// Behind selected text.
    pub selection: Hsla,
    /// Over the page, behind a question.
    pub overlay: Hsla,
    /// Alive: on, playing, safe. Green in every theme.
    pub live: Hsla,
    /// Something is happening, or a warning.
    pub busy: Hsla,
    /// Bad news, or something that can't be undone.
    pub danger: Hsla,
    pub danger_foreground: Hsla,
    /// Lines of a chart.
    pub chart_1: Hsla,
    pub chart_2: Hsla,
    pub chart_3: Hsla,
    /// Behind the console's text.
    pub console: Hsla,
    /// What lies on the land's sky, when the world is on and when it sleeps.
    pub sky: Sky,
    pub night: Sky,
    /// The font for everything except the console (Inter, packed into the app).
    pub font: &'static str,
    /// The font for addresses, commands and logs (JetBrains Mono, packed into the app).
    pub mono_font: &'static str,
    /// Corners: the big panel, cards, controls, and things inside controls.
    pub radius_panel: Pixels,
    pub radius: Pixels,
    pub radius_small: Pixels,
    pub radius_inner: Pixels,
}

/// The colours of what's drawn over the land, where the page's own wouldn't be seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sky {
    pub foreground: Hsla,
    pub muted: Hsla,
    /// Boxes with buttons in them.
    pub panel: Hsla,
    pub line: Hsla,
    pub selected: Hsla,
    /// Somebody's name over their head.
    pub tag: Hsla,
    pub tag_foreground: Hsla,
    /// What somebody says.
    pub bubble: Hsla,
    pub bubble_foreground: Hsla,
}

impl Sky {
    fn dark(panel: u32) -> Sky {
        Sky {
            foreground: white(),
            muted: white().opacity(0.8),
            panel: rgb(panel).into(),
            line: white().opacity(0.14),
            selected: white().opacity(0.14),
            tag: Hsla::from(rgb(0x080e0e)).opacity(0.86),
            tag_foreground: white(),
            bubble: rgb(0xfdfdf8).into(),
            bubble_foreground: rgb(0x16201a).into(),
        }
    }

    fn light() -> Sky {
        let ink = Hsla::from(rgb(0x0f2433));
        Sky {
            foreground: ink,
            muted: rgb(0x24404f).into(),
            panel: white(),
            line: ink.opacity(0.14),
            selected: ink.opacity(0.09),
            tag: white().opacity(0.94),
            tag_foreground: rgb(0x141a16).into(),
            bubble: white(),
            bubble_foreground: rgb(0x141a16).into(),
        }
    }

    fn toward(&self, to: &Sky, t: f32) -> Sky {
        let mix = |a, b| blend(a, b, t);
        Sky {
            foreground: mix(self.foreground, to.foreground),
            muted: mix(self.muted, to.muted),
            panel: mix(self.panel, to.panel),
            line: mix(self.line, to.line),
            selected: mix(self.selected, to.selected),
            tag: mix(self.tag, to.tag),
            tag_foreground: mix(self.tag_foreground, to.tag_foreground),
            bubble: mix(self.bubble, to.bubble),
            bubble_foreground: mix(self.bubble_foreground, to.bubble_foreground),
        }
    }
}

impl Global for Theme {}

impl Theme {
    /// The theme in use. `cx` is GPUI's handle to the app.
    pub fn of(cx: &App) -> &Theme {
        cx.global::<Theme>()
    }

    pub fn font(&self) -> SharedString {
        self.font.into()
    }

    /// Partway (`t` from 0 to 1) from this theme to another.
    fn toward(&self, to: &Theme, t: f32) -> Theme {
        let mix = |a, b| blend(a, b, t);
        Theme {
            background: mix(self.background, to.background),
            rail: mix(self.rail, to.rail),
            card: mix(self.card, to.card),
            popover: mix(self.popover, to.popover),
            secondary: mix(self.secondary, to.secondary),
            secondary_hover: mix(self.secondary_hover, to.secondary_hover),
            foreground: mix(self.foreground, to.foreground),
            muted_foreground: mix(self.muted_foreground, to.muted_foreground),
            primary: mix(self.primary, to.primary),
            primary_hover: mix(self.primary_hover, to.primary_hover),
            primary_foreground: mix(self.primary_foreground, to.primary_foreground),
            hover: mix(self.hover, to.hover),
            selected: mix(self.selected, to.selected),
            border: mix(self.border, to.border),
            input: mix(self.input, to.input),
            ring: mix(self.ring, to.ring),
            selection: mix(self.selection, to.selection),
            overlay: mix(self.overlay, to.overlay),
            live: mix(self.live, to.live),
            busy: mix(self.busy, to.busy),
            danger: mix(self.danger, to.danger),
            danger_foreground: mix(self.danger_foreground, to.danger_foreground),
            chart_1: mix(self.chart_1, to.chart_1),
            chart_2: mix(self.chart_2, to.chart_2),
            chart_3: mix(self.chart_3, to.chart_3),
            console: mix(self.console, to.console),
            sky: self.sky.toward(&to.sky, t),
            night: self.night.toward(&to.night, t),
            ..*to
        }
    }
}

/// How long the app takes to change its colours.
const CHANGE_TAKES: Duration = Duration::from_millis(220);

/// The change that's under way. Dropping it stops it.
#[derive(Default)]
struct Changing(Option<Task<()>>);

impl Global for Changing {}

/// Puts a theme on the whole app, the colours flowing from the old one to the new.
pub fn wear(id: ThemeId, cx: &mut App) {
    let (from, to) = (*Theme::of(cx), id.theme());
    if from == to {
        return;
    }
    if cx.reduce_motion() {
        cx.default_global::<Changing>().0 = None;
        cx.set_global(to);
        cx.refresh_windows();
        return;
    }
    let change = cx.spawn(async move |cx| {
        let start = Instant::now();
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(16))
                .await;
            let t = start.elapsed().as_secs_f32() / CHANGE_TAKES.as_secs_f32();
            let now = if t >= 1. {
                to
            } else {
                from.toward(&to, 1. - (1. - t).powi(3))
            };
            cx.update(|cx| {
                cx.set_global(now);
                cx.refresh_windows();
            });
            if t >= 1. {
                return;
            }
        }
    });
    cx.default_global::<Changing>().0 = Some(change);
}

/// `a` with `t` (0 to 1) of `b` mixed in, see-through parts included. Mixed as red, green and
/// blue: going from one hue to another would pass through all the colours between them.
pub fn blend(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let (a, b) = (Rgba::from(a), Rgba::from(b));
    let mix = |a: f32, b: f32| a + (b - a) * t;
    Rgba {
        r: mix(a.r, b.r),
        g: mix(a.g, b.g),
        b: mix(a.b, b.b),
        a: mix(a.a, b.a),
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::{Theme, ThemeId};
    use gpui::{Hsla, Rgba};

    /// How bright a colour looks, 0 to 1 (WCAG's "relative luminance").
    fn brightness(color: Hsla) -> f32 {
        let color = Rgba::from(color);
        let part = |part: f32| match part <= 0.03928 {
            true => part / 12.92,
            false => ((part + 0.055) / 1.055).powf(2.4),
        };
        0.2126 * part(color.r) + 0.7152 * part(color.g) + 0.0722 * part(color.b)
    }

    /// How well one colour can be read on another: 1 (not at all) to 21 (black on white).
    fn contrast(text: Hsla, behind: Hsla) -> f32 {
        let (a, b) = (brightness(text), brightness(behind));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn every_theme_can_be_read() {
        for id in ThemeId::ALL {
            let theme: Theme = id.theme();
            let check = |what: &str, text: Hsla, behind: Hsla, least: f32| {
                let got = contrast(text, behind);
                assert!(
                    got >= least,
                    "{}: {what} is {got:.1}, not {least}",
                    id.name()
                );
            };
            for behind in [theme.background, theme.card, theme.popover, theme.rail] {
                check("text", theme.foreground, behind, 7.);
                check("quiet text", theme.muted_foreground, behind, 4.5);
                check("red text", theme.danger, behind, 4.5);
                check("yellow text", theme.busy, behind, 4.5);
                check("green text", theme.live, behind, 4.5);
            }
            check("plain button", theme.foreground, theme.secondary_hover, 7.);
            check("main button", theme.primary_foreground, theme.primary, 4.5);
            check(
                "main button under the mouse",
                theme.primary_foreground,
                theme.primary_hover,
                4.5,
            );
            check("red button", theme.danger_foreground, theme.danger, 4.5);
            for sky in [theme.sky, theme.night] {
                check("text in the bar", sky.foreground, sky.panel, 7.);
                check("speech", sky.bubble_foreground, sky.bubble, 7.);
            }
        }
    }

    #[test]
    fn ids_stay_as_they_are() {
        // Saved on people's PCs: changing one would lose their choice.
        let ids = ThemeId::ALL.map(ThemeId::id);
        assert_eq!(ids, ["emerald", "diamond", "amethyst", "copper", "quartz"]);
        for id in ThemeId::ALL {
            assert_eq!(ThemeId::from_id(id.id()), Some(id));
        }
        assert_eq!(ThemeId::from_id("obsidian"), None);
    }
}
