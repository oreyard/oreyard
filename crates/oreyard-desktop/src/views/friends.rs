//! The Friends page: everyone in a list on the left, and one of them on the right. Whoever
//! stands at the gate and can't get in comes first. In a small window it's one or the other.

use gpui::{
    AnyElement, Context, Div, Focusable, FontWeight, IntoElement, SharedString, Stateful, Window,
    div, prelude::*, px, relative,
};
use oreyard_core::{FriendChange, Timestamp, TurnedAway};
use oreyard_land::Paint;
use oreyard_ui::{
    Avatar, Button, Icon, IconName, Switch, Theme, fade, focus_ring, status_dot, tip,
};

use crate::door::Visitor;
use crate::servers::ServerEntry;
use crate::views::home::capitalized;
use crate::views::join_check::{self, JoinCheck, Who};
use crate::views::land::{self, Painted, Scene, TALL, View, Wanted, little_person};
use crate::views::shell::{Confirm, Copied, Page, Shell};
use crate::views::{camp, settings, time};

/// From this page width on, the list and the person are next to each other.
const SIDE_BY_SIDE: f32 = 740.;
/// From this width on, the list gets its full width.
const ROOMY: f32 = 1100.;
/// The space between boxes.
const GAP: f32 = 16.;
/// How high the line over the page is that says everyone can join.
const OPEN_LINE: f32 = 56.;
/// A page lower than this makes the rows of the list lower.
const LOW: f32 = 560.;
/// How high a picture is at least, and at most.
const PICTURE: (f32, f32) = (136., 400.);
/// From this height on, somebody in a picture is half again as tall.
const HIGH_PICTURE: f32 = 190.;
/// How much of a friend's picture lies under the grass.
const UNDER: f32 = 33.;
/// How many days the chart shows.
const DAYS: u64 = 7;
/// A chart is at least this high: two minutes shouldn't look like a whole evening.
const LEAST_AT_TOP: u64 = 30 * 60;

/// Someone in the list.
#[derive(Clone)]
struct Person {
    name: String,
    /// The owner of this Oreyard.
    you: bool,
    admin: bool,
    /// On the friends list. Without one (or before it was turned on), others can play too.
    friend: bool,
    /// On their way onto the list: shown at once, until the world confirms it.
    adding: bool,
    /// They've been in this world before.
    came: bool,
    playing_since: Option<Timestamp>,
    /// They tried to join and couldn't.
    turned_away: Option<Visitor>,
}

impl Person {
    fn new(name: &str) -> Person {
        Person {
            name: name.to_string(),
            you: false,
            admin: false,
            friend: false,
            adding: false,
            came: false,
            playing_since: None,
            turned_away: None,
        }
    }
}

/// Everyone to show: who's at the gate first, then who's playing, you before the others, then
/// who's new, then by name.
fn people(entry: &ServerEntry, owner: Option<&str>) -> Vec<Person> {
    let mut people: Vec<Person> = entry
        .friends
        .iter()
        .map(|friend| Person {
            admin: friend.admin,
            friend: true,
            ..Person::new(&friend.name)
        })
        .collect();
    for (player, since) in entry.activity.online() {
        find_or_add(&mut people, &player).playing_since = Some(since);
    }
    for visitor in entry.door.visitors() {
        find_or_add(&mut people, &visitor.player).turned_away = Some(visitor.clone());
    }
    for player in &entry.adding {
        find_or_add(&mut people, player).adding = true;
    }
    for person in &mut people {
        person.you = owner.is_some_and(|owner| owner.eq_ignore_ascii_case(&person.name));
        person.came = entry.activity.player(&person.name).is_some();
    }
    people.sort_by_key(|person| {
        (
            // Whoever can't get in first, the latest at the top.
            std::cmp::Reverse(person.turned_away.as_ref().map(|visitor| visitor.last)),
            person.playing_since.is_none(),
            !person.you,
            !person.adding,
            person.came,
            person.name.to_lowercase(),
        )
    });
    people
}

/// Is there something to show about this person?
pub fn shows(entry: &ServerEntry, name: &str) -> bool {
    people(entry, None)
        .iter()
        .any(|person| person.name.eq_ignore_ascii_case(name))
}

/// The person with this name, put into the list if they aren't there yet.
fn find_or_add<'a>(people: &'a mut Vec<Person>, name: &str) -> &'a mut Person {
    let index = people
        .iter()
        .position(|person| person.name.eq_ignore_ascii_case(name));
    let index = index.unwrap_or_else(|| {
        people.push(Person::new(name));
        people.len() - 1
    });
    &mut people[index]
}

/// Why someone couldn't join, in a few words.
fn reason(why: TurnedAway) -> &'static str {
    match why {
        TurnedAway::NotOnList => "Not on your list",
        TurnedAway::NotVerified | TurnedAway::GaveUp => "Account not verified",
        TurnedAway::Banned => "Banned",
        TurnedAway::Full => "Your world is full",
    }
}

