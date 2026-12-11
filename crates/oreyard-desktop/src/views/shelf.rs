//! The card at the bottom of Home, in three parts: who came today, the world's numbers, and
//! how the PC is doing (or, while the world sleeps, the last things said).

use std::collections::VecDeque;

use gpui::{
    AnyElement, Context, Div, ElementId, FontWeight, HighlightStyle, Hsla, SharedString, Stateful,
    StyledText, div, prelude::*, px, transparent_black,
};
use oreyard_core::{FeedItem, FeedKind, Timestamp};
use oreyard_ui::{Avatar, Icon, IconName, Link, Theme, focus_ring, section_label, status_dot};

use crate::servers::ServerEntry;
use crate::views::frame::Room;
use crate::views::home::{Phase, capitalized, is_slow};
use crate::views::pc::{self, gb, speed};
use crate::views::people;
use crate::views::shell::{Page, Shell};
use crate::views::usage_chart::{self, Line};
use crate::views::{status, time};

/// How many readings the little lines show: the last two minutes.
const SHOWN: usize = 60;
/// Rows in each part.
const ROWS: usize = 4;
/// The first and the last space in a part, and its title.
const AROUND: f32 = 66.;
/// The low one, with one line in each part.
const LOW: f32 = 84.;

/// How high the card is.
pub fn height(room: &Room) -> f32 {
    match room.low() || room.small() {
        true => LOW,
        false => AROUND + ROWS as f32 * row_height(room),
    }
}

fn row_height(room: &Room) -> f32 {
    if room.height < 780. { 32. } else { 36. }
}

pub fn render(
    shell: &Shell,
    entry: &ServerEntry,
    phase: Phase,
    room: &Room,
    now: Timestamp,
    cx: &Context<Shell>,
) -> Div {
    let theme = *Theme::of(cx);
    let mut feed: Vec<&FeedItem> = entry.activity.feed_since(time::start_of_today()).collect();
    // It comes newest first.
    feed.reverse();
    let card = div()
        .size_full()
        .flex()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .bg(theme.card);
    if room.low() || room.small() {
        return card
            .child(low_today(entry, &feed, &theme).flex_grow(1.))
            .child(low_world(entry, now, &theme).flex_grow(1.))
            .child(match phase.is_off() {
                true => low_backup(entry, now, &theme, cx),
                false => low_pc(entry, phase, now, &theme, cx),
            });
    }
    let row = row_height(room);
    let said = last_said(entry);
    let third = match phase.is_off() && !said.is_empty() {
        true => chat(said, row, &theme, cx),
        false => this_pc(shell, entry, phase, row, now, &theme, cx),
    };
    card.child(
        part()
            .flex_grow(1.46)
            .children(today(entry, &feed, row, now, &theme, cx)),
    )
    .child(
        part()
            .flex_grow(1.)
            .border_l_1()
            .border_color(theme.border)
            .children(world(shell, entry, row, now, &theme, cx)),
    )
    .child(
        part()
            .flex_grow(1.2)
            .border_l_1()
            .border_color(theme.border)
            .child(third),
    )
}

/// A third of the card.
fn part() -> Div {
    div()
        .flex_basis(px(0.))
        .min_w_0()
        .px_5()
        .pt(px(18.))
        .flex()
        .flex_col()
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
    row: f32,
    now: Timestamp,
    theme: &Theme,
    cx: &Context<Shell>,
) -> Vec<AnyElement> {
    let came = came_today(entry, feed);
    if came.is_empty() {
        let before = entry.activity.players_by_last_seen();
        let nobody = before.is_empty().then(|| {
            div()
                .h(px(row))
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
                person(player, "", when, row, theme, cx)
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
            person(&came.player, what, when, row, theme, cx)
        }))
        .collect()
}

