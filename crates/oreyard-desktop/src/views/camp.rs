//! The people on the land: everyone who's on stands round the fire, with what they just said
//! over their heads. Your own head has the box to say something in.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, App, Context, Div, ElementId, FontWeight, SharedString,
    SpringAnimation, Window, div, ease_out_quint, prelude::*, px,
};
use oreyard_core::{FeedKind, FriendChange, Timestamp, TurnedAway};
use oreyard_ui::{GLIDE, Icon, IconName, NEAR, Sky, Theme, focus_ring, tip};

use crate::servers::ServerEntry;
use crate::views::frame::Room;
use crate::views::land::{Painted, SHORT, TALL, little_person};
use crate::views::shell::{Page, Shell};
use crate::views::time;

/// Where friends stand, in pixels from the fire, the best places first.
pub const PLACES: [f32; 6] = [-104., -220., 220., 340., -336., 456.];
/// Where you stand.
pub const YOURS: f32 = 104.;
/// The same on the strip over the other pages.
const SMALL_PLACES: [f32; 7] = [-38., -76., 76., 114., -114., 152., -152.];
const YOURS_SMALL: f32 = 38.;
/// The room somebody needs: their name mustn't touch the next one's.
const EACH: f32 = 116.;
/// How long what somebody said stays over their head, and over how many heads at most.
const SAID_FOR: i64 = 2 * 60;
const SPEAKERS: usize = 2;
/// The longest a bubble gets, in letters.
const LETTERS: usize = 26;
/// How wide the box to say something in is.
const SAY: f32 = 208.;
/// Somebody who joined this many seconds ago is just arriving.
const ARRIVING: i64 = 3;

/// Somebody who's on.
pub struct Here {
    name: String,
    since: Timestamp,
    you: bool,
    first_time: bool,
    said: Option<(Timestamp, String)>,
}

/// Everyone who's on: you first, then whoever came first.
pub fn everyone(entry: &ServerEntry, owner: Option<&str>, now: Timestamp) -> Vec<Here> {
    let is_owner = |name: &str| owner.is_some_and(|owner| owner.eq_ignore_ascii_case(name));
    let today = time::start_of_today();
    // The feed comes newest first, so the first thing found is the last thing they said.
    let mut speaking: Vec<(&str, Timestamp, &str)> = Vec::new();
    for item in entry.activity.feed_since(now - SAID_FOR) {
        if let FeedKind::Chat(text) = &item.kind
            && speaking.len() < SPEAKERS
            && !is_owner(&item.player)
            && !speaking.iter().any(|(name, ..)| *name == item.player)
        {
            speaking.push((&item.player, item.time, text));
        }
    }
    let mut here: Vec<Here> = entry
        .activity
        .online()
        .into_iter()
        .map(|(name, since)| Here {
            you: is_owner(&name),
            first_time: entry
                .activity
                .feed_since(today)
                .any(|item| item.kind == FeedKind::FirstJoin && item.player == name),
            said: speaking
                .iter()
                .find(|(speaker, ..)| *speaker == name)
                .map(|(_, time, text)| (*time, (*text).to_string())),
            name,
            since,
        })
        .collect();
    here.sort_by(|a, b| (!a.you, a.since, &a.name).cmp(&(!b.you, b.since, &b.name)));
    here
}

/// How many of them are friends, and the first one's name.
pub fn friends(here: &[Here]) -> (usize, Option<&str>) {
    let mut friends = here
        .iter()
        .filter(|one| !one.you)
        .map(|one| one.name.as_str());
    let first = friends.next();
    (usize::from(first.is_some()) + friends.count(), first)
}

/// Where the friends stand in this much room, and how many don't fit.
pub fn places(friends: usize, all: &[f32], left: f32, right: f32) -> (Vec<f32>, usize) {
    let fitting = all.iter().copied().filter(|at| (left..=right).contains(at));
    let places: Vec<f32> = fitting.take(friends).collect();
    let rest = friends - places.len();
    (places, rest)
}

