//! The Overview tab: how friends join, who's playing, what happened today, and on the side
//! how the server is doing, the world's numbers, and whether it's safe.
//!
//! Every card is as tall as what's in it, and the page scrolls when they don't fit. Only the
//! server's logs, last on the left, grow to fill what's left of a big window.

use gpui::{
    AnyElement, Context, FontWeight, HighlightStyle, IntoElement, StyledText, div, prelude::*, px,
};
use oreyard_core::{
    FeedKind, Oreyard, ServerState, WorldFacts, free_memory_mb, total_memory_mb, with_port,
};
use oreyard_ui::{Button, Card, Icon, IconName, ProgressBar, Theme, section_label};

use crate::servers::{ServerEntry, Status, Task};
use crate::views::people::avatar;
use crate::views::shell::{Page, Shell};
use crate::views::time;

/// Lag this recent still shows in Health, in seconds.
const LAG_SHOWN_FOR: i64 = 5 * 60;
/// How often the world's numbers and the PC's memory are read again, in seconds.
const FACTS_KEPT_FOR: i64 = 30;
/// The logs card is never shorter than this.
const LOGS_MIN_HEIGHT: f32 = 300.;

/// Numbers that come from files, kept for a moment: the page is drawn many times a second
/// while a server prints, and reading the world's file each time would be wasteful.
pub struct Facts {
    server: String,
    read_at: i64,
    world: WorldFacts,
    free_mb: Option<u32>,
    total_mb: Option<u32>,
}

impl Facts {
    fn read(oreyard: &Oreyard, server: &str, now: i64) -> Facts {
        Facts {
            server: server.to_string(),
            read_at: now,
            world: oreyard.world_facts(server),
            free_mb: free_memory_mb(),
            total_mb: total_memory_mb(),
        }
    }
}

/// `narrow`: the window is small, so the side cards go under the others, in one column.
pub fn render(
    shell: &mut Shell,
    narrow: bool,
    cx: &mut Context<Shell>,
) -> impl IntoElement + use<> {
    let theme = Theme::of(cx).clone();
    let Some(name) = shell.selected_name(cx) else {
        return div().into_any_element();
    };
    let now = time::now();
    let servers = shell.servers.read(cx);
    let (Some(entry), Some(oreyard)) = (servers.entry(&name), servers.oreyard()) else {
        return div().into_any_element();
    };
    if shell
        .facts
        .as_ref()
        .is_none_or(|facts| facts.server != name || now - facts.read_at >= FACTS_KEPT_FOR)
    {
        shell.facts = Some(Facts::read(oreyard, &name, now));
    }
    let facts = shell.facts.as_ref().expect("just read");
    let owner = servers.owner().map(str::to_string);

    let main = vec![
        invite(entry, servers.lan_address(entry), shell.copied, &theme, cx),
        playing(entry, now, &theme, cx),
        today(entry, &theme, cx),
    ];
    let side = vec![
        health(entry, facts, now, &theme, cx),
        world(entry, facts, owner.as_deref(), now, &theme, cx),
        safe(entry, &shell.servers, now, &theme, cx),
    ];

    let column = |cards: Vec<AnyElement>| div().flex().flex_col().gap_4().children(cards);
    div()
        .id("overview")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(if narrow {
            column(main.into_iter().chain(side).collect())
                .child(logs(entry, false, &theme, cx))
                .into_any_element()
        } else {
            // At least as tall as the page, so the logs can take the room left under the cards.
            div()
                .min_h_full()
                .flex()
                .gap_4()
                .child(
                    column(main)
                        .flex_1()
                        .min_w_0()
                        .child(logs(entry, true, &theme, cx)),
                )
                .child(column(side).w(px(280.)).flex_none())
                .into_any_element()
        })
        .into_any_element()
}

/// How friends join: the address, big, with a Copy button.
fn invite(
    entry: &ServerEntry,
    lan_address: Option<String>,
    copied: bool,
    theme: &Theme,
    cx: &Context<Shell>,
) -> AnyElement {
    // On this PC itself the server is at `localhost` (with its port, if not the usual one).
    let here = with_port("localhost", entry.port());
    let address = lan_address.unwrap_or_else(|| here.clone());
    let running = is_running(entry);
    let to_copy = address.clone();
    Card::new()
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
                    Button::new("copy-address", if copied { "Copied" } else { "Copy address" })
                        .primary()
                        .icon(if copied {
                            IconName::Check
                        } else {
                            IconName::Copy
                        })
                        .on_click(cx.listener(move |shell, _event, _window, cx| {
                            shell.copy(to_copy.clone(), cx)
                        })),
                ),
        )
        .child(
            div()
                .text_size(px(13.))
                .text_color(theme.text_muted)
                .child(if running {
                    format!(
                        "In Minecraft: Multiplayer → Add Server → paste. On this PC itself, use {here}."
                    )
                } else {
                    "Start the server, then friends on the same Wi-Fi can join with this address."
                        .to_string()
                }),
        )
        .into_any_element()
}

