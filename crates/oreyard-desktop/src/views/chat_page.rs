//! The Chat page: what everyone said in the game, with who came and left in between, and a box
//! to answer them.

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, Context, Div, Focusable, FollowMode, FontWeight, HighlightStyle, IntoElement,
    ListOffset, SharedString, StyledText, WeakEntity, Window, div, list, prelude::*, px,
};
use oreyard_core::{FeedItem, FeedKind, Timestamp};
use oreyard_ui::{Avatar, Button, Icon, IconName, Theme, fade, focus_ring};

use crate::servers::ServerEntry;
use crate::views::home::{Phase, capitalized};
use crate::views::shell::Shell;
use crate::views::{people, time, type_box};

/// Messages from one person this close together share one name and face. So do people who come
/// and go: they share one line.
const GROUP_SECS: Timestamp = 5 * 60;
/// The widest the chat gets.
const COLUMN: f32 = 720.;
/// Who's here, on the right, and the room between that and the chat.
const ASIDE: f32 = 208.;
const ASIDE_GAP: f32 = 24.;
/// The page has to be this wide for it.
const WIDE: f32 = 1000.;
const FACE: f32 = 36.;
const GAP: f32 = 12.;
/// The soft edges where messages scroll out of sight.
const SOFT_TOP: f32 = 28.;
const SOFT_BOTTOM: f32 = 16.;
/// At most this many faces before a line about who came, and on an empty page.
const FACES_ON_LINE: usize = 3;
const FACES_WHEN_EMPTY: usize = 5;

/// One row of the list.
#[derive(Debug, PartialEq)]
pub(crate) enum Row {
    /// "Today", "Yesterday", "7 Dec", where a new day starts.
    Day { time: Timestamp, words: String },
    Message {
        player: String,
        time: Timestamp,
        text: String,
        /// You said it.
        yours: bool,
        /// The first of a group: shows the face, the name and the time.
        first: bool,
    },
    /// People came or left. Those who did so shortly after each other share a line.
    Passing {
        time: Timestamp,
        people: Vec<(String, What)>,
    },
}

/// What somebody did, after everything they did within one line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum What {
    Came,
    CameFirst,
    CameBack,
    /// Came and left again.
    LookedIn,
    Left,
}

/// What the list is showing, to tell what's new in it.
#[derive(Clone)]
pub(crate) struct Shown {
    server: String,
    rows: Rc<Vec<Row>>,
    /// The time of the newest message that's been seen.
    seen: Option<Timestamp>,
}

