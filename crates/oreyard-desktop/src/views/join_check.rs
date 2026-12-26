//! Why a friend can't join: what Oreyard can check from here, and, when that's all fine, what
//! to try about what they see on their screen.

use gpui::{
    AnyElement, ClipboardItem, Context, Div, FontWeight, IntoElement, SharedString, div,
    prelude::*, px,
};
use oreyard_core::{Reach, ServerState, Timestamp};
use oreyard_ui::{Button, Icon, IconName, Link, Pill, Theme, fade, section_label};

use crate::community;
use crate::door::Visitor;
use crate::servers::{ServerEntry, Status};
use crate::views::shell::Shell;
use crate::views::time;

/// How high one line is.
const LINE: f32 = 48.;

/// "Friend can't join?", while it's open.
pub struct JoinCheck {
    /// When it was opened: whoever joins after that got in.
    since: Timestamp,
    seen: Seen,
}

impl JoinCheck {
    pub fn new() -> JoinCheck {
        JoinCheck {
            since: time::now(),
            seen: Seen::UnknownHost,
        }
    }
}

/// What a friend sees on their screen. Minecraft tells the server nothing about these.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Seen {
    UnknownHost,
    TimedOut,
    Outdated,
    NotVerified,
    Disabled,
    SomethingElse,
}

impl Seen {
    const ALL: [Seen; 6] = [
        Seen::UnknownHost,
        Seen::TimedOut,
        Seen::Outdated,
        Seen::NotVerified,
        Seen::Disabled,
        Seen::SomethingElse,
    ];

    /// The words Minecraft uses.
    fn label(self) -> &'static str {
        match self {
            Seen::UnknownHost => "Unknown host",
            Seen::TimedOut => "Timed out",
            Seen::Outdated => "Outdated client",
            Seen::NotVerified => "Failed to verify",
            Seen::Disabled => "Multiplayer is disabled",
            Seen::SomethingElse => "Something else",
        }
    }
}

/// Something to try.
pub struct Fix {
    icon: IconName,
    name: String,
    text: String,
}

fn fix(icon: IconName, name: impl Into<String>, text: impl Into<String>) -> Fix {
    Fix {
        icon,
        name: name.into(),
        text: text.into(),
    }
}

/// When Minecraft can't check someone's account.
pub fn account_fixes() -> [Fix; 2] {
    [
        fix(
            IconName::Undo,
            "Restart Minecraft",
            "And the launcher, if they bought the game",
        ),
        fix(IconName::Info, "TLauncher?", "It can't join this world"),
    ]
}

/// What to try about what a friend sees.
fn fixes(seen: Seen, entry: &ServerEntry) -> Vec<Fix> {
    let version = || {
        fix(
            IconName::Game,
            format!("Use Minecraft {}", entry.server.config.version),
            "Pick it in the launcher",
        )
    };
    let paste = || {
        fix(
            IconName::Copy,
            "Paste the address again",
            "One wrong letter is enough",
        )
    };
    let hotspot = || {
        fix(
            IconName::Phone,
            "Try a phone's hotspot",
            "Works? Then their internet blocks it",
        )
    };
    let long = entry
        .long_address
        .as_ref()
        .map(|address| fix(IconName::Globe, "Try the long address", address));
    match seen {
        Seen::UnknownHost => [Some(paste()), long, Some(hotspot())]
            .into_iter()
            .flatten()
            .collect(),
        Seen::TimedOut => long.into_iter().chain([hotspot()]).collect(),
        Seen::Outdated => vec![version()],
        Seen::NotVerified if entry.checks_accounts() => account_fixes().into(),
        Seen::NotVerified => vec![fix(IconName::Undo, "Restart Minecraft", "And the launcher")],
        Seen::Disabled => vec![
            fix(
                IconName::Person,
                "Allow multiplayer",
                "In their Xbox account's privacy settings",
            ),
            fix(IconName::Info, "Under 18?", "A parent has to allow it"),
        ],
        Seen::SomethingElse => vec![
            version(),
            paste(),
            fix(
                IconName::Archive,
                "Take out the mods",
                "This world has none",
            ),
        ],
    }
}

/// What to send a friend: the fixes, as a message.
fn help(fixes: &[Fix], entry: &ServerEntry, address: &str) -> String {
    let mut lines = vec![
        format!("Can't join {}? Try this:", entry.server.title()),
        format!("• Minecraft {}", entry.server.config.version),
        format!("• Address: {address}"),
    ];
    lines.extend(
        fixes
            .iter()
            // The version and the address are in there already.
            .filter(|fix| !matches!(fix.icon, IconName::Game | IconName::Copy))
            .map(|fix| format!("• {}: {}", fix.name, fix.text)),
    );
    lines.join("\n")
}