/// "At 18:42", "3 tries, last at 18:42".
fn tries(visitor: &Visitor) -> String {
    let last = time::clock(visitor.last);
    match visitor.times {
        1 => format!("At {last}"),
        times => format!("{times} tries, last at {last}"),
    }
}

/// How somebody's doing, for the list: "48 min", "Yesterday".
fn about(person: &Person, entry: &ServerEntry, now: Timestamp) -> String {
    match (person.playing_since, entry.activity.player(&person.name)) {
        _ if person.adding => "Adding…".into(),
        (Some(since), _) => time::duration(now - since),
        (None, Some(record)) => capitalized(&time::ago_short(record.last_seen, now)),
        (None, None) => "Not here yet".into(),
    }
}

/// The same in a sentence, for their own page.
fn status(person: &Person, entry: &ServerEntry, now: Timestamp) -> String {
    match (person.playing_since, entry.activity.player(&person.name)) {
        _ if person.adding => "Adding…".into(),
        (Some(since), _) if now - since < 60 => "Just came".into(),
        (Some(since), _) => format!("Here for {}", time::duration(now - since)),
        (None, Some(record)) => format!("Last here {}", time::ago(record.last_seen, now)),
        (None, None) => "Not here yet".into(),
    }
}

/// What's next to the list.
enum Show {
    /// Only the list, in a small window.
    Nothing,
    /// "Friend can't join?".
    Check,
    Person(Person),
}

/// `width` and `height`: how much room the page has.
pub fn render(
    shell: &mut Shell,
    width: f32,
    height: f32,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let theme = *Theme::of(cx);
    let Some(name) = shell.selected_name(cx) else {
        return div().into_any_element();
    };
    let at_the_gate = |entry: &ServerEntry| !entry.door.visitors().is_empty();
    if shell.join_check.is_some() || shell.servers.read(cx).entry(&name).is_some_and(at_the_gate) {
        shell
            .servers
            .update(cx, |servers, cx| servers.try_reach(&name, cx));
    }

    let servers = shell.servers.read(cx);
    let Some(entry) = servers.entry(&name) else {
        return div().into_any_element();
    };
    let people = people(entry, servers.owner());
    let owner = servers.owner().map(str::to_string);
    let paint = land::paint_for(entry, &theme);
    let open = !entry.whitelist_on;
    let height = if open {
        height - OPEN_LINE - GAP
    } else {
        height
    };
    let alone = people
        .iter()
        .all(|person| person.adding || person.you && person.turned_away.is_none());
    let side_by_side = width >= SIDE_BY_SIDE;
    let list_width = match () {
        _ if !side_by_side => width,
        _ if width < ROOMY => 320.,
        _ => 360.,
    };
    let picked = shell.friend.as_ref().and_then(|name| {
        let mut people = people.iter();
        people.find(|person| person.name.eq_ignore_ascii_case(name))
    });
    // There's always someone to show next to the list, but never you, unless you were picked or
    // can't get into your own world.
    let first = people
        .iter()
        .find(|person| !person.you || person.turned_away.is_some());
    let show = match (&shell.join_check, picked.or(first.filter(|_| side_by_side))) {
        (Some(_), _) => Show::Check,
        (None, Some(person)) => Show::Person(person.clone()),
        (None, None) => Show::Nothing,
    };

    // The pictures first: painting them needs the whole shell.
    let room = if side_by_side && !alone {
        width - list_width - GAP
    } else {
        width
    };
    let page = match (alone, show) {
        (true, show) if !matches!(show, Show::Check) => {
            // Alone in a big land: the picture gets all the room there is.
            let size = (room - 2., (height - 190.).max(PICTURE.0).round());
            let you = owner.as_deref();
            let picture = camp_picture(shell, paint, you, size, window, cx);
            nobody_yet(shell, &name, picture, window, cx).into_any_element()
        }
        (_, show) => {
            let beside = match show {
                Show::Nothing => None,
                Show::Check => {
                    join_check::panel(shell, &name, cx).map(IntoElement::into_any_element)
                }
                Show::Person(person) => {
                    let panel = match person.turned_away.clone() {
                        Some(visitor) => {
                            let more = match visitor.why {
                                TurnedAway::NotVerified | TurnedAway::GaveUp => 106.,
                                _ => 0.,
                            };
                            let size = (room - 2., picture_height(height, 254. + more));
                            // Whoever has been on for longest stands by the fire too (in a small
                            // window, that's where the way back to the list is).
                            let longest = people
                                .iter()
                                .filter(|_| side_by_side)
                                .filter(|person| !person.you && person.turned_away.is_none())
                                .filter_map(|person| Some((person.playing_since?, &person.name)))
                                .min()
                                .map(|(_, name)| name.as_str());
                            let who = (owner.as_deref(), longest, person.name.as_str());
                            let picture = gate_picture(shell, paint, who, size, window, cx);
                            let picture = picture.children((!side_by_side).then(|| back(cx)));
                            gate(shell, &name, &person, &visitor, picture, cx)
                        }
                        None => {
                            // Without numbers under it, the picture may be bigger.
                            let height = match person.came || person.playing_since.is_some() {
                                true => picture_height(height, 262.).min(260.),
                                false => picture_height(height, 160.),
                            };
                            let size = (room - 2., height);
                            let person_name = Some(person.name.as_str());
                            let picture = camp_picture(shell, paint, person_name, size, window, cx);
                            let picture = picture.children((!side_by_side).then(|| back(cx)));
                            profile(shell, &name, &person, picture, cx)
                        }
                    };
                    Some(panel.into_any_element())
                }
            };
            let shown = picked.or(first).map(|person| person.name.clone());
            let list = (side_by_side || beside.is_none()).then(|| {
                let shown = shown.filter(|_| side_by_side && shell.join_check.is_none());
                list(shell, &name, &people, shown.as_deref(), height, window, cx)
                    .w(px(list_width))
                    .flex_none()
                    .h_full()
            });
            div()
                .size_full()
                .flex()
                .gap(px(GAP))
                .children(list)
                .children(beside.map(|beside| div().flex_1().min_w_0().h_full().child(beside)))
                .into_any_element()
        }
    };
    let open = open.then(|| anyone_can_join(shell, &name, cx));
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .gap(px(GAP))
        .children(open)
        .child(div().flex_1().min_h_0().child(page))
        .into_any_element()
}

