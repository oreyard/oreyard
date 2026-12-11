//! The question before a world is deleted: keep its backups, or delete those too?

use gpui::{AnyElement, Context, KeyDownEvent, div, prelude::*};
use oreyard_ui::{Button, Checkbox, Theme, dialog, dialog_title, hold_focus};

use crate::views::people::{self, server_icon};
use crate::views::shell::{Confirm, Page, Shell};
use crate::views::status;

const WIDTH: f32 = 440.;

/// `everything`: "Delete its backups too" is ticked. Nothing if the world is gone meanwhile.
pub fn render(
    shell: &Shell,
    name: String,
    everything: bool,
    cx: &mut Context<Shell>,
) -> Option<AnyElement> {
    let theme = *Theme::of(cx);
    let servers = shell.servers.read(cx);
    let entry = servers.entry(&name)?;
    let icon = server_icon(entry, 48., theme.radius_small, &theme);
    let running = entry.is_running();
    let playing = people::who_is_playing(&[entry], servers.owner(), &theme);
    let what_happens = match (entry.backups.is_empty(), everything) {
        (true, _) => "It has no backups, so it's gone for good.",
        (false, true) => "It's gone for good.",
        (false, false) => "Only its backups stay.",
    };
    let size: u64 = entry.backups.iter().map(|backup| backup.size).sum();
    let backups = match entry.backups.len() {
        0 => None,
        1 => Some("Delete its backup too".to_string()),
        n => Some(format!("Delete its {n} backups too")),
    };
    let backups = backups.map(|label| {
        let label = div()
            .flex_1()
            .flex()
            .justify_between()
            .gap_3()
            .child(label)
            .child(
                div()
                    .text_color(theme.muted_foreground)
                    .child(status::size(size)),
            );
        Checkbox::new("delete-backups", everything)
            .label(label)
            .on_toggle({
                let (shell, name) = (cx.entity().downgrade(), name.clone());
                move |everything, _event, _window, cx| {
                    let _ = shell.update(cx, |shell, cx| {
                        shell.confirm = Some(Confirm::Delete {
                            name: name.clone(),
                            everything,
                        });
                        cx.notify();
                    });
                }
            })
    });
    let title = dialog_title(format!("Delete {}?", entry.server.title()));

    let servers = shell.servers.clone();
    let cancel =
        Button::new("delete-no", "Cancel").on_click(cx.listener(|shell, _event, _window, cx| {
            shell.confirm = None;
            cx.notify();
        }));
    let delete = Button::new(
        "delete-yes",
        if running { "Stop and delete" } else { "Delete" },
    )
    .danger()
    .on_click(cx.listener(move |shell, _event, _window, cx| {
        shell.confirm = None;
        shell.motd_for = None;
        // Land somewhere calm: what's left to do there, or the next world.
        shell.page = Page::Home;
        servers.update(cx, |servers, cx| servers.delete(&name, everything, cx));
    }));
    let body = div()
        .flex()
        .flex_col()
        .gap_5()
        .child(
            div().flex().items_center().gap_4().child(icon).child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(title)
                    .child(div().text_color(theme.muted_foreground).child(what_happens)),
            ),
        )
        .children(playing)
        .children(backups)
        .child(
            div()
                .flex()
                .justify_end()
                .gap_2()
                .child(cancel)
                .child(delete),
        );
    Some(
        hold_focus(dialog(WIDTH, body, cx), &shell.dialog_focus)
            .on_key_down(cx.listener(|shell, event: &KeyDownEvent, _window, cx| {
                if event.keystroke.key == "escape" {
                    shell.confirm = None;
                    cx.notify();
                }
            }))
            .into_any_element(),
    )
}
