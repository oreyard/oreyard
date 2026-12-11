//! The Friends tab: everyone on the list on the left (the whitelist, and whoever is playing),
//! and one friend's profile on the right: when and how much they play, and whether they're an
//! admin. In a small window it's one or the other.

use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, SharedString, div, prelude::*, px, relative,
};
use oreyard_core::{FriendChange, Timestamp, TurnedAway};
use oreyard_ui::{
    Avatar, Button, Card, Icon, IconName, IconTile, Link, Switch, Tag, Theme, section_label,
    status_dot,
};

use crate::door::Visitor;
use crate::servers::ServerEntry;
use crate::views::home::capitalized;
use crate::views::join_check::{self, JoinCheck, Who};
use crate::views::scenery::{self, scenery};
use crate::views::settings;
use crate::views::shell::{Page, Shell};
use crate::views::time;

/// From this page width on, the list and the profile are next to each other.
const SIDE_BY_SIDE: f32 = 740.;
const LIST_WIDTH: f32 = 340.;
/// In a window lower than this, the landscape makes room for the rest.
const LOW: f32 = 780.;
/// The face on the profile, and the frame around it.
const FACE: f32 = 100.;
const FRAME: f32 = 6.;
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
    playing_since: Option<Timestamp>,
    /// They tried to join and couldn't.
    turned_away: Option<Visitor>,
}

