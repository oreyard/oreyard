//! The Overview tab, a dashboard on a fixed grid: four numbers on top (players, how smooth it
//! runs, memory, how long it's been on), the PC's processors, memory and disk live beside
//! who's playing, then the world, who came today and backups, and the server's logs at the
//! bottom.
//!
//! Every card has a fixed height, so nothing jumps when numbers change or people come and go.
//! Columns come and go with the window's width, and the logs take the room left at the bottom.

use std::collections::VecDeque;

use gpui::{
    AnyElement, Context, Div, FontWeight, HighlightStyle, Hsla, IntoElement, StyledText, div,
    prelude::*, px,
};
use oreyard_core::{
    FeedItem, FeedKind, Oreyard, PcUsage, ProcessUsage, ServerState, Timestamp, WorldFacts,
};
use oreyard_ui::{Avatar, Card, Link, Theme, fade, section_label};

use crate::servers::{SAMPLES_KEPT, ServerEntry, Status, Task};
use crate::views::shell::{Page, Shell};
use crate::views::today::Today;
use crate::views::usage_chart::{self, Line};
use crate::views::{status, time};

/// Lag this recent makes the server "Slow".
const LAG_SHOWN_FOR: i64 = 5 * 60;
/// Lag this recent is still mentioned under "Smooth".
const LAG_MENTIONED_FOR: i64 = 60 * 60;
/// How often the world's numbers are read again, in seconds (it walks the world's folder).
const WORLD_KEPT_FOR: i64 = 30;

/// Less free memory than this on the PC shows in yellow: the game and the server may
/// start to stutter.
const LOW_MEMORY_MB: u32 = 1024;

/// The space between cards.
const GAP: f32 = 16.;
const TILE_HEIGHT: f32 = 124.;
const MIDDLE_HEIGHT: f32 = 272.;
const BOTTOM_HEIGHT: f32 = 212.;
const LOGS_MIN_HEIGHT: f32 = 196.;
/// The narrowest a number tile or a bottom card gets before the row has fewer columns.
const TILE_MIN_WIDTH: f32 = 200.;
const BOTTOM_MIN_WIDTH: f32 = 260.;
/// The widths the System card and the people card next to it start from.
const SYSTEM_BASIS: f32 = 480.;
const PEOPLE_BASIS: f32 = 280.;
/// One line of the System card's keys ("Server", "PC 8%").
const KEY_HEIGHT: f32 = 18.;
/// How wide the longest keys are side by side: "Read 999 KB/s", "Write 999 KB/s".
const KEYS_WIDTH: f32 = 210.;
/// The lists in the cards (playing now, who came today) show this many people at most.
const ROWS_SHOWN: usize = 4;

/// Numbers that come from files, kept for a moment: the page is drawn many times a second
/// while a server prints, and reading them each time would be wasteful.
pub struct Facts {
    server: String,
    read_at: Timestamp,
    world: WorldFacts,
}

impl Facts {
    /// Reads them again if they're out of date, or for another server.
    fn refresh(facts: &mut Option<Facts>, oreyard: &Oreyard, server: &str, now: Timestamp) {
        if facts
            .as_ref()
            .is_none_or(|facts| facts.server != server || now - facts.read_at >= WORLD_KEPT_FOR)
        {
            *facts = Some(Facts {
                server: server.to_string(),
                read_at: now,
                world: oreyard.world_facts(server),
            });
        }
    }
}

/// Where the server is, as the dashboard sees it.
#[derive(Clone, Copy, PartialEq)]
enum Phase {
    /// Running, started by the app: everything can be seen.
    On,
    /// Running, started from a terminal: who's on and its output can't be seen.
    Elsewhere,
    Starting,
    Stopping,
    /// Stopped by a problem, or couldn't start.
    Problem,
    Off,
}

impl Phase {
    fn of(entry: &ServerEntry) -> Phase {
        match &entry.status {
            Status::Live(ServerState::Running) => Phase::On,
            Status::RunningElsewhere { .. } => Phase::Elsewhere,
            Status::Preparing(_) | Status::Live(ServerState::Starting) => Phase::Starting,
            Status::Live(ServerState::Stopping) => Phase::Stopping,
            Status::Live(ServerState::Crashed { .. }) | Status::Failed(_) => Phase::Problem,
            Status::Stopped | Status::Live(ServerState::Stopped) => Phase::Off,
        }
    }

    /// Is the server up (or on its way up or down)? Then the page shows this run; otherwise
    /// the last one.
    fn running(self) -> bool {
        !matches!(self, Phase::Problem | Phase::Off)
    }
}

