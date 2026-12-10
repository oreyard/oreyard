//! The question before a server is deleted: keep its backups, or delete those too?

use gpui::{AnyElement, Context, FontWeight, KeyDownEvent, div, prelude::*, px};
use oreyard_ui::{Button, ChoiceCard, Theme, dialog, status_dot};

use crate::views::people::server_icon;
use crate::views::shell::{Confirm, Page, Shell};
use crate::views::status;

const WIDTH: f32 = 500.;

/// `everything`: "Delete them too" is picked. Nothing if the server is gone meanwhile.
pub fn render(shell: &Shell, everything: bool, cx: &mut Context<Shell>) -> Option<AnyElement> {
    let theme = Theme::of(cx).clone();
    let name = shell.selected_name(cx)?;
    let entry = shell.servers.read(cx).entry(&name)?;
    let title = entry.server.title().to_string();
    let icon = server_icon(entry, 56., theme.radius, &theme);
    let running = entry.is_running();
    let playing = match entry.activity.online().len() {
        0 => None,
        1 => Some("1 friend is playing".to_string()),
        n => Some(format!("{n} friends are playing")),
    };
    let backups = match entry.backups.len() {
        0 => None,
        1 => Some("1 backup".to_string()),
        n => Some(format!("{n} backups")),
    };
    let size: u64 = entry.backups.iter().map(|backup| backup.size).sum();

    let choice = |id: &'static str, title: &'static str, text: String, this: bool| {
        ChoiceCard::new(id, title)
            .text(text)
            .selected(this == everything)
            .on_click(cx.listener(move |shell, _event, _window, cx| {
                shell.confirm = Some(Confirm::Delete { everything: this });
                cx.notify();
            }))
    };
    let has_backups = backups.is_some();
    let choices = backups.map(|count| {
        let count = format!("{count}, {}", status::size(size));
        div()
            .flex()
            .gap_3()
            .child(choice("keep", "Keep the backups", count, false))
            .child(choice(
                "delete-too",
                "Delete them too",
                "Gone for good".into(),
                true,
            ))
    });
    let servers = shell.servers.clone();
    let buttons = div()
        .flex()
        .justify_end()
        .gap_3()
        .child(Button::new("delete-no", "Cancel").on_click(cx.listener(
            |shell, _event, _window, cx| {
                shell.confirm = None;
                cx.notify();
            },
        )))
        .child(
            Button::new(
                "delete-yes",
                if running { "Stop and delete" } else { "Delete" },
            )
            .danger()
            .on_click(cx.listener(move |shell, _event, _window, cx| {
                shell.confirm = None;
                // Land somewhere calm: what's left to do there, or the next server.
                shell.page = Page::Overview;
                servers.update(cx, |servers, cx| servers.delete(&name, everything, cx));
            })),
        );
    let body = div()
        .flex()
        .flex_col()
        .gap_5()
        .child(
            div().flex().items_center().gap_4().child(icon).child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(20.))
                            .font_weight(FontWeight::BOLD)
                            .child(format!("Delete {title}?")),
                    )
                    .children(playing.map(|text| {
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_sm()
                            .text_color(theme.busy)
                            .child(status_dot(theme.busy))
                            .child(text)
                    }))
                    .when(!has_backups, |words| {
                        words.child(
                            div()
                                .text_sm()
                                .text_color(theme.text_muted)
                                .child("It has no backups, so it's gone for good."),
                        )
                    }),
            ),
        )
        .children(choices)
        .child(buttons);
    Some(
        dialog(WIDTH, body, cx)
            .track_focus(&shell.dialog_focus)
            .on_key_down(cx.listener(|shell, event: &KeyDownEvent, _window, cx| {
                if event.keystroke.key == "escape" {
                    shell.confirm = None;
                    cx.notify();
                }
            }))
            .into_any_element(),
    )
}
