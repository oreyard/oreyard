//! The buttons at the bottom of Home, over the land: who came today, the world, and how the
//! PC is doing (or, while the world sleeps, its last backup). Each opens what's behind it.

use std::collections::VecDeque;

use gpui::{
    AnyElement, Context, Div, ElementId, FontWeight, HighlightStyle, Hsla, KeyDownEvent,
    MouseButton, SharedString, Stateful, StyledText, deferred, div, prelude::*, px,
    transparent_black,
};
use oreyard_core::{FeedItem, FeedKind, Timestamp};
use oreyard_ui::{Avatar, Icon, IconName, Link, Sky, Theme, focus_ring, section_label, status_dot};

use crate::servers::ServerEntry;
use crate::views::frame::Room;
use crate::views::home::{Phase, capitalized, is_slow};
use crate::views::pc::{self, gb, speed};
use crate::views::shell::{Page, Shell};
use crate::views::usage_chart::{self, Line};
use crate::views::{status, time};

/// How many readings the little lines show: the last two minutes.
const SHOWN: usize = 60;
/// Rows in what opens.
const ROWS: usize = 4;
/// How high a button is.
const BUTTON: f32 = 44.;
/// A row in what opens.
const ROW: f32 = 36.;

/// What one of the buttons opens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Opened {
    Today,
    World,
    Pc,
}

/// How high the buttons are.
pub fn height() -> f32 {
    BUTTON
}

/// Something under what's open that closes it when it's clicked: over the land and the people,
/// under the buttons. Nothing when nothing is open.
pub fn catcher(shell: &Shell, cx: &Context<Shell>) -> Option<Stateful<Div>> {
    shell.home_open?;
    Some(
        div()
            .id("shelf-catcher")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|shell, _event, _window, cx| {
                    shell.home_open = None;
                    cx.notify();
                }),
            ),
    )
}

pub fn render(
    shell: &Shell,
    entry: &ServerEntry,
    phase: Phase,
    room: &Room,
    sky: &Sky,
    now: Timestamp,
    cx: &Context<Shell>,
) -> Stateful<Div> {
    let theme = *Theme::of(cx);
    let mut feed: Vec<&FeedItem> = entry.activity.feed_since(time::start_of_today()).collect();
    // It comes newest first.
    feed.reverse();
    let open = shell.home_open;
    let button = |which: Opened, label: Div| {
        let body = match which {
            Opened::Today => today(entry, &feed, now, &theme, cx),
            Opened::World => world(shell, entry, now, &theme, cx),
            Opened::Pc => vec![this_pc(shell, entry, phase, now, &theme, cx).into_any_element()],
        };
        let width = if which == Opened::Pc { 340. } else { 300. };
        let popover = (open == Some(which)).then(|| {
            deferred(
                div()
                    .id(SharedString::from(format!("opened-{which:?}")))
                    .occlude()
                    .absolute()
                    .left_0()
                    .bottom(px(BUTTON + 8.))
                    .w(px(width))
                    .px_4()
                    .pt(px(14.))
                    .pb_2()
                    .flex()
                    .flex_col()
                    .rounded(theme.radius)
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.popover)
                    .shadow_lg()
                    .text_color(theme.foreground)
                    .children(body),
            )
            .with_priority(1)
        });
        pill(which, label, open == Some(which), sky, &theme, cx).children(popover)
    };
    let today_label = today_label(entry, &feed, now, sky);
    let world_label = world_label(shell, entry, phase, room, now, sky);
    let third = match phase.is_off() {
        true => backup_pill(entry, now, sky, &theme, cx),
        false => button(Opened::Pc, pc_label(entry, phase, now, &theme)),
    };
    div()
        .id("shelf")
        .flex()
        .items_center()
        .gap_2()
        .on_key_down(cx.listener(|shell, event: &KeyDownEvent, _window, cx| {
            if event.keystroke.key == "escape" && shell.home_open.is_some() {
                shell.home_open = None;
                cx.notify();
                cx.stop_propagation();
            }
        }))
        .child(button(Opened::Today, today_label))
        .child(button(Opened::World, world_label))
        .child(third)
}