/// Everyone to show: who's playing first, you before the others, then by name.
fn people(entry: &ServerEntry, owner: Option<&str>) -> Vec<Person> {
    let online = entry.activity.online();
    let is_you = |name: &str| owner.is_some_and(|owner| owner.eq_ignore_ascii_case(name));
    let mut people: Vec<Person> = entry
        .friends
        .iter()
        .map(|friend| Person {
            name: friend.name.clone(),
            you: is_you(&friend.name),
            admin: friend.admin,
            friend: true,
            playing_since: online
                .iter()
                .find(|(player, _)| player.eq_ignore_ascii_case(&friend.name))
                .map(|(_, since)| *since),
            turned_away: None,
        })
        .collect();
    for (player, since) in &online {
        if !people.iter().any(|p| p.name.eq_ignore_ascii_case(player)) {
            people.push(Person {
                name: player.clone(),
                you: is_you(player),
                admin: false,
                friend: false,
                playing_since: Some(*since),
                turned_away: None,
            });
        }
    }
    for visitor in entry.door.visitors() {
        match people
            .iter_mut()
            .find(|p| p.name.eq_ignore_ascii_case(&visitor.player))
        {
            Some(person) => person.turned_away = Some(visitor.clone()),
            None => people.push(Person {
                name: visitor.player.clone(),
                you: false,
                admin: false,
                friend: false,
                playing_since: None,
                turned_away: Some(visitor.clone()),
            }),
        }
    }
    people.sort_by_key(|person| {
        (
            // Whoever can't get in first, the latest at the top.
            std::cmp::Reverse(person.turned_away.as_ref().map(|visitor| visitor.last)),
            person.playing_since.is_none(),
            !person.you,
            person.name.to_lowercase(),
        )
    });
    people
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

/// "Tried at 18:42", "Tried 3 times since 18:42".
fn tries(visitor: &Visitor) -> String {
    match visitor.times {
        1 => format!("Tried at {}", time::clock(visitor.first)),
        times => format!("Tried {times} times since {}", time::clock(visitor.first)),
    }
}

/// "48 min", "Yesterday", "Hasn't joined yet".
fn about(person: &Person, entry: &ServerEntry, now: Timestamp) -> String {
    match (person.playing_since, entry.activity.player(&person.name)) {
        (Some(since), _) => capitalized(&time::playing_for(now - since)),
        (None, Some(record)) => capitalized(&time::ago(record.last_seen, now)),
        (None, None) => "Hasn't joined yet".into(),
    }
}

fn role(person: &Person, theme: &Theme) -> Option<Tag> {
    match (person.you, person.admin) {
        (true, _) => Some(Tag::new("OWNER", theme.primary_hover)),
        (false, true) => Some(Tag::new("ADMIN", theme.chart_3)),
        (false, false) => None,
    }
}

/// `width`: how wide the page is. `height`: how tall the whole window is.
pub fn render(
    shell: &mut Shell,
    width: f32,
    height: f32,
    cx: &mut Context<Shell>,
) -> impl IntoElement + use<> {
    let theme = *Theme::of(cx);
    let Some(name) = shell.selected_name(cx) else {
        return div().into_any_element();
    };
    let at_the_door = |entry: &ServerEntry| !entry.door.visitors().is_empty();
    let checking =
        shell.join_check.is_some() || shell.servers.read(cx).entry(&name).is_some_and(at_the_door);
    if checking {
        shell
            .servers
            .update(cx, |servers, cx| servers.try_reach(&name, cx));
    }
    let servers = shell.servers.read(cx);
    let Some(entry) = servers.entry(&name) else {
        return div().into_any_element();
    };
    let busy = entry.task.is_some();
    let people = people(entry, servers.owner());
    let side_by_side = width >= SIDE_BY_SIDE;
    let picked = shell
        .friend
        .as_ref()
        .and_then(|name| people.iter().find(|person| person.name == *name));
    // There's always someone to show next to the list.
    let shown = picked.or_else(|| people.first().filter(|_| side_by_side));

    // Not on yet: anyone who has the address can walk in. Say so, with the fix right there.
    let warning = (!entry.whitelist_on).then(|| {
        let servers = shell.servers.clone();
        let name = name.clone();
        Card::new()
            .highlighted()
            .flex_none()
            .flex_row()
            .items_center()
            .gap_4()
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Anyone with the address can join right now"),
            )
            .child(
                Button::new("whitelist-on", "Only let friends in")
                    .primary()
                    .disabled(busy)
                    .on_click(move |_event, _window, cx| {
                        servers.update(cx, |servers, cx| {
                            servers.change_friends(&name, FriendChange::WhitelistOn, cx);
                        })
                    }),
            )
    });

    let list = list(
        shell,
        entry,
        &people,
        shown.filter(|_| side_by_side && shell.join_check.is_none()),
        &theme,
        cx,
    );
    let profile = match (&shell.join_check, shown) {
        (Some(check), _) => Some(join_check::panel(shell, entry, check, width, &theme, cx)),
        (None, Some(person)) => Some(match &person.turned_away {
            Some(visitor) => turned_away(shell, entry, person, visitor, height < LOW, &theme, cx),
            None => profile(shell, entry, person, height < LOW, &theme, cx),
        }),
        (None, None) => None,
    };
    let columns = match (side_by_side, profile) {
        (true, profile) => div()
            .flex()
            .gap_4()
            .child(list.w(px(LIST_WIDTH)).flex_none().h_full())
            .children(profile.map(|profile| profile.flex_1().min_w_0().h_full())),
        (false, Some(profile)) => div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                Link::new("all-friends", "← All friends")
                    .quiet()
                    .on_click(cx.listener(|shell, _event, _window, cx| {
                        shell.friend = None;
                        shell.join_check = None;
                        cx.notify();
                    })),
            )
            .child(profile.flex_1().min_h_0()),
        (false, None) => div().flex().child(list.flex_1().min_w_0().h_full()),
    };
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .gap_4()
        .children(warning)
        .child(columns.flex_1().min_h_0())
        .into_any_element()
}