/// How high a picture gets on a page this high, when what's under it needs this much.
fn picture_height(page: f32, needed: f32) -> f32 {
    (page - needed).clamp(PICTURE.0, PICTURE.1).round()
}

/// A box on the page.
fn card(theme: &Theme) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .bg(theme.card)
}

/// The list isn't on: anyone who has the address can walk in. Says so, with the fix right
/// there.
fn anyone_can_join(shell: &Shell, name: &str, cx: &Context<Shell>) -> Div {
    let theme = *Theme::of(cx);
    let (servers, name) = (shell.servers.clone(), name.to_string());
    let busy = servers
        .read(cx)
        .entry(&name)
        .is_some_and(|entry| entry.task.is_some());
    card(&theme)
        .h(px(OPEN_LINE))
        .flex_none()
        .flex_row()
        .items_center()
        .gap_3()
        .pl(px(19.))
        .pr(px(9.))
        .child(Icon::new(IconName::Globe).color(theme.busy))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .font_weight(FontWeight::MEDIUM)
                .child("Anyone with the address can join"),
        )
        .child(
            Button::new("whitelist-on", "Only friends")
                .disabled(busy)
                .on_click(move |_event, _window, cx| {
                    servers.update(cx, |servers, cx| {
                        servers.change_friends(&name, FriendChange::WhitelistOn, cx);
                    })
                }),
        )
}

// ----- The list -----

/// The box to add someone, everyone, and the way to the checks.
fn list(
    shell: &Shell,
    name: &str,
    people: &[Person],
    picked: Option<&str>,
    height: f32,
    window: &Window,
    cx: &Context<Shell>,
) -> Div {
    let theme = *Theme::of(cx);
    let servers = shell.servers.read(cx);
    let Some(entry) = servers.entry(name) else {
        return div();
    };
    let now = time::now();
    let tall = if height < LOW { 44. } else { 52. };
    let group = |title: &'static str, people: Vec<&Person>| {
        let label = div()
            .px_3()
            .pt_3()
            .pb_1()
            .text_size(px(12.))
            .line_height(px(16.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.muted_foreground)
            .child(title);
        let rows: Vec<AnyElement> = people
            .into_iter()
            .map(|person| {
                let this = picked.is_some_and(|name| name.eq_ignore_ascii_case(&person.name));
                person_row(person, entry, this, tall, now, &theme, cx)
            })
            .collect();
        (!rows.is_empty()).then(|| div().flex().flex_col().child(label).children(rows))
    };
    let (gate, in_or_out): (Vec<&Person>, Vec<&Person>) = people
        .iter()
        .partition(|person| person.turned_away.is_some());
    let (here, away): (Vec<&Person>, Vec<&Person>) = in_or_out
        .into_iter()
        .partition(|person| person.playing_since.is_some());

    card(&theme)
        .child(
            div()
                .flex_none()
                .p_3()
                .pb_0()
                .child(add_box(shell, entry, false, window, cx)),
        )
        .child(
            div()
                .id("friend-list")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                // Room for the ring around a row.
                .px_2()
                .pt_1()
                .pb_2()
                .children(group("At the gate", gate))
                .children(group("Here now", here))
                .children(group("Away", away)),
        )
        .child(div().flex_none().mx_3().h(px(1.)).bg(theme.border))
        .child(
            div()
                .flex_none()
                .p_2()
                .child(can_not_join(shell, tall, &theme, cx)),
        )
}