/// One of the buttons over the land.
fn pill(
    which: Opened,
    label: Div,
    open: bool,
    sky: &Sky,
    theme: &Theme,
    cx: &Context<Shell>,
) -> Stateful<Div> {
    let chevron = if open {
        IconName::Down
    } else {
        IconName::Right
    };
    base(
        ElementId::from(SharedString::from(format!("pill-{which:?}"))),
        label,
        chevron,
        open,
        sky,
        theme,
    )
    .on_click(cx.listener(move |shell, _event, _window, cx| {
        shell.home_open = match shell.home_open == Some(which) {
            true => None,
            false => Some(which),
        };
        cx.notify();
    }))
}

fn base(
    id: ElementId,
    label: Div,
    chevron: IconName,
    open: bool,
    sky: &Sky,
    theme: &Theme,
) -> Stateful<Div> {
    let ring = focus_ring(theme);
    let wash = sky.selected;
    div()
        .id(id)
        .relative()
        .h(px(BUTTON))
        .min_w_0()
        .pl(px(10.))
        .pr(px(12.))
        .flex()
        .items_center()
        .gap(px(10.))
        .rounded(theme.radius)
        .border_1()
        .border_color(sky.line)
        .bg(if open { theme.popover } else { sky.panel })
        .text_color(sky.foreground)
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .cursor_pointer()
        .tab_index(0)
        .hover(move |style| style.bg(wash))
        .active(|style| style.top(px(1.)))
        .focus_visible(move |style| style.shadow(ring))
        .child(label)
        .child(Icon::new(chevron).size(px(14.)).color(sky.muted))
}

/// "4 came today", with their faces; or who was here last.
fn today_label(entry: &ServerEntry, feed: &[&FeedItem], now: Timestamp, sky: &Sky) -> Div {
    let came: Vec<String> = came_today(entry, feed)
        .into_iter()
        .map(|came| came.player)
        .collect();
    let label = div().flex().items_center().gap(px(10.));
    if !came.is_empty() {
        let words = match came.len() {
            1 => "1 came today".to_string(),
            many => format!("{many} came today"),
        };
        return label.child(faces(&came)).child(words);
    }
    let before = entry.activity.players_by_last_seen();
    match before.first() {
        Some((_, record)) => {
            let names: Vec<String> = before
                .iter()
                .take(3)
                .map(|(name, _)| name.to_string())
                .collect();
            label.child(faces(&names)).child(format!(
                "Last here {}",
                time::ago_short(record.last_seen, now)
            ))
        }
        None => label
            .child(Icon::new(IconName::Person).size(px(16.)).color(sky.muted))
            .child("Nobody yet"),
    }
}

/// Up to three faces, side by side. No names on them: the whole button is one thing to press.
fn faces(names: &[String]) -> Div {
    div()
        .flex()
        .flex_none()
        .gap_1()
        .children(names.iter().take(3).map(|name| Avatar::new(name, 20.)))
}

/// "Day 31 · 137 h together".
fn world_label(
    shell: &Shell,
    entry: &ServerEntry,
    phase: Phase,
    room: &Room,
    now: Timestamp,
    sky: &Sky,
) -> Div {
    let day = shell
        .facts
        .as_ref()
        .and_then(|facts| facts.world.day)
        .unwrap_or(1);
    let icon = match phase {
        Phase::Off | Phase::Problem => IconName::Moon,
        _ => IconName::Sun,
    };
    let together = (entry.activity.total_play_secs(now) >= 60 && !room.small())
        .then(|| format!(" · {} together", played(entry, now)));
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(Icon::new(icon).size(px(16.)).color(sky.muted))
        .child(format!("Day {day}{}", together.unwrap_or_default()))
}

/// "This PC: smooth".
fn pc_label(entry: &ServerEntry, phase: Phase, now: Timestamp, theme: &Theme) -> Div {
    let label = div().flex().items_center().gap(px(10.));
    match pace(entry, phase, now, theme) {
        Some((word, color)) => label
            .child(status_dot(color))
            .child(format!("This PC: {}", word.to_lowercase())),
        None => label
            .child(Icon::new(IconName::Server).size(px(16.)))
            .child("This PC"),
    }
}