/// A bubble with words: about how wide it is.
fn bubble_width(letters: usize) -> f32 {
    letters as f32 * 7.6 + 28.
}

/// How high each bubble hangs, so that none lies on another: 0 is right over the head. Each is
/// where it is and how wide; the first ones get to hang low.
fn levels(bubbles: &[(f32, f32)]) -> Vec<usize> {
    let mut levels: Vec<usize> = Vec::new();
    for (index, (at, width)) in bubbles.iter().enumerate() {
        let level = (0..)
            .find(|level| {
                bubbles[..index]
                    .iter()
                    .zip(&levels)
                    .filter(|(_, other)| *other == level)
                    .all(|((other_at, other_width), _)| {
                        (at - other_at).abs() > (width + other_width) / 2. + 8.
                    })
            })
            .expect("there is always a higher place");
        levels.push(level);
    }
    levels
}

/// The people on Home. `height` is the panel's; they stand on the grass from its bottom edge.
#[allow(clippy::too_many_arguments)]
pub fn on_home(
    shell: &Shell,
    painted: &Painted,
    name: &str,
    here: &[Here],
    can_say: bool,
    room: &Room,
    sky: &Sky,
    window: &Window,
    cx: &mut Context<Shell>,
) -> Vec<AnyElement> {
    let now = time::now();
    let fire = painted.fire();
    let knocking = gate_visitor(shell, name, room, cx);
    let gate_at = (fire + 530.).min(room.width - 74.);
    let left = 70. - fire;
    let right = match &knocking {
        Some(_) => gate_at - EACH - fire,
        None => room.width - 70. - fire,
    };
    let you = here.iter().find(|one| one.you);
    let friends: Vec<&Here> = here.iter().filter(|one| !one.you).collect();
    let (places, rest) = places(friends.len(), &PLACES, left, right);

    // Your own box comes first, then whoever spoke last.
    let mut spoken: Vec<(usize, &(Timestamp, String))> = friends[..places.len()]
        .iter()
        .enumerate()
        .filter_map(|(index, one)| one.said.as_ref().map(|said| (index, said)))
        .collect();
    spoken.sort_by_key(|(_, (time, _))| std::cmp::Reverse(*time));
    let mut bubbles = vec![(YOURS, if can_say { SAY } else { 0. })];
    bubbles.extend(spoken.iter().map(|(index, (_, text))| {
        (
            places[*index],
            bubble_width(text.chars().count().min(LETTERS)),
        )
    }));
    let levels = levels(&bubbles);

    let mut people = Vec::new();
    let standing = |at: f32, id: String, column: Div| -> AnyElement {
        // From the middle of the person; when somebody leaves, the others close up.
        let grass = room.height - painted.ground(fire + at);
        div()
            .absolute()
            .bottom(px(grass))
            .w(px(240.))
            .child(column.w_full().flex().flex_col().items_center())
            .with_spring(
                ElementId::from(SharedString::from(id)),
                SpringAnimation::new(GLIDE).to(at).with_epsilon(NEAR),
                move |person, at: f32| person.left(px(fire + at - 120.)),
            )
            .into_any_element()
    };
    for (index, (one, at)) in friends.iter().zip(&places).enumerate() {
        let spoke = spoken.iter().position(|(speaker, _)| *speaker == index);
        let bubble = spoke.map(|spoke| {
            let (time, text) = spoken[spoke].1;
            bubble(&one.name, *time, text, levels[spoke + 1], sky, cx)
        });
        let more = (rest > 0 && index + 1 == places.len()).then(|| {
            tag(sky)
                .id("more-friends")
                .cursor_pointer()
                .child(format!("+{rest}"))
                .on_click(cx.listener(|shell, _event, _window, cx| shell.show(Page::Friends, cx)))
        });
        let names = div()
            .flex()
            .gap_1()
            .child(name_tag(&one.name, one.first_time, sky))
            .children(more);
        let lit = if *at < 0. { 1 } else { -1 };
        let figure = figure(one, TALL, lit, now, window, cx);
        people.push(standing(
            *at,
            format!("here-{}", one.name),
            div()
                .children(bubble)
                .child(names)
                .child(div().h(px(6.)))
                .child(figure),
        ));
    }
    let box_to_say = can_say.then(|| say(shell, sky, window, cx));
    match you {
        Some(you) => {
            let figure = figure(you, TALL, -1, now, window, cx);
            people.push(standing(
                YOURS,
                "here-you".into(),
                div()
                    .children(box_to_say)
                    .child(tag(sky).child("You"))
                    .child(div().h(px(6.)))
                    .child(figure),
            ));
        }
        // Not in the game yourself: the box alone.
        None => people.extend(box_to_say.map(|say| {
            standing(
                YOURS,
                "here-box".into(),
                div().child(say).child(div().h(px(TALL - 24.))),
            )
        })),
    }
    if let Some((player, why)) = knocking {
        people.push(at_the_gate(
            shell, painted, name, &player, why, gate_at, room, sky, window, cx,
        ));
    }
    people
}