/// Their exact Minecraft name, then Enter or the button.
fn add_box(
    shell: &Shell,
    entry: &ServerEntry,
    big: bool,
    window: &Window,
    cx: &Context<Shell>,
) -> impl IntoElement + use<> {
    let theme = *Theme::of(cx);
    let input = shell.friend_name.clone();
    let focused = input.read(cx).is_focused(window);
    let typed = !input.read(cx).text().is_empty();
    let adding = !entry.adding.is_empty();
    // While the world is off, waking it up is the page's one solid button; and while somebody's
    // waiting, letting them in.
    let solid = !entry.can_start() && (big || typed && entry.door.visitors().is_empty());
    let button = Button::new("add-friend", if adding { "Adding…" } else { "Add" })
        .map(|button| if big { button } else { button.small() })
        .disabled(entry.task.is_some());
    let button = if solid { button.primary() } else { button };
    let ring = focus_ring(&theme);
    let (add_from, to_focus) = (input.clone(), input.clone());
    div()
        .id("add-box")
        .h(px(if big { 48. } else { 40. }))
        .pl_3()
        .pr(px(if big { 5. } else { 3. }))
        .flex()
        .items_center()
        .gap_2()
        .rounded(if big {
            theme.radius
        } else {
            theme.radius_small
        })
        .border_1()
        .border_color(if focused { theme.ring } else { theme.input })
        .when(focused, |field| field.shadow(ring))
        .bg(theme.background)
        .cursor_text()
        // Anywhere in the box will do, not just on the words.
        .on_click(move |_event, window, cx| {
            let handle = to_focus.focus_handle(cx);
            window.focus(&handle, cx);
        })
        .child(Icon::new(IconName::Person).color(theme.muted_foreground))
        .child(div().flex_1().min_w_0().child(input))
        .child(
            button.on_click(cx.listener(move |shell, _event, _window, cx| {
                // Empties the box at once; the name only comes back if it was refused.
                let player = add_from.update(cx, |input, cx| input.take(cx));
                if !shell.add_friend(&player, cx) {
                    add_from.update(cx, |input, cx| input.set_text(player, cx));
                }
            })),
        )
}

/// A line of the list that can be clicked.
fn row(id: impl Into<SharedString>, tall: f32, picked: bool, theme: &Theme) -> Stateful<Div> {
    let wash = theme.hover;
    let ring = focus_ring(theme);
    div()
        .id(id.into())
        .h(px(tall))
        .flex_none()
        .px_3()
        .flex()
        .items_center()
        .gap_3()
        .rounded(theme.radius_small)
        .cursor_pointer()
        .tab_index(0)
        .map(|row| match picked {
            true => row.bg(theme.selected),
            false => row.hover(move |style| style.bg(wash)),
        })
        .focus_visible(move |style| style.shadow(ring))
}

fn person_row(
    person: &Person,
    entry: &ServerEntry,
    picked: bool,
    tall: f32,
    now: Timestamp,
    theme: &Theme,
    cx: &Context<Shell>,
) -> AnyElement {
    let visitor = person.turned_away.as_ref();
    let under = match visitor {
        Some(visitor) => Some((reason(visitor.why), theme.danger)),
        None if person.you => Some(("You", theme.muted_foreground)),
        None if person.admin => Some(("Admin", theme.muted_foreground)),
        None => None,
    };
    let right = match visitor {
        Some(visitor) => time::clock(visitor.last),
        None => about(person, entry, now),
    };
    let name = person.name.clone();
    row(format!("friend-{name}"), tall, picked, theme)
        .child(
            div()
                .flex_none()
                .when(person.adding, |face| face.opacity(0.5))
                .child(Avatar::new(&person.name, 32.)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .truncate()
                        .when(person.adding, |name| {
                            name.text_color(theme.muted_foreground)
                        })
                        .child(person.name.clone()),
                )
                .children(under.map(|(words, color)| {
                    div()
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .text_color(color)
                        .truncate()
                        .child(words)
                })),
        )
        .child(
            div()
                .flex_none()
                .text_size(px(12.))
                .line_height(px(16.))
                .text_color(theme.muted_foreground)
                .child(right),
        )
        .on_click(cx.listener(move |shell, _event, _window, cx| {
            shell.friend = Some(name.clone());
            shell.join_check = None;
            shell.confirm = None;
            cx.notify();
        }))
        .into_any_element()
}

/// The way in to the checks, for when a friend can't even reach the world.
fn can_not_join(
    shell: &Shell,
    tall: f32,
    theme: &Theme,
    cx: &Context<Shell>,
) -> impl IntoElement + use<> {
    let open = shell.join_check.is_some();
    row("friend-cant-join", tall, open, theme)
        .text_color(match open {
            true => theme.foreground,
            false => theme.muted_foreground,
        })
        .child(Icon::new(IconName::Help))
        .child(div().flex_1().child("Friend can't join?"))
        .child(Icon::new(IconName::Right))
        .on_click(cx.listener(|shell, _event, _window, cx| {
            shell.join_check = match shell.join_check {
                Some(_) => None,
                None => Some(JoinCheck::new()),
            };
            cx.notify();
        }))
}