/// The box to add someone, and everyone under it.
fn list(
    shell: &Shell,
    entry: &ServerEntry,
    people: &[Person],
    picked: Option<&Person>,
    theme: &Theme,
    cx: &Context<Shell>,
) -> Card {
    let now = time::now();
    // Their exact Minecraft name, then Enter or the button.
    let add_input = shell.friend_name.clone();
    let add_from = shell.friend_name.clone();
    let add = div()
        .flex_none()
        .flex()
        .gap_2()
        .child(div().flex_1().min_w_0().child(add_input))
        .child(
            Button::new("add-friend", "Add")
                .primary()
                .icon(IconName::Plus)
                .disabled(entry.task.is_some())
                .on_click(cx.listener(move |shell, _event, _window, cx| {
                    // Empties the box at once; the name only comes back if it was refused.
                    let player = add_from.update(cx, |input, cx| input.take(cx));
                    if !shell.add_friend(&player, cx) {
                        add_from.update(cx, |input, cx| input.set_text(player, cx));
                    }
                })),
        );

    let row = |person: &Person| {
        let turned_away = person.turned_away.as_ref();
        let this = picked.is_some_and(|picked| picked.name == person.name);
        let name = person.name.clone();
        let hover = theme.secondary;
        row_frame()
            .id(SharedString::from(format!("friend-{name}")))
            .cursor_pointer()
            .border_1()
            .border_color(gpui::transparent_black())
            .map(|row| match (turned_away.is_some(), this) {
                (true, true) => row
                    .bg(theme.danger.opacity(0.16))
                    .border_color(theme.danger.opacity(0.4)),
                (true, false) => row.bg(theme.danger.opacity(0.08)),
                (false, true) => row.bg(theme.secondary),
                (false, false) => row,
            })
            .when(turned_away.is_none(), |row| {
                row.hover(move |row| row.bg(hover))
            })
            .child(
                div()
                    .relative()
                    .flex_none()
                    .child(Avatar::new(&person.name, 42.))
                    .when(turned_away.is_some(), |face| {
                        face.child(
                            div()
                                .absolute()
                                .right(px(-5.))
                                .bottom(px(-5.))
                                .size(px(18.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .border_2()
                                .border_color(theme.card)
                                .bg(theme.danger)
                                .child(
                                    Icon::new(IconName::Cross).size(px(9.)).color(gpui::white()),
                                ),
                        )
                    })
                    .when(
                        turned_away.is_none() && person.playing_since.is_some(),
                        |face| {
                            face.child(
                                div()
                                    .absolute()
                                    .right(px(-4.))
                                    .bottom(px(-4.))
                                    .size(px(14.))
                                    .rounded_full()
                                    .border_3()
                                    .border_color(if this { theme.secondary } else { theme.card })
                                    .bg(theme.live),
                            )
                        },
                    ),
            )
            .child(name_and_about(
                &person.name,
                match turned_away {
                    Some(visitor) => reason(visitor.why).into(),
                    None => about(person, entry, now),
                },
                theme,
            ))
            .map(|row| match turned_away {
                Some(visitor) => row.child(
                    div()
                        .flex_none()
                        .text_size(px(13.))
                        .text_color(theme.muted_foreground)
                        .child(time::ago_short(visitor.last, now)),
                ),
                None => row.children(role(person, theme)),
            })
            .on_click(cx.listener(move |shell, _event, _window, cx| {
                shell.friend = Some(name.clone());
                shell.join_check = None;
                cx.notify();
            }))
            .into_any_element()
    };
    let (turned_away, people): (Vec<_>, Vec<_>) = people
        .iter()
        .partition(|person| person.turned_away.is_some());
    let (playing, others): (Vec<_>, Vec<_>) = people
        .into_iter()
        .partition(|person| person.playing_since.is_some());
    let label = |text: &str, count: usize| {
        section_label(format!("{text} · {count}"), cx)
            .px_3()
            .pt_3()
            .pb_1()
    };
    let turned_away_rows: Vec<AnyElement> = turned_away.into_iter().map(row).collect();
    let playing_rows: Vec<AnyElement> = playing.into_iter().map(row).collect();
    let mut other_rows: Vec<AnyElement> = others.into_iter().map(row).collect();
    other_rows.extend(entry.adding.iter().map(|player| adding_row(player, theme)));

    Card::new()
        .p_3()
        .gap_1()
        .min_h_0()
        .child(add)
        .child(
            div()
                .id("friend-list")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                // One child, so that rows keep their height instead of being squeezed.
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .when(!turned_away_rows.is_empty(), |list| {
                            list.child(
                                label("Can't get in", turned_away_rows.len())
                                    .text_color(theme.danger),
                            )
                        })
                        .children(turned_away_rows)
                        .when(!playing_rows.is_empty(), |list| {
                            list.child(label("Playing", playing_rows.len()))
                        })
                        .children(playing_rows)
                        .when(!other_rows.is_empty(), |list| {
                            list.child(label("Friends", other_rows.len()))
                        })
                        .children(other_rows),
                ),
        )
        .child(can_not_join(shell, theme, cx))
}

/// The way in to the checks, for when a friend can't even reach the server.
fn can_not_join(shell: &Shell, theme: &Theme, cx: &Context<Shell>) -> impl IntoElement + use<> {
    let open = shell.join_check.is_some();
    let hover = theme.secondary;
    div()
        .id("friend-cant-join")
        .flex_none()
        .flex()
        .items_center()
        .gap_3()
        .px(px(14.))
        .py_3()
        .rounded(px(12.))
        .border_1()
        .border_color(theme.border)
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .when(open, |link| link.bg(theme.secondary))
        .hover(move |link| link.bg(hover))
        .child(Icon::new(IconName::Help).size(px(20.)).color(theme.busy))
        .child("Friend can't join?")
        .on_click(cx.listener(|shell, _event, _window, cx| {
            shell.join_check = match shell.join_check {
                Some(_) => None,
                None => Some(JoinCheck::new()),
            };
            cx.notify();
        }))
}

fn row_frame() -> Div {
    div()
        .flex()
        .items_center()
        .gap_3()
        .px_3()
        .py(px(9.))
        .rounded(px(12.))
}

fn name_and_about(name: &str, about: String, theme: &Theme) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .text_size(px(15.))
                .font_weight(FontWeight::SEMIBOLD)
                .truncate()
                .child(name.to_string()),
        )
        .child(
            div()
                .text_size(px(13.))
                .text_color(theme.muted_foreground)
                .truncate()
                .child(about),
        )
}

