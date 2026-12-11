//! Why a friend can't join: what Oreyard can check from here, and, when that's all fine, what
//! to try about what they see on their screen.

use gpui::{
    AnyElement, ClipboardItem, Context, Div, FontWeight, IntoElement, SharedString, div,
    prelude::*, px,
};
use oreyard_core::{Reach, ServerState, Timestamp};
use oreyard_ui::{Button, Card, Icon, IconName, IconTile, Theme, section_label};

use crate::door::Visitor;
use crate::servers::{ServerEntry, Status};
use crate::views::shell::Shell;
use crate::views::time;

/// From this width on, the fixes and what friends see stand next to each other.
const WIDE: f32 = 900.;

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
fn help(seen: Seen, entry: &ServerEntry, address: &str) -> String {
    let mut lines = vec![
        format!("Can't join {}? Try this:", entry.server.title()),
        format!("• Minecraft {}", entry.server.config.version),
        format!("• Address: {address}"),
    ];
    lines.extend(
        fixes(seen, entry)
            .into_iter()
            // The version and the address are in there already.
            .filter(|fix| !matches!(fix.icon, IconName::Game | IconName::Copy))
            .map(|fix| format!("• {}: {}", fix.name, fix.text)),
    );
    lines.join("\n")
}

/// The panel that "Friend can't join?" opens. `width`: how wide the whole page is.
pub fn panel(
    shell: &Shell,
    entry: &ServerEntry,
    check: &JoinCheck,
    width: f32,
    theme: &Theme,
    cx: &Context<Shell>,
) -> Card {
    let title = div()
        .flex_none()
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_size(px(26.))
                .font_weight(FontWeight::BOLD)
                .child("Friend can't join?"),
        )
        .child(
            div()
                .id("close-join-check")
                .p_2()
                .rounded(px(8.))
                .cursor_pointer()
                .hover(|button| button.bg(theme.secondary))
                .child(
                    Icon::new(IconName::Cross)
                        .size(px(18.))
                        .color(theme.muted_foreground),
                )
                .on_click(cx.listener(|shell, _event, _window, cx| {
                    shell.join_check = None;
                    cx.notify();
                })),
        );

    let columns = if width >= WIDE { 3 } else { 2 };
    let seen = div()
        .flex_none()
        .grid()
        .grid_cols(columns)
        .gap(px(10.))
        .children(Seen::ALL.map(|seen| {
            let on = seen == check.seen;
            let hover = theme.secondary;
            div()
                .id(seen.label())
                .flex()
                .items_center()
                .h(px(46.))
                .px_4()
                .rounded(px(10.))
                .border_1()
                .border_color(if on { theme.primary } else { theme.border })
                .bg(if on {
                    theme.primary.opacity(0.12)
                } else {
                    theme.background
                })
                .font_family(theme.mono_font)
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .when(!on, |option| {
                    option
                        .text_color(theme.muted_foreground)
                        .cursor_pointer()
                        .hover(move |option| option.bg(hover))
                })
                .child(div().min_w_0().truncate().child(seen.label()))
                .on_click(cx.listener(move |shell, _event, _window, cx| {
                    if let Some(check) = &mut shell.join_check {
                        check.seen = seen;
                        cx.notify();
                    }
                }))
        }));

    let servers = shell.servers.clone();
    let name = entry.name().to_string();
    let message = help(
        check.seen,
        entry,
        &shell.servers.read(cx).address_for_friends(entry),
    );
    let copy = Button::new("copy-help", "Copy help for them")
        .primary()
        .icon(IconName::Copy)
        .on_click(move |_event, _window, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(message.clone()));
            servers.update(cx, |servers, cx| {
                servers.say(&name, "Copied. Send it to your friend.", true, cx);
            });
        });

    Card::new().p_0().min_h_0().child(
        div()
            .id("join-check")
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_1()
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .gap_5()
                    .p(px(28.))
                    .child(title)
                    .child(checks(shell, entry, Who::Anyone(check.since), theme, cx))
                    .child(section_label("What do they see?", cx))
                    .child(seen)
                    .child(
                        fix_box(fixes(check.seen, entry), theme)
                            .flex_1()
                            .child(copy),
                    ),
            ),
    )
}

/// Fixes under each other, in a box of their own; a button goes to the right of them.
pub fn fix_box(fixes: impl IntoIterator<Item = Fix>, theme: &Theme) -> Div {
    let fixes = div()
        .flex_1()
        .min_w(px(260.))
        .flex()
        .flex_col()
        .gap_5()
        .children(fixes.into_iter().map(|fix| {
            div()
                .flex()
                .items_center()
                .gap(px(14.))
                .child(IconTile::new(fix.icon, theme.chart_2, 42.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(15.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(fix.name),
                        )
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(theme.muted_foreground)
                                .child(fix.text),
                        ),
                )
        }));
    div()
        .flex_shrink_0()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_5()
        .p_6()
        .rounded(px(12.))
        .bg(theme.background)
        .child(fixes)
}

// ----- What Oreyard can check from here -----

/// Who the last check is about.
pub enum Who<'a> {
    /// This person, who reached the server but couldn't join.
    Visitor(&'a Visitor),
    /// Anyone who joined or tried to since then.
    Anyone(Timestamp),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Good,
    Bad,
    /// Not known yet, or not there yet.
    Waiting,
}

/// The way from a friend to the world, step by step.
pub fn checks(
    shell: &Shell,
    entry: &ServerEntry,
    who: Who,
    theme: &Theme,
    cx: &Context<Shell>,
) -> impl IntoElement + use<> {
    let name = entry.name().to_string();
    let servers = shell.servers.read(cx);

    let (world, about) = match &entry.status {
        Status::Live(ServerState::Running) | Status::RunningElsewhere { .. } => (
            State::Good,
            format!("Minecraft {}", entry.server.config.version),
        ),
        Status::Live(ServerState::Stopping) => (State::Waiting, "Stopping…".into()),
        _ if entry.is_running() => (State::Waiting, "Starting…".into()),
        _ => (State::Bad, "Off".into()),
    };
    let start = entry.can_start().then(|| {
        let (servers, name) = (shell.servers.clone(), name.clone());
        Button::new("check-start", "Start")
            .small()
            .primary()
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
            Who::Visitor(visitor) => row(
                format!("{} reached you", visitor.player),
                time::clock(visitor.last),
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
                    State::Waiting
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
    div()
        .id("checks")
        .flex_none()
        .flex()
        .flex_col()
        .px(px(22.))
        .py_2()
        .rounded(px(12.))
        .bg(theme.background)
        .children(rows.into_iter().enumerate().map(|(index, row)| {
            row.when(index > 0, |row| row.border_t_1().border_color(theme.border))
        }))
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
        return row("Your address works", "", State::Waiting, None, theme);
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
        Some(Reach::WifiOnly) => (State::Waiting, "Only on your Wi-Fi".into()),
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
    };
    div()
        .flex()
        .items_center()
        .gap(px(14.))
        .min_h(px(54.))
        .child(
            div()
                .size(px(30.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(color.opacity(0.15))
                .child(Icon::new(icon).size(px(15.)).color(color)),
        )
        .child(
            div()
                .flex_none()
                .text_size(px(15.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(name.into()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_right()
                .truncate()
                .text_size(px(14.))
                .text_color(theme.muted_foreground)
                .child(about.into()),
        )
        .children(button)
}
