//! The box to type in, at the bottom of Chat and of the Console, with a button that does what
//! Enter does. While there's nothing to type to, it says why, with Start in its place.

use gpui::{App, Div, Entity, FocusHandle, Focusable, MouseButton, Window, div, prelude::*, px};
use oreyard_ui::{Button, IconName, TextInput, Theme};

use crate::servers::{ServerEntry, Servers};
use crate::views::home::Phase;

/// How high it is.
pub const HEIGHT: f32 = 48.;

/// The box itself, the same whether you can type in it or not.
fn frame(theme: &Theme) -> Div {
    div()
        .w_full()
        .h(px(HEIGHT))
        .flex_none()
        .flex()
        .items_center()
        .gap_2()
        .pl_4()
        .pr(px(7.))
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.input)
        .bg(theme.card)
}

/// A box to type in. `send` is the button's picture and what it does; it lights up when
/// there's something to send.
pub fn open(
    input: &Entity<TextInput>,
    send: (IconName, &'static str),
    window: &Window,
    cx: &App,
) -> Div {
    let theme = Theme::of(cx);
    let field = input.read(cx);
    let focused = field.is_focused(window);
    let button = Button::only_icon("send", send.0, send.1).small();
    let button = match field.text().trim().is_empty() {
        true => button.disabled(true),
        false => button.primary(),
    };
    let (typed, keyboard) = (input.clone(), field.focus_handle(cx));
    frame(theme)
        .cursor_text()
        // Only a brighter line, not the thick ring: the keyboard is here most of the time.
        .when(focused, |line| line.border_color(theme.ring))
        // A click beside the words is meant for the box too.
        .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
            window.focus(&keyboard, cx);
            window.prevent_default();
        })
        .child(div().flex_1().min_w_0().child(input.clone()))
        .child(button.on_click(move |_event, _window, cx| {
            typed.update(cx, |input, cx| input.send(cx));
        }))
}

/// Puts the keyboard in the box when its page opens, so you can type right away. `page` names
/// it; a question over the page keeps the keyboard.
pub fn take_keyboard(
    page: &'static str,
    input: &Entity<TextInput>,
    question: &FocusHandle,
    window: &mut Window,
    cx: &mut App,
) {
    let keyboard = input.read(cx).focus_handle(cx);
    let free = !question.is_focused(window);
    // What's kept under a key is made once, and forgotten when the page is left.
    window.use_keyed_state((page, 0usize), cx, move |window, cx| {
        if free {
            window.focus(&keyboard, cx);
        }
    });
}

/// The same box while there's nothing to type to.
pub fn closed(words: &'static str, start: Option<Button>, theme: &Theme) -> Div {
    frame(theme)
        .border_color(theme.border)
        .bg(theme.background)
        .text_color(theme.muted_foreground)
        .child(div().flex_1().min_w_0().truncate().child(words))
        .children(start)
}

/// The box of a world that can't be typed to: what it's doing, and Start if that helps.
pub fn asleep(entry: &ServerEntry, servers: &Entity<Servers>, theme: &Theme) -> Div {
    let (words, start) = match Phase::of(entry) {
        Phase::Off => ("Your world is asleep", Some("Start")),
        Phase::Problem => ("Your world stopped", Some("Start again")),
        Phase::Starting | Phase::On => ("Waking up", None),
        Phase::Stopping => ("Good night", None),
        Phase::Elsewhere => ("Started from a terminal", None),
    };
    let start = start.map(|word| {
        let (servers, name) = (servers.clone(), entry.name().to_string());
        Button::new("wake", word)
            .icon(IconName::Play)
            .small()
            .disabled(!entry.can_start())
            .on_click(move |_event, _window, cx| {
                servers.update(cx, |servers, cx| servers.start(&name, cx));
            })
    });
    closed(words, start, theme)
}