/// While the world sleeps: when it was last backed up. Opens Backups.
fn backup_pill(
    entry: &ServerEntry,
    now: Timestamp,
    sky: &Sky,
    theme: &Theme,
    cx: &Context<Shell>,
) -> Stateful<Div> {
    let (icon, color, words) = match entry.backups.first() {
        Some(backup) => (
            IconName::Shield,
            theme.live,
            format!(
                "Backed up {}",
                time::ago_short(time::timestamp_of(backup.created), now)
            ),
        ),
        None => (
            IconName::ShieldEmpty,
            theme.busy,
            "No backup yet".to_string(),
        ),
    };
    let label = div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(Icon::new(icon).size(px(16.)).color(color))
        .child(words);
    base(
        "pill-backups".into(),
        label,
        IconName::Right,
        false,
        sky,
        theme,
    )
    .on_click(cx.listener(|shell, _event, _window, cx| shell.show(Page::Backups, cx)))
}

/// A part's title, and something at its right end.
fn head(title: &'static str, right: Option<AnyElement>, cx: &Context<Shell>) -> Div {
    div()
        .h(px(20.))
        .mb_2()
        .flex_none()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(section_label(title, cx))
        .children(right)
}

/// One line that can be clicked.
fn line(id: impl Into<ElementId>, height: f32, theme: &Theme) -> Stateful<Div> {
    let wash = theme.hover;
    let ring = focus_ring(theme);
    div()
        .id(id)
        .h(px(height))
        .flex_none()
        .mx(px(-8.))
        .px_2()
        .flex()
        .items_center()
        .gap_3()
        .rounded(theme.radius_inner)
        .cursor_pointer()
        .tab_index(0)
        .hover(move |style| style.bg(wash))
        .focus_visible(move |style| style.shadow(ring))
}

/// What it is on the left, how much on the right.
fn fact(height: f32, label: &'static str, value: String, theme: &Theme) -> Div {
    div()
        .h(px(height))
        .flex_none()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .child(
            div()
                .flex_none()
                .text_color(theme.muted_foreground)
                .child(label),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .font_weight(FontWeight::MEDIUM)
                .child(value),
        )
}

/// One line of "Today".
#[derive(Debug, PartialEq)]
struct Came {
    time: Timestamp,
    player: String,
    first_time: bool,
    /// How long they played, once they've left.
    played: Option<i64>,
}