/// Everyone, small, round the fire in the strip over a page.
pub fn on_the_strip(
    painted: &Painted,
    here: &[Here],
    width: f32,
    window: &Window,
    cx: &mut Context<Shell>,
) -> Vec<AnyElement> {
    let now = time::now();
    let fire = painted.fire();
    let friends: Vec<&Here> = here.iter().filter(|one| !one.you).collect();
    let (places, _) = places(friends.len(), &SMALL_PLACES, 24. - fire, width - 24. - fire);
    let you = here.iter().find(|one| one.you);
    let all = friends
        .into_iter()
        .zip(places)
        .chain(you.map(|you| (you, YOURS_SMALL)));
    all.map(|(one, at)| {
        div()
            .absolute()
            .left(px(fire + at - SHORT / 4.))
            .top(px(painted.ground(fire + at) - SHORT))
            .child(figure(
                one,
                SHORT,
                if at < 0. { 1 } else { -1 },
                now,
                window,
                cx,
            ))
            .into_any_element()
    })
    .collect()
}

/// Somebody's body. Clicking it opens what there is to know about them.
fn figure(
    one: &Here,
    tall: f32,
    lit: i8,
    now: Timestamp,
    window: &Window,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let name = one.name.clone();
    let on_for = now - one.since;
    let about = match on_for < 60 {
        true => format!("{name} · just came"),
        false => format!("{name} · {}", time::duration(on_for)),
    };
    let ring = focus_ring(Theme::of(cx));
    let person = little_person(&one.name, tall, lit, window, cx)
        .id(SharedString::from(format!("person-{name}")))
        .cursor_pointer()
        .rounded(px(6.))
        .tab_index(0)
        .focus_visible(move |style| style.shadow(ring))
        .tooltip(tip(about))
        .on_click(cx.listener(move |shell, _event, _window, cx| {
            shell.open_friend(name.clone(), cx);
        }));
    match on_for < ARRIVING && tall == TALL {
        // Drops down onto the grass, once.
        true => person
            .with_animation(
                ElementId::from(SharedString::from(format!(
                    "drop-{}-{}",
                    one.name, one.since
                ))),
                Animation::new(Duration::from_millis(360)).with_easing(landing),
                |person, t| {
                    person
                        .opacity((t * 3.).min(1.))
                        .relative()
                        .top(px(-28. * (1. - t)))
                },
            )
            .into_any_element(),
        false => person.into_any_element(),
    }
}

/// Falls faster and faster, and bounces a little. Goes from 0 (in the air) to 1 (landed).
pub fn landing(t: f32) -> f32 {
    match t < 0.7 {
        true => (t / 0.7).powi(2),
        false => {
            let bounce = (t - 0.7) / 0.3;
            1. - 0.5 * bounce * (1. - bounce)
        }
    }
}