pub fn render(
    shell: &mut Shell,
    width: f32,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> impl IntoElement + use<> {
    let theme = *Theme::of(cx);
    let Some(name) = shell.selected_name(cx) else {
        return div();
    };
    let servers = shell.servers.read(cx);
    let Some(entry) = servers.entry(&name) else {
        return div();
    };
    let owner = servers.owner();
    let wide = width >= WIDE;
    // The chat stays in the middle, whether somebody's here or not: nothing moves when a
    // friend comes.
    let column = match wide {
        true => COLUMN.min(width - 2. * (ASIDE + ASIDE_GAP)),
        false => COLUMN.min(width),
    };
    let mut feed: Vec<&FeedItem> = entry.activity.feed_since(0).collect();
    feed.reverse();
    let rows = Rc::new(rows(&feed, owner));
    let nobody = entry.activity.online().is_empty();
    let phase = Phase::of(entry);
    let can_send = phase == Phase::On && !nobody;
    let here = wide.then(|| here(entry, owner, &theme, cx));
    let empty = rows
        .is_empty()
        .then(|| empty(entry, owner, can_send, &theme));
    let closed = match () {
        _ if phase != Phase::On => Some(type_box::asleep(entry, &shell.servers, &theme)),
        _ if nobody => Some(type_box::closed("Nobody's here", None, &theme)),
        _ => None,
    };

    let new_below = keep_up(shell, name, rows.clone());
    let messages = match empty {
        Some(empty) => empty.into_any_element(),
        None => {
            let owner = shell.servers.read(cx).owner().map(str::to_string);
            let this = cx.entity().downgrade();
            let last = rows.len().saturating_sub(1);
            let list = list(shell.chat_list.clone(), move |index, _window, cx| {
                let theme = Theme::of(cx);
                let Some(row) = rows.get(index) else {
                    return div().into_any_element();
                };
                let row = match row {
                    Row::Day { words, .. } => day(words, theme),
                    Row::Message { yours: true, .. } => yours(row, theme),
                    Row::Message { .. } => theirs(row, index, &this, theme),
                    Row::Passing { time, people } => {
                        passing(*time, people, owner.as_deref(), theme)
                    }
                };
                // As wide as the page, so the wheel works beside the messages too.
                div()
                    .w_full()
                    .flex()
                    .justify_center()
                    .when(index == 0, |line| line.pt(px(SOFT_TOP)))
                    .when(index == last, |line| line.pb(px(SOFT_BOTTOM)))
                    .child(row.w(px(column)))
                    .into_any_element()
            })
            .size_full();
            div()
                .size_full()
                .fade_edges(px(SOFT_TOP), px(SOFT_BOTTOM))
                .child(list)
                .into_any_element()
        }
    };
    let jump = new_below.then(|| {
        fade(
            "new-messages",
            div()
                .absolute()
                .bottom_2()
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    div().rounded(theme.radius_inner).shadow_lg().child(
                        Button::new("new-messages", "New messages")
                            .icon(IconName::Down)
                            .small()
                            .on_click(cx.listener(|shell, _event, window, cx| {
                                shell.chat_list.set_follow_mode(FollowMode::Tail);
                                // Back to the box, to answer.
                                window.focus(&shell.chat.read(cx).focus_handle(cx), cx);
                                cx.notify();
                            })),
                    ),
                ),
        )
    });
    let field = match closed {
        Some(closed) => closed,
        None => {
            type_box::take_keyboard("chat", &shell.chat, &shell.dialog_focus, window, cx);
            type_box::open(&shell.chat, (IconName::Send, "Send"), window, cx)
        }
    };

    div()
        .relative()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .items_center()
        .gap_1()
        .child(
            div()
                .relative()
                .w_full()
                .flex_1()
                .min_h_0()
                .child(messages)
                .children(jump),
        )
        .child(div().w(px(column)).flex_none().child(field))
        .children(here)
}

impl Row {
    fn time(&self) -> Timestamp {
        match self {
            Row::Day { time, .. } | Row::Message { time, .. } | Row::Passing { time, .. } => *time,
        }
    }
}

/// Tells the list what it shows now. While you're at the newest message it follows new ones;
/// while you're reading older ones it stays where it is. Gives back whether there are new
/// ones below then.
fn keep_up(shell: &mut Shell, server: String, rows: Rc<Vec<Row>>) -> bool {
    let list = &shell.chat_list;
    let newest = rows.iter().rev().find_map(|row| match row {
        Row::Message {
            time, yours: false, ..
        } => Some(*time),
        _ => None,
    });
    let mut seen = newest;
    match &shell.chat_shown {
        Some(old) if old.server == server => {
            if old.rows != rows {
                let said_it = matches!(rows.last(), Some(Row::Message { yours: true, .. }))
                    && old.rows.last() != rows.last();
                let place = match list.is_following_tail() || said_it {
                    true => None,
                    false => same_place(&old.rows, &rows, list.logical_scroll_top()),
                };
                list.reset(rows.len());
                match place {
                    Some(place) => list.scroll_to(place),
                    None => list.set_follow_mode(FollowMode::Tail),
                }
            }
            if !list.is_following_tail() {
                seen = old.seen;
            }
        }
        _ => {
            list.reset(rows.len());
            list.set_follow_mode(FollowMode::Tail);
        }
    }
    shell.chat_shown = Some(Shown { server, rows, seen });
    newest > seen
}

