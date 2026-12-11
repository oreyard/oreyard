//! The Chat tab: what everyone said in the game, with who joined and left in between, and a box
//! to answer them.

use std::rc::Rc;

use gpui::{AnyElement, Context, FontWeight, Hsla, IntoElement, div, list, prelude::*, px};
use oreyard_core::{FeedItem, FeedKind, Timestamp};
use oreyard_ui::{Avatar, Button, Card, Theme};

use crate::views::shell::Shell;
use crate::views::time;

/// Messages from one person this close together share one name and picture.
const GROUP_SECS: Timestamp = 5 * 60;
const AVATAR: f32 = 32.;
/// Space left and right of the rows, and between a picture and the text.
const SIDE: f32 = 16.;
const GAP: f32 = 12.;

/// One row of the list.
#[derive(Debug, PartialEq)]
enum Row {
    /// "Today", "Yesterday", "7 Dec", where a new day starts.
    Day(String),
    Message {
        player: String,
        time: Timestamp,
        text: String,
        /// The first of a group: shows the picture, name and time.
        first: bool,
    },
    /// Someone joined or left.
    Moment {
        player: String,
        time: Timestamp,
        what: &'static str,
        first_time: bool,
    },
}

/// What the list knows it's showing, to tell new messages at the end from a different list.
#[derive(Clone, PartialEq)]
pub(crate) struct Shown {
    server: String,
    rows: usize,
    first: Option<Timestamp>,
    last: Option<Timestamp>,
}

pub fn render(shell: &mut Shell, cx: &mut Context<Shell>) -> impl IntoElement + use<> {
    let theme = *Theme::of(cx);
    let Some(name) = shell.selected_name(cx) else {
        return div();
    };
    let (rows, running, anyone_on) = {
        let servers = shell.servers.read(cx);
        let Some(entry) = servers.entry(&name) else {
            return div();
        };
        let mut feed: Vec<&FeedItem> = entry.activity.feed_since(0).collect();
        feed.reverse();
        (
            rows(&feed),
            entry.can_stop(),
            !entry.activity.online().is_empty(),
        )
    };

    // Tell the list what changed: new messages at the end keep the scroll place (and it
    // follows them while at the bottom); anything else starts it over, at the newest.
    let shown = Shown {
        server: name,
        rows: rows.len(),
        first: rows.iter().find_map(Row::time),
        last: rows.iter().rev().find_map(Row::time),
    };
    match &shell.chat_shown {
        Some(old) if *old == shown => {}
        Some(old)
            if old.server == shown.server && old.first == shown.first && old.rows < shown.rows =>
        {
            shell
                .chat_list
                .splice(old.rows..old.rows, shown.rows - old.rows);
        }
        _ => shell.chat_list.reset(shown.rows),
    }
    shell.chat_shown = Some(shown);

    let can_send = running && anyone_on;
    let placeholder = if !running {
        "The server is off"
    } else if !anyone_on {
        "Nobody's on"
    } else {
        "Message everyone"
    };
    shell
        .chat
        .update(cx, |input, cx| input.set_placeholder(placeholder, cx));

    let messages = if rows.is_empty() {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_sm()
            .text_color(theme.muted_foreground)
            .child("No messages yet")
            .into_any_element()
    } else {
        let rows = Rc::new(rows);
        list(shell.chat_list.clone(), move |index, _window, cx| {
            row(&rows[index], Theme::of(cx))
        })
        .size_full()
        .into_any_element()
    };

    let input = shell.chat.clone();
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            Card::new()
                .flex_1()
                .min_h_0()
                .p_0()
                .py_2()
                .overflow_hidden()
                .child(messages),
        )
        .child(
            div()
                .flex()
                .gap_2()
                .child(div().flex_1().child(input))
                .child(
                    Button::new("send-chat", "Send")
                        .primary()
                        .disabled(!can_send)
                        .on_click(cx.listener(|shell, _event, _window, cx| shell.send_chat(cx))),
                ),
        )
}

impl Row {
    fn time(&self) -> Option<Timestamp> {
        match self {
            Row::Day(_) => None,
            Row::Message { time, .. } | Row::Moment { time, .. } => Some(*time),
        }
    }
}