/// The chip over somebody's head.
pub fn tag(sky: &Sky) -> Div {
    div()
        .h(px(24.))
        .px(px(9.))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.))
        .rounded(px(8.))
        .bg(sky.tag)
        .text_color(sky.tag_foreground)
        .text_size(px(12.))
        .line_height(px(16.))
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
}

pub fn name_tag(name: &str, first_time: bool, sky: &Sky) -> Div {
    tag(sky)
        .max_w(px(EACH - 4.))
        .child(div().min_w_0().truncate().child(name.to_string()))
        .when(first_time, |tag| {
            tag.child(
                div()
                    .id(SharedString::from(format!("first-{name}")))
                    .flex_none()
                    .tooltip(tip("First time"))
                    .child(Icon::new(IconName::Star).size(px(12.))),
            )
        })
}

/// Something over a head, with a little tail of two blocks.
pub fn over_head(body: impl IntoElement, color: gpui::Hsla, level: usize) -> Div {
    div()
        .mb(px(4. + level as f32 * 44.))
        .flex()
        .flex_col()
        .items_center()
        .child(body)
        .child(div().w(px(12.)).h(px(4.)).bg(color))
        .child(div().w(px(6.)).h(px(4.)).bg(color))
}

/// What somebody said. Clicking it opens the chat.
fn bubble(
    name: &str,
    time: Timestamp,
    text: &str,
    level: usize,
    sky: &Sky,
    cx: &Context<Shell>,
) -> impl IntoElement + use<> {
    let short = match text.chars().count() > LETTERS {
        true => {
            text.chars()
                .take(LETTERS - 1)
                .collect::<String>()
                .trim_end()
                .to_string()
                + "…"
        }
        false => text.to_string(),
    };
    let bubble = div()
        .id(SharedString::from(format!("said-{name}")))
        .cursor_pointer()
        .px(px(13.))
        .py_2()
        .rounded(px(13.))
        .bg(sky.bubble)
        .text_color(sky.bubble_foreground)
        .text_size(px(14.))
        .line_height(px(20.))
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .shadow_lg()
        .child(short)
        .on_click(cx.listener(|shell, _event, _window, cx| shell.show(Page::Chat, cx)));
    over_head(bubble, sky.bubble, level).with_animation(
        ElementId::from(SharedString::from(format!("bubble-{name}-{time}"))),
        Animation::new(Duration::from_millis(180)).with_easing(ease_out_quint()),
        |bubble, t| bubble.opacity(t).relative().top(px(6. * (1. - t))),
    )
}

/// The box over your own head.
fn say(shell: &Shell, sky: &Sky, window: &Window, cx: &Context<Shell>) -> impl IntoElement + use<> {
    let theme = Theme::of(cx);
    let focused = shell.say.read(cx).is_focused(window);
    let ring = focus_ring(theme);
    let field = div()
        .w(px(SAY))
        .h(px(36.))
        .pl(px(13.))
        .pr_2()
        .flex()
        .items_center()
        .gap_2()
        .rounded(px(13.))
        .bg(sky.panel)
        .text_color(sky.foreground)
        .shadow_lg()
        .when(focused, |field| field.shadow(ring))
        .child(div().flex_1().min_w_0().child(shell.say.clone()))
        .child(
            div()
                .id("say-it")
                .size(px(20.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.))
                .bg(sky.selected)
                .cursor_pointer()
                .child(
                    Icon::new(IconName::Enter)
                        .size(px(12.))
                        .color(sky.foreground),
                )
                .on_click(cx.listener(|shell, _event, _window, cx| shell.say_it(cx))),
        );
    over_head(field, sky.panel, 0)
}

/// Who stands outside, if there's room to show them.
fn gate_visitor(shell: &Shell, name: &str, room: &Room, cx: &App) -> Option<(String, TurnedAway)> {
    let entry = shell.servers.read(cx).entry(name)?;
    let visitor = entry.door.visitors().first()?;
    (!room.small()).then(|| (visitor.player.clone(), visitor.why))
}