/// Where what's at the top of the old rows is in the new ones. `None` when it's gone.
fn same_place(old: &[Row], new: &[Row], top: ListOffset) -> Option<ListOffset> {
    let row = old.get(top.item_ix)?;
    let item_ix = new
        .iter()
        .position(|new| new == row)
        .or_else(|| new.iter().position(|new| new.time() >= row.time()))?;
    Some(ListOffset { item_ix, ..top })
}

/// The rows for a feed, oldest first. `owner`: you.
fn rows(feed: &[&FeedItem], owner: Option<&str>) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    let mut day = String::new();
    // When somebody last came or left, while the next one could still share the line.
    let mut passed_at: Timestamp = 0;
    // The last message, while the next could still join its group.
    let mut last: Option<(&str, Timestamp)> = None;
    for item in feed {
        let item_day = time::day(item.time);
        if item_day != day {
            rows.push(Row::Day {
                time: item.time,
                words: item_day.clone(),
            });
            day = item_day;
            last = None;
        }
        let did = match &item.kind {
            FeedKind::Chat(text) => {
                let first = !last.is_some_and(|(player, time)| {
                    player == item.player && item.time - time <= GROUP_SECS
                });
                rows.push(Row::Message {
                    player: item.player.clone(),
                    time: item.time,
                    text: text.clone(),
                    yours: is_owner(&item.player, owner),
                    first,
                });
                last = Some((&item.player, item.time));
                continue;
            }
            FeedKind::Joined => What::Came,
            FeedKind::FirstJoin => What::CameFirst,
            FeedKind::Left => What::Left,
        };
        last = None;
        match rows.last_mut() {
            Some(Row::Passing { people, .. }) if item.time - passed_at <= GROUP_SECS => {
                match people.iter_mut().find(|(player, _)| *player == item.player) {
                    Some((_, what)) => *what = what.then(did),
                    None => people.push((item.player.clone(), did)),
                }
            }
            _ => rows.push(Row::Passing {
                time: item.time,
                people: vec![(item.player.clone(), did)],
            }),
        }
        passed_at = item.time;
    }
    rows
}

fn is_owner(player: &str, owner: Option<&str>) -> bool {
    owner.is_some_and(|owner| owner.eq_ignore_ascii_case(player))
}

impl What {
    /// What it comes to when they did this, and then that.
    fn then(self, next: What) -> What {
        match (self, next) {
            // Their first visit is the news, however long they stayed.
            (What::CameFirst, _) | (_, What::CameFirst) => What::CameFirst,
            (What::Came | What::LookedIn, What::Left) => What::LookedIn,
            (What::Left | What::CameBack, What::Came) => What::CameBack,
            (_, next) => next,
        }
    }

    fn words(self) -> &'static str {
        match self {
            What::Came => "came",
            What::CameFirst => "came for the first time",
            What::CameBack => "came back",
            What::LookedIn => "stopped by",
            What::Left => "left",
        }
    }
}

/// You before everyone else.
fn you_first(people: &[(String, What)], owner: Option<&str>) -> Vec<(String, What)> {
    let mut people = people.to_vec();
    people.sort_by_key(|(player, _)| !is_owner(player, owner));
    people
}