/// A button that copies that message.
pub fn copy_help(shell: &Shell, entry: &ServerEntry, fixes: &[Fix], cx: &Context<Shell>) -> Button {
    let servers = shell.servers.clone();
    let name = entry.name().to_string();
    let address = servers.read(cx).address_for_friends(entry);
    let message = help(fixes, entry, &address);
    Button::new("copy-help", "Copy help")
        .icon(IconName::Copy)
        .on_click(move |_event, _window, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(message.clone()));
            servers.update(cx, |servers, cx| {
                servers.say(&name, "Copied. Send it to your friend.", true, cx);
            });
        })
}

/// What "Friend can't join?" opens.
pub fn panel(shell: &Shell, name: &str, cx: &Context<Shell>) -> Option<Div> {
    let theme = *Theme::of(cx);
    let check = shell.join_check.as_ref()?;
    let entry = shell.servers.read(cx).entry(name)?;
    let fixes = fixes(check.seen, entry);
    let copy = copy_help(shell, entry, &fixes, cx).large();
    // With the world off, waking it up is the page's one solid button.
    let copy = match entry.can_start() {
        true => copy,
        false => copy.primary(),
    };
    let title = div()
        .flex_none()
        .mb_2()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(24.))
                .line_height(px(32.))
                .font_weight(FontWeight::SEMIBOLD)
                .child("Friend can't join?"),
        )
        .child(copy)
        // The cross ends where everything else does.
        .child(
            div().mr(px(-12.)).child(
                Button::only_icon("close-join-check", IconName::Cross, "Close")
                    .ghost()
                    .large()
                    .on_click(cx.listener(|shell, _event, _window, cx| {
                        shell.join_check = None;
                        cx.notify();
                    })),
            ),
        );
    let seen = div()
        .flex_none()
        .flex()
        .flex_wrap()
        .gap_2()
        .children(Seen::ALL.map(|seen| {
            Pill::new(seen.label(), seen.label())
                .selected(seen == check.seen)
                .on_click(cx.listener(move |shell, _event, _window, cx| {
                    if let Some(check) = &mut shell.join_check {
                        check.seen = seen;
                        cx.notify();
                    }
                }))
        }));
    Some(
        div()
            .size_full()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.card)
            .child(
                div()
                    .id("join-check")
                    .size_full()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .px_6()
                    .py_5()
                    .child(title)
                    .child(checks(shell, entry, Who::Anyone(check.since), &theme, cx))
                    .child(div().flex_none().mt_1().mb_4().h(px(1.)).bg(theme.border))
                    .child(section_label("What do they see?", cx).flex_none().mb_3())
                    .child(seen)
                    .child(fade(
                        format!("fixes-{}", check.seen.label()),
                        fix_list(fixes, &theme).mt_2(),
                    ))
                    // When nothing here helps, people who've seen it before can.
                    .child(
                        div().flex_none().mt_4().child(
                            Link::new("ask-discord", "Ask on Discord")
                                .icon(IconName::Chat)
                                .on_click(|_event, _window, cx| cx.open_url(community::DISCORD)),
                        ),
                    ),
            ),
    )
}

/// Things to try, under each other.
pub fn fix_list(fixes: impl IntoIterator<Item = Fix>, theme: &Theme) -> Div {
    div()
        .flex_none()
        .flex()
        .flex_col()
        .children(fixes.into_iter().map(|fix| {
            let icon = Icon::new(fix.icon).color(theme.muted_foreground);
            let about = div().child(fix.text);
            line(icon, fix.name, about, None, theme)
        }))
}

/// A line: what it is on the left, more about it on the right, and maybe a button.
fn line(
    icon: Icon,
    name: impl Into<SharedString>,
    about: Div,
    button: Option<AnyElement>,
    theme: &Theme,
) -> Div {
    div()
        .h(px(LINE))
        .flex_none()
        .flex()
        .items_center()
        .gap_3()
        .child(icon)
        .child(
            div()
                .flex_none()
                .font_weight(FontWeight::MEDIUM)
                .child(name.into()),
        )
        .child(
            about
                .flex_1()
                .min_w_0()
                .text_right()
                .truncate()
                .text_color(theme.muted_foreground),
        )
        .children(button)
}

// ----- What Oreyard can check from here -----

/// Who the last check is about.
pub enum Who<'a> {
    /// This person, who reached the world but couldn't join; and how often they tried.
    Visitor(&'a Visitor, String),
    /// Anyone who joined or tried to since then.
    Anyone(Timestamp),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Good,
    Bad,
    /// Not known yet, or not there yet.
    Waiting,
    /// It works at home, and nowhere else.
    Home,
    Off,
}

impl State {
    /// With the world like this: what something is that can't be told yet.
    fn unknown(self) -> State {
        match self {
            State::Off => State::Off,
            _ => State::Waiting,
        }
    }
}

