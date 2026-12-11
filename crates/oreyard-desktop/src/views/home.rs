//! Home: your world as a place. Whoever's on stands round the fire; at the bottom is a card
//! with what happened today, the world's numbers and how the PC is doing.

use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, SharedString, Window, div, prelude::*, px,
};
use oreyard_core::{Oreyard, ServerState, Timestamp, WorldFacts};
use oreyard_ui::{Button, IconName, Sky, Theme, fade, status_dot};

use crate::servers::{ServerEntry, Status, Task};
use crate::views::frame::Room;
use crate::views::land::{self, View, Wanted};
use crate::views::shell::{Page, Shell};
use crate::views::{camp, people, shelf, status, time};

/// How often the world's numbers are read again, in seconds (it walks the world's folder).
const WORLD_KEPT_FOR: i64 = 30;
/// Lag this recent makes the world "Slow".
const LAG_SHOWN_FOR: i64 = 5 * 60;
/// How much of the ground shows between the grass and the buttons at the bottom, on a page of
/// the usual height and on a low one.
const GROUND: f32 = 84.;
const GROUND_LOW: f32 = 52.;
/// At most this many faces of who was there the last time.
const FACES: usize = 8;

/// Numbers that come from files, kept for a moment: the page is drawn many times a second
/// while a server prints, and reading them each time would be wasteful.
pub struct Facts {
    server: String,
    read_at: Timestamp,
    pub(crate) world: WorldFacts,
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

/// Where the world is, as Home sees it.
#[derive(Clone, Copy, PartialEq)]
pub enum Phase {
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
    pub fn of(entry: &ServerEntry) -> Phase {
        match &entry.status {
            Status::Live(ServerState::Running) => Phase::On,
            Status::RunningElsewhere { .. } => Phase::Elsewhere,
            Status::Preparing(_) | Status::Live(ServerState::Starting) => Phase::Starting,
            Status::Live(ServerState::Stopping) => Phase::Stopping,
            Status::Live(ServerState::Crashed { .. }) | Status::Failed(_) => Phase::Problem,
            Status::Stopped | Status::Live(ServerState::Stopped) => Phase::Off,
        }
    }