/// A friend on their way onto the list: there at once, faded, until the server confirms.
fn adding_row(player: &str, theme: &Theme) -> AnyElement {
    row_frame()
        .opacity(0.6)
        .child(Avatar::new(player, 42.))
        .child(name_and_about(player, "Adding…".into(), theme))
        .into_any_element()
}

/// One friend: their face over a landscape, how much they play, and what you can change.
fn profile(
    shell: &Shell,
    entry: &ServerEntry,
    person: &Person,
    low: bool,
    theme: &Theme,
    cx: &Context<Shell>,
) -> Card {
    let now = time::now();
    let name = &person.name;
    let playing = person.playing_since.is_some();
    let status = about(person, entry, now);
    let status = match playing {
        true => div()
            .text_color(theme.live)
            .child(status_dot(theme.live))
            .child(format!("Playing · {status}")),
        false => div().text_color(theme.muted_foreground).child(status),
    };
    let title = div()
        .flex_none()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x_3()
        .gap_y_1()
        .child(
            div()
                .text_size(px(26.))
                .font_weight(FontWeight::BOLD)
                .child(name.clone()),
        )
        .children(role(person, theme))
        .child(status.flex().items_center().gap_2().text_size(px(13.)));

    let record = entry.activity.player(name);
    let played = (record.is_some() || playing).then(|| {
        let days = entry.activity.play_secs_by_day(name, DAYS, now);
        let week: u64 = days.iter().map(|(_, secs)| secs).sum();
        let joined = record.map_or(0, |record| record.first_seen);
        let numbers = div()
            .flex_none()
            .flex()
            .gap_4()
            .child(number(time::played(week), "this week", theme))
            .child(number(
                time::played(entry.activity.play_secs(name, now)),
                "in this world",
                theme,
            ))
            // Unknown for those who played here before Oreyard did.
            .when(joined > 0, |numbers| {
                numbers.child(number(time::day(joined), "first joined", theme))
            });
        (numbers, week_chart(&days, theme, cx))
    });
    let (numbers, chart) = played.unzip();

    // You're always on the list and always an admin: nothing to switch or remove.
    let busy = entry.task.is_some();
    let change = |change: FriendChange| {
        let (servers, server) = (shell.servers.clone(), entry.name().to_string());
        move |cx: &mut gpui::App| {
            servers.update(cx, |servers, cx| {
                servers.change_friends(&server, change.clone(), cx);
            })
        }
    };
    let actions = (!person.you).then(|| {
        let row = div().flex_none().flex().items_center().gap_3();
        if !person.friend {
            let add = change(FriendChange::Add(name.clone()));
            return row.child(
                Button::new("add-this-one", "Add friend")
                    .primary()
                    .icon(IconName::Plus)
                    .disabled(busy)
                    .on_click(move |_event, _window, cx| add(cx)),
            );
        }
        let set_admin = change(FriendChange::SetAdmin(name.clone(), !person.admin));
        let remove = change(FriendChange::Remove(name.clone()));
        row.child(
            Switch::new("admin", person.admin)
                .disabled(busy)
                .on_toggle(move |_admin, _event, _window, cx| set_admin(cx)),
        )
        .child(div().font_weight(FontWeight::SEMIBOLD).child("Admin"))
        .child(div().flex_1())
        .child(
            Button::new("remove", "Remove")
                .icon(IconName::Trash)
                .disabled(busy)
                .on_click(move |_event, _window, cx| remove(cx)),
        )
    });

    Card::new().p_0().min_h_0().child(
        div()
            .id(SharedString::from(format!("profile-{name}")))
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .child(banner(name, &scenery::EVENING, low, theme))
            .child(
                div()
                    .flex_1()
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .gap_5()
                    .px(px(28.))
                    .pt(px(56.))
                    .pb_6()
                    .child(title)
                    .children(numbers)
                    .map(|page| match chart {
                        Some(chart) => page.child(chart),
                        None => page.child(div().flex_1()),
                    })
                    .children(actions),
            ),
    )
}