/// Who's on right now, side by side: the first thing a kid checks ("is anyone playing?").
fn playing(entry: &ServerEntry, now: i64, theme: &Theme, cx: &Context<Shell>) -> AnyElement {
    let online = entry.activity.online();
    let is_admin = |player: &str| {
        entry
            .friends
            .iter()
            .any(|f| f.admin && f.name.eq_ignore_ascii_case(player))
    };
    let body = if online.is_empty() {
        div()
            .text_sm()
            .text_color(theme.text_muted)
            .child(if matches!(entry.status, Status::RunningElsewhere { .. }) {
                "It was started from a terminal, so Oreyard can't see who's on."
            } else if is_running(entry) {
                "Nobody's on yet. Send friends the address above."
            } else {
                "Start the server, then friends can join."
            })
            .into_any_element()
    } else {
        div()
            .flex()
            .flex_wrap()
            .gap_x_5()
            .gap_y_3()
            .children(online.iter().map(|(player, since)| {
                let mut detail = time::playing_for(now - since);
                if is_admin(player) {
                    detail = format!("Admin · {detail}");
                }
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(avatar(player, 36., theme))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(player.clone()),
                            )
                            .child(div().text_xs().text_color(theme.text_muted).child(detail)),
                    )
            }))
            .into_any_element()
    };
    Card::new()
        .gap_3()
        .child(section_label(format!("Playing now · {}", online.len()), cx))
        .child(body)
        .into_any_element()
}

/// What happened today: joins, first-timers and chat, newest first. New things here are the
/// reason to come back and look.
/// The server's logs, only to read (commands are typed on the Console tab). `grow`: take the
/// room left in the column; otherwise a fixed height.
fn logs(entry: &ServerEntry, grow: bool, theme: &Theme, cx: &Context<Shell>) -> AnyElement {
    let accent = theme.accent_hover;
    let bright = theme.busy;
    Card::new()
        .gap_3()
        .when(grow, |card| card.flex_1().min_h(px(LOGS_MIN_HEIGHT)))
        .when(!grow, |card| card.h(px(LOGS_MIN_HEIGHT)))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(section_label("Logs", cx))
                .child(
                    div()
                        .id("open-console")
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(accent)
                        .cursor_pointer()
                        .hover(move |style| style.text_color(bright))
                        .child("Type a command →")
                        .on_click(
                            cx.listener(|shell, _event, _window, cx| shell.show(Page::Console, cx)),
                        ),
                ),
        )
        .child(div().flex_1().min_h_0().child(entry.output.clone()))
        .into_any_element()
}

fn today(entry: &ServerEntry, theme: &Theme, cx: &Context<Shell>) -> AnyElement {
    let items: Vec<_> = entry
        .activity
        .feed_since(time::start_of_today())
        .filter(|item| !matches!(item.kind, FeedKind::Left))
        .take(30)
        .collect();
    let body = if items.is_empty() {
        div()
            .text_sm()
            .text_color(theme.text_muted)
            .child("Joins and chat from today show up here.")
            .into_any_element()
    } else {
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .children(items.iter().map(|item| {
                let (what, color) = match &item.kind {
                    FeedKind::Joined => ("joined".to_string(), theme.text),
                    FeedKind::FirstJoin => {
                        ("joined for the first time".to_string(), theme.accent_hover)
                    }
                    FeedKind::Chat(text) => (format!("\u{201c}{text}\u{201d}"), theme.text),
                    FeedKind::Left => (String::new(), theme.text_muted),
                };
                // One sentence that wraps as a whole: the name in bold, the rest in its colour
                // (Riya: "we found diamonds").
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
                            font_weight: Some(FontWeight::BOLD),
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
                    .gap(px(10.))
                    .text_sm()
                    .child(
                        div()
                            .w(px(52.))
                            .flex_none()
                            .text_color(theme.text_muted)
                            .child(time::clock(item.time)),
                    )
                    .child(div().flex_1().min_w_0().child(text))
            }))
            .into_any_element()
    };
    Card::new()
        .gap_3()
        .child(section_label("Today", cx))
        .child(body)
        .into_any_element()
}