    /// Nothing's running, so the page is about the last time.
    pub fn is_off(self) -> bool {
        matches!(self, Phase::Off | Phase::Problem)
    }
}

/// Is the world running slowly: did it fall behind in the last minutes?
pub fn is_slow(entry: &ServerEntry, now: Timestamp) -> bool {
    entry.last_lag.is_some_and(|lag| now - lag < LAG_SHOWN_FOR)
}

pub fn render(
    shell: &mut Shell,
    room: &Room,
    sky: &Sky,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let theme = *Theme::of(cx);
    let now = time::now();
    let Some(name) = shell.selected_name(cx) else {
        return div().into_any_element();
    };
    let servers = shell.servers.read(cx);
    let (Some(entry), Some(oreyard)) = (servers.entry(&name), servers.oreyard()) else {
        return div().into_any_element();
    };
    Facts::refresh(&mut shell.facts, oreyard, &name, now);
    let phase = Phase::of(entry);
    let here = camp::everyone(entry, servers.owner(), now);
    let can_say = phase == Phase::On && camp::friends(&here).0 > 0;
    let paint = land::paint_for(entry, &theme);

    let shelf_height = shelf::height();
    let under = room.side() + shelf_height + if room.low() { GROUND_LOW } else { GROUND };
    let wanted = Wanted {
        view: View::Home { under },
        paint,
        width: room.width,
        height: room.height,
        scale: window.scale_factor(),
    };
    let mut scene = std::mem::take(&mut shell.land);
    scene.want(wanted, |shell| &mut shell.land, cx);
    let crowd = match scene.painted() {
        Some(painted) => {
            camp::on_home(shell, painted, &name, &here, can_say, room, sky, window, cx)
        }
        None => Vec::new(),
    };
    let picture = scene.draw(theme.radius_panel);
    shell.land = scene;

    let Some(entry) = shell.servers.read(cx).entry(&name) else {
        return div().into_any_element();
    };
    let hello = hello(shell, entry, phase, &here, room, sky, now, cx);
    let catcher = shelf::catcher(shell, cx);
    let shelf = shelf::render(shell, entry, phase, room, sky, now, cx);
    div()
        .absolute()
        .inset_0()
        .children(picture)
        .children(crowd)
        .child(hello)
        .children(catcher)
        .child(
            div()
                .absolute()
                .left(px(room.side()))
                .right(px(room.side()))
                .bottom(px(room.side()))
                .h(px(shelf_height))
                .flex()
                .child(shelf),
        )
        .into_any_element()
}

/// Everyone, in the strip over another page. Nobody when the strip is too low to stand in.
pub fn people_on_the_strip(
    shell: &Shell,
    name: &str,
    room: &Room,
    strip: f32,
    window: &Window,
    cx: &mut Context<Shell>,
) -> Vec<AnyElement> {
    let Some(painted) = shell.strip.painted().filter(|_| strip > 100.) else {
        return Vec::new();
    };
    let servers = shell.servers.read(cx);
    let Some(entry) = servers.entry(name) else {
        return Vec::new();
    };
    let here = camp::everyone(entry, servers.owner(), time::now());
    camp::on_the_strip(painted, &here, room.width, window, cx)
}

/// The words over the land, and Start when it's off.
#[allow(clippy::too_many_arguments)]
fn hello(
    shell: &Shell,
    entry: &ServerEntry,
    phase: Phase,
    here: &[camp::Here],
    room: &Room,
    sky: &Sky,
    now: Timestamp,
    cx: &Context<Shell>,
) -> impl IntoElement + use<> {
    let words = headline(phase, camp::friends(here));
    let small = room.small() || room.low();
    let (top, size, line) = match () {
        _ if small => (76., 24., 32.),
        _ if room.height < 780. => (88., 40., 48.),
        _ => (108., 40., 48.),
    };
    let second = second_line(shell, entry, phase, here.len(), sky, now, cx);
    let action = action(shell, entry, phase, sky, cx);
    div()
        .absolute()
        .left(px(room.side()))
        .top(px(top))
        .max_w(px(room.width - 2. * room.side()))
        .text_color(sky.foreground)
        .flex()
        .flex_col()
        .items_start()
        .child(fade(
            format!("hello-{words}"),
            div()
                .text_size(px(size))
                .line_height(px(line))
                .font_weight(FontWeight::SEMIBOLD)
                .child(words.clone()),
        ))
        .children(second.map(|(key, line)| {
            fade(
                format!("second-{key}"),
                line.mt(px(6.))
                    .max_w(px(640.))
                    .text_size(px(16.))
                    .line_height(px(24.)),
            )
        }))
        .children(action.map(|action| div().mt(px(if small { 12. } else { 16. })).child(action)))
}

/// What Home says. `friends`: how many are on, and the first one's name.
fn headline(phase: Phase, friends: (usize, Option<&str>)) -> String {
    match (phase, friends) {
        (Phase::On, (1, Some(friend))) => format!("{friend} is here"),
        (Phase::On, (2.., _)) => format!("{} friends are here", friends.0),
        (Phase::On | Phase::Elsewhere, _) => "Your world is awake".into(),
        (Phase::Starting, _) => "Waking up".into(),
        (Phase::Stopping, _) => "Good night".into(),
        (Phase::Problem, _) => "Your world stopped".into(),
        (Phase::Off, _) => "Your world is asleep".into(),
    }
}

/// The line under it, when there's something to know: what it's doing, what went wrong, when
/// it was last on. With a name for what it means (see [`fade`]).
fn second_line(
    shell: &Shell,
    entry: &ServerEntry,
    phase: Phase,
    on: usize,
    sky: &Sky,
    now: Timestamp,
    cx: &Context<Shell>,
) -> Option<(&'static str, Div)> {
    let theme = *Theme::of(cx);
    let line = || div().flex().items_center().gap_2().text_color(sky.muted);
    let warning = |key: &'static str, words: String| {
        let line = line()
            .text_color(sky.foreground)
            .child(status_dot(theme.busy))
            .child(words);
        Some((key, line))
    };
    match phase {
        Phase::On => {
            let servers = shell.servers.read(cx);
            let room_for: Option<usize> = entry
                .property("max-players")
                .and_then(|max| max.trim().parse().ok());
            match servers.internet.problems.get(entry.name()) {
                _ if is_slow(entry, now) => warning("slow", "Running slowly".into()),
                _ if room_for.is_some_and(|max| on >= max) => {
                    warning("full", "Your world is full".into())
                }
                Some(problem) => warning("no-address", problem.clone()),
                None => None,
            }
        }
        Phase::Elsewhere => Some(("elsewhere", line().child("Started from a terminal"))),
        Phase::Starting => {
            let step = match &entry.status {
                // Before Minecraft runs: finding or fetching Java, the server file.
                Status::Preparing(step) => step.clone(),
                _ => entry.startup?.0.to_string(),
            };
            Some(("starting", line().child(step)))
        }
        Phase::Stopping => Some(("stopping", line().child("Saving your world"))),
        Phase::Problem => {
            let why = status::detail(&entry.status)?;
            Some((
                "problem",
                line()
                    .child(status_dot(theme.danger))
                    .child(div().min_w_0().child(why)),
            ))
        }
        Phase::Off => {
            if entry.task.is_some_and(|task| task != Task::Saving) {
                let (doing, _) = status::entry_label(entry, &theme);
                return warning("busy", doing.into());
            }
            let run = entry.activity.last_run()?;
            let there: Vec<String> = entry
                .activity
                .players_by_last_seen()
                .into_iter()
                .filter(|(_, record)| record.last_seen >= run.start)
                .map(|(name, _)| name.to_string())
                .collect();
            let words = format!(
                "Last on {}, for {}",
                time::ago(run.end, now),
                time::duration(run.end - run.start)
            );
            Some((
                "last-run",
                line()
                    .children(people::faces(&there, 24., FACES, &theme))
                    .child(words),
            ))
        }
    }
}

