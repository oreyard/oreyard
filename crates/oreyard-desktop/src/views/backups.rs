//! The Backups tab: the world's safety net. One made every time the server stops, more by
//! hand, and any of them can be put back.

use gpui::{AnyElement, Context, FontWeight, IntoElement, SharedString, div, prelude::*, px};
use oreyard_core::BackupKind;
use oreyard_ui::{Button, Card, Icon, IconName, Link, Theme};

use crate::servers::Task;
use crate::views::shell::{Confirm, Shell};
use crate::views::{status, time};

pub fn render(
    shell: &mut Shell,
    _narrow: bool,
    cx: &mut Context<Shell>,
) -> impl IntoElement + use<> {
    let theme = Theme::of(cx).clone();
    let Some(name) = shell.selected_name(cx) else {
        return div().into_any_element();
    };
    let servers = shell.servers.read(cx);
    let Some(entry) = servers.entry(&name) else {
        return div().into_any_element();
    };
    let busy = entry.task.is_some();
    let running = entry.is_running();
    let folder = servers.oreyard().map(|oreyard| oreyard.backups_dir(&name));

    // The top card: is the world safe, and the button to make it safer now.
    let title = match entry.backups.first() {
        Some(_) => "Your world is safe",
        None => "No backups yet",
    };
    let backing_up = entry.task == Some(Task::BackingUp);
    let servers_handle = shell.servers.clone();
    let server = name.clone();
    let top = div()
        .flex()
        .items_center()
        .gap_4()
        .p_4()
        .child(
            // `min_w_0` lets the sentence wrap instead of pushing the button out of the card.
            div().flex_1().min_w_0().flex().flex_col().gap_1().child(
                div()
                    .text_base()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            ),
        )
        .child(
            Button::new(
                "backup-now",
                if backing_up {
                    "Backing up…"
                } else {
                    "Back up now"
                },
            )
            .primary()
            .disabled(busy)
            .on_click(move |_event, _window, cx| {
                servers_handle.update(cx, |servers, cx| servers.backup_now(&server, cx))
            }),
        );

    let rows: Vec<AnyElement> = entry
        .backups
        .iter()
        .map(|backup| {
            let when = time::backup_time(backup.created);
            let when_in_sentence = time::backup_time_in_sentence(backup.created);
            let why = match backup.kind {
                BackupKind::AfterStop => "When the server stopped",
                BackupKind::Manual => "You made this one",
                BackupKind::BeforeRestore => "Before restoring an older backup",
            };
            let file = backup.file_name.clone();
            let confirming = shell.confirm == Some(Confirm::Restore(file.clone()));
            let row = div()
                .px_4()
                .py_3()
                .border_t_1()
                .border_color(theme.surface_raised)
                .flex()
                .flex_col()
                .gap_2();
            let line = div()
                .flex()
                .items_center()
                .gap(px(14.))
                .child(
                    Icon::new(IconName::Archive)
                        .size(px(20.))
                        .color(theme.text_muted),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(px(15.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(when.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(theme.text_muted)
                                .child(format!("{why} · {}", status::size(backup.size))),
                        ),
                )
                .when(!confirming, |line| {
                    let file = file.clone();
                    line.child(
                        Button::new(SharedString::from(format!("restore-{file}")), "Restore")
                            .small()
                            .disabled(busy)
                            .on_click(cx.listener(move |shell, _event, _window, cx| {
                                shell.confirm = Some(Confirm::Restore(file.clone()));
                                cx.notify();
                            })),
                    )
                });
            // Asking first, right in the row: what happens, and that nothing gets lost.
            let ask = confirming.then(|| {
                let servers = shell.servers.clone();
                let server = name.clone();
                let file = file.clone();
                let stops = if running {
                    " The server restarts."
                } else {
                    ""
                };
                div()
                    .p_3()
                    .rounded(theme.radius_small)
                    .bg(theme.background)
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(div().text_sm().child(format!(
                        "Put the world back to {when_in_sentence}? Your world now is backed up first.{stops}"
                    )))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                Button::new("restore-yes", "Restore")
                                    .primary()
                                    .small()
                                    .on_click(cx.listener(move |shell, _event, _window, cx| {
                                        shell.confirm = None;
                                        let file = file.clone();
                                        servers.update(cx, |servers, cx| {
                                            servers.restore(&server, file, cx)
                                        });
                                    })),
                            )
                            .child(Button::new("restore-no", "Cancel").small().on_click(
                                cx.listener(|shell, _event, _window, cx| {
                                    shell.confirm = None;
                                    cx.notify();
                                }),
                            )),
                    )
            });
            row.child(line).children(ask).into_any_element()
        })
        .collect();

    // One card: is the world safe (and a backup now) on top, every backup under it.
    let list = Card::new()
        .p_0()
        .overflow_hidden()
        .child(top)
        .children(rows);

    let open_folder = folder.map(|folder| {
        Link::new("open-backups", "Open the backups folder")
            .px_1()
            .on_click(move |_event, _window, cx| {
                let _ = std::fs::create_dir_all(&folder);
                cx.open_with_system(&folder)
            })
    });

    // Cards are as tall as what's in them; the page scrolls when they don't fit.
    div()
        .id("backups")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(
            div()
                .max_w(px(crate::views::friends::LIST_MAX_WIDTH))
                .flex()
                .flex_col()
                .gap_3()
                .child(list)
                .children(open_folder),
        )
        .into_any_element()
}