/// In a small window: from a person back to the list.
fn back(cx: &Context<Shell>) -> Div {
    let sky = Theme::of(cx).sky;
    div().absolute().left_3().top_3().child(
        Button::new("all-friends", "Friends")
            .icon(IconName::Left)
            .small()
            .on_sky(sky)
            .on_click(cx.listener(|shell, _event, _window, cx| {
                shell.friend = None;
                shell.confirm = None;
                cx.notify();
            })),
    )
}

// ----- The pictures -----

/// Asks for a picture of the land and shows the one there is, with people on it.
fn picture(
    shell: &mut Shell,
    wanted: Wanted,
    scene: fn(&mut Shell) -> &mut Scene,
    cx: &mut Context<Shell>,
    people: impl FnOnce(&Painted, &mut Context<Shell>) -> Vec<AnyElement>,
) -> Div {
    let theme = *Theme::of(cx);
    let mut land = std::mem::take(scene(shell));
    land.want(wanted, scene, cx);
    let people = land.painted().map(|painted| people(painted, cx));
    // Inside the box's line, so one pixel rounder than its corners.
    let mut round = gpui::Corners::all(theme.radius - px(1.));
    round.bottom_left = px(0.);
    round.bottom_right = px(0.);
    let drawn = land.draw(round);
    *scene(shell) = land;
    div()
        .relative()
        .flex_none()
        .w_full()
        .h(px(wanted.height))
        .overflow_hidden()
        .children(drawn)
        .children(people.into_iter().flatten())
}

/// Somebody standing on the grass, with the middle of their feet this far from the left.
fn standing(at: f32, painted: &Painted, tag: Option<Div>, body: Div, tall: f32) -> AnyElement {
    const WIDE: f32 = 160.;
    div()
        .absolute()
        .left(px(at - WIDE / 2.))
        .top(px(painted.ground(at) - tall - 30.))
        .w(px(WIDE))
        .h(px(tall + 30.))
        .flex()
        .flex_col()
        .items_center()
        .justify_end()
        .gap(px(6.))
        .children(tag)
        .child(body)
        .into_any_element()
}

/// You and a friend by the fire, and somebody outside the gate.
fn gate_picture(
    shell: &mut Shell,
    paint: Paint,
    (you, friend, visitor): (Option<&str>, Option<&str>, &str),
    (width, height): (f32, f32),
    window: &Window,
    cx: &mut Context<Shell>,
) -> Div {
    let sky = Theme::of(cx).sky;
    let wanted = Wanted {
        view: View::Gate,
        paint,
        width,
        height,
        scale: window.scale_factor(),
    };
    picture(
        shell,
        wanted,
        |shell| &mut shell.gate,
        cx,
        |painted, cx| {
            let at = (painted.after_gate() + 76.).min(width - 64.);
            let body = little_person(visitor, TALL, 0, window, cx);
            let tag = camp::name_tag(visitor, false, &sky);
            let mut people = vec![standing(at, painted, Some(tag), body, TALL)];
            if let Some(you) = you {
                let at = painted.fire() + 68.;
                let body = little_person(you, TALL, -1, window, cx);
                let tag = camp::tag(&sky).child("You");
                people.push(standing(at, painted, Some(tag), body, TALL));
            }
            let at = painted.fire() - 72.;
            // Their name must fit in the picture too.
            if let Some(friend) = friend.filter(|_| at >= 64.) {
                let body = little_person(friend, TALL, 1, window, cx);
                let tag = camp::name_tag(friend, false, &sky);
                people.push(standing(at, painted, Some(tag), body, TALL));
            }
            people
        },
    )
}

/// Somebody by the fire.
fn camp_picture(
    shell: &mut Shell,
    paint: Paint,
    who: Option<&str>,
    (width, height): (f32, f32),
    window: &Window,
    cx: &mut Context<Shell>,
) -> Div {
    let wanted = Wanted {
        view: View::Home { under: UNDER },
        paint,
        width,
        height,
        scale: window.scale_factor(),
    };
    let tall = if height < HIGH_PICTURE {
        TALL
    } else {
        TALL * 1.5
    };
    picture(
        shell,
        wanted,
        |shell| &mut shell.camp,
        cx,
        |painted, cx| {
            let Some(who) = who else {
                return Vec::new();
            };
            let body = little_person(who, tall, 1, window, cx);
            vec![standing(painted.fire() - 84., painted, None, body, tall)]
        },
    )
}

// ----- What's under them -----

/// A box with a picture on top; all of it scrolls when the window is too low.
fn page(id: String, picture: Div, theme: &Theme) -> (Div, Stateful<Div>) {
    let body = div()
        .id(SharedString::from(id))
        .size_full()
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .child(picture);
    (card(theme), body)
}

/// Their name in big letters, maybe with words around it, a line under it, and buttons at the
/// right. Only the name gets cut when it's too long.
fn title((before, name, after): (&str, &str, &str), about: Div, buttons: Vec<AnyElement>) -> Div {
    let word = |word: &str| div().flex_none().child(word.to_string());
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(24.))
                        .line_height(px(32.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .flex()
                        .gap(px(6.))
                        .children((!before.is_empty()).then(|| word(before)))
                        .child(div().min_w_0().truncate().child(name.to_string()))
                        .children((!after.is_empty()).then(|| word(after))),
                )
                .child(about.h(px(20.)).flex().items_center().gap_2()),
        )
        .children(buttons)
}

