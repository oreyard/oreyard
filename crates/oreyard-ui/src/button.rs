//! A clickable button.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, BoxShadow, ClickEvent, ElementId, FontWeight, Hsla, SharedString,
    SpringAnimation, Window, black, div, ease_in_out, prelude::*, px, relative, transparent_black,
    white,
};

use crate::control::{Control, focus_ring};
use crate::motion::GLIDE;
use crate::{Icon, IconName, Sky, Theme, blend, tip};

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// How long a busy button takes to fill up once.
const BUSY: Duration = Duration::from_millis(1500);

/// What a button looks like.
#[derive(Clone, Copy, PartialEq)]
enum Look {
    Plain,
    Primary,
    Danger,
    Ghost,
    Quiet,
    OnSky(Sky),
}

#[derive(Clone, Copy, PartialEq)]
enum Size {
    Small,
    Normal,
    Large,
    Huge,
    Bar,
}

/// A button with a label and maybe an icon. Plain by default; [`Button::primary`] gives it the
/// theme's colour, for the one main thing to do on a page.
///
/// Built like GPUI's own elements: `Button::new("start", "Start").primary().on_click(…)`.
/// Each method takes the button and gives it back changed, so calls chain.
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    icon: Option<IconName>,
    /// The icon's own colour, when it says something the words don't (a red cloud: it failed).
    icon_color: Option<Hsla>,
    /// Only the icon shows; the label is the word that shows under the mouse.
    icon_only: bool,
    look: Look,
    size: Size,
    full_width: bool,
    disabled: bool,
    progress: Option<f32>,
    busy: bool,
    on_click: Option<OnClick>,
}

impl Button {
    /// `id` must be unique among its neighbours: GPUI uses it to know which button was hovered
    /// or clicked between two frames.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
        Button {
            id: id.into(),
            label: label.into(),
            icon: None,
            icon_color: None,
            icon_only: false,
            look: Look::Plain,
            size: Size::Normal,
            full_width: false,
            disabled: false,
            progress: None,
            busy: false,
            on_click: None,
        }
    }

    /// A square button with only an icon; `label` shows when the mouse rests on it.
    pub fn only_icon(
        id: impl Into<ElementId>,
        icon: IconName,
        label: impl Into<SharedString>,
    ) -> Button {
        let mut button = Button::new(id, label).icon(icon);
        button.icon_only = true;
        button
    }

    /// The theme's colour: the one main thing to do on a page.
    pub fn primary(mut self) -> Button {
        self.look = Look::Primary;
        self
    }

    /// Red, for the last click of something that can't be undone, like deleting.
    pub fn danger(mut self) -> Button {
        self.look = Look::Danger;
        self
    }

    /// Only the words, until the mouse is on it.
    pub fn ghost(mut self) -> Button {
        self.look = Look::Ghost;
        self
    }

    /// The same in grey, for one on every row of a list.
    pub fn quiet(mut self) -> Button {
        self.look = Look::Quiet;
        self
    }

    /// For a button that lies on the land.
    pub fn on_sky(mut self, sky: Sky) -> Button {
        self.look = Look::OnSky(sky);
        self
    }

    pub fn icon(mut self, icon: IconName) -> Button {
        self.icon = Some(icon);
        self
    }

    /// A shorter button, for rows of quick actions.
    /// Colours the icon (a role from the theme), when its colour means something.
    pub fn icon_color(mut self, color: Hsla) -> Button {
        self.icon_color = Some(color);
        self
    }

    pub fn small(mut self) -> Button {
        self.size = Size::Small;
        self
    }

    /// A taller button, for the main thing to do on a page.
    pub fn large(mut self) -> Button {
        self.size = Size::Large;
        self
    }

    /// The biggest one: Start.
    pub fn huge(mut self) -> Button {
        self.size = Size::Huge;
        self
    }

    /// As high as the bar over a page.
    pub fn bar(mut self) -> Button {
        self.size = Size::Bar;
        self
    }

    /// As wide as the space it's in.
    pub fn full_width(mut self) -> Button {
        self.full_width = true;
        self
    }

    /// A disabled button is greyed out and can't be clicked.
    pub fn disabled(mut self, disabled: bool) -> Button {
        self.disabled = disabled;
        self
    }

    /// Fills up from the left while something is going on (0 to 1). It can't be clicked then,
    /// and stays the size it was.
    pub fn progress(mut self, progress: f32) -> Button {
        self.progress = Some(progress.clamp(0., 1.));
        self
    }

    /// Fills up again and again while something is going on that can't say how far it is.
    pub fn busy(mut self, busy: bool) -> Button {
        self.busy = busy;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Button {
        self.on_click = Some(Box::new(handler));
        self
    }
}