/// The rows for a feed, oldest first.
fn rows(feed: &[&FeedItem]) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut day = String::new();
    // The last message, while the next could still join its group.
    let mut last: Option<(&str, Timestamp)> = None;
    for item in feed {
        let item_day = time::day(item.time);
        if item_day != day {
            rows.push(Row::Day(item_day.clone()));
            day = item_day;
            last = None;
        }
        let moment = |what, first_time| Row::Moment {
            player: item.player.clone(),
            time: item.time,
            what,
            first_time,
        };
        match &item.kind {
            FeedKind::Chat(text) => {
                let first = !last.is_some_and(|(player, time)| {
                    player == item.player && item.time - time <= GROUP_SECS
                });
                rows.push(Row::Message {
                    player: item.player.clone(),
                    time: item.time,
                    text: text.clone(),
                    first,
                });
                last = Some((&item.player, item.time));
                continue;
            }
            FeedKind::Joined => rows.push(moment("joined", false)),
            FeedKind::FirstJoin => rows.push(moment("joined for the first time", true)),
            FeedKind::Left => rows.push(moment("left", false)),
        }
        last = None;
    }
    rows
}

fn row(row: &Row, theme: &Theme) -> AnyElement {
    match row {
        Row::Day(day) => div()
            .w_full()
            .flex()
            .justify_center()
            .pt_4()
            .pb_1()
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.muted_foreground)
            .child(day.clone())
            .into_any_element(),
        Row::Message {
            player,
            time,
            text,
            first: true,
        } => div()
            .flex()
            .gap(px(GAP))
            .px(px(SIDE))
            .pt_3()
            .child(Avatar::new(player, AVATAR))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(player.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme.muted_foreground)
                                    .child(time::clock(*time)),
                            ),
                    )
                    .child(div().text_sm().child(text.clone())),
            )
            .into_any_element(),
        Row::Message { text, .. } => div()
            .pl(px(SIDE + AVATAR + GAP))
            .pr(px(SIDE))
            .pt(px(2.))
            .text_sm()
            .child(text.clone())
            .into_any_element(),
        Row::Moment {
            player,
            time,
            what,
            first_time,
        } => {
            let color: Hsla = if *first_time {
                theme.primary_hover
            } else {
                theme.muted_foreground
            };
            div()
                .flex()
                .items_center()
                .gap(px(GAP))
                .px(px(SIDE))
                .pt_2()
                .text_size(px(13.))
                .child(
                    div()
                        .w(px(AVATAR))
                        .flex_none()
                        .flex()
                        .justify_center()
                        .child(div().size(px(6.)).rounded_full().bg(color)),
                )
                .child(div().text_color(color).child(format!("{player} {what}")))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme.muted_foreground)
                        .child(time::clock(*time)),
                )
                .into_any_element()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chat(player: &str, time: Timestamp, text: &str) -> FeedItem {
        FeedItem {
            time,
            player: player.into(),
            kind: FeedKind::Chat(text.into()),
        }
    }

    fn firsts(rows: &[Row]) -> Vec<bool> {
        rows.iter()
            .filter_map(|row| match row {
                Row::Message { first, .. } => Some(*first),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn messages_close_together_share_a_name() {
        let now = time::now();
        let feed = [
            chat("Riya", now - 600, "hi"),
            chat("Riya", now - 590, "anyone?"),
            chat("Kabir", now - 580, "here"),
            chat("Riya", now - 570, "cool"),
            // Long after: a new group, even from the same person.
            chat("Riya", now - 10, "back"),
        ];
        let refs: Vec<&FeedItem> = feed.iter().collect();
        let rows = rows(&refs);
        assert_eq!(rows[0], Row::Day("Today".into()));
        assert_eq!(firsts(&rows), [true, false, true, true, true]);
    }

    #[test]
    fn a_join_ends_a_group() {
        let now = time::now();
        let feed = [
            chat("Riya", now - 60, "hi"),
            FeedItem {
                time: now - 50,
                player: "Kabir".into(),
                kind: FeedKind::FirstJoin,
            },
            chat("Riya", now - 40, "welcome!"),
        ];
        let refs: Vec<&FeedItem> = feed.iter().collect();
        let rows = rows(&refs);
        assert!(matches!(
            rows[2],
            Row::Moment {
                first_time: true,
                ..
            }
        ));
        assert_eq!(firsts(&rows), [true, true]);
    }
}