/// "Riya, Kabir and Zara came, Meera left", and where the names are in it.
fn passing_words(people: &[(String, What)], owner: Option<&str>) -> (String, Vec<Range<usize>>) {
    let mut did: Vec<What> = Vec::new();
    for (_, what) in people {
        if !did.contains(what) {
            did.push(*what);
        }
    }
    let mut text = String::new();
    let mut names_at = Vec::new();
    for what in did {
        let mut names: Vec<&str> = people
            .iter()
            .filter(|(_, theirs)| *theirs == what)
            .map(|(player, _)| match is_owner(player, owner) {
                true => "You",
                false => player.as_str(),
            })
            .collect();
        // Three names, or two and how many more.
        let more = match names.len() {
            ..=3 => None,
            all => Some(format!("{} more", all - 2)),
        };
        if let Some(more) = &more {
            names.truncate(2);
            names.push(more);
        }
        if !text.is_empty() {
            text.push_str(", ");
        }
        for (index, name) in names.iter().enumerate() {
            text.push_str(match index {
                0 => "",
                _ if index + 1 == names.len() => " and ",
                _ => ", ",
            });
            names_at.push(text.len()..text.len() + name.len());
            text.push_str(name);
        }
        text.push(' ');
        text.push_str(what.words());
    }
    (text, names_at)
}

fn day(words: &str, theme: &Theme) -> Div {
    quiet(theme)
        .pt_6()
        .flex()
        .justify_center()
        .font_weight(FontWeight::MEDIUM)
        .child(words.to_string())
}

/// Small grey text.
fn quiet(theme: &Theme) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(16.))
        .text_color(theme.muted_foreground)
}

/// What's said, in its box.
fn bubble(text: &str, theme: &Theme) -> Div {
    div()
        .max_w(gpui::relative(0.8))
        .px(px(13.))
        .py(px(7.))
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .text_color(theme.foreground)
        .child(text.to_string())
}

/// A message of yours: on the right, without your face.
fn yours(row: &Row, theme: &Theme) -> Div {
    let Row::Message {
        time, text, first, ..
    } = row
    else {
        return div();
    };
    div()
        .pt(px(if *first { 16. } else { 4. }))
        .flex()
        .flex_col()
        .items_end()
        .children(first.then(|| quiet(theme).pb_1().child(time::clock(*time))))
        .child(bubble(text, theme).bg(theme.secondary))
}

/// Somebody else's, with their face and name. A click on the face opens that friend.
fn theirs(row: &Row, index: usize, shell: &WeakEntity<Shell>, theme: &Theme) -> Div {
    let Row::Message {
        player,
        time,
        text,
        first,
        ..
    } = row
    else {
        return div();
    };
    let face = match first {
        true => {
            let (shell, friend) = (shell.clone(), player.clone());
            div()
                .id(("said-by", index))
                // Beside the bubble, under the name.
                .mt(px(20.))
                .size(px(FACE))
                .flex_none()
                .cursor_pointer()
                .child(Avatar::new(player, FACE))
                .on_click(move |_event, _window, cx| {
                    let _ = shell.update(cx, |shell, cx| shell.open_friend(friend.clone(), cx));
                })
                .into_any_element()
        }
        false => div().w(px(FACE)).flex_none().into_any_element(),
    };
    let name = first.then(|| {
        quiet(theme)
            .pb_1()
            .flex()
            .gap_2()
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .child(player.clone()),
            )
            .child(time::clock(*time))
    });
    div()
        .pt(px(if *first { 16. } else { 4. }))
        .flex()
        .gap(px(GAP))
        .child(face)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .items_start()
                .children(name)
                .child(bubble(text, theme).bg(theme.card)),
        )
}

/// Who came and left: one quiet line in the middle.
fn passing(time: Timestamp, people: &[(String, What)], owner: Option<&str>, theme: &Theme) -> Div {
    let people = you_first(people, owner);
    let (words, names) = passing_words(&people, owner);
    let bright = HighlightStyle {
        color: Some(theme.foreground),
        font_weight: Some(FontWeight::MEDIUM),
        ..Default::default()
    };
    let words = StyledText::new(words).with_highlights(names.into_iter().map(|at| (at, bright)));
    let faces = people
        .iter()
        .take(FACES_ON_LINE)
        .map(|(player, _)| Avatar::new(player, 20.));
    quiet(theme)
        .pt_5()
        .pb_1()
        .flex()
        .justify_center()
        .items_center()
        .gap_2()
        .child(div().flex().flex_none().gap_1().children(faces))
        .child(div().min_w_0().child(words))
        .child(div().flex_none().child(time::clock(time)))
}