/// Someone who couldn't join: why, and the one thing to do about it.
fn gate(
    shell: &Shell,
    server: &str,
    person: &Person,
    visitor: &Visitor,
    picture: Div,
    cx: &Context<Shell>,
) -> Div {
    let theme = *Theme::of(cx);
    let name = person.name.clone();
    let Some(entry) = shell.servers.read(cx).entry(server) else {
        return div();
    };
    let busy = entry.task.is_some();
    let account = matches!(visitor.why, TurnedAway::NotVerified | TurnedAway::GaveUp);
    let ignore = {
        let (servers, server, name) = (shell.servers.clone(), server.to_string(), name.clone());
        Button::new("ignore", "Ignore")
            .ghost()
            .large()
            .on_click(move |event, _window, cx| {
                // The second click of a double click would ignore the next one in line too.
                if event.click_count() < 2 {
                    servers.update(cx, |servers, cx| servers.ignore(&server, &name, cx))
                }
            })
    };
    let (servers, server_name, player) = (shell.servers.clone(), server.to_string(), name.clone());
    let answer = match visitor.why {
        TurnedAway::NotOnList => {
            Button::new("let-in", "Let in")
                .disabled(busy)
                .on_click(cx.listener(move |shell, _event, _window, cx| {
                    servers.update(cx, |servers, cx| {
                        let change = FriendChange::Add(player.clone());
                        servers.change_friends(&server_name, change, cx);
                    });
                    // Stay with them, now that they're no longer at the gate.
                    shell.friend = Some(player.clone());
                }))
        }
        TurnedAway::Banned => Button::new("unban", "Unban")
            .disabled(!entry.takes_commands())
            .on_click(move |_event, _window, cx| {
                servers.update(cx, |servers, cx| servers.unban(&server_name, &player, cx))
            }),
        TurnedAway::Full => Button::new("make-room", "Make room").on_click(cx.listener(
            |shell, _event, _window, cx| {
                shell.section = settings::Section::Game;
                shell.show(Page::Settings, cx);
            },
        )),
        TurnedAway::NotVerified | TurnedAway::GaveUp => {
            join_check::copy_help(shell, entry, &join_check::account_fixes(), cx)
        }
    };
    // With the world off, waking it up is the page's one solid button.
    let answer = match entry.can_start() {
        true => answer.large(),
        false => answer.large().primary(),
    };
    let question = match account {
        true => ("", name.as_str(), "can't get in"),
        false => ("Let", name.as_str(), "in?"),
    };
    let why = div()
        .text_color(theme.muted_foreground)
        .child(reason(visitor.why));
    let (card, body) = page(format!("gate-{name}"), picture, &theme);
    card.child(
        body.child(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .px_6()
                .pt_5()
                .pb_3()
                .child(fade(
                    format!("asking-{name}"),
                    title(
                        question,
                        why,
                        vec![ignore.into_any_element(), answer.into_any_element()],
                    ),
                ))
                .child(line(&theme))
                .when(account, |page| {
                    page.child(join_check::fix_list(join_check::account_fixes(), &theme))
                        .child(line(&theme).mt_1())
                })
                .child(join_check::checks(
                    shell,
                    entry,
                    Who::Visitor(visitor, tries(visitor)),
                    &theme,
                    cx,
                )),
        ),
    )
}

/// A line between two parts of a box.
fn line(theme: &Theme) -> Div {
    div().flex_none().mt_4().mb_1().h(px(1.)).bg(theme.border)
}