/// `width`: how wide the page is, which decides how many columns the rows have.
pub fn render(shell: &mut Shell, width: f32, cx: &mut Context<Shell>) -> impl IntoElement + use<> {
    let theme = *Theme::of(cx);
    let Some(name) = shell.selected_name(cx) else {
        return div().into_any_element();
    };
    let now = time::now();
    let servers = shell.servers.read(cx);
    let (Some(entry), Some(oreyard)) = (servers.entry(&name), servers.oreyard()) else {
        return div().into_any_element();
    };
    Facts::refresh(&mut shell.facts, oreyard, &name, now);
    let facts = shell.facts.as_ref().expect("just read");
    let phase = Phase::of(entry);

    let midnight = time::start_of_today();
    let mut feed: Vec<&FeedItem> = entry.activity.feed_since(midnight).collect();
    feed.reverse();
    let today = Today::new(&feed, entry.activity.online().len());
    let pc = servers.pc_usage.back().copied();

    let tiles = [
        players_tile(entry, phase, &today, &theme, cx),
        performance_tile(entry, phase, now, &theme, cx),
        memory_tile(entry, phase, pc, &theme, cx),
        time_tile(entry, phase, now, cx),
    ];
    // Four across, or two and two, or one under the other: never three and one.
    let tile_columns = match columns(width, TILE_MIN_WIDTH) {
        4.. => 4,
        2 | 3 => 2,
        _ => 1,
    };
    let bottom = [
        world_card(entry, facts, now, &theme, cx),
        came_card(entry, &feed, &theme, cx),
        backups_card(entry, &shell.servers, now, &theme, cx),
    ];

    div()
        .id("overview")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(
            // At least as tall as the page, so the logs can take the room left under the cards.
            div()
                .min_h_full()
                .flex()
                .flex_col()
                .gap(px(GAP))
                .child(
                    div()
                        .grid()
                        .grid_cols(tile_columns)
                        .gap(px(GAP))
                        .children(tiles),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(GAP))
                        .child(system_card(entry, &servers.pc_usage, width, &theme, cx))
                        .child(people_card(entry, phase, now, &theme, cx)),
                )
                .child(
                    div()
                        .grid()
                        .grid_cols(columns(width, BOTTOM_MIN_WIDTH).min(3))
                        .gap(px(GAP))
                        .children(bottom),
                )
                .child(logs(entry, cx)),
        )
        .into_any_element()
}

/// How many columns of at least `min` fit in `width`, like CSS's `auto-fit`.
fn columns(width: f32, min: f32) -> u16 {
    (((width + GAP) / (min + GAP)).floor() as u16).max(1)
}

/// Is there room for a part of the System card to have its keys on one line, on a page this
/// wide?
fn keys_fit_on_one_line(width: f32) -> bool {
    // Next to the people card it gets two thirds of the room that's left; else the whole row.
    let left = width - (SYSTEM_BASIS + GAP + PEOPLE_BASIS);
    let card = if left >= 0. {
        SYSTEM_BASIS + left * 2. / 3.
    } else {
        width
    };
    // Less the card's edges (17 each) and the two gaps between its three parts.
    (card - 2. * 17. - 2. * 16.) / 3. >= KEYS_WIDTH
}

/// One of the four numbers on top: a label, the number big, and a line under it.
/// `state` names what the tile is showing ("Starting", "Smooth", …): when it changes, the
/// new value fades in; when only the number moves, nothing fades.
fn tile(
    label: &'static str,
    state: &str,
    value: Div,
    below: Option<AnyElement>,
    cx: &Context<Shell>,
) -> AnyElement {
    Card::new()
        .h(px(TILE_HEIGHT))
        .min_w_0()
        .child(section_label(label, cx))
        .child(fade(
            format!("tile-{label}-{state}"),
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(value.mt(px(10.)))
                .children(below),
        ))
        .into_any_element()
}