/// Who was here today: whoever came, and after midnight whoever has stayed.
fn came_today(entry: &ServerEntry, feed: &[&FeedItem]) -> Vec<Came> {
    let mut came = who_came(feed);
    for (player, since) in entry.activity.online() {
        if !came.iter().any(|seen| seen.player == player) {
            came.push(Came {
                time: since,
                player,
                first_time: false,
                played: None,
            });
        }
    }
    came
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

/// One person's line: their face, what they did, and when.
fn person(
    player: &str,
    what: &str,
    when: String,
    height: f32,
    theme: &Theme,
    cx: &Context<Shell>,
) -> AnyElement {
    let name = player.to_string();
    line(SharedString::from(format!("came-{player}")), height, theme)
        .child(Avatar::new(player, 24.))
        .child(div().flex_1().min_w_0().truncate().child(sentence(
            player,
            what,
            theme.muted_foreground,
        )))
        .child(
            div()
                .flex_none()
                .text_color(theme.muted_foreground)
                .child(when),
        )
        .on_click(cx.listener(move |shell, _event, _window, cx| {
            shell.open_friend(name.clone(), cx);
        }))
        .into_any_element()
}

/// "Riya came": the name bright, the rest in its colour.
fn sentence(player: &str, what: &str, color: Hsla) -> StyledText {
    let text = format!("{player} {what}");
    let rest = player.len()..text.len();
    StyledText::new(text).with_highlights([
        (
            0..player.len(),
            HighlightStyle {
                font_weight: Some(FontWeight::MEDIUM),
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

/// Who came today; if nobody did yet, who was there last.
fn today(
    entry: &ServerEntry,
    feed: &[&FeedItem],
    now: Timestamp,
    theme: &Theme,
    cx: &Context<Shell>,
) -> Vec<AnyElement> {
    let came = came_today(entry, feed);
    if came.is_empty() {
        let before = entry.activity.players_by_last_seen();
        let nobody = before.is_empty().then(|| {
            div()
                .h(px(ROW))
                .flex()
                .items_center()
                .text_color(theme.muted_foreground)
                .child("Nobody yet")
                .into_any_element()
        });
        let title = if before.is_empty() {
            "Today"
        } else {
            "Last here"
        };
        return [head(title, None, cx).into_any_element()]
            .into_iter()
            .chain(nobody)
            .chain(before.into_iter().take(ROWS).map(|(player, record)| {
                let when = capitalized(&time::ago_short(record.last_seen, now));
                person(player, "", when, ROW, theme, cx)
            }))
            .collect();
    }
    let more = came.len().saturating_sub(ROWS);
    let more = (more > 0).then(|| {
        Link::new("more-came", format!("+{more}"))
            .quiet()
            .on_click(cx.listener(|shell, _event, _window, cx| shell.show(Page::Friends, cx)))
            .into_any_element()
    });
    [head("Today", more, cx).into_any_element()]
        .into_iter()
        .chain(came.into_iter().take(ROWS).map(|came| {
            let (what, when) = match came.played {
                _ if came.first_time => ("came for the first time", time::clock(came.time)),
                Some(secs) => ("played", time::duration(secs)),
                None => ("came", time::clock(came.time)),
            };
            person(&came.player, what, when, ROW, theme, cx)
        }))
        .collect()
}

/// The world's numbers: something to be proud of, and more of them the more you play.
fn world(
    shell: &Shell,
    entry: &ServerEntry,
    now: Timestamp,
    theme: &Theme,
    cx: &Context<Shell>,
) -> Vec<AnyElement> {
    let facts = shell.facts.as_ref().map(|facts| &facts.world);
    let day = facts.and_then(|facts| facts.day).unwrap_or(1);
    let age = facts
        .and_then(|facts| facts.created)
        .map(|made| (now - made).max(0) / 86_400)
        .filter(|days| *days > 0);
    let age = age.map(|days| {
        div()
            .text_size(px(12.))
            .text_color(theme.muted_foreground)
            .child(match days {
                1 => "1 day old".to_string(),
                _ => format!("{days} days old"),
            })
            .into_any_element()
    });
    let size = facts
        .and_then(|facts| facts.size_bytes)
        .map_or("–".to_string(), status::size);
    let (backup, color) = backed_up(entry, now, theme);
    let last_backup = line("last-backup", ROW, theme)
        .justify_between()
        .child(
            div()
                .flex_none()
                .text_color(theme.muted_foreground)
                .child("Last backup"),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .font_weight(FontWeight::MEDIUM)
                .text_color(color)
                .child(backup),
        )
        .on_click(cx.listener(|shell, _event, _window, cx| shell.show(Page::Backups, cx)));
    vec![
        head("Your world", age, cx).into_any_element(),
        fact(ROW, "Played together", played(entry, now), theme).into_any_element(),
        fact(ROW, "In the game", format!("Day {day}"), theme).into_any_element(),
        fact(ROW, "Size", size, theme).into_any_element(),
        last_backup.into_any_element(),
    ]
}

/// "9 h ago", and its colour: never is a worry.
fn backed_up(entry: &ServerEntry, now: Timestamp, theme: &Theme) -> (String, Hsla) {
    match entry.backups.first() {
        Some(backup) => {
            let made = time::timestamp_of(backup.created);
            (capitalized(&time::ago_short(made, now)), theme.foreground)
        }
        None => ("Never".to_string(), theme.busy),
    }
}

/// "137 h", "40 min".
fn played(entry: &ServerEntry, now: Timestamp) -> String {
    match entry.activity.total_play_secs(now) {
        secs if secs < 3600 => format!("{} min", secs / 60),
        secs => format!("{} h", secs / 3600),
    }
}

/// Whether it runs well, in a word, and its colour.
fn pace(
    entry: &ServerEntry,
    phase: Phase,
    now: Timestamp,
    theme: &Theme,
) -> Option<(&'static str, Hsla)> {
    match phase {
        Phase::On if is_slow(entry, now) => Some(("Slow", theme.busy)),
        Phase::On => Some(("Smooth", theme.live)),
        _ => None,
    }
}

/// How the PC is doing: three little lines, and the way to the logs.
fn this_pc(
    shell: &Shell,
    entry: &ServerEntry,
    phase: Phase,
    now: Timestamp,
    theme: &Theme,
    cx: &Context<Shell>,
) -> Div {
    let servers = shell.servers.read(cx);
    let pc = servers.pc_usage.back().copied();
    let server = entry.usage.back().copied().flatten();
    // The world's share while it runs, the whole PC's while it doesn't.
    let running = server.is_some();
    let cpu: Vec<Option<f32>> = match running {
        true => of(&entry.usage, |usage| usage.as_ref().map(|usage| usage.cpu)),
        false => of(&servers.pc_usage, |pc| Some(pc.cpu)),
    };
    let memory: Vec<Option<f32>> = match running {
        true => of(&entry.usage, |usage| {
            usage.as_ref().map(|usage| usage.memory_mb as f32)
        }),
        false => of(&servers.pc_usage, |pc| Some(pc.memory_used_mb as f32)),
    };
    let disk = of(&servers.pc_usage, |pc| Some(pc.disk_read + pc.disk_write));
    let low_on_memory = pc.is_some_and(pc::is_low_on_memory);
    let metric =
        |id: &'static str, values: Vec<Option<f32>>, least: f32, now: String, hot: bool| {
            let top = values.iter().flatten().fold(least, |a, b| a.max(*b)) * 1.15;
            let chart = usage_chart::chart(
                vec![Line {
                    values,
                    color: theme.muted_foreground,
                    fill: transparent_black(),
                }],
                top,
                SHOWN,
                transparent_black(),
            );
            line(id, ROW, theme)
                .child(
                    div()
                        .w(px(76.))
                        .flex_none()
                        .text_color(theme.muted_foreground)
                        .child(id),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .max_w(px(120.))
                        .h(px(18.))
                        .child(chart),
                )
                .child(div().flex_grow(0.01))
                .child(
                    div()
                        .w(px(72.))
                        .ml_auto()
                        .flex_none()
                        .flex()
                        .justify_end()
                        .whitespace_nowrap()
                        .font_weight(FontWeight::MEDIUM)
                        .when(hot, |value| value.text_color(theme.busy))
                        .child(now),
                )
                .on_click(cx.listener(|shell, _event, window, cx| pc::open(shell, window, cx)))
        };
    let dash = || "–".to_string();
    let cpu_now = server.map(|one| one.cpu).or(pc.map(|pc| pc.cpu));
    let memory_now = server
        .map(|one| one.memory_mb)
        .or(pc.map(|pc| pc.memory_used_mb));
    div()
        .child(head(
            "This PC",
            pace(entry, phase, now, theme).map(|(word, color)| {
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .font_weight(FontWeight::MEDIUM)
                    .child(status_dot(color))
                    .child(word)
                    .into_any_element()
            }),
            cx,
        ))
        .child(metric(
            "Processor",
            cpu,
            20.,
            cpu_now.map_or_else(dash, |cpu| format!("{cpu:.0}%")),
            false,
        ))
        .child(metric(
            "Memory",
            memory,
            512.,
            memory_now.map_or_else(dash, gb),
            low_on_memory,
        ))
        .child(metric(
            "Disk",
            disk,
            256. * 1024.,
            pc.map_or_else(dash, |pc| speed(pc.disk_read + pc.disk_write)),
            false,
        ))
        .child(
            line("Logs", ROW, theme)
                .justify_between()
                .child(div().text_color(theme.muted_foreground).child("Logs"))
                .child(
                    Icon::new(IconName::Right)
                        .size(px(14.))
                        .color(theme.muted_foreground),
                )
                .on_click(cx.listener(|shell, _event, _window, cx| shell.show(Page::Console, cx))),
        )
}

fn of<T>(readings: &VecDeque<T>, value: fn(&T) -> Option<f32>) -> Vec<Option<f32>> {
    readings
        .iter()
        .skip(readings.len().saturating_sub(SHOWN))
        .map(value)
        .collect()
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
}