/// The way from a friend to the world, step by step.
pub fn checks(
    shell: &Shell,
    entry: &ServerEntry,
    who: Who,
    theme: &Theme,
    cx: &Context<Shell>,
) -> Div {
    let name = entry.name().to_string();
    let servers = shell.servers.read(cx);

    let (world, about) = match &entry.status {
        Status::Live(ServerState::Running) | Status::RunningElsewhere { .. } => (
            State::Good,
            format!("Minecraft {}", entry.server.config.version),
        ),
        Status::Live(ServerState::Stopping) => (State::Waiting, "Stopping…".into()),
        _ if entry.is_running() => (State::Waiting, "Starting…".into()),
        _ => (State::Off, "Off".into()),
    };
    let start = entry.can_start().then(|| {
        let (servers, name) = (shell.servers.clone(), name.clone());
        Button::new("check-start", "Start")
            .small()
            .icon(IconName::Play)
            .on_click(move |_event, _window, cx| {
                servers.update(cx, |servers, cx| servers.start(&name, cx))
            })
            .into_any_element()
    });
    let rows = [
        row("Your world is on", about, world, start, theme),
        address_row(shell, entry, world, theme, cx),
        match who {
            Who::Visitor(visitor, tries) => row(
                format!("{} reached you", visitor.player),
                tries,
                State::Good,
                None,
                theme,
            ),
            Who::Anyone(since) => {
                let online = entry.activity.online();
                let joined = online
                    .iter()
                    .find(|(player, when)| {
                        let you = servers
                            .owner()
                            .is_some_and(|o| o.eq_ignore_ascii_case(player));
                        *when >= since && !you
                    })
                    .map(|(player, _)| format!("{player} joined"));
                let tried = || {
                    let visitor = entry.door.visitors().iter().find(|v| v.last >= since)?;
                    Some(visitor.player.clone())
                };
                let someone = joined.or_else(tried);
                let state = if someone.is_some() {
                    State::Good
                } else {
                    world.unknown()
                };
                row(
                    "Your friend reached you",
                    someone.unwrap_or_else(|| "Nobody yet".into()),
                    state,
                    None,
                    theme,
                )
            }
        },
    ];
    div().flex_none().flex().flex_col().children(rows)
}

/// Does the address friends use lead to the world?
fn address_row(
    shell: &Shell,
    entry: &ServerEntry,
    world: State,
    theme: &Theme,
    cx: &Context<Shell>,
) -> Div {
    let servers = shell.servers.read(cx);
    let internet = &servers.internet;
    let address = servers.address_for_friends(entry);
    if world != State::Good {
        return row("Your address works", "", world.unknown(), None, theme);
    }
    let (state, about) = match entry.reach {
        None => (State::Waiting, "Checking…".to_string()),
        Some(Reach::Works) => (State::Good, address),
        Some(Reach::AddressSilent) => (State::Bad, "Doesn't answer".into()),
        Some(Reach::AddressUnknown) => (State::Bad, "No internet".into()),
        Some(Reach::ServerSilent) => (State::Waiting, "Checking…".into()),
        Some(Reach::WifiOnly) if internet.linked => match internet.problems.get(entry.name()) {
            Some(problem) => (State::Bad, problem.clone()),
            None => (State::Waiting, "Making it…".into()),
        },
        Some(Reach::WifiOnly) => (State::Home, "Your Wi-Fi only".into()),
    };
    let offer = entry.reach == Some(Reach::WifiOnly) && !internet.linked && entry.is_ours();
    let button = offer.then(|| match internet.linking.clone() {
        Some((url, _)) => Button::new("check-approve", "Approve on playit.gg")
            .small()
            .icon(IconName::Globe)
            .on_click(move |_event, _window, cx| cx.open_url(&url))
            .into_any_element(),
        None => {
            let (servers, name) = (shell.servers.clone(), entry.name().to_string());
            Button::new("check-anywhere", "From anywhere")
                .small()
                .icon(IconName::Globe)
                .on_click(move |_event, _window, cx| {
                    let url = servers.update(cx, |servers, cx| servers.link_playit(&name, cx));
                    if let Some(url) = url {
                        cx.open_url(&url);
                    }
                })
                .into_any_element()
        }
    });
    row("Your address works", about, state, button, theme)
}

fn row(
    name: impl Into<SharedString>,
    about: impl Into<SharedString>,
    state: State,
    button: Option<AnyElement>,
    theme: &Theme,
) -> Div {
    let (icon, color) = match state {
        State::Good => (IconName::Check, theme.live),
        State::Bad => (IconName::Cross, theme.danger),
        State::Waiting => (IconName::Clock, theme.busy),
        State::Home => (IconName::Wifi, theme.busy),
        State::Off => (IconName::Clock, theme.muted_foreground),
    };
    let icon = Icon::new(icon).color(color);
    line(icon, name, div().child(about.into()), button, theme)
}