/// Before anyone has said anything.
fn empty(entry: &ServerEntry, owner: Option<&str>, can_send: bool, theme: &Theme) -> Div {
    // Whoever's here, else the friends who could be.
    let mut names: Vec<String> = entry
        .activity
        .online()
        .into_iter()
        .map(|(player, _)| player)
        .collect();
    if names.is_empty() {
        names.extend(entry.friends.iter().map(|friend| friend.name.clone()));
    }
    names.retain(|name| !is_owner(name, owner));
    let picture = match people::faces(&names, 40., FACES_WHEN_EMPTY, theme) {
        Some(faces) => faces.gap_2().into_any_element(),
        None => Icon::new(IconName::Chat)
            .size(px(24.))
            .color(theme.muted_foreground)
            .into_any_element(),
    };
    let words = match can_send {
        true => "Say hi",
        false => "Nothing said yet",
    };
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_4()
        .child(picture)
        .child(
            div()
                .text_size(px(16.))
                .line_height(px(24.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(words),
        )
}

/// Who's here, and how long: a column on the right.
fn here(
    entry: &ServerEntry,
    owner: Option<&str>,
    theme: &Theme,
    cx: &Context<Shell>,
) -> impl IntoElement + use<> {
    let now = time::now();
    let mut friends = entry.activity.online();
    friends.retain(|(player, _)| !is_owner(player, owner));
    friends.sort_by(|a, b| (a.1, &a.0).cmp(&(b.1, &b.0)));
    let wash = theme.hover;
    let rows: Vec<AnyElement> = friends
        .into_iter()
        .map(|(player, since)| {
            let ring = focus_ring(theme);
            let friend = player.clone();
            div()
                .id(SharedString::from(format!("here-{player}")))
                .h(px(48.))
                .flex_none()
                .px_2()
                .flex()
                .items_center()
                .gap_3()
                .rounded(theme.radius_small)
                .cursor_pointer()
                .tab_index(0)
                .hover(move |style| style.bg(wash))
                .focus_visible(move |style| style.shadow(ring))
                .child(Avatar::new(&player, 32.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .child(player.clone()),
                        )
                        .child(quiet(theme).child(capitalized(&time::playing_for(now - since)))),
                )
                .on_click(cx.listener(move |shell, _event, _window, cx| {
                    shell.open_friend(friend.clone(), cx);
                }))
                .into_any_element()
        })
        .collect();
    let some = !rows.is_empty();
    div()
        .id("here")
        .absolute()
        .top_0()
        .right(px(-8.))
        .bottom(px(type_box::HEIGHT))
        .w(px(ASIDE + 16.))
        .p_2()
        .pt_6()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .children(some.then(|| quiet(theme).px_2().pb_2().child("Here now")))
        .children(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    const YOU: Option<&str> = Some("Surani");

    fn item(player: &str, time: Timestamp, kind: FeedKind) -> FeedItem {
        FeedItem {
            time,
            player: player.into(),
            kind,
        }
    }

    fn chat(player: &str, time: Timestamp, text: &str) -> FeedItem {
        item(player, time, FeedKind::Chat(text.into()))
    }

    /// Noon today, so that no test runs into midnight.
    fn noon() -> Timestamp {
        time::start_of_today() + 12 * 3600
    }

    fn rows_of(feed: &[FeedItem]) -> Vec<Row> {
        let refs: Vec<&FeedItem> = feed.iter().collect();
        rows(&refs, YOU)
    }

    fn firsts(rows: &[Row]) -> Vec<bool> {
        rows.iter()
            .filter_map(|row| match row {
                Row::Message { first, .. } => Some(*first),
                _ => None,
            })
            .collect()
    }

    /// The lines about who came and left.
    fn passed(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .filter_map(|row| match row {
                Row::Passing { people, .. } => Some(passing_words(&you_first(people, YOU), YOU).0),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn messages_close_together_share_a_name() {
        let now = noon();
        let rows = rows_of(&[
            chat("Riya", now - 600, "hi"),
            chat("Riya", now - 590, "anyone?"),
            chat("Kabir", now - 580, "here"),
            chat("Riya", now - 570, "cool"),
            // Long after: a new group, even from the same person.
            chat("Riya", now - 10, "back"),
        ]);
        assert!(matches!(&rows[0], Row::Day { words, .. } if words == "Today"));
        assert_eq!(firsts(&rows), [true, false, true, true, true]);
    }

    #[test]
    fn a_join_ends_a_group() {
        let now = noon();
        let rows = rows_of(&[
            chat("Riya", now - 60, "hi"),
            item("Kabir", now - 50, FeedKind::FirstJoin),
            chat("Riya", now - 40, "welcome!"),
        ]);
        assert_eq!(passed(&rows), ["Kabir came for the first time"]);
        assert_eq!(firsts(&rows), [true, true]);
    }

    #[test]
    fn your_own_messages_are_yours() {
        let rows = rows_of(&[chat("surani", noon(), "hi"), chat("Riya", noon(), "hi")]);
        let yours: Vec<bool> = rows
            .iter()
            .filter_map(|row| match row {
                Row::Message { yours, .. } => Some(*yours),
                _ => None,
            })
            .collect();
        assert_eq!(yours, [true, false]);
    }

    #[test]
    fn coming_and_going_share_a_line() {
        let now = noon();
        let rows = rows_of(&[
            item("Riya", now, FeedKind::Joined),
            item("Kabir", now + 60, FeedKind::Joined),
            item("Surani", now + 120, FeedKind::Joined),
            item("Meera", now + 180, FeedKind::Left),
            // Longer after that: a line of its own.
            item("Riya", now + 600, FeedKind::Left),
        ]);
        assert_eq!(
            passed(&rows),
            ["You, Riya and Kabir came, Meera left", "Riya left"]
        );
    }

    #[test]
    fn one_line_says_what_it_came_to() {
        let now = noon();
        let rows = rows_of(&[
            item("Riya", now, FeedKind::Joined),
            item("Riya", now + 10, FeedKind::Left),
            item("Kabir", now + 20, FeedKind::Left),
            item("Kabir", now + 30, FeedKind::Joined),
            item("Zara", now + 40, FeedKind::FirstJoin),
            item("Zara", now + 50, FeedKind::Left),
        ]);
        assert_eq!(
            passed(&rows),
            ["Riya stopped by, Kabir came back, Zara came for the first time"]
        );
    }

    #[test]
    fn many_names_are_counted() {
        let people: Vec<(String, What)> = ["Riya", "Kabir", "Zara", "Meera", "Dev"]
            .map(|name| (name.to_string(), What::Came))
            .into();
        let (words, names) = passing_words(&people, YOU);
        assert_eq!(words, "Riya, Kabir and 3 more came");
        let names: Vec<&str> = names.into_iter().map(|at| &words[at]).collect();
        assert_eq!(names, ["Riya", "Kabir", "3 more"]);
    }

    #[test]
    fn reading_older_messages_keeps_the_place() {
        let now = noon();
        let mut feed = vec![
            chat("Riya", now, "one"),
            chat("Kabir", now + 10, "two"),
            chat("Riya", now + 20, "three"),
        ];
        let old = rows_of(&feed);
        // The oldest one is forgotten when there are too many.
        feed.remove(0);
        feed.push(chat("Kabir", now + 30, "four"));
        let new = rows_of(&feed);
        let top = ListOffset {
            item_ix: 2,
            offset_in_item: px(5.),
        };
        let place = same_place(&old, &new, top).expect("it's still there");
        assert_eq!((place.item_ix, place.offset_in_item), (1, px(5.)));
    }
}