/// The button under the words: Start, and how far it is while it starts.
fn action(
    shell: &Shell,
    entry: &ServerEntry,
    phase: Phase,
    sky: &Sky,
    cx: &Context<Shell>,
) -> Option<Div> {
    let (servers, name) = (shell.servers.clone(), entry.name().to_string());
    match phase {
        Phase::Starting => {
            let percent = match entry.status {
                Status::Preparing(_) => 0,
                _ => entry.startup.map_or(0, |(_, percent)| percent),
            };
            Some(
                div().w(px(180.)).child(
                    Button::new("start", SharedString::from(format!("{percent}%")))
                        .huge()
                        .full_width()
                        .progress(f32::from(percent) / 100.),
                ),
            )
        }
        Phase::Off | Phase::Problem => {
            let again = phase == Phase::Problem;
            let start = Button::new("start", if again { "Start again" } else { "Start" })
                .icon(IconName::Play)
                .primary()
                .huge()
                .disabled(!entry.can_start())
                .on_click(move |_event, _window, cx| {
                    servers.update(cx, |servers, cx| servers.start(&name, cx))
                });
            let logs = again.then(|| {
                Button::new("logs", "Logs").on_sky(*sky).huge().on_click(
                    cx.listener(|shell, _event, _window, cx| shell.show(Page::Console, cx)),
                )
            });
            Some(div().flex().gap_2().child(start).children(logs))
        }
        _ => None,
    }
}

/// "yesterday" → "Yesterday".
pub fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or(String::new(), |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_says_who_is_here() {
        assert_eq!(headline(Phase::On, (0, None)), "Your world is awake");
        assert_eq!(headline(Phase::On, (1, Some("Riya"))), "Riya is here");
        assert_eq!(headline(Phase::On, (4, Some("Riya"))), "4 friends are here");
        assert_eq!(headline(Phase::Off, (0, None)), "Your world is asleep");
    }
}
