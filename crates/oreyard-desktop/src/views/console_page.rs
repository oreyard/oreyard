//! The Console tab: everything the server says, quick buttons for common commands, and a box
//! to type any command.

use gpui::{Context, IntoElement, div, prelude::*};
use oreyard_ui::{Button, Theme};

use crate::views::shell::Shell;

/// Common commands, in words a kid would use.
const QUICK: &[(&str, &str)] = &[
    ("Make it day", "time set day"),
    ("Clear weather", "weather clear"),
    ("Save the world now", "save-all"),
    ("Who's online?", "list"),
];

pub fn render(shell: &mut Shell, cx: &mut Context<Shell>) -> impl IntoElement + use<> {
    let theme = Theme::of(cx).clone();
    let Some(name) = shell.selected_name(cx) else {
        return div();
    };
    let servers = shell.servers.read(cx);
    let Some(entry) = servers.entry(&name) else {
        return div();
    };
    let can_type = entry.can_stop();
    let output = entry.output.clone();

    let quick = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(
            div()
                .text_size(gpui::px(13.))
                .text_color(theme.text_muted)
                .mr_1()
                .child("Quick:"),
        )
        .children(QUICK.iter().enumerate().map(|(index, (label, command))| {
            Button::new(("quick", index), *label)
                .small()
                .disabled(!can_type)
                .on_click(cx.listener(move |shell, _event, _window, cx| shell.send(command, cx)))
        }));

    let input = shell.command.clone();
    let send_from = shell.command.clone();
    let command_row = div()
        .flex()
        .gap_2()
        .child(
            div()
                .flex_1()
                .font_family(theme.mono_font.clone())
                .child(input),
        )
        .child(Button::new("send", "Send").primary().on_click(cx.listener(
            move |shell, _event, _window, cx| {
                let text = send_from.update(cx, |input, cx| input.take(cx));
                shell.send(&text, cx);
            },
        )));

    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .gap_3()
        .child(quick)
        .child(div().flex_1().min_h_0().child(output))
        .child(command_row)
}