// `RenderOnce`: a button is rebuilt from scratch every frame; it keeps no state of its own.
impl RenderOnce for Button {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *Theme::of(cx);
        let none = transparent_black();
        let (background, hover, text, line) = match self.look {
            Look::Plain => (
                theme.secondary,
                theme.secondary_hover,
                theme.foreground,
                theme.border,
            ),
            Look::Primary => (
                theme.primary,
                theme.primary_hover,
                theme.primary_foreground,
                none,
            ),
            Look::Danger => (
                theme.danger,
                blend(theme.danger, black(), 0.1),
                theme.danger_foreground,
                none,
            ),
            Look::Ghost => (none, theme.hover, theme.foreground, none),
            Look::Quiet => (none, theme.hover, theme.muted_foreground, none),
            Look::OnSky(sky) => (
                sky.panel,
                blend(sky.panel, sky.foreground, 0.1),
                sky.foreground,
                sky.line,
            ),
        };
        let (height, padding, icon_size, round) = match self.size {
            Size::Small => (32., 12., 14., theme.radius_inner),
            Size::Normal => (36., 14., 16., theme.radius_small),
            Size::Large => (40., 16., 16., theme.radius_small),
            Size::Bar => (48., 16., 16., theme.radius),
            Size::Huge => (56., 24., 18., theme.radius),
        };
        let solid = matches!(self.look, Look::Primary | Look::Danger);

        if self.busy || self.progress.is_some() {
            // Dark behind and the theme's colour over it: the words read well on both.
            let fill = div()
                .absolute()
                .top_0()
                .left_0()
                .h_full()
                .min_w(px(28.))
                .rounded(round)
                .bg(theme.primary.opacity(0.4));
            let fill = match self.progress {
                Some(progress) => fill
                    .with_spring(
                        (self.id.clone(), "filling"),
                        SpringAnimation::new(GLIDE).to(progress).with_epsilon(0.002),
                        |fill, progress: f32| fill.w(relative(progress.clamp(0., 1.))),
                    )
                    .into_any_element(),
                None => fill
                    .with_animation(
                        (self.id.clone(), "busy"),
                        Animation::new(BUSY).repeat(),
                        |fill, t| {
                            // Full after two thirds of the time, then it fades to start again.
                            let filled = ease_in_out((t * 1.5).min(1.));
                            let faded = (t * 3. - 2.).max(0.);
                            fill.w(relative(filled)).opacity(1. - faded)
                        },
                    )
                    .into_any_element(),
            };
            // A button that's only a picture stays one, and keeps saying what it's doing.
            let inside = match (self.icon_only, self.icon) {
                (true, Some(icon)) => Icon::new(icon)
                    .size(px(icon_size))
                    .color(theme.sky.foreground)
                    .into_any_element(),
                _ => self.label.clone().into_any_element(),
            };
            let button = div()
                .id(self.id)
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .h(px(height))
                .map(|button| match self.icon_only {
                    true => button.w(px(height)),
                    false => button.px(px(padding)),
                })
                .when(self.full_width, |button| button.w_full())
                .rounded(round)
                .border_1()
                .border_color(theme.border)
                .bg(theme.sky.panel)
                .text_color(theme.sky.foreground)
                .text_size(px(if self.size == Size::Huge { 16. } else { 14. }))
                .font_weight(FontWeight::SEMIBOLD)
                .whitespace_nowrap()
                .overflow_hidden()
                .child(fill)
                .child(div().relative().flex().child(inside));
            return match self.icon_only {
                true => button.tooltip(tip(self.label)),
                false => button,
            };
        }

        let button = div()
            .id(self.id)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap_2()
            .h(px(height))
            .map(|button| match self.icon_only {
                true => button.w(px(height)),
                false => button.px(px(padding)),
            })
            .when(self.full_width, |button| button.w_full())
            .rounded(round)
            .border_1()
            .border_color(line)
            .bg(background)
            .text_color(text)
            .text_size(px(if self.size == Size::Huge { 16. } else { 14. }))
            .font_weight(if solid {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            })
            .whitespace_nowrap()
            .children(self.icon.map(|icon| {
                Icon::new(icon)
                    .size(px(icon_size))
                    .color(self.icon_color.unwrap_or(text))
            }))
            .when(!self.icon_only, |button| button.child(self.label.clone()));

        if self.disabled {
            return button.opacity(0.5);
        }
        // A button's top edge catches a little light.
        let lit = BoxShadow::new(px(0.), px(1.), white().opacity(0.22)).inset();
        let quiet = self.look == Look::Quiet;
        let button = button.control(&theme).hover(move |style| {
            let style = style.bg(hover);
            match quiet {
                true => style.text_color(theme.foreground),
                false => style,
            }
        });
        let button = match solid {
            true => {
                let mut ring = focus_ring(&theme);
                ring.push(lit.clone());
                button
                    .shadow(vec![lit])
                    .focus_visible(move |style| style.shadow(ring))
            }
            false => button,
        };
        let button = match self.icon_only {
            true => button.tooltip(tip(self.label)),
            false => button,
        };
        match self.on_click {
            Some(on_click) => button.on_click(on_click),
            None => button,
        }
    }
}