/// Someone's face over a landscape of their own.
fn banner(name: &str, scene: &'static scenery::Scene, low: bool, theme: &Theme) -> Div {
    let seed = name
        .bytes()
        .fold(7_u32, |seed, b| seed.wrapping_mul(31) ^ u32::from(b));
    let mut top = gpui::Corners::all(theme.radius);
    top.bottom_left = px(0.);
    top.bottom_right = px(0.);
    div()
        .relative()
        .flex_none()
        .h(px(if low { 112. } else { 168. }))
        .child(scenery(scene, seed % 1000, top))
        .child(
            div()
                .absolute()
                .left(px(24.))
                .bottom(px(-40.))
                .p(px(FRAME))
                .rounded(px(FACE * 0.22 + FRAME))
                .bg(theme.card)
                .child(Avatar::new(name, FACE)),
        )
}

/// Someone who couldn't join: why, and what to do about it.
fn turned_away(
    shell: &Shell,
    entry: &ServerEntry,
    person: &Person,
    visitor: &Visitor,
    low: bool,
    theme: &Theme,
    cx: &Context<Shell>,
) -> Card {
    let name = &person.name;
    let (servers, server) = (shell.servers.clone(), entry.name().to_string());
    let player = name.clone();
    let ignore = Button::new("ignore", "Ignore")
        .small()
        .icon(IconName::Cross)
        .on_click(move |_event, _window, cx| {
            servers.update(cx, |servers, cx| servers.ignore(&server, &player, cx))
        });
    let title = div()
        .flex_none()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x_3()
        .gap_y_1()
        .child(
            div()
                .text_size(px(26.))
                .font_weight(FontWeight::BOLD)
                .child(name.clone()),
        )
        .child(Tag::new("CAN'T GET IN", theme.danger))
        .child(div().flex_1())
        .child(ignore);

    let busy = entry.task.is_some();
    let (servers, server) = (shell.servers.clone(), entry.name().to_string());
    let player = name.clone();
    let fix = match visitor.why {
        TurnedAway::NotOnList => Some(
            Button::new("let-in", format!("Add {name}"))
                .primary()
                .large()
                .icon(IconName::Plus)
                .disabled(busy)
                .on_click(move |_event, _window, cx| {
                    servers.update(cx, |servers, cx| {
                        servers.change_friends(&server, FriendChange::Add(player.clone()), cx);
                    })
                }),
        ),
        TurnedAway::Banned => Some(
            Button::new("unban", "Unban")
                .large()
                .disabled(!entry.takes_commands())
                .on_click(move |_event, _window, cx| {
                    servers.update(cx, |servers, cx| servers.unban(&server, &player, cx))
                }),
        ),
        TurnedAway::Full => Some(Button::new("make-room", "Make room").large().on_click(
            cx.listener(|shell, _event, _window, cx| {
                shell.section = settings::Section::Game;
                shell.show(Page::Settings, cx);
            }),
        )),
        TurnedAway::NotVerified | TurnedAway::GaveUp => None,
    };
    let icon = match visitor.why {
        TurnedAway::NotOnList | TurnedAway::Full => IconName::Person,
        _ => IconName::Cross,
    };
    let why = div()
        .flex_none()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_5()
        .p_6()
        .rounded(px(14.))
        .border_1()
        .border_color(theme.danger.opacity(0.35))
        .bg(theme.danger.opacity(0.09))
        .child(IconTile::new(icon, theme.danger, 56.))
        .child(
            div()
                .flex_1()
                .min_w(px(170.))
                .child(
                    div()
                        .text_size(px(20.))
                        .font_weight(FontWeight::BOLD)
                        .child(reason(visitor.why)),
                )
                .child(
                    div()
                        .text_color(theme.muted_foreground)
                        .child(tries(visitor)),
                ),
        )
        .children(fix);
    let account = matches!(visitor.why, TurnedAway::NotVerified | TurnedAway::GaveUp);

    Card::new().p_0().min_h_0().child(
        div()
            .id(SharedString::from(format!("turned-away-{name}")))
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .child(banner(name, &scenery::NIGHT, low, theme))
            .child(
                div()
                    .flex_1()
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .gap_5()
                    .px(px(28.))
                    .pt(px(56.))
                    .pb_6()
                    .child(title)
                    .child(why)
                    .when(account, |page| {
                        page.child(join_check::fix_box(join_check::account_fixes(), theme))
                    })
                    .child(join_check::checks(
                        shell,
                        entry,
                        Who::Visitor(visitor),
                        theme,
                        cx,
                    )),
            ),
    )
}

