//! The Backups tab: the world's safety net. One made every time the server stops, more by
//! hand, and any of them can be put back.

use gpui::{AnyElement, Context, FontWeight, IntoElement, SharedString, div, prelude::*, px};
use oreyard_core::{BackupKind, STOP_BACKUPS_KEPT};
use oreyard_ui::{Button, Card, Theme, section_label};

use crate::servers::Task;
use crate::views::shell::{Confirm, Shell};
use crate::views::{status, time};

pub fn render(
    shell: &mut Shell,
    narrow: bool,
    cx: &mut Context<Shell>,
) -> impl IntoElement + use<> {
    let theme = Theme::of(cx).clone();
    let Some(name) = shell.selected_name(cx) else {
        return div();
    };
    let servers = shell.servers.read(cx);
    let Some(entry) = servers.entry(&name) else {
        return div();
    };
    let busy = entry.task.is_some();
    let running = entry.is_running();
    let folder = servers.oreyard().map(|oreyard| oreyard.backups_dir(&name));

    // The top card: is the world safe, and the button to make it safer now.
    let (title, text) = match entry.backups.first() {
        Some(last) => (
            "Your world is safe".to_string(),
            format!(
                "Last backup {}. One is made every time the server stops; the newest {STOP_BACKUPS_KEPT} of those are kept.",
                time::ago(time::timestamp_of(last.created), time::now())
            ),
        ),
        None => (
            "No backups yet".to_string(),
            "One is made every time the server stops. You can also make one now.".to_string(),
        ),
    };
    let backing_up = entry.task == Some(Task::BackingUp);
    let servers_handle = shell.servers.clone();
    let server = name.clone();
    let top = Card::new()
        .highlighted()
        .flex_row()
        .items_center()
        .gap_4()
        .child(
            // `min_w_0` lets the sentence wrap instead of pushing the button out of the card.
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .child(div().text_sm().text_color(theme.text_muted).child(text)),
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
                .py(px(10.))
                .border_t_1()
                .border_color(theme.surface_raised)
                .flex()
                .flex_col()
                .gap_2();
            let line = div()
                .flex()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(when.clone()))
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
                    " The server stops while it's put back, then starts again."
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
                        "Put the world back to {when_in_sentence}? Your world as it is now is backed up first, so nothing is lost.{stops}"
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

    let count = rows.len();
    let list = Card::new()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .child(
            div()
                .pb_2()
                .child(section_label(format!("Backups · {count}"), cx)),
        )
        .child(if rows.is_empty() {
            div()
                .text_sm()
                .text_color(theme.text_muted)
                .child("Backups show up here.")
                .into_any_element()
        } else {
            div()
                .id("backup-rows")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .children(rows)
                .into_any_element()
        });

    let side = Card::new()
        .gap_2()
        .child(div().font_weight(FontWeight::SEMIBOLD).child("Restoring"))
        .child(
            div()
                .text_size(px(13.))
                .text_color(theme.text_muted)
                .child("Puts the world back to that moment. Your world as it is now is backed up first, so nothing is ever lost."),
        )
        .children(folder.map(|folder| {
            div().pt_2().child(
                Button::new("open-backups", "Open the backups folder")
                    .small()
                    .on_click(move |_event, _window, cx| {
                        let _ = std::fs::create_dir_all(&folder);
                        cx.open_with_system(&folder)
                    }),
            )
        }));

    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .gap_4()
        .child(top)
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .gap_4()
                .child(list)
                .when(!narrow, |row| {
                    row.child(div().w(px(280.)).flex_none().child(side))
                }),
        )
}
