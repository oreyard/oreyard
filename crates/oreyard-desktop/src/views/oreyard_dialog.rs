//! Settings for Oreyard itself, not one server. They open from your name in the sidebar.

use gpui::{AnyElement, Context, FontWeight, KeyDownEvent, Window, div, prelude::*, px};
use oreyard_ui::{Avatar, Button, Link, Switch, Theme, dialog};

use crate::numbers;
use crate::views::shell::Shell;

const WIDTH: f32 = 440.;

pub fn render(shell: &Shell, cx: &mut Context<Shell>) -> AnyElement {
    let theme = *Theme::of(cx);
    let servers = shell.servers.read(cx);
    let owner = servers.owner().unwrap_or_default().to_string();
    let (notifications, sharing) = (servers.notifications, servers.sharing);

    let row = |label: &'static str, link: Option<Link>, switch: Switch| {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .min_h(px(60.))
            .py(px(10.))
            .border_t_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .items_start()
                    .child(div().text_size(px(15.)).child(label))
                    .children(link),
            )
            .child(switch)
    };
    let notify = {
        let servers = shell.servers.clone();
        Switch::new("notifications", notifications).on_toggle(move |on, _event, _window, cx| {
            servers.update(cx, |servers, cx| servers.set_notifications(on, cx));
        })
    };
    let share = {
        let servers = shell.servers.clone();
        Switch::new("share-numbers", sharing).on_toggle(move |on, _event, _window, cx| {
            servers.update(cx, |servers, cx| servers.set_sharing(on, cx));
        })
    };
    let whats_sent = Link::new("whats-sent", "What\u{2019}s sent")
        .small()
        .on_click(|_event, _window, cx| cx.open_url(numbers::WHATS_SENT));

    let body = div()
        .flex()
        .flex_col()
        .gap_5()
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(Avatar::new(&owner, 44.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(18.))
                        .font_weight(FontWeight::BOLD)
                        .child(owner),
                )
                .child(
                    Link::new("change-name", "Change name")
                        .small()
                        .on_click(cx.listener(|shell, _event, window, cx| {
                            shell.oreyard_open = false;
                            shell.open_setup(true, window, cx);
                        })),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .child(row("Notifications", None, notify))
                .child(row("Share anonymous numbers", Some(whats_sent), share)),
        )
        .child(
            div().flex().justify_end().child(
                Button::new("oreyard-done", "Done")
                    .primary()
                    .on_click(cx.listener(|shell, _event, _window, cx| close(shell, cx))),
            ),
        );
    dialog(WIDTH, body, cx)
        .track_focus(&shell.dialog_focus)
        .on_key_down(cx.listener(|shell, event: &KeyDownEvent, _window, cx| {
            if event.keystroke.key == "escape" {
                close(shell, cx);
            }
        }))
        .into_any_element()
}

/// Opens it.
pub fn open(shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>) {
    shell.oreyard_open = true;
    window.focus(&shell.dialog_focus, cx);
    cx.notify();
}

fn close(shell: &mut Shell, cx: &mut Context<Shell>) {
    shell.oreyard_open = false;
    cx.notify();
}