/// A big number, with what it's out of after it in grey: "3 / 10".
fn big(value: impl Into<String>, out_of: Option<String>, color: Hsla, theme: &Theme) -> Div {
    div()
        .flex()
        .items_baseline()
        .gap(px(6.))
        .min_w_0()
        .child(
            div()
                .text_size(px(28.))
                .line_height(px(31.))
                .font_weight(FontWeight::BOLD)
                .text_color(color)
                .truncate()
                .child(value.into()),
        )
        .children(out_of.map(|out_of| {
            div()
                .flex_none()
                .text_size(px(16.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.muted_foreground)
                .child(out_of)
        }))
}

/// The grey line under a big number.
fn sub(text: impl Into<String>, theme: &Theme) -> AnyElement {
    sub_in(text, theme.muted_foreground)
}

/// The line under a big number, in another colour (yellow for a warning).
fn sub_in(text: impl Into<String>, color: Hsla) -> AnyElement {
    div()
        .mt(px(6.))
        .text_size(px(13.))
        .text_color(color)
        .truncate()
        .child(text.into())
        .into_any_element()
}

fn players_tile(
    entry: &ServerEntry,
    phase: Phase,
    today: &Today,
    theme: &Theme,
    cx: &Context<Shell>,
) -> AnyElement {
    let max = entry.property("max-players").map(str::to_string);
    let out_of = max.map(|max| format!("/ {max}"));
    let peak = if today.peak > 0 {
        format!("Peak today {} · {} came", today.peak, today.came)
    } else {
        "Nobody yet today".to_string()
    };
    if phase == Phase::Elsewhere {
        let value = big("–", out_of, theme.foreground, theme);
        return tile(
            "Players",
            "hidden",
            value,
            Some(sub("Can't be seen", theme)),
            cx,
        );
    }
    let on = entry.activity.online().len();
    tile(
        "Players",
        "seen",
        big(on.to_string(), out_of, theme.foreground, theme),
        Some(sub(peak, theme)),
        cx,
    )
}

fn performance_tile(
    entry: &ServerEntry,
    phase: Phase,
    now: Timestamp,
    theme: &Theme,
    cx: &Context<Shell>,
) -> AnyElement {
    let lag_ago = entry.last_lag.map(|lag| now - lag);
    let on_for = entry.activity.started().map(|started| now - started);
    let (word, color, below): (&str, Hsla, String) = match phase {
        Phase::On => match lag_ago {
            Some(ago) if ago < LAG_SHOWN_FOR => (
                "Slow",
                theme.busy,
                format!("Fell behind {}", time::ago_short(now - ago, now)),
            ),
            Some(ago) if ago < LAG_MENTIONED_FOR => (
                "Smooth",
                theme.live,
                format!("Slow {}", time::ago_short(now - ago, now)),
            ),
            _ if on_for.is_some_and(|secs| secs < LAG_MENTIONED_FOR) => {
                ("Smooth", theme.live, "No lag since it started".into())
            }
            _ => ("Smooth", theme.live, "No lag in the last hour".into()),
        },
        Phase::Elsewhere => ("Running", theme.live, "Started from a terminal".into()),
        Phase::Starting => (
            "Starting",
            theme.busy,
            match &entry.status {
                // Before Minecraft runs: finding or fetching Java, the server file.
                Status::Preparing(step) => step.clone(),
                _ => entry
                    .startup
                    .map_or(String::new(), |(step, _)| step.to_string()),
            },
        ),
        Phase::Stopping => ("Stopping", theme.busy, "Saving the world".into()),
        Phase::Problem => (
            if matches!(entry.status, Status::Failed(_)) {
                "Failed"
            } else {
                "Crashed"
            },
            theme.danger,
            "See the logs below".into(),
        ),
        Phase::Off => (
            "Off",
            theme.muted_foreground,
            if entry.last_lag.is_some() {
                "Was slow last time".into()
            } else {
                String::new()
            },
        ),
    };
    tile(
        "Performance",
        word,
        big(word, None, color, theme),
        (!below.is_empty()).then(|| sub(below, theme)),
        cx,
    )
}

fn memory_tile(
    entry: &ServerEntry,
    phase: Phase,
    pc: Option<PcUsage>,
    theme: &Theme,
    cx: &Context<Shell>,
) -> AnyElement {
    // While it runs: what it really holds. Java takes the memory it's given early on and
    // keeps it, so "used out of given" would always look full; what matters is the PC.
    let used = entry
        .usage
        .back()
        .copied()
        .flatten()
        .map(|usage| usage.memory_mb);
    let (state, value) = match used.filter(|_| phase.running()) {
        Some(used) => ("used", gb(used)),
        None => ("given", status::memory(entry.server.config.memory_mb)),
    };
    let free = pc.map(|pc| pc.memory_total_mb.saturating_sub(pc.memory_used_mb));
    let below = free.map(|free| {
        let color = if free < LOW_MEMORY_MB {
            theme.busy
        } else {
            theme.muted_foreground
        };
        sub_in(
            format!("PC has {:.1} GB free", f64::from(free) / 1024.),
            color,
        )
    });
    tile(
        "Server memory",
        state,
        big(value, None, theme.foreground, theme),
        below,
        cx,
    )
}

/// How long it's been on, or when it was last on and for how long.
fn time_tile(entry: &ServerEntry, phase: Phase, now: Timestamp, cx: &Context<Shell>) -> AnyElement {
    let theme = *Theme::of(cx);
    if phase.running() {
        let started = entry.activity.started();
        let value = started.map_or("–".to_string(), |started| time::duration(now - started));
        let below = started.map(|started| sub(format!("Since {}", time::clock(started)), &theme));
        return tile(
            "On for",
            "",
            big(value, None, theme.foreground, &theme),
            below,
            cx,
        );
    }
    match entry.activity.last_run() {
        Some(run) => tile(
            "Last on",
            "",
            big(
                capitalized(&time::ago_short(run.end, now)),
                None,
                theme.foreground,
                &theme,
            ),
            Some(sub(
                format!("For {}", time::duration(run.end - run.start)),
                &theme,
            )),
            cx,
        ),
        None => tile(
            "Last on",
            "",
            big("Not yet", None, theme.foreground, &theme),
            None,
            cx,
        ),
    }
}

pub(super) fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or(String::new(), |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// A card's top line: its label, and a link or a note on the right.
fn card_head(label: impl Into<String>, right: Option<AnyElement>, cx: &Context<Shell>) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(section_label(label.into(), cx))
        .children(right)
}

/// The disk chart's colours: blue for reading, purple for writing (orange means the server).
const DISK_READ: u32 = 0x4BA3E3;
const DISK_WRITE: u32 = 0xB07CE8;
const MB: f32 = 1024. * 1024.;

/// A speed in words: "640 KB/s", "3.2 MB/s", "48 MB/s", "1.2 GB/s".
fn speed(bytes_per_sec: f32) -> String {
    let mb = bytes_per_sec / MB;
    match () {
        _ if mb < 1. => format!("{:.0} KB/s", bytes_per_sec / 1024.),
        _ if mb < 10. => format!("{mb:.1} MB/s"),
        _ if mb < 1000. => format!("{mb:.0} MB/s"),
        _ => format!("{:.1} GB/s", mb / 1024.),
    }
}

/// The top of the disk chart: a round number of MB/s (1, 2, 5, 10, 20, 50, …) just above
/// the busiest moment, and never under 1 MB/s, so a quiet drive looks quiet.
fn disk_scale(busiest: f32) -> f32 {
    let mut top = 1.;
    for step in [2., 2.5, 2.].iter().cycle() {
        if top * MB >= busiest {
            return top * MB;
        }
        top *= step;
    }
    unreachable!("the steps go on until the busiest moment fits")
}

/// Megabytes as gigabytes with one decimal: "1.9 GB".
fn gb(mb: u32) -> String {
    format!("{:.1} GB", f64::from(mb) / 1024.)
}

/// The PC and the server, live: processors (CPU) and memory over the last five minutes, the
/// server's part in orange on top of the whole PC's in grey, and how fast the drives read and
/// write. `width`: how wide the page is.
fn system_card(
    entry: &ServerEntry,
    pc_usage: &VecDeque<PcUsage>,
    width: f32,
    theme: &Theme,
    cx: &Context<Shell>,
) -> AnyElement {
    let roomy = keys_fit_on_one_line(width);
    let server = entry.usage.back().copied().flatten();
    let pc = pc_usage.back().copied();
    let pc_line = |value: fn(&PcUsage) -> f32| Line {
        values: pc_usage.iter().map(|usage| Some(value(usage))).collect(),
        color: theme.muted_foreground,
        fill: theme.muted_foreground.opacity(0.1),
    };
    let server_line = |value: fn(&ProcessUsage) -> f32| Line {
        values: entry
            .usage
            .iter()
            .map(|usage| usage.as_ref().map(value))
            .collect(),
        color: theme.primary,
        fill: theme.primary.opacity(0.25),
    };
    let chart = |lines: Vec<Line>, max: f32| {
        usage_chart::chart(lines, max, SAMPLES_KEPT, theme.border.opacity(0.6)).into_any_element()
    };
    let legend = |color: Hsla, text: String| {
        div()
            .flex()
            .items_center()
            .gap_1()
            .child(div().size(px(6.)).flex_none().rounded_full().bg(color))
            .child(text)
    };
    // Below the number: which line is which. Side by side, or one under the other; then they
    // all have room for two lines, so that the charts start at the same height.
    let keys = || {
        div()
            .flex()
            .text_xs()
            .line_height(px(KEY_HEIGHT))
            .text_color(theme.muted_foreground)
            .whitespace_nowrap()
            .map(|keys| match roomy {
                true => keys.gap_3(),
                false => keys.flex_col().h(px(2. * KEY_HEIGHT)),
            })
    };
    let key = |pc_text: String| {
        keys()
            .when(server.is_some(), |key| {
                key.child(legend(theme.primary, "Server".to_string()))
            })
            .child(legend(theme.muted_foreground, pc_text))
            .into_any_element()
    };

    let cpu = column(
        "CPU",
        server
            .map(|server| server.cpu)
            .or(pc.map(|pc| pc.cpu))
            .map_or("–".to_string(), |cpu| format!("{cpu:.0}%")),
        key(match (server, pc) {
            (Some(_), Some(pc)) => format!("PC {:.0}%", pc.cpu),
            _ => "Whole PC".to_string(),
        }),
        chart(
            vec![pc_line(|pc| pc.cpu), server_line(|server| server.cpu)],
            100.,
        ),
        theme,
    );
    let memory = column(
        "Memory",
        server
            .map(|server| server.memory_mb)
            .or(pc.map(|pc| pc.memory_used_mb))
            .map_or("–".to_string(), gb),
        key(match (server, pc) {
            (Some(_), Some(pc)) => {
                format!(
                    "PC {:.1} / {}",
                    f64::from(pc.memory_used_mb) / 1024.,
                    gb(pc.memory_total_mb)
                )
            }
            (None, Some(pc)) => format!("Whole PC, of {}", gb(pc.memory_total_mb)),
            _ => "Whole PC".to_string(),
        }),
        chart(
            vec![
                pc_line(|pc| pc.memory_used_mb as f32),
                server_line(|server| server.memory_mb as f32),
            ],
            pc.map_or(1., |pc| pc.memory_total_mb as f32),
        ),
        theme,
    );
    // The drives: how fast they read and write, on a scale that follows the busiest moment.
    let (read_color, write_color) = (gpui::rgb(DISK_READ).into(), gpui::rgb(DISK_WRITE).into());
    let top = disk_scale(
        pc_usage
            .iter()
            .map(|usage| usage.disk_read.max(usage.disk_write))
            .fold(0., f32::max),
    );
    let disk_line = |value: fn(&PcUsage) -> f32, color: Hsla| Line {
        values: pc_usage.iter().map(|usage| Some(value(usage))).collect(),
        color,
        fill: color.opacity(0.12),
    };
    let disk = column(
        "Disk",
        pc.map_or("–".to_string(), |pc| speed(pc.disk_read + pc.disk_write)),
        keys()
            .child(legend(
                read_color,
                format!("Read {}", pc.map_or("–".into(), |pc| speed(pc.disk_read))),
            ))
            .child(legend(
                write_color,
                format!("Write {}", pc.map_or("–".into(), |pc| speed(pc.disk_write))),
            ))
            .into_any_element(),
        div()
            .relative()
            .size_full()
            .child(chart(
                vec![
                    disk_line(|pc| pc.disk_read, read_color),
                    disk_line(|pc| pc.disk_write, write_color),
                ],
                top,
            ))
            .child(
                div()
                    .absolute()
                    .top_1()
                    .left_2()
                    .text_size(px(10.))
                    .text_color(theme.muted_foreground)
                    .child(speed(top)),
            )
            .into_any_element(),
        theme,
    );

    Card::new()
        .h(px(MIDDLE_HEIGHT))
        .flex_grow(2.)
        .flex_shrink(1.)
        .flex_basis(px(SYSTEM_BASIS))
        .min_w_0()
        .gap(px(14.))
        .child(card_head(
            "System",
            Some(
                div()
                    .text_size(px(13.))
                    .text_color(theme.muted_foreground)
                    .child("Last 5 min")
                    .into_any_element(),
            ),
            cx,
        ))
        .child(
            div()
                .flex_1()
                .min_h_0()
                .grid()
                .grid_cols(3)
                .gap_4()
                .child(cpu)
                .child(memory)
                .child(disk),
        )
        .into_any_element()
}

/// One part of the System card: what it is, the number now, which line is which, and the
/// chart (or the disk's bar) filling the rest.
fn column(
    label: &'static str,
    value: String,
    key: AnyElement,
    body: AnyElement,
    theme: &Theme,
) -> AnyElement {
    div()
        .min_w_0()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.muted_foreground)
                .child(label),
        )
        .child(
            div()
                .text_size(px(22.))
                .font_weight(FontWeight::BOLD)
                .truncate()
                .child(value),
        )
        .child(key)
        .child(
            div()
                .mt_2()
                .flex_1()
                .min_h_0()
                .rounded(theme.radius_small)
                .bg(theme.background)
                .overflow_hidden()
                .child(body),
        )
        .into_any_element()
}

