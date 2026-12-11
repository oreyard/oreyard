//! Welcome: the first thing anybody sees of Oreyard. You type your name over an empty field,
//! and there you are.

use gpui::{AnyElement, ClickEvent, Context, Div, FontWeight, Window, div, prelude::*, px};
use oreyard_ui::{Button, Theme, fade, focus_ring, status_dot};

use super::Setup;
use super::scene::{OVER_HEAD, Space};
use crate::views::camp;
use crate::views::land::TALL;

/// From the grass up to over your box.
const YOU: f32 = TALL + 6. + 12. + 48.;

impl Setup {
    /// The words in the sky. The box itself hangs over your head (see [`Setup::name_box`]).
    pub(super) fn welcome(&self, space: &Space, cx: &Context<Setup>) -> AnyElement {
        let sky = Theme::of(cx).sky;
        let small = space.small();
        let (size, line) = if small { (24., 32.) } else { (40., 48.) };
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(self.sky(space) - YOU))
            .px(px(space.side()))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(if small { 12. } else { 24. }))
            .text_color(sky.foreground)
            .font_weight(FontWeight::SEMIBOLD)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .text_size(px(24.))
                    .line_height(px(32.))
                    .child(crate::logo::mark(40.))
                    .child("Oreyard"),
            )
            .child(
                div()
                    .text_center()
                    .text_size(px(size))
                    .line_height(px(line))
                    .child("What's your Minecraft name?"),
            )
            .into_any_element()
    }

    /// The box over your head: your name, and Continue.
    pub(super) fn name_box(&self, space: &Space, window: &Window, cx: &mut Context<Setup>) -> Div {
        let theme = *Theme::of(cx);
        let sky = theme.sky;
        let focused = self.player.read(cx).is_focused(window);
        let wrong = self.error.clone().map(|error| {
            fade(
                "name-error",
                div()
                    .mb_2()
                    .px_3()
                    .py_2()
                    .rounded(theme.radius_small)
                    .border_1()
                    .border_color(sky.line)
                    .bg(sky.panel)
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(status_dot(theme.danger))
                    .child(div().min_w_0().child(error)),
            )
        });
        let field = div()
            .w(px(OVER_HEAD.min(space.width - 2. * space.side())))
            .h(px(48.))
            .pl_4()
            .pr(px(5.))
            .flex()
            .items_center()
            .gap_3()
            .rounded(theme.radius)
            .border_1()
            .border_color(sky.line)
            .bg(sky.panel)
            .text_color(sky.foreground)
            .when(focused, |field| field.shadow(focus_ring(&theme)))
            .child(div().flex_1().min_w_0().child(self.player.clone()))
            .child(
                Button::new("continue", "Continue")
                    .primary()
                    .on_click(cx.listener(|setup, _: &ClickEvent, window, cx| {
                        setup.welcome_done(window, cx);
                    })),
            );
        div()
            .text_color(sky.foreground)
            .flex()
            .flex_col()
            .items_center()
            .children(wrong)
            .child(camp::over_head(field, sky.panel, 0))
    }
}