/// A number and what it's about.
fn number(value: String, about: &'static str, theme: &Theme) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .text_size(px(22.))
                .font_weight(FontWeight::BOLD)
                .truncate()
                .child(value),
        )
        .child(
            div()
                .text_size(px(13.))
                .text_color(theme.muted_foreground)
                .truncate()
                .child(about),
        )
}

/// A bar for each of the last days, as high as the time played; today is the bright one.
fn week_chart(days: &[(chrono::NaiveDate, u64)], theme: &Theme, cx: &Context<Shell>) -> Div {
    let most = days.iter().map(|(_, secs)| *secs).max().unwrap_or(0);
    let most = most.max(LEAST_AT_TOP);
    let bars = days.iter().enumerate().map(|(index, (day, secs))| {
        let today = index + 1 == days.len();
        let color = if today {
            theme.chart_2
        } else {
            theme.chart_2.opacity(0.4)
        };
        let small = |text: String| {
            div()
                .h(px(16.))
                .flex_none()
                .text_size(px(12.))
                .line_height(px(16.))
                .whitespace_nowrap()
                .text_color(if today {
                    theme.foreground
                } else {
                    theme.muted_foreground
                })
                .child(text)
        };
        let time = match secs {
            0 => String::new(),
            secs => time::played(*secs),
        };
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_end()
                    .gap_1()
                    .child(small(time))
                    .child(
                        div()
                            .w_full()
                            .max_w(px(52.))
                            .h(relative(*secs as f32 / most as f32))
                            .min_h(px(4.))
                            .rounded(px(6.))
                            .bg(color),
                    ),
            )
            .child(small(day.format("%a").to_string()))
    });
    div()
        .flex_1()
        .min_h(px(190.))
        .flex()
        .flex_col()
        .gap_2()
        .px_6()
        .py_4()
        .rounded(px(12.))
        .bg(theme.background)
        .child(section_label("This week", cx))
        .child(div().flex_1().min_h_0().flex().gap_3().children(bars))
}