/// One person in a list: their face, name, a word about them, and a time on the right.
fn person(player: &str, about: &str, about_color: Hsla, right: String, theme: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .text_sm()
        .child(Avatar::new(player, 32.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .child(player.to_string()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(about_color)
                        .child(about.to_string()),
                ),
        )
        .child(
            div()
                .flex_none()
                .text_size(px(13.))
                .text_color(theme.muted_foreground)
                .child(right),
        )
}

/// Who's on now, or, when the server is off, who played last.
fn people_card(
    entry: &ServerEntry,
    phase: Phase,
    now: Timestamp,
    theme: &Theme,
    cx: &Context<Shell>,
) -> AnyElement {
    let is_admin = |player: &str| {
        entry
            .friends
            .iter()
            .any(|friend| friend.admin && friend.name.eq_ignore_ascii_case(player))
    };
    let first_today = |player: &str| {
        entry
            .activity
            .feed_since(time::start_of_today())
            .any(|item| item.kind == FeedKind::FirstJoin && item.player == player)
    };
    let quiet = |text: &str| {
        div()
            .text_sm()
            .text_color(theme.muted_foreground)
            .child(text.to_string())
            .into_any_element()
    };
    let (label, body) = if phase.running() {
        let online = entry.activity.online();
        let label = format!("Playing now · {}", online.len());
        let body = if phase == Phase::Elsewhere {
            quiet("Can't be seen: started from a terminal")
        } else if online.is_empty() {
            quiet("Nobody's on")
        } else {
            let more = online.len().saturating_sub(ROWS_SHOWN);
            div()
                .flex()
                .flex_col()
                .gap_3()
                .children(online.iter().take(ROWS_SHOWN).map(|(player, since)| {
                    let (about, color) = if is_admin(player) {
                        ("Admin", theme.muted_foreground)
                    } else if first_today(player) {
                        ("First time today", theme.primary_hover)
                    } else {
                        ("Friend", theme.muted_foreground)
                    };
                    let on_for = now - since;
                    let right = if on_for < 60 {
                        "Just now".to_string()
                    } else {
                        time::duration(on_for)
                    };
                    person(player, about, color, right, theme)
                }))
                .when(more > 0, |list| {
                    list.child(
                        div()
                            .text_size(px(13.))
                            .text_color(theme.muted_foreground)
                            .child(format!("and {more} more")),
                    )
                })
                .into_any_element()
        };
        (label, body)
    } else {
        let players = entry.activity.players_by_last_seen();
        let body = if players.is_empty() {
            quiet("Nobody has played yet")
        } else {
            div()
                .flex()
                .flex_col()
                .gap_3()
                .children(
                    players
                        .into_iter()
                        .take(ROWS_SHOWN)
                        .map(|(player, record)| {
                            let about = if is_admin(player) { "Admin" } else { "Friend" };
                            person(
                                player,
                                about,
                                theme.muted_foreground,
                                capitalized(&time::ago_short(record.last_seen, now)),
                                theme,
                            )
                        }),
                )
                .into_any_element()
        };
        ("Last played".to_string(), body)
    };
    Card::new()
        .h(px(MIDDLE_HEIGHT))
        .flex_grow(1.)
        .flex_shrink(1.)
        .flex_basis(px(PEOPLE_BASIS))
        .min_w_0()
        .gap(px(14.))
        .child(card_head(
            label,
            Some(
                Link::new("open-friends", "Friends →")
                    .small()
                    .on_click(
                        cx.listener(|shell, _event, _window, cx| shell.show(Page::Friends, cx)),
                    )
                    .into_any_element(),
            ),
            cx,
        ))
        .child(fade(
            format!("people-{}", phase.running()),
            div().flex().flex_col().min_h_0().child(body),
        ))
        .into_any_element()
}

/// The world's numbers: something to be proud of, and more of them the more you play.
fn world_card(
    entry: &ServerEntry,
    facts: &Facts,
    now: Timestamp,
    theme: &Theme,
    cx: &Context<Shell>,
) -> AnyElement {
    let days = facts.world.created.map(|made| (now - made).max(0) / 86_400);
    let (age, age_label) = match days {
        Some(0) | None => ("New".to_string(), "made today"),
        Some(1) => ("1 day".to_string(), "old"),
        Some(days) => (format!("{days} days"), "old"),
    };
    let played = entry.activity.total_play_secs(now);
    let played = if played < 3600 {
        format!("{} min", played / 60)
    } else {
        format!("{} h", played / 3600)
    };
    let day = facts.world.day.unwrap_or(1);
    let size = facts.world.size_bytes.map_or("–".to_string(), status::size);
    let stat = |value: String, label: &'static str| {
        div()
            .min_w_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .text_size(px(20.))
                    .font_weight(FontWeight::BOLD)
                    .truncate()
                    .child(value),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(label),
            )
    };
    Card::new()
        .h(px(BOTTOM_HEIGHT))
        .min_w_0()
        .gap_3()
        .child(section_label("Your world", cx))
        .child(
            div()
                .grid()
                .grid_cols(2)
                .gap(px(14.))
                .child(stat(age, age_label))
                .child(stat(played, "played together"))
                .child(stat(format!("Day {day}"), "in the game"))
                .child(stat(size, "world size")),
        )
        .into_any_element()
}