/// One friend: where they are, how much they play, and what you can change.
fn profile(shell: &Shell, server: &str, person: &Person, picture: Div, cx: &Context<Shell>) -> Div {
    let theme = *Theme::of(cx);
    let Some(entry) = shell.servers.read(cx).entry(server) else {
        return div();
    };
    let now = time::now();
    let name = &person.name;
    let playing = person.playing_since.is_some();
    let busy = entry.task.is_some();
    let about = div()
        .text_color(theme.muted_foreground)
        .children(playing.then(|| status_dot(theme.live)))
        .child(status(person, entry, now));

    let record = entry.activity.player(name);
    let numbers = (record.is_some() || playing).then(|| {
        let days = entry.activity.play_secs_by_day(name, DAYS, now);
        let week: u64 = days.iter().map(|(_, secs)| secs).sum();
        let came = record.map_or(0, |record| record.first_seen);
        let facts = div()
            .w(px(200.))
            .flex_none()
            .flex()
            .flex_col()
            .child(fact("This week", time::played(week), &theme))
            .child(fact(
                "In all",
                time::played(entry.activity.play_secs(name, now)),
                &theme,
            ))
            // Unknown for those who played here before Oreyard did.
            .when(came > 0, |facts| {
                facts.child(fact("First came", time::day(came), &theme))
            });
        div()
            .flex_1()
            .flex_shrink_0()
            .min_h(px(148.))
            .flex()
            .gap(px(40.))
            .child(facts)
            .child(week_chart(&days, &theme))
    });

    // You're always on the list and always an admin: nothing to switch or remove.
    let buttons = match (person.you || person.adding, person.friend) {
        (true, _) => Vec::new(),
        (false, true) => changes(shell, server, person, busy, cx),
        (false, false) => {
            let (servers, server, name) = (shell.servers.clone(), server.to_string(), name.clone());
            let add = Button::new("add-this-one", "Add friend")
                .primary()
                .large()
                .disabled(busy)
                .on_click(move |_event, _window, cx| {
                    servers.update(cx, |servers, cx| {
                        servers.change_friends(&server, FriendChange::Add(name.clone()), cx);
                    })
                });
            vec![add.into_any_element()]
        }
    };
    // Somebody who has never been here needs the address.
    let invite = (numbers.is_none() && entry.is_up()).then(|| {
        let servers = shell.servers.read(cx);
        let address = servers.address_for_friends(entry);
        let (word, icon) = match shell.copied == Some(Copied::Address) {
            true => ("Copied", IconName::Check),
            false => ("Copy address", IconName::Copy),
        };
        let invite = servers.invite_for(entry).map(|message| {
            let (word, icon) = match shell.copied == Some(Copied::Invite) {
                true => ("Copied", IconName::Check),
                false => ("Copy invite", IconName::People),
            };
            Button::new("invite-them", word)
                .icon(icon)
                .large()
                .on_click(cx.listener(move |shell, _event, _window, cx| {
                    shell.copy_invite(message.clone(), cx)
                }))
        });
        div()
            .flex()
            .gap_2()
            .child(
                Button::new("copy-for-them", word)
                    .icon(icon)
                    .large()
                    .on_click(cx.listener(move |shell, _event, _window, cx| {
                        shell.copy(address.clone(), cx)
                    })),
            )
            .children(invite)
    });
    // Asking whether to remove them happens in the title, so that nothing moves.
    let asked = format!("{name}?");
    let words = match asks_to_remove(shell, name) {
        true => ("Remove", asked.as_str(), ""),
        false => ("", name.as_str(), ""),
    };
    let (card, body) = page(format!("profile-{name}"), picture, &theme);
    card.child(
        body.child(
            div()
                .flex_1()
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap_5()
                .px_6()
                .py_5()
                .child(title(words, about, buttons))
                .children(numbers)
                .children(invite),
        ),
    )
}

fn asks_to_remove(shell: &Shell, name: &str) -> bool {
    matches!(&shell.confirm, Some(Confirm::Remove(asked)) if asked == name)
}

/// Make them an admin, or take them off the list (it asks first).
fn changes(
    shell: &Shell,
    server: &str,
    person: &Person,
    busy: bool,
    cx: &Context<Shell>,
) -> Vec<AnyElement> {
    let name = &person.name;
    let change = |change: FriendChange| {
        let (servers, server) = (shell.servers.clone(), server.to_string());
        move |cx: &mut gpui::App| {
            servers.update(cx, |servers, cx| {
                servers.change_friends(&server, change.clone(), cx);
            })
        }
    };
    if asks_to_remove(shell, name) {
        let remove = change(FriendChange::Remove(name.clone()));
        let yes = Button::new("remove-yes", "Remove")
            .danger()
            .disabled(busy)
            .on_click(cx.listener(move |shell, _event, _window, cx| {
                remove(cx);
                shell.confirm = None;
                shell.friend = None;
                cx.notify();
            }));
        // Where "Remove" was, so that clicking there twice doesn't remove anybody.
        let no = Button::new("remove-cancel", "Cancel")
            .ghost()
            .on_click(cx.listener(|shell, _event, _window, cx| {
                shell.confirm = None;
                cx.notify();
            }));
        let no = div().w(px(112.)).flex().justify_end().child(no);
        return vec![yes.into_any_element(), no.into_any_element()];
    }
    let set_admin = change(FriendChange::SetAdmin(name.clone(), !person.admin));
    let admin = div()
        .flex_none()
        .mr_2()
        .flex()
        .items_center()
        .gap_3()
        .child(div().font_weight(FontWeight::MEDIUM).child("Admin"))
        .child(
            Switch::new("admin", person.admin)
                .disabled(busy)
                .on_toggle(move |_admin, _event, _window, cx| set_admin(cx)),
        );
    let ask = name.clone();
    let remove = Button::new("remove", "Remove")
        .ghost()
        .icon(IconName::Trash)
        .disabled(busy)
        .on_click(cx.listener(move |shell, _event, _window, cx| {
            shell.confirm = Some(Confirm::Remove(ask.clone()));
            cx.notify();
        }));
    // Its words end where everything else does.
    let remove = div().mr(px(-14.)).child(remove);
    vec![admin.into_any_element(), remove.into_any_element()]
}

/// What it is on the left, how much on the right.
fn fact(label: &'static str, value: String, theme: &Theme) -> Div {
    div()
        .h(px(36.))
        .flex_none()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .child(div().text_color(theme.muted_foreground).child(label))
        .child(div().font_weight(FontWeight::MEDIUM).child(value))
}

