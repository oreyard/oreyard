//! The Console tab: everything the server says, quick buttons for common commands, and a box
//! to type any command, with suggestions as you type.

use gpui::{
    AnyElement, Context, Entity, Focusable, FontWeight, IntoElement, SharedString, div, prelude::*,
    px,
};
use oreyard_ui::{Button, TextInput, Theme};

use crate::commands::Suggestion;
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
    let suggestions = shell.suggestions(cx);
    let pick = shell.pick;
    let typed = shell.command.read(cx).text().to_string();
    let servers = shell.servers.read(cx);
    let Some(entry) = servers.entry(&name) else {
        return div();
    };
    let can_type = entry.can_stop();
    let output = entry.output.clone();

    // The rest of the picked suggestion, faint, right after what's typed.
    let ghost = suggestions
        .get(pick)
        .and_then(|suggestion| ghost(&typed, suggestion));
    shell
        .command
        .update(cx, |input, cx| input.set_ghost(ghost, cx));

    let quick = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(
            div()
                .text_size(px(13.))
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
        .relative()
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
        )))
        .when(!suggestions.is_empty(), |row| {
            let command = shell.command.clone();
            row.child(suggestion_list(
                &suggestions,
                pick,
                &typed,
                command,
                &theme,
                cx,
            ))
        });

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

/// What's still to come after `typed`, if the suggestion carries on from it.
fn ghost(typed: &str, suggestion: &Suggestion) -> Option<SharedString> {
    let fill = &suggestion.fill;
    let rest = if fill.len() >= typed.len()
        && fill.is_char_boundary(typed.len())
        && fill[..typed.len()].eq_ignore_ascii_case(typed)
    {
        &fill[typed.len()..]
    } else {
        return None;
    };
    // Only what follows a space: a hint glued to a half-typed word reads as one word.
    let hint = if suggestion.hint.is_empty()
        || !(rest.ends_with(' ') || rest.is_empty() && typed.ends_with(' '))
    {
        ""
    } else {
        suggestion.hint.as_str()
    };
    let ghost = format!("{rest}{hint}");
    (!ghost.is_empty()).then(|| ghost.into())
}

/// The suggestions, floating just above the box: the command, what still comes, and what
/// it does. A click takes one, like Tab.
fn suggestion_list(
    suggestions: &[Suggestion],
    pick: usize,
    typed: &str,
    command: Entity<TextInput>,
    theme: &Theme,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let rows: Vec<AnyElement> = suggestions
        .iter()
        .enumerate()
        .map(|(index, suggestion)| {
            let picked = index == pick;
            let fills = suggestion.fills(typed);
            let hover = theme.surface_raised;
            let take = suggestion.clone();
            let focus = command.clone();
            div()
                .id(("suggestion", index))
                .flex()
                .items_center()
                .gap_3()
                .px_3()
                .py(px(7.))
                .rounded(theme.radius_small)
                .when(picked, |row| row.bg(theme.surface_raised))
                .when(fills, |row| {
                    row.cursor_pointer().hover(move |style| style.bg(hover))
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .gap(px(8.))
                        .font_family(theme.mono_font.clone())
                        .text_size(px(13.))
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(
                            div()
                                .text_color(theme.text)
                                .font_weight(FontWeight::MEDIUM)
                                .child(suggestion.fill.trim_end().to_string()),
                        )
                        .child(
                            div()
                                .text_color(theme.text_faint)
                                .child(suggestion.hint.clone()),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(px(13.))
                        .text_color(theme.text_muted)
                        .child(suggestion.about),
                )
                .on_click(cx.listener(move |shell, _event, window, cx| {
                    if take.fills(shell.command.read(cx).text()) {
                        shell.take_suggestion(&take, cx);
                    }
                    // Back to the box, to go on typing.
                    let handle = focus.read(cx).focus_handle(cx);
                    window.focus(&handle, cx);
                }))
                .into_any_element()
        })
        .collect();

    div()
        .id("suggestions")
        .absolute()
        .bottom(px(52.))
        .left_0()
        .right(px(84.))
        .flex()
        .flex_col()
        .p_1()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .shadow_lg()
        .occlude()
        .children(rows)
        .child(
            div()
                .px_3()
                .pt_1()
                .pb(px(4.))
                .text_size(px(12.))
                .text_color(theme.text_faint)
                .child("Tab to fill in  ·  ↑ ↓ to choose  ·  Esc to hide"),
        )
        .into_any_element()
}