/// One line of "Who came today".
#[derive(Debug, PartialEq)]
struct Came {
    time: Timestamp,
    player: String,
    first_time: bool,
    /// How long they played, once they've left.
    played: Option<i64>,
}

/// Who came today, newest first, each person once (their latest visit). `feed`: today's
/// feed, oldest first.
fn who_came(feed: &[&FeedItem]) -> Vec<Came> {
    let mut came: Vec<Came> = Vec::new();
    for (index, item) in feed.iter().enumerate().rev() {
        if !matches!(item.kind, FeedKind::Joined | FeedKind::FirstJoin)
            || came.iter().any(|seen| seen.player == item.player)
        {
            continue;
        }
        let left = feed[index + 1..]
            .iter()
            .find(|later| later.kind == FeedKind::Left && later.player == item.player);
        came.push(Came {
            time: item.time,
            player: item.player.clone(),
            first_time: feed
                .iter()
                .any(|other| other.kind == FeedKind::FirstJoin && other.player == item.player),
            played: left.map(|left| left.time - item.time),
        });
    }
    came
}

fn came_card(
    entry: &ServerEntry,
    feed: &[&FeedItem],
    theme: &Theme,
    cx: &Context<Shell>,
) -> AnyElement {
    let came = who_came(feed);
    let messages = feed
        .iter()
        .filter(|item| matches!(item.kind, FeedKind::Chat(_)))
        .count();
    let link = (messages > 0).then(|| {
        Link::new(
            "open-chat",
            match messages {
                1 => "1 message →".to_string(),
                n => format!("{n} messages →"),
            },
        )
        .small()
        .on_click(cx.listener(|shell, _event, _window, cx| shell.show(Page::Chat, cx)))
        .into_any_element()
    });
    let body = if came.is_empty() {
        div()
            .text_sm()
            .text_color(theme.muted_foreground)
            .child(if matches!(entry.status, Status::RunningElsewhere { .. }) {
                "Can't be seen: started from a terminal"
            } else {
                "Nobody yet today"
            })
            .into_any_element()
    } else {
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .children(came.into_iter().take(ROWS_SHOWN).map(|came| {
                let (what, color) = match came.played {
                    _ if came.first_time => {
                        ("joined for the first time".to_string(), theme.primary_hover)
                    }
                    Some(secs) => (format!("played {}", time::duration(secs)), theme.foreground),
                    None => ("joined".to_string(), theme.foreground),
                };
                div()
                    .flex()
                    .gap(px(10.))
                    .text_sm()
                    .child(
                        div()
                            .w(px(44.))
                            .flex_none()
                            .text_size(px(13.))
                            .text_color(theme.muted_foreground)
                            .child(time::clock(came.time)),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(sentence(
                        &came.player,
                        &what,
                        color,
                    )))
            }))
            .into_any_element()
    };
    Card::new()
        .h(px(BOTTOM_HEIGHT))
        .min_w_0()
        .gap_3()
        .child(card_head("Who came today", link, cx))
        .child(body)
        .into_any_element()
}