/// How the server is doing, in one line, and how full the PC's memory is.
fn health(
    entry: &ServerEntry,
    facts: &Facts,
    now: i64,
    theme: &Theme,
    cx: &Context<Shell>,
) -> AnyElement {
    let lagging = entry.last_lag.is_some_and(|lag| now - lag < LAG_SHOWN_FOR);
    let (icon, word, note, color) = match &entry.status {
        Status::Live(ServerState::Running) | Status::RunningElsewhere { .. } if lagging => (
            Some(IconName::Info),
            "Running slow",
            Some("The PC can't keep up right now. Fewer programs open helps."),
            theme.busy,
        ),
        Status::Live(ServerState::Running) | Status::RunningElsewhere { .. } => (
            Some(IconName::Check),
            "Running smoothly",
            None,
            theme.success,
        ),
        Status::Live(ServerState::Crashed { .. }) | Status::Failed(_) => (
            Some(IconName::Info),
            "Stopped by a problem",
            Some("The Console tab says what happened."),
            theme.danger,
        ),
        Status::Preparing(_) | Status::Live(ServerState::Starting) => {
            (None, "Starting…", None, theme.busy)
        }
        Status::Live(ServerState::Stopping) => (None, "Stopping…", None, theme.busy),
        _ => (None, "Stopped", None, theme.text_muted),
    };
    let memory = facts.total_mb.zip(facts.free_mb).map(|(total, free)| {
        let used = total.saturating_sub(free);
        let fraction = used as f32 / total.max(1) as f32;
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .pt_1()
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(theme.text_muted)
                    .child(format!(
                        "PC memory · {:.1} of {:.0} GB used",
                        f64::from(used) / 1024.,
                        (f64::from(total) / 1024.).round()
                    )),
            )
            .child(ProgressBar::new(fraction))
    });
    Card::new()
        .gap_2()
        .child(section_label("Health", cx))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_color(color)
                .font_weight(FontWeight::SEMIBOLD)
                .children(icon.map(|icon| Icon::new(icon).size(px(18.)).color(color)))
                .child(word),
        )
        .children(note.map(|note| {
            div()
                .text_size(px(13.))
                .text_color(theme.text_muted)
                .child(note)
        }))
        .children(memory)
        .into_any_element()
}

/// The world's numbers: something to be proud of, and more of them the more you play.
fn world(
    entry: &ServerEntry,
    facts: &Facts,
    owner: Option<&str>,
    now: i64,
    theme: &Theme,
    cx: &Context<Shell>,
) -> AnyElement {
    let days = facts.world.created.map(|made| (now - made).max(0) / 86_400);
    let (age, age_label) = match days {
        Some(0) | None => ("New".to_string(), "made today"),
        Some(1) => ("1".to_string(), "day old"),
        Some(days) => (days.to_string(), "days old"),
    };
    let played = entry.activity.total_play_secs(now);
    let played = if played < 3600 {
        format!("{} min", played / 60)
    } else {
        format!("{} h", played / 3600)
    };
    let friends = entry
        .friends
        .iter()
        .filter(|friend| owner.is_none_or(|owner| !friend.name.eq_ignore_ascii_case(owner)))
        .count();
    let day = facts.world.day.unwrap_or(1);
    let stat = |value: String, label: &'static str| {
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .text_size(px(22.))
                    .font_weight(FontWeight::BOLD)
                    .child(value),
            )
            .child(div().text_xs().text_color(theme.text_muted).child(label))
    };
    let pair = |a, b| div().flex().gap_3().child(a).child(b);
    Card::new()
        .gap_3()
        .child(section_label("Your world", cx))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_3()
                .child(pair(
                    stat(age, age_label).flex_1(),
                    stat(played, "played together").flex_1(),
                ))
                .child(pair(
                    stat(
                        friends.to_string(),
                        if friends == 1 { "friend" } else { "friends" },
                    )
                    .flex_1(),
                    stat(format!("Day {day}"), "in the game").flex_1(),
                )),
        )
        .into_any_element()
}

/// Is the world safe? When the last backup was, and a link to make one now.
fn safe(
    entry: &ServerEntry,
    servers: &gpui::Entity<crate::servers::Servers>,
    now: i64,
    theme: &Theme,
    cx: &Context<Shell>,
) -> AnyElement {
    let last_backup = entry.backups.first().map(|b| time::timestamp_of(b.created));
    let backing_up = entry.task == Some(Task::BackingUp);
    let busy = entry.task.is_some();
    let servers = servers.clone();
    let name = entry.server.name.clone();
    let accent = theme.accent_hover;
    let bright = theme.busy;
    Card::new()
        .gap_1()
        .child(div().pb_1().child(section_label(
            if last_backup.is_some() {
                "Safe"
            } else {
                "Not backed up yet"
            },
            cx,
        )))
        .child(div().text_sm().child(match last_backup {
            Some(time) => format!("Backed up {}", time::ago(time, now)),
            None => "No backup yet".to_string(),
        }))
        .child(
            div()
                .text_xs()
                .text_color(theme.text_muted)
                .child("Every time the server stops"),
        )
        .child(
            div()
                .id("home-backup")
                .pt_2()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .when(busy, |link| link.text_color(theme.text_muted))
                .when(!busy, |link| {
                    link.text_color(accent)
                        .cursor_pointer()
                        .hover(move |style| style.text_color(bright))
                        .on_click(move |_event, _window, cx| {
                            servers.update(cx, |servers, cx| servers.backup_now(&name, cx))
                        })
                })
                .child(if backing_up {
                    "Backing up…"
                } else {
                    "Back up now"
                }),
        )
        .into_any_element()
}

fn is_running(entry: &ServerEntry) -> bool {
    matches!(
        entry.status,
        Status::Live(ServerState::Running) | Status::RunningElsewhere { .. }
    )
}