/// Whoever tried to come in and couldn't, outside the fence.
#[allow(clippy::too_many_arguments)]
fn at_the_gate(
    shell: &Shell,
    painted: &Painted,
    name: &str,
    player: &str,
    why: TurnedAway,
    at: f32,
    room: &Room,
    sky: &Sky,
    window: &Window,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let theme = *Theme::of(cx);
    let person = little_person(player, TALL, 0, window, cx);
    let (servers, server) = (shell.servers.clone(), name.to_string());
    let (added, opened) = (player.to_string(), player.to_string());
    // Only somebody who isn't on the list can be let in with one click.
    let quick = why == TurnedAway::NotOnList;
    let button = div()
        .id("let-in")
        .h(px(20.))
        .px(px(7.))
        .mr(px(-5.))
        .flex_none()
        .rounded(px(6.))
        .cursor_pointer()
        .bg(sky.tag_foreground)
        .text_color(sky.panel)
        .font_weight(FontWeight::SEMIBOLD)
        .line_height(px(20.))
        .hover(|style| style.opacity(0.85))
        .child(if quick { "Let in" } else { "Why?" })
        .on_click(cx.listener(move |shell, _event, _window, cx| {
            // Not a click on the tag it's in, too.
            cx.stop_propagation();
            match quick {
                true => servers.update(cx, |servers, cx| {
                    servers.change_friends(&server, FriendChange::Add(added.clone()), cx);
                }),
                false => shell.open_friend(opened.clone(), cx),
            }
        }));
    let opened = player.to_string();
    let label = tag(sky)
        .id("at-the-gate")
        .max_w(px(236.))
        .cursor_pointer()
        .child(
            div()
                .size(px(7.))
                .flex_none()
                .rounded_full()
                .bg(theme.danger),
        )
        .child(div().min_w_0().truncate().child(player.to_string()))
        .child(button)
        .on_click(cx.listener(move |shell, _event, _window, cx| {
            shell.open_friend(opened.clone(), cx);
        }));
    // The tag must stay on the page; the person stands under its middle, or further right.
    div()
        .absolute()
        .right(px(room.width - at - 60.))
        .bottom(px(room.height - painted.ground(at)))
        .flex()
        .flex_col()
        .items_end()
        .child(label)
        .child(div().h(px(6.)))
        .child(person.mr(px(60. - TALL / 4.)))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friends_stand_where_there_is_room() {
        // A big window: six of eight, and two that don't fit.
        let (all, rest) = places(8, &PLACES, -600., 600.);
        assert_eq!((all.len(), rest), (6, 2));
        // A small one.
        let (few, rest) = places(3, &PLACES, -300., 330.);
        assert_eq!((few, rest), (vec![-104., -220., 220.], 0));
        assert_eq!(places(0, &PLACES, -300., 300.), (vec![], 0));
    }

    #[test]
    fn nobody_stands_on_anybody() {
        let mut all = PLACES.to_vec();
        all.push(YOURS);
        all.sort_by(f32::total_cmp);
        assert!(all.windows(2).all(|two| two[1] - two[0] >= EACH));
        // And not in the fire.
        assert!(all.iter().all(|at| at.abs() > 90.));
    }

    #[test]
    fn bubbles_never_lie_on_each_other() {
        assert_eq!(levels(&[(100., 200.), (-100., 100.)]), [0, 0]);
        // Too close to the first: one higher. Too close to both: higher still.
        assert_eq!(
            levels(&[(100., 200.), (220., 200.), (160., 200.)]),
            [0, 1, 2]
        );
    }

    #[test]
    fn landing_ends_on_the_grass() {
        assert_eq!(landing(0.), 0.);
        assert!((landing(0.7) - 1.).abs() < 0.01);
        assert!((landing(1.) - 1.).abs() < 0.01);
    }
}