/// The world's numbers: something to be proud of, and more of them the more you play.
fn world(
    shell: &Shell,
    entry: &ServerEntry,
    row: f32,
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
    let last_backup = line("last-backup", row, theme)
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
        fact(row, "Played together", played(entry, now), theme).into_any_element(),
        fact(row, "In the game", format!("Day {day}"), theme).into_any_element(),
        fact(row, "Size", size, theme).into_any_element(),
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

/// The last things said, oldest first.
fn last_said(entry: &ServerEntry) -> Vec<(&FeedItem, &str)> {
    let mut said: Vec<(&FeedItem, &str)> = entry
        .activity
        .feed_since(0)
        .filter_map(|item| match &item.kind {
            FeedKind::Chat(text) => Some((item, text.as_str())),
            _ => None,
        })
        .take(ROWS)
        .collect();
    // They came newest first.
    said.reverse();
    said
}

fn chat(said: Vec<(&FeedItem, &str)>, row: f32, theme: &Theme, cx: &Context<Shell>) -> Div {
    let lines = said.into_iter().enumerate().map(|(index, (item, text))| {
        line(("said", index), row, theme)
            .child(Avatar::new(&item.player, 24.))
            .child(div().flex_1().min_w_0().truncate().child(text.to_string()))
            .child(
                div()
                    .flex_none()
                    .text_color(theme.muted_foreground)
                    .child(time::clock(item.time)),
            )
            .on_click(cx.listener(|shell, _event, _window, cx| shell.show(Page::Chat, cx)))
    });
    div().child(head("Chat", None, cx)).children(lines)
}

/// Whether it runs well, in a word.
fn pace(entry: &ServerEntry, phase: Phase, now: Timestamp, theme: &Theme) -> Option<Div> {
    let (word, color) = match phase {
        Phase::On if is_slow(entry, now) => ("Slow", theme.busy),
        Phase::On => ("Smooth", theme.live),
        _ => return None,
    };
    Some(
        div()
            .flex()
            .items_center()
            .gap_2()
            .font_weight(FontWeight::MEDIUM)
            .child(status_dot(color))
            .child(word),
    )
}

/// How the PC is doing: three little lines, and the way to the logs.
fn this_pc(
    shell: &Shell,
    entry: &ServerEntry,
    phase: Phase,
    row: f32,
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
            line(id, row, theme)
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
            pace(entry, phase, now, theme).map(IntoElement::into_any_element),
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
            line("Logs", row, theme)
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

/// A part of the low card: what it is, over one line.
fn low(title: &'static str, body: impl IntoElement, theme: &Theme) -> Div {
    div()
        .flex_basis(px(0.))
        .flex_grow(1.)
        .min_w_0()
        .px(px(18.))
        .flex()
        .flex_col()
        .justify_center()
        .gap(px(6.))
        .child(div().text_color(theme.muted_foreground).child(title))
        .child(
            div()
                .h(px(24.))
                .flex()
                .items_center()
                .text_size(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(body),
        )
}

fn low_today(entry: &ServerEntry, feed: &[&FeedItem], theme: &Theme) -> Div {
    let came: Vec<String> = came_today(entry, feed)
        .into_iter()
        .map(|came| came.player)
        .collect();
    let (title, names) = match came.is_empty() {
        false => ("Came today", came),
        true => (
            "Last here",
            entry
                .activity
                .players_by_last_seen()
                .into_iter()
                .map(|(player, _)| player.to_string())
                .collect(),
        ),
    };
    let faces = people::faces(&names, 24., 5, theme);
    low(
        title,
        faces.unwrap_or_else(|| div().child("Nobody yet")),
        theme,
    )
}

fn low_world(entry: &ServerEntry, now: Timestamp, theme: &Theme) -> Div {
    low("Played together", played(entry, now), theme)
        .border_l_1()
        .border_color(theme.border)
}

fn low_pc(
    entry: &ServerEntry,
    phase: Phase,
    now: Timestamp,
    theme: &Theme,
    cx: &Context<Shell>,
) -> Stateful<Div> {
    let memory = entry
        .usage
        .back()
        .copied()
        .flatten()
        .map(|usage| usage.memory_mb);
    let state = pace(entry, phase, now, theme).unwrap_or_else(|| {
        div().child(match memory {
            Some(memory) => gb(memory),
            None => "–".to_string(),
        })
    });
    low_button("this-pc", low("This PC", state, theme), theme)
        .on_click(cx.listener(|shell, _event, window, cx| pc::open(shell, window, cx)))
}

/// With the world off this PC has nothing to do, so its place goes to the last backup.
fn low_backup(
    entry: &ServerEntry,
    now: Timestamp,
    theme: &Theme,
    cx: &Context<Shell>,
) -> Stateful<Div> {
    let (backup, color) = backed_up(entry, now, theme);
    let backup = div().text_color(color).child(backup);
    low_button("last-backup", low("Last backup", backup, theme), theme)
        .on_click(cx.listener(|shell, _event, _window, cx| shell.show(Page::Backups, cx)))
}

/// The last part of the low shelf, which can be pressed.
fn low_button(id: &'static str, part: Div, theme: &Theme) -> Stateful<Div> {
    let wash = theme.hover;
    let ring = focus_ring(theme);
    part.id(id)
        .border_l_1()
        .border_color(theme.border)
        .rounded_r(theme.radius)
        .cursor_pointer()
        .tab_index(0)
        .hover(move |style| style.bg(wash))
        .focus_visible(move |style| style.shadow(ring))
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
