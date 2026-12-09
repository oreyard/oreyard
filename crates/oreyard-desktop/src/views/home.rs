//! The Overview tab: how friends join, who's playing, what happened today, and whether the
//! world is safe.

use gpui::{Context, FontWeight, HighlightStyle, IntoElement, StyledText, div, prelude::*, px};
use oreyard_core::{DEFAULT_PORT, FeedKind, ServerState, with_port};
use oreyard_ui::{Button, Card, IconName, Theme, section_label, status_dot};

use crate::servers::{Status, Task};
use crate::views::people::avatar;
use crate::views::shell::Shell;
use crate::views::{status, time};

/// `narrow`: the window is small, so the side column (backup state and facts, which have their
/// own tab and the header) is left out and the main cards get the whole width.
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
    let oreyard = servers.oreyard();
    // On this PC itself the server is at `localhost` (with its port, if not the usual one).
    let here = with_port(
        "localhost",
        oreyard.map_or(DEFAULT_PORT, |oreyard| oreyard.server_port(&name)),
    );
    let address = oreyard
        .and_then(|oreyard| oreyard.lan_address(&name))
        .unwrap_or_else(|| here.clone());
    let offline = oreyard.is_some_and(|oreyard| oreyard.is_offline(&name));
    let folder = oreyard.map(|oreyard| oreyard.server_dir(&name));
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
            format!("In Minecraft: Multiplayer → Add Server → paste. On this PC itself, use {here}.")
        } else {
            "Start the server, then friends on the same Wi-Fi can join with this address.".to_string()
        }));

    // Who's on right now: the first thing a kid checks ("is anyone playing?").
    let now = time::now();
    let online = entry.activity.online();
    let is_admin = |player: &str| {
        entry
            .friends
            .iter()
            .any(|f| f.admin && f.name.eq_ignore_ascii_case(player))
    };
    let playing = Card::new()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .gap_3()
        .child(section_label(format!("Playing now · {}", online.len()), cx))
        .child(if online.is_empty() {
            div()
                .text_sm()
                .text_color(theme.text_muted)
                .child(if elsewhere {
                    "It was started from a terminal, so Oreyard can't see who's on."
                } else if running {
                    "Nobody's on yet. Send friends the address above."
                } else {
                    "Start the server, then friends can join."
                })
                .into_any_element()
        } else {
            div()
                .id("playing")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap_3()
                .children(online.iter().map(|(player, since)| {
                    let mut detail = time::playing_for(now - since);
                    if is_admin(player) {
                        detail = format!("Admin · {detail}");
                    }
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(avatar(player, 30., &theme))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(player.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(theme.text_muted)
                                .child(detail),
                        )
                }))
                .into_any_element()
        });

    // What happened today: joins, first-timers and chat. New things here are the reason to
    // come back and look.
    let today: Vec<_> = entry
        .activity
        .feed_since(time::start_of_today())
        .filter(|item| !matches!(item.kind, FeedKind::Left))
        .take(30)
        .collect();
    let today_card = Card::new()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .gap_3()
        .child(section_label("Today", cx))
        .child(if today.is_empty() {
            div()
                .text_sm()
                .text_color(theme.text_muted)
                .child("Joins and chat from today show up here.")
                .into_any_element()
        } else {
            div()
                .id("today")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap_2()
                .children(today.iter().map(|item| {
                    let (what, color) = match &item.kind {
                        FeedKind::Joined => ("joined".to_string(), theme.text_muted),
                        FeedKind::FirstJoin => {
                            ("joined for the first time".to_string(), theme.accent_hover)
                        }
                        FeedKind::Chat(text) => (format!("\u{201c}{text}\u{201d}"), theme.text),
                        FeedKind::Left => (String::new(), theme.text_muted),
                    };
                    // One sentence that wraps as a whole: the name in bold, the rest in
                    // its colour (Riya: "we found diamonds").
                    let player = if matches!(item.kind, FeedKind::Chat(_)) {
                        format!("{}:", item.player)
                    } else {
                        item.player.clone()
                    };
                    let sentence = format!("{player} {what}");
                    let bold = 0..player.len();
                    let rest = player.len()..sentence.len();
                    let text = StyledText::new(sentence).with_highlights([
                        (
                            bold,
                            HighlightStyle {
                                font_weight: Some(FontWeight::SEMIBOLD),
                                color: Some(theme.text),
                                ..Default::default()
                            },
                        ),
                        (
                            rest,
                            HighlightStyle {
                                color: Some(color),
                                ..Default::default()
                            },
                        ),
                    ]);
                    div()
                        .flex()
                        .gap_3()
                        .text_sm()
                        .child(
                            div()
                                .flex_none()
                                .font_family(theme.mono_font.clone())
                                .text_size(px(12.5))
                                .text_color(theme.text_faint)
                                .child(time::clock(item.time)),
                        )
                        .child(div().flex_1().min_w_0().child(text))
                }))
                .into_any_element()
        });

    // Is the world safe? When the last backup was, and a button to make one now.
    let last_backup = entry.backups.first().map(|b| time::timestamp_of(b.created));
    let backing_up = entry.task == Some(Task::BackingUp);
    let servers_handle = shell.servers.clone();
    let backup_server = name.clone();
    let safe = Card::new()
        .gap_1()
        .child(div().pb_1().child(section_label("Your world", cx)))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(status_dot(if last_backup.is_some() {
                    theme.success
                } else {
                    theme.busy
                }))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(match last_backup {
                            Some(_) => "Safe",
                            None => "Not backed up yet",
                        }),
                ),
        )
        .child(
            div()
                .text_size(px(13.))
                .text_color(theme.text_muted)
                .child(match last_backup {
                    Some(time) => format!("Backed up {}", time::ago(time, now)),
                    None => "A backup is made every time the server stops.".to_string(),
                }),
        )
        .child(
            div().pt_2().child(
                Button::new(
                    "home-backup",
                    if backing_up {
                        "Backing up…"
                    } else {
                        "Back up now"
                    },
                )
                .small()
                .disabled(entry.task.is_some())
                .on_click(move |_event, _window, cx| {
                    servers_handle.update(cx, |servers, cx| servers.backup_now(&backup_server, cx))
                }),
            ),
        );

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
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .gap_4()
                        .child(playing)
                        .child(today_card),
                ),
        )
        .when(!narrow, |row| {
            row.child(
                div()
                    .w(px(280.))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(safe)
                    .child(facts),
            )
        })
}