/// "Riya joined": the name in bold, the rest in its colour.
fn sentence(player: &str, what: &str, color: Hsla) -> StyledText {
    let text = format!("{player} {what}");
    let rest = player.len()..text.len();
    StyledText::new(text).with_highlights([
        (
            0..player.len(),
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
    ])
}

/// When the last backup was, how many are kept, and a link to make one now.
fn backups_card(
    entry: &ServerEntry,
    servers: &gpui::Entity<crate::servers::Servers>,
    now: Timestamp,
    theme: &Theme,
    cx: &Context<Shell>,
) -> AnyElement {
    let last = entry.backups.first().map(|b| time::timestamp_of(b.created));
    let kept = entry.backups.len();
    let size: u64 = entry.backups.iter().map(|backup| backup.size).sum();
    let backing_up = entry.task == Some(Task::BackingUp);
    let busy = entry.task.is_some();
    let servers = servers.clone();
    let name = entry.server.name.clone();
    Card::new()
        .h(px(BOTTOM_HEIGHT))
        .min_w_0()
        .child(section_label("Backups", cx))
        .child(
            div()
                .mt(px(12.))
                .text_size(px(20.))
                .font_weight(FontWeight::BOLD)
                .text_color(if last.is_some() {
                    theme.foreground
                } else {
                    theme.busy
                })
                .child(match last {
                    Some(time) => capitalized(&time::ago(time, now)),
                    None => "Not backed up yet".to_string(),
                }),
        )
        .when(kept > 0, |card| {
            card.child(sub(format!("{kept} kept · {}", status::size(size)), theme))
        })
        .child(div().flex_1())
        .child(
            Link::new(
                "home-backup",
                if backing_up {
                    "Backing up…"
                } else {
                    "Back up now"
                },
            )
            .disabled(busy)
            .on_click(move |_event, _window, cx| {
                servers.update(cx, |servers, cx| servers.backup_now(&name, cx))
            }),
        )
        .into_any_element()
}

/// The server's logs, only to read (commands are typed on the Console tab). Takes the room
/// left at the bottom of the page.
fn logs(entry: &ServerEntry, cx: &Context<Shell>) -> AnyElement {
    let link = if entry.takes_commands() {
        "Type a command →"
    } else {
        "Console →"
    };
    Card::new()
        .flex_1()
        .min_h(px(LOGS_MIN_HEIGHT))
        .gap_3()
        .child(card_head(
            "Logs",
            Some(
                Link::new("open-console", link)
                    .small()
                    .on_click(
                        cx.listener(|shell, _event, _window, cx| shell.show(Page::Console, cx)),
                    )
                    .into_any_element(),
            ),
            cx,
        ))
        .child(div().flex_1().min_h_0().child(entry.output.clone()))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(time: Timestamp, player: &str, kind: FeedKind) -> FeedItem {
        FeedItem {
            time,
            player: player.into(),
            kind,
        }
    }

    #[test]
    fn who_came_shows_each_person_once() {
        let feed = [
            item(100, "Meera", FeedKind::Joined),
            item(200, "Kabir", FeedKind::FirstJoin),
            item(250, "Kabir", FeedKind::Chat("hi".into())),
            item(300, "Kabir", FeedKind::Left),
            item(400, "Meera", FeedKind::Left),
            item(500, "Meera", FeedKind::Joined),
            item(700, "Meera", FeedKind::Left),
            item(800, "Riya", FeedKind::Joined),
        ];
        let refs: Vec<&FeedItem> = feed.iter().collect();
        let came = who_came(&refs);
        let lines: Vec<(&str, bool, Option<i64>)> = came
            .iter()
            .map(|came| (came.player.as_str(), came.first_time, came.played))
            .collect();
        // Newest first; Meera's latest visit (500 to 700); Riya is still on.
        assert_eq!(
            lines,
            [
                ("Riya", false, None),
                ("Meera", false, Some(200)),
                ("Kabir", true, Some(100)),
            ]
        );
    }

    #[test]
    fn speeds_and_scales_read_naturally() {
        assert_eq!(speed(640. * 1024.), "640 KB/s");
        assert_eq!(speed(3.2 * MB), "3.2 MB/s");
        assert_eq!(speed(48. * MB), "48 MB/s");
        assert_eq!(disk_scale(0.), MB);
        assert_eq!(disk_scale(3. * MB), 5. * MB);
        assert_eq!(disk_scale(11. * MB), 20. * MB);
        assert_eq!(disk_scale(400. * MB), 500. * MB);
    }

    #[test]
    fn keys_get_two_lines_when_there_is_no_room() {
        assert!(!keys_fit_on_one_line(812.), "the window's size at first");
        assert!(!keys_fit_on_one_line(512.), "the smallest window");
        assert!(keys_fit_on_one_line(760.), "on a row of its own");
        assert!(keys_fit_on_one_line(1300.), "a big window");
    }

    #[test]
    fn columns_fit_the_width() {
        assert_eq!(columns(1112., TILE_MIN_WIDTH), 5);
        assert_eq!(columns(700., TILE_MIN_WIDTH), 3);
        assert_eq!(columns(150., TILE_MIN_WIDTH), 1);
        assert_eq!(columns(820., BOTTOM_MIN_WIDTH), 3);
        assert_eq!(columns(800., BOTTOM_MIN_WIDTH), 2);
    }
}
