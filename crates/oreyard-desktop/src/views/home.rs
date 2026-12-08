//! The Overview tab: how friends join, what the server said last, and the server's facts.

use gpui::{Context, FontWeight, IntoElement, div, prelude::*, px};
use oreyard_core::ServerState;
use oreyard_ui::{Button, Card, IconName, Theme, section_label};

use crate::servers::Status;
use crate::views::shell::{Page, Shell};
use crate::views::status;

/// `narrow`: the window is small, so the facts card (mostly what the header already says) is
/// left out and the two important cards get the whole width.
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
    let running = matches!(
        entry.status,
        Status::Live(ServerState::Running) | Status::RunningElsewhere { .. }
    );
    let address = servers
        .lan_address(&name)
        .unwrap_or_else(|| "localhost".into());
    let offline = servers.is_offline(&name);
    let folder = servers.server_dir(&name);
    let output = entry.output.clone();
    let has_lines = !output.read(cx).is_empty();
    let elsewhere = matches!(entry.status, Status::RunningElsewhere { .. });
    let config = entry.server.config.clone();

    // How friends join.
    let copy_label = if shell.copied {
        "Copied"
    } else {
        "Copy address"
    };
    let copy_icon = if shell.copied {
        IconName::Check
    } else {
        IconName::Copy
    };
    let to_copy = address.clone();
    let invite = Card::new()
        .highlighted()
        .gap_3()
        .child(section_label("Friends on your Wi-Fi join at", cx))
        .child(
            // Wraps instead of cutting the address short: it's the one thing that must be whole.
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .flex_1()
                        .flex_none()
                        .font_family(theme.mono_font.clone())
                        .text_size(px(20.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(address),
                )
                .child(
                    Button::new("copy-address", copy_label)
                        .primary()
                        .icon(copy_icon)
                        .on_click(cx.listener(move |shell, _event, _window, cx| {
                            shell.copy(to_copy.clone(), cx)
                        })),
                ),
        )
        .child(div().text_size(px(13.)).text_color(theme.text_muted).child(if running {
            "In Minecraft: Multiplayer → Add Server → paste. On this PC itself, use localhost."
        } else {
            "Start the server, then friends on the same Wi-Fi can join with this address."
        }));

    // The live console, for a quick look. It fills the card with as many lines as fit and
    // follows the newest, whatever the window's size. (It's the same console as the Console
    // tab's; only one of the two is on screen at a time.)
    let latest_card = Card::new()
        .when(has_lines, |card| card.flex_1().min_h_0())
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(section_label("Latest from the server", cx))
                .child(
                    Button::new("open-console", "Open console")
                        .small()
                        .on_click(
                            cx.listener(|shell, _event, _window, cx| shell.show(Page::Console, cx)),
                        ),
                ),
        )
        .child(if !has_lines {
            div()
                .text_sm()
                .text_color(theme.text_muted)
                .child(if elsewhere {
                    "It was started from a terminal, so what it says shows there."
                } else {
                    "Nothing yet. Start the server to see what it says."
                })
        } else {
            div().flex_1().min_h_0().child(output)
        });

    // Facts about the server.
    let fact = |label: &'static str, value: String| {
        div()
            .flex()
            .justify_between()
            .gap_3()
            .py_2()
            .border_t_1()
            .border_color(theme.surface_raised)
            .text_sm()
            .child(div().text_color(theme.text_muted).child(label))
            .child(div().font_weight(FontWeight::MEDIUM).child(value))
    };
    let accounts = if offline {
        "Any launcher"
    } else {
        "Bought accounts"
    };
    let facts = Card::new()
        .gap_1()
        .child(div().pb_2().child(section_label("This server", cx)))
        .child(fact("Type", config.kind.to_string()))
        .child(fact("Minecraft", config.version.clone()))
        .child(fact("Memory", status::memory(config.memory_mb)))
        .child(fact("Who can join", accounts.to_string()))
        .children(folder.map(|folder| {
            div().pt_2().child(
                Button::new("open-folder", "Open the server's folder")
                    .small()
                    .on_click(move |_event, _window, cx| cx.open_with_system(&folder)),
            )
        }));

    div()
        .flex_1()
        .min_h_0()
        .flex()
        .gap_4()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_4()
                .child(invite)
                .child(latest_card),
        )
        .when(!narrow, |row| {
            row.child(
                div()
                    .w(px(280.))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(facts),
            )
        })
}