/// How long, short enough to stand over a narrow bar: "45 min", "1.8 h".
fn short(secs: u64) -> String {
    let minutes = secs.div_ceil(60);
    match minutes {
        0..60 => format!("{minutes} min"),
        _ => {
            let tenths = (minutes + 3) / 6;
            match tenths % 10 {
                0 => format!("{} h", tenths / 10),
                rest => format!("{}.{rest} h", tenths / 10),
            }
        }
    }
}

/// A bar for each of the last days, as high as the time played; today is the bright one.
fn week_chart(days: &[(chrono::NaiveDate, u64)], theme: &Theme) -> Div {
    let most = days.iter().map(|(_, secs)| *secs).max().unwrap_or(0);
    let most = most.max(LEAST_AT_TOP);
    let bars = days.iter().enumerate().map(|(index, (day, secs))| {
        let today = index + 1 == days.len();
        let small = |text: String| {
            div()
                .h(px(16.))
                .w_full()
                .flex_none()
                .text_size(px(12.))
                .line_height(px(16.))
                .text_center()
                .whitespace_nowrap()
                .text_color(match today {
                    true => theme.foreground,
                    false => theme.muted_foreground,
                })
                .child(text)
        };
        let (color, high) = match (secs, today) {
            (0, _) => (theme.border, px(2.)),
            (_, true) => (theme.chart_2, px(4.)),
            (_, false) => (theme.chart_2.opacity(0.45), px(4.)),
        };
        let bar = div()
            .relative()
            .w_full()
            .max_w(px(32.))
            .h(relative(*secs as f32 / most as f32))
            .min_h(high)
            .rounded_t(px(6.))
            .rounded_b(px(2.))
            .bg(color)
            // Over the bar, and wider than it.
            .when(*secs > 0, |bar| {
                bar.child(
                    small(short(*secs))
                        .absolute()
                        .top(px(-20.))
                        .left(px(-12.))
                        .right(px(-12.))
                        .w_auto(),
                )
            });
        let exact = match secs {
            0 => day.format("%A").to_string(),
            secs => format!("{} · {}", day.format("%A"), time::played(*secs)),
        };
        div()
            .id(SharedString::from(format!("day-{index}")))
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .tooltip(tip(exact))
            .child(
                div().flex_1().min_h_0().w_full().pt_5().child(
                    div()
                        .size_full()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_end()
                        .child(bar),
                ),
            )
            .child(small(day.format("%a").to_string()))
    });
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .gap_2()
        .children(bars)
}

/// Nobody's on the list yet: your land, with you alone on it, and the box to add someone.
fn nobody_yet(
    shell: &Shell,
    name: &str,
    picture: Div,
    window: &Window,
    cx: &Context<Shell>,
) -> Div {
    let theme = *Theme::of(cx);
    let Some(entry) = shell.servers.read(cx).entry(name) else {
        return div();
    };
    let (card, body) = page("nobody-yet".into(), picture, &theme);
    card.child(
        body.child(
            div()
                .flex_1()
                .flex_shrink_0()
                .px_6()
                .flex()
                .flex_col()
                .justify_center()
                .gap_4()
                .child(
                    div()
                        .text_size(px(24.))
                        .line_height(px(32.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Who's coming?"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_4()
                        .child(
                            div()
                                .w(px(400.))
                                .child(add_box(shell, entry, true, window, cx)),
                        )
                        .child(div().child(can_not_join(shell, 48., &theme, cx))),
                ),
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_only_once_in_the_list() {
        let mut people = vec![Person::new("Riya")];
        find_or_add(&mut people, "riya").adding = true;
        find_or_add(&mut people, "Kabir").friend = true;
        assert_eq!(people.len(), 2);
        assert!(people[0].adding && people[1].friend);
    }

    #[test]
    fn times_over_the_bars_are_short() {
        assert_eq!(short(30), "1 min");
        assert_eq!(short(45 * 60), "45 min");
        assert_eq!(short(60 * 60), "1 h");
        assert_eq!(short(105 * 60), "1.8 h");
        assert_eq!(short(166 * 60), "2.8 h");
        assert_eq!(short(10 * 3600), "10 h");
        assert!((0..24 * 60).all(|minutes| short(minutes * 60).len() <= 6));
    }

    #[test]
    fn a_picture_takes_what_the_rest_leaves() {
        assert_eq!(picture_height(524., 254.), 270.);
        assert_eq!(picture_height(1200., 254.), PICTURE.1);
        assert_eq!(picture_height(300., 254.), PICTURE.0);
    }

    #[test]
    fn tries_are_counted() {
        let visitor = |times| Visitor {
            player: "Aman".into(),
            why: TurnedAway::NotOnList,
            first: 0,
            last: 0,
            times,
        };
        assert!(tries(&visitor(1)).starts_with("At "));
        assert!(tries(&visitor(3)).starts_with("3 tries, last at "));
    }
}
