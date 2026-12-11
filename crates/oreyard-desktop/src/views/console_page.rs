//! The Console page: everything the server says, quick buttons for common commands, and a box
//! to type any command, with suggestions as you type.

use gpui::{
    AnyElement, ClickEvent, Context, Entity, Focusable, FontWeight, IntoElement, SharedString,
    Window, div, prelude::*, px,
};
use oreyard_ui::{Button, IconName, TextInput, Theme};

use crate::commands::Suggestion;
use crate::views::shell::Shell;
use crate::views::type_box;

/// Common commands, in words a kid would use.
const QUICK: &[(&str, &str)] = &[
    ("Make it day", "time set day"),
    ("Clear weather", "weather clear"),
    ("Save the world now", "save-all"),
    ("Who's online?", "list"),
];

pub fn render(
    shell: &mut Shell,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> impl IntoElement + use<> {
    let theme = *Theme::of(cx);
    let Some(name) = shell.selected_name(cx) else {
        return div();
    };
    let suggestions = shell.suggestions(cx);
    let pick = shell.pick;
    let typed = shell.command.read(cx).text().to_string();
    let Some(entry) = shell.servers.read(cx).entry(&name) else {
        return div();
    };
    let can_type = entry.can_stop();
    let output = entry.output.clone();
    let asleep = (!can_type).then(|| type_box::asleep(entry, &shell.servers, &theme));

    // The rest of the picked suggestion, faint, right after what's typed.
    let ghost = suggestions
        .get(pick)
        .and_then(|suggestion| ghost(&typed, suggestion));
    shell.command.update(cx, |input, cx| {
        input.set_ghost(ghost, cx);
        input.set_completes(can_type && !suggestions.is_empty());
    });

    let quick = div()
        .flex()
        .flex_wrap()
        .gap_2()
        .children(QUICK.iter().enumerate().map(|(index, (label, command))| {
            Button::new(("quick", index), *label)
                .small()
                .disabled(!can_type)
                .on_click(cx.listener(move |shell, event: &ClickEvent, window, cx| {
                    shell.send(command, cx);
                    // Back to the box, to go on typing (unless the keyboard brought you here).
                    if !event.is_keyboard() {
                        window.focus(&shell.command.read(cx).focus_handle(cx), cx);
                    }
                }))
        }));
    let field = match asleep {
        Some(asleep) => asleep,
        None => {
            type_box::take_keyboard("console", &shell.command, &shell.dialog_focus, window, cx);
            type_box::open(&shell.command, (IconName::Enter, "Send"), window, cx)
                .font_family(theme.mono_font)
                .text_size(px(13.))
        }
    };
    let list = (can_type && !suggestions.is_empty()).then(|| {
        suggestion_list(
            &suggestions,
            pick,
            &typed,
            shell.command.clone(),
            &theme,
            cx,
        )
    });

    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .gap_3()
        .child(div().flex_1().min_h_0().child(output))
        .child(quick)
        .child(div().relative().child(field).children(list))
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
            let wash = theme.hover;
            let take = suggestion.clone();
            let focus = command.clone();
            div()
                .id(("suggestion", index))
                .h(px(36.))
                .flex()
                .items_center()
                .gap_4()
                .px_3()
                .rounded(theme.radius_small)
                .when(picked, |row| row.bg(theme.selected))
                .when(fills, |row| row.cursor_pointer())
                .when(fills && !picked, |row| {
                    row.hover(move |style| style.bg(wash))
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .gap_2()
                        .font_family(theme.mono_font)
                        .text_size(px(13.))
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(
                            div()
                                .text_color(theme.foreground)
                                .font_weight(FontWeight::MEDIUM)
                                .child(suggestion.fill.trim_end().to_string()),
                        )
                        .child(
                            div()
                                .text_color(theme.muted_foreground)
                                .child(suggestion.hint.clone()),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .text_color(theme.muted_foreground)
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
        .bottom(px(type_box::HEIGHT + 8.))
        .left_0()
        .right_0()
        .flex()
        .flex_col()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .bg(theme.popover)
        .shadow_lg()
        .occlude()
        .child(div().p_1().flex().flex_col().children(rows))
        .child(
            div()
                .px_4()
                .py_2()
                .flex()
                .gap_4()
                .border_t_1()
                .border_color(theme.border)
                .text_size(px(12.))
                .line_height(px(16.))
                .text_color(theme.muted_foreground)
                .child(key("Tab", "Fill in", theme))
                .child(key("↑ ↓", "Choose", theme))
                .child(key("Esc", "Hide", theme)),
        )
        .into_any_element()
}

/// A key on the keyboard, and what it does.
fn key(name: &'static str, does: &'static str, theme: &Theme) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .px(px(6.))
                .rounded(px(4.))
                .border_1()
                .border_color(theme.input)
                .text_color(theme.foreground)
                .child(name),
        )
        .child(does)
}
