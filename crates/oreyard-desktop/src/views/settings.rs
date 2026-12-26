//! The Settings page: on the left a menu, on the right what's picked in it. First what's
//! about this world (how it looks in Minecraft's list, the game's rules, friends on other
//! networks, the server itself), then what's about Oreyard (its theme, notifications, Google
//! Drive, you).

use std::path::PathBuf;

use gpui::{Context, Div, Entity, FontWeight, IntoElement, Window, div, prelude::*, px, rgb};
use oreyard_core::ServerKind;
use oreyard_ui::{
    Avatar, Button, Icon, IconName, Link, Menu, MenuItem, Segmented, Stepper, Switch, Theme, fade,
    focus_ring, section_label, status_dot,
};

use crate::servers::{ServerEntry, Servers};
use crate::views::frame::Room;
use crate::views::people::server_icon;
use crate::views::shell::{Confirm, Copied, Page, Shell};
use crate::views::{memory_card, status, theme_page};
use crate::{community, numbers};

/// Minecraft's own defaults, for settings missing from `server.properties`.
const DEFAULT_MOTD: &str = "A Minecraft Server";
const DIFFICULTIES: [(&str, &str); 4] = [
    ("Peaceful", "peaceful"),
    ("Easy", "easy"),
    ("Normal", "normal"),
    ("Hard", "hard"),
];
const GAME_MODES: [(&str, &str); 3] = [
    ("Survival", "survival"),
    ("Creative", "creative"),
    ("Adventure", "adventure"),
];
const MAX_PLAYERS: u32 = 100;

/// How wide the settings get: further apart, a name and its switch no longer look like a pair.
const MAX_WIDTH: f32 = 640.;
/// The menu's width, and in a small window.
const MENU: f32 = 220.;
const SMALL_MENU: f32 = 168.;
const GAP: f32 = 24.;

/// The colours of Minecraft's own list of servers, which looks the same in every theme.
const LIST: u32 = 0x0f1115;
const LIST_NAME: u32 = 0xffffff;
const LIST_WORDS: u32 = 0xa8a8a8;
const LIST_BARS: u32 = 0x5fd94f;

/// The parts of the page, picked in the menu on its left.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Look,
    Game,
    Anywhere,
    Server,
    Theme,
    Notifications,
    Drive,
    You,
}

impl Section {
    /// What's about the world that's open, and what's about Oreyard itself.
    const WORLD: [Section; 4] = [
        Section::Look,
        Section::Game,
        Section::Anywhere,
        Section::Server,
    ];
    const OREYARD: [Section; 4] = [
        Section::Theme,
        Section::Notifications,
        Section::Drive,
        Section::You,
    ];

    fn label(self) -> &'static str {
        match self {
            Section::Look => "Look",
            Section::Game => "Game",
            Section::Anywhere => "From anywhere",
            Section::Server => "Server",
            Section::Theme => "Theme",
            Section::Notifications => "Notifications",
            Section::Drive => "Google Drive",
            Section::You => "You",
        }
    }

    fn icon(self) -> IconName {
        match self {
            Section::Look => IconName::Eye,
            Section::Game => IconName::Game,
            Section::Anywhere => IconName::Globe,
            Section::Server => IconName::Server,
            Section::Theme => IconName::Palette,
            Section::Notifications => IconName::Bell,
            Section::Drive => IconName::Cloud,
            Section::You => IconName::Person,
        }
    }

    /// The part with this name, for opening it while developing.
    #[cfg(debug_assertions)]
    pub fn called(label: &str) -> Option<Section> {
        let all = Section::WORLD.into_iter().chain(Section::OREYARD);
        all.into_iter()
            .find(|section| section.label().eq_ignore_ascii_case(label))
    }
}

/// `width`: how much room there is.
pub fn render(shell: &mut Shell, width: f32, window: &Window, cx: &mut Context<Shell>) -> Div {
    let world = shell.selected_name(cx);
    // Without a world, there's only Oreyard itself.
    if world.is_none() && Section::WORLD.contains(&shell.section) {
        shell.section = Section::Theme;
    }
    // A copy of Oreyard built without Google's app ID has no Google Drive.
    let has_drive = shell.servers.read(cx).cloud().is_some();
    if !has_drive && shell.section == Section::Drive {
        shell.section = Section::Theme;
    }
    let section = shell.section;
    let menu_width = if width < 860. { SMALL_MENU } else { MENU };
    let room = width - menu_width - GAP;

    let content = match (section, &world) {
        (Section::Theme, _) => theme_page::render(shell, room, window, cx),
        (Section::Notifications, _) => notifications(shell, cx),
        (Section::Drive, _) => google_drive(shell, cx),
        (Section::You, _) => you(shell, cx),
        (Section::Look, Some(name)) => look(shell, name, cx),
        (Section::Game, Some(name)) => game(shell, name, cx),
        (Section::Anywhere, Some(name)) => from_anywhere(shell, name, cx),
        (Section::Server, Some(name)) => server(shell, name, cx),
        (_, None) => div(),
    };
    let full_width = section == Section::Theme;
    let page = div()
        .when(!full_width, |page| page.max_w(px(MAX_WIDTH)))
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .text_size(px(24.))
                .line_height(px(32.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(section.label()),
        )
        .child(content);
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .gap(px(GAP))
        .child(div().flex_none().w(px(menu_width)).pt_3().child(menu(
            section,
            world.is_some(),
            has_drive,
            cx,
        )))
        // The menu stays; what's picked in it scrolls when the window is short.
        .child(
            div()
                .id(section.label())
                .flex_1()
                .min_w_0()
                .min_h_0()
                .overflow_y_scroll()
                // Room for rings and washes, which the edge would cut off.
                .mx(px(-8.))
                .px_2()
                .pt_1()
                .pb_2()
                .child(page),
        )
}

/// The settings of Oreyard itself, when there's no world yet to show them under.
pub fn without_a_world(
    shell: &mut Shell,
    room: &Room,
    window: &Window,
    cx: &mut Context<Shell>,
) -> impl IntoElement + use<> {
    let width = room.width - 2. * room.side();
    div()
        .absolute()
        .inset_0()
        .p(px(room.side()))
        .flex()
        .flex_col()
        .items_start()
        .child(
            Button::new("settings-back", "Back")
                .ghost()
                .icon(IconName::Left)
                .on_click(cx.listener(|shell, _event, _window, cx| shell.show(Page::Home, cx))),
        )
        .child(render(shell, width, window, cx).w_full())
}

fn menu(section: Section, has_world: bool, has_drive: bool, cx: &Context<Shell>) -> Menu {
    let world: &[Section] = if has_world { &Section::WORLD } else { &[] };
    let oreyard: Vec<Section> = Section::OREYARD
        .into_iter()
        .filter(|part| has_drive || *part != Section::Drive)
        .collect();
    let all: Vec<Section> = world
        .iter()
        .copied()
        .chain(oreyard.iter().copied())
        .collect();
    let items = |sections: &[Section]| {
        let item = |part: &Section| MenuItem::new(part.icon(), part.label());
        sections.iter().map(item).collect::<Vec<_>>()
    };
    let picked = all.iter().position(|part| *part == section).unwrap_or(0);
    let menu = Menu::new("settings-menu", picked);
    let menu = match has_world {
        true => menu.group("This world", items(world)),
        false => menu,
    };
    let shell = cx.entity().downgrade();
    menu.group("Oreyard", items(&oreyard))
        .on_pick(move |index, _window, cx| {
            let _ = shell.update(cx, |shell, cx| {
                shell.section = all[index];
                shell.confirm = None;
                cx.notify();
            });
        })
}

/// One setting: what it is on the left, what changes it on the right.
pub fn row(label: impl IntoElement, control: impl IntoElement) -> Div {
    div()
        .min_h(px(60.))
        .py_3()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        // The label gives way (it wraps); the control keeps its size.
        .child(div().flex_1().min_w_0().child(label))
        .child(div().flex_none().child(control))
}

/// Rows under each other, with a line between every two.
fn rows<const N: usize>(rows: [Div; N], theme: &Theme) -> Div {
    let rows = rows
        .into_iter()
        .enumerate()
        .map(|(index, row)| row.when(index > 0, |row| row.border_t_1().border_color(theme.border)));
    div().flex().flex_col().children(rows)
}

/// How the world looks in Minecraft, in the list friends pick it from.
fn look(shell: &mut Shell, name: &str, cx: &mut Context<Shell>) -> Div {
    let theme = *Theme::of(cx);
    let (saved, saved_title) = {
        let Some(entry) = shell.servers.read(cx).entry(name) else {
            return div();
        };
        let motd = entry.property("motd").unwrap_or(DEFAULT_MOTD).to_string();
        (motd, entry.server.title().to_string())
    };
    // The boxes start with this world's message and name (once per world shown).
    shell.load_motd(name, &saved, cx);
    shell.load_title(name, &saved_title, cx);
    let title_box = {
        let typed = shell.title.read(cx).text().trim().to_string();
        let edited = !typed.is_empty() && typed != saved_title;
        let input = shell.title.clone();
        let save = Button::new("save-title", "Save").on_click(cx.listener(
            move |shell, _event, _window, cx| {
                let text = input.read(cx).text().to_string();
                shell.rename(&text, cx);
            },
        ));
        div()
            .w(px(340.))
            .flex()
            .items_center()
            .gap_2()
            // Enter saves it too.
            .child(div().flex_1().min_w_0().child(shell.title.clone()))
            .children(edited.then(|| fade("save-title", div().flex_none().child(save))))
    };
    let Some(entry) = shell.servers.read(cx).entry(name) else {
        return div();
    };
    // What's in the box shows in the list right away.
    let message = shell.motd.read(cx).text().to_string();
    let edited = message != saved;
    let motd = shell.motd.clone();
    let save = Button::new("save-motd", "Save").on_click(cx.listener(
        move |shell, _event, _window, cx| {
            let text = motd.read(cx).text().to_string();
            shell.set_property("motd", &text, cx);
        },
    ));
    let message_box = div()
        .w(px(340.))
        .flex()
        .items_center()
        .gap_2()
        // Enter saves it too.
        .child(div().flex_1().min_w_0().child(shell.motd.clone()))
        .children(edited.then(|| fade("save-motd", div().flex_none().child(save))));
    let icon = Button::new("change-icon", "Change icon")
        .on_click(cx.listener(|shell, _event, _window, cx| shell.pick_icon(cx)));
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(in_minecrafts_list(entry, message, &theme))
        .child(rows(
            [
                row("Name", title_box),
                row("Message", message_box),
                row("Icon", icon),
            ],
            &theme,
        ))
}

/// The world as Minecraft's list of servers shows it.
fn in_minecrafts_list(entry: &ServerEntry, message: String, theme: &Theme) -> Div {
    let online = entry.activity.online().len();
    // How good the connection is: all five bars, as at home.
    let bars = div()
        .flex()
        .items_end()
        .gap(px(2.))
        .children((1..=5).map(|bar| {
            div()
                .w(px(3.))
                .h(px(2. + 2. * bar as f32))
                .bg(rgb(LIST_BARS))
        }));
    div()
        .flex()
        .items_center()
        .gap_4()
        .p_4()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .bg(rgb(LIST))
        .font_family(theme.mono_font)
        .text_size(px(14.))
        .line_height(px(24.))
        .child(server_icon(entry, 64., px(0.), theme))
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
                        .gap_3()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(rgb(LIST_NAME))
                                .child(entry.server.title().to_string()),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_color(rgb(LIST_WORDS))
                                .child(format!("{online}/{}", most_players(entry))),
                        )
                        .child(bars),
                )
                .child(
                    div()
                        .h(px(24.))
                        .truncate()
                        .text_color(rgb(LIST_WORDS))
                        .child(message),
                ),
        )
}

fn most_players(entry: &ServerEntry) -> u32 {
    entry
        .property("max-players")
        .and_then(|value| value.parse().ok())
        .unwrap_or(20)
}

/// The rules of the game.
fn game(shell: &Shell, name: &str, cx: &Context<Shell>) -> Div {
    let theme = *Theme::of(cx);
    let Some(entry) = shell.servers.read(cx).entry(name) else {
        return div();
    };
    let choice =
        |key: &'static str, choices: &'static [(&'static str, &'static str)], usual: &str| {
            let value = entry.property(key).unwrap_or(usual);
            let picked = choices.iter().position(|(_, choice)| *choice == value);
            Segmented::new(key, choices.iter().map(|(label, _)| *label), picked)
                .on_select(choice_handler(key, choices, cx))
        };
    // Switches and steppers hand over their new value as well as the click, so they reach the
    // shell through a weak handle (one that doesn't keep the window alive).
    let this = cx.entity().downgrade();
    let hurt = Switch::new("pvp", entry.property("pvp") != Some("false")).on_toggle({
        let this = this.clone();
        move |on, _event, _window, cx| {
            let value = if on { "true" } else { "false" };
            let _ = this.update(cx, |shell, cx| shell.set_property("pvp", value, cx));
        }
    });
    let most = most_players(entry);
    let players = Stepper::new("max-players", most.to_string())
        .limits(most > 1, most < MAX_PLAYERS)
        .on_step(move |step, _event, _window, cx| {
            let value = most.saturating_add_signed(step).clamp(1, MAX_PLAYERS);
            let _ = this.update(cx, |shell, cx| {
                shell.set_property("max-players", &value.to_string(), cx)
            });
        });
    rows(
        [
            row("Difficulty", choice("difficulty", &DIFFICULTIES, "easy")),
            row(
                "Game mode for new friends",
                choice("gamemode", &GAME_MODES, "survival"),
            ),
            row("Friends can hurt each other", hurt),
            row("Most players at once", players),
        ],
        &theme,
    )
}

/// Saves the picked choice of a [`Segmented`] as a setting.
fn choice_handler(
    key: &'static str,
    choices: &'static [(&'static str, &'static str)],
    cx: &Context<Shell>,
) -> impl Fn(usize, &gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static {
    let shell = cx.entity().downgrade();
    move |index, _event, _window, cx| {
        let Some((_, value)) = choices.get(index) else {
            return;
        };
        let _ = shell.update(cx, |shell, cx| shell.set_property(key, value, cx));
    }
}

/// Friends on other networks, through playit.gg: whether Oreyard is connected to it, this
/// world's address there, and connecting or disconnecting.
fn from_anywhere(shell: &Shell, name: &str, cx: &Context<Shell>) -> Div {
    let theme = *Theme::of(cx);
    let servers = shell.servers.read(cx);
    let Some(entry) = servers.entry(name) else {
        return div();
    };
    let internet = &servers.internet;
    if !internet.linked {
        let url = internet.linking.clone().map(|(url, _)| url);
        return rows(
            [row("Friends on other networks", connect(shell, name, url))],
            &theme,
        );
    }

    let asking = matches!(shell.confirm, Some(Confirm::Unlink));
    let address = match (
        servers.internet_address(entry),
        internet.problems.get(name).cloned(),
    ) {
        (Some(address), _) => {
            let to_copy = address.clone();
            let icon = match shell.copied == Some(Copied::Address) {
                true => IconName::Check,
                false => IconName::Copy,
            };
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .font_family(theme.mono_font)
                        .text_size(px(13.))
                        .child(address),
                )
                .child(
                    Button::only_icon("copy-anywhere", icon, "Copy")
                        .ghost()
                        .on_click(cx.listener(move |shell, _event, _window, cx| {
                            shell.copy(to_copy.clone(), cx)
                        })),
                )
        }
        (None, Some(problem)) => div()
            .max_w(px(400.))
            .text_color(theme.danger)
            .child(problem),
        (None, None) => div()
            .text_color(theme.muted_foreground)
            .child("Made when it starts"),
    };
    rows(
        [
            match asking {
                true => disconnect_question(name, cx),
                false => connection(internet.online, &theme, cx),
            },
            row("Address", address),
        ],
        &theme,
    )
}

/// The button that connects Oreyard to playit.gg; once clicked, the one that opens playit.gg
/// again to approve it.
fn connect(shell: &Shell, name: &str, url: Option<String>) -> Div {
    let servers = shell.servers.clone();
    let name = name.to_string();
    let Some(url) = url else {
        return div().child(
            Button::new("settings-connect-playit", "Connect playit.gg")
                .icon(IconName::Globe)
                .on_click(move |_event, _window, cx| {
                    let url = servers.update(cx, |servers, cx| servers.link_playit(&name, cx));
                    if let Some(url) = url {
                        cx.open_url(&url);
                    }
                }),
        );
    };
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            Button::new("settings-cancel-playit", "Cancel")
                .ghost()
                .on_click(move |_event, _window, cx| {
                    servers.update(cx, |servers, cx| servers.cancel_link(cx))
                }),
        )
        .child(
            Button::new("settings-approve-playit", "Approve on playit.gg")
                .icon(IconName::Globe)
                .on_click(move |_event, _window, cx| cx.open_url(&url)),
        )
}

/// Connected to playit.gg, and how that's going.
fn connection(online: bool, theme: &Theme, cx: &Context<Shell>) -> Div {
    let (word, color) = match online {
        true => ("Connected", theme.live),
        false => ("Connecting…", theme.busy),
    };
    let disconnect = Button::new("ask-unlink-playit", "Disconnect").on_click(cx.listener(
        |shell, _event, _window, cx| {
            shell.confirm = Some(Confirm::Unlink);
            cx.notify();
        },
    ));
    row(
        div()
            .flex()
            .items_center()
            .gap_3()
            .child("playit.gg")
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_color(theme.muted_foreground)
                    .child(status_dot(color))
                    .child(word),
            ),
        disconnect,
    )
}

fn disconnect_question(name: &str, cx: &Context<Shell>) -> Div {
    let name = name.to_string();
    let cancel = Button::new("unlink-cancel", "Cancel").on_click(cx.listener(
        |shell, _event, _window, cx| {
            shell.confirm = None;
            cx.notify();
        },
    ));
    let disconnect = Button::new("unlink-playit", "Disconnect")
        .danger()
        .on_click(cx.listener(move |shell, _event, _window, cx| {
            shell.confirm = None;
            shell
                .servers
                .update(cx, |servers, cx| servers.unlink_playit(&name, cx));
        }));
    row(
        "Friends outside your Wi\u{2011}Fi can't join until you connect again.",
        // Cancel where "Disconnect" was, so that clicking there twice doesn't disconnect.
        div().flex().gap_2().child(disconnect).child(cancel),
    )
}

/// The server behind the world: its memory, its files, and deleting it.
fn server(shell: &Shell, name: &str, cx: &Context<Shell>) -> Div {
    let theme = *Theme::of(cx);
    let servers = shell.servers.read(cx);
    let (Some(entry), Some(oreyard)) = (servers.entry(name), servers.oreyard()) else {
        return div();
    };
    let title = div()
        // As high as the button in it, so one coming and going moves nothing.
        .h(px(32.))
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .child(section_label("Memory", cx))
        .children(
            entry
                .needs_restart()
                .then(|| restart(&shell.servers, name, &theme)),
        );
    let memory = memory_card::render(entry, servers.pc_usage.back().copied(), &theme, cx);
    let folder = oreyard.server_dir(name);
    let world = entry
        .property("level-name")
        .filter(|level| !level.is_empty());
    let world = folder.join(world.unwrap_or("world"));
    // Not in the middle of something, and not started from a terminal.
    let deletable = entry.task.is_none() && (!entry.is_running() || entry.can_stop());
    div()
        .flex()
        .flex_col()
        .child(title)
        .child(memory.mt_2().mb_5())
        .child(
            rows(
                [
                    kind(entry, &shell.servers, name, &theme),
                    file("World folder", world, &theme, cx),
                    file("Server folder", folder.clone(), &theme, cx),
                    file(
                        "server.properties",
                        folder.join("server.properties"),
                        &theme,
                        cx,
                    ),
                    delete(deletable, &theme, cx),
                ],
                &theme,
            )
            .border_t_1()
            .border_color(theme.border),
        )
}

/// Vanilla or Fabric (Fabric loads mods). Paper keeps its worlds in other folders, so a
/// Paper world stays Paper.
fn kind(entry: &ServerEntry, shell_servers: &Entity<Servers>, name: &str, theme: &Theme) -> Div {
    let label = div()
        .flex()
        .flex_col()
        .child("Type")
        .children(entry.changing_to.map(|kind| {
            let doing = match kind {
                ServerKind::Fabric => "Adding Fabric\u{2026}",
                _ => "Taking Fabric out\u{2026}",
            };
            div()
                .text_size(px(12.))
                .line_height(px(16.))
                .text_color(theme.muted_foreground)
                .child(doing)
        }));
    let current = entry.changing_to.unwrap_or(entry.server.config.kind);
    if current == ServerKind::Paper {
        return row(
            label,
            div().text_color(theme.muted_foreground).child("Paper"),
        );
    }
    let name = name.to_string();
    let servers = shell_servers.clone();
    let switch = Segmented::new(
        "server-kind",
        ["Vanilla", "Fabric"],
        Some(usize::from(current == ServerKind::Fabric)),
    )
    // Only while the world is off and nothing else is going on.
    .disabled(entry.is_running() || entry.task.is_some())
    .on_select(move |index, _event, _window, cx| {
        let kind = match index {
            0 => ServerKind::Vanilla,
            _ => ServerKind::Fabric,
        };
        servers.update(cx, |servers, cx| servers.change_kind(&name, kind, cx));
    });
    row(label, switch)
}

/// A row that's all one button. `color`: of its words and its icon, if they have one.
fn button_row(
    label: &'static str,
    icon: Icon,
    theme: &Theme,
    enabled: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> Div {
    let (wash, ring) = (theme.hover, focus_ring(theme));
    div().py_1().child(
        div()
            .id(label)
            .relative()
            .mx(px(-8.))
            .h(px(44.))
            .px_2()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .rounded(theme.radius_small)
            .child(label)
            .child(icon)
            .when(!enabled, |row| row.opacity(0.5))
            .when(enabled, |row| {
                row.cursor_pointer()
                    .tab_index(0)
                    .hover(move |style| style.bg(wash))
                    .active(|style| style.top(px(1.)))
                    .focus_visible(move |style| style.shadow(ring))
                    .on_click(on_click)
            }),
    )
}

/// A file or folder of the world, opened with a click.
fn file(label: &'static str, path: PathBuf, theme: &Theme, cx: &Context<Shell>) -> Div {
    let icon = Icon::new(IconName::Out).color(theme.muted_foreground);
    let open = cx.listener(move |shell, _event, _window, cx| {
        if path.exists() {
            cx.open_with_system(&path);
        } else if let Some(name) = shell.selected_name(cx) {
            // Minecraft makes its files when it runs for the first time.
            shell.servers.update(cx, |servers, cx| {
                servers.say(&name, "Start your world once, then it's there.", false, cx)
            });
        }
    });
    button_row(label, icon, theme, true, open)
}

/// Deletes the world; the question comes in a window of its own.
fn delete(possible: bool, theme: &Theme, cx: &Context<Shell>) -> Div {
    let icon = Icon::new(IconName::Trash).color(theme.danger);
    let ask = cx.listener(|shell, _event, window: &mut Window, cx| {
        let Some(name) = shell.selected_name(cx) else {
            return;
        };
        shell.confirm = Some(Confirm::Delete {
            name,
            everything: false,
        });
        // For Escape.
        window.focus(&shell.dialog_focus, cx);
        cx.notify();
    });
    button_row("Delete this world", icon, theme, possible, ask).text_color(theme.danger)
}

/// "Restart to use it", for a change that counts from the next start.
fn restart(servers: &gpui::Entity<Servers>, name: &str, theme: &Theme) -> impl IntoElement + use<> {
    let servers = servers.clone();
    let name = name.to_string();
    fade(
        "restart-to-use-it",
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_color(theme.busy)
                    .child(Icon::new(IconName::Bolt).color(theme.busy))
                    .child("Restart to use it"),
            )
            .child(Button::new("restart", "Restart").small().on_click(
                move |_event, _window, cx| {
                    servers.update(cx, |servers, cx| servers.restart(&name, cx))
                },
            )),
    )
}

/// Whether Oreyard says when friends come, and what that looks like.
fn notifications(shell: &Shell, cx: &Context<Shell>) -> Div {
    let theme = *Theme::of(cx);
    let servers = shell.servers.read(cx);
    let on = servers.notifications;
    let switch = {
        let servers = shell.servers.clone();
        Switch::new("notifications", on).on_toggle(move |on, _event, _window, cx| {
            servers.update(cx, |servers, cx| servers.set_notifications(on, cx));
        })
    };
    let entry = shell
        .selected_name(cx)
        .and_then(|name| servers.entry(&name));
    // Not you: you'd know.
    let friend = entry.and_then(|entry| {
        let mut friends = entry.friends.iter().map(|friend| friend.name.as_str());
        friends.find(|name| servers.owner() != Some(*name))
    });
    let example = entry
        .zip(friend)
        .map(|(entry, friend)| notification(friend, entry.server.title(), on, &theme));
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(row("Show notifications", switch))
        .children(example)
}

/// One of the boxes that show in a corner of the screen.
fn notification(friend: &str, world: &str, on: bool, theme: &Theme) -> Div {
    div()
        .w(px(360.))
        .flex()
        .items_center()
        .gap_4()
        .p_4()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .bg(theme.popover)
        .when(!on, |example| example.opacity(0.5))
        .child(crate::logo::mark(40.))
        .child(
            div()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::MEDIUM)
                        .child(format!("{friend} joined")),
                )
                .child(
                    div()
                        .truncate()
                        .text_color(theme.muted_foreground)
                        .child(format!("{world} · 1 playing")),
                ),
        )
}

/// Backups in the player's own Google Drive: connecting their account, what's there, and
/// disconnecting.
fn google_drive(shell: &Shell, cx: &Context<Shell>) -> Div {
    let theme = *Theme::of(cx);
    let servers = shell.servers.read(cx);
    let Some(cloud) = servers.cloud() else {
        return div();
    };
    let problem = cloud
        .problem
        .clone()
        .map(|problem| div().pt_2().text_color(theme.danger).child(problem));
    let Some(email) = cloud.email.clone() else {
        let url = cloud.signing_in.as_ref().map(|(url, _)| url.clone());
        let state = match url.is_some() {
            true => ("Waiting for Google\u{2026}", theme.busy),
            false => ("Not connected", theme.muted_foreground),
        };
        return div()
            .flex()
            .flex_col()
            .child(rows(
                [row(drive_state(state, &theme), connect_drive(shell, url))],
                &theme,
            ))
            .children(problem);
    };
    let account = match shell.confirm == Some(Confirm::DisconnectDrive) {
        true => disconnect_drive_question(cx),
        false => {
            let disconnect = Button::new("ask-disconnect-drive", "Disconnect").on_click(
                cx.listener(|shell, _event, window, cx| {
                    shell.confirm = Some(Confirm::DisconnectDrive);
                    // For Escape.
                    window.focus(&shell.dialog_focus, cx);
                    cx.notify();
                }),
            );
            row(drive_state(("Connected", theme.live), &theme), disconnect)
        }
    };
    let muted = |text: String| div().text_color(theme.muted_foreground).child(text);
    let in_drive = match &cloud.files {
        None => muted("\u{2026}".into()),
        Some(files) => {
            let all = files.values().flatten();
            let (count, size) = all.fold((0, 0), |(count, size), b| (count + 1, size + b.size));
            muted(match count {
                0 => "None yet".into(),
                1 => format!("1 \u{b7} {}", status::size(size)),
                n => format!("{n} \u{b7} {}", status::size(size)),
            })
        }
    };
    let now = cloud.moving.as_ref().map(|moving| {
        let title = servers
            .entry(&moving.world)
            .map_or(moving.world.clone(), |entry| {
                entry.server.title().to_string()
            });
        let what = match moving.up {
            true => "Uploading",
            false => "Downloading",
        };
        row(what, muted(format!("{title} \u{b7} {}%", moving.percent())))
    });
    let open = button_row(
        "Open Google Drive",
        Icon::new(IconName::Out).color(theme.muted_foreground),
        &theme,
        true,
        |_event, _window, cx| cx.open_url(DRIVE_PAGE),
    );
    let mut list = vec![
        account,
        row("Account", muted(email)),
        row("Backups in Drive", in_drive),
    ];
    list.extend(now);
    list.push(open);
    let list = list
        .into_iter()
        .enumerate()
        .map(|(index, row)| row.when(index > 0, |row| row.border_t_1().border_color(theme.border)));
    div()
        .flex()
        .flex_col()
        .child(div().flex().flex_col().children(list))
        .children(problem)
}

/// Google Drive's own page, where the backups are in a folder of their own.
const DRIVE_PAGE: &str = "https://drive.google.com/drive/my-drive";

/// "Google Drive", and whether it's connected.
fn drive_state((word, color): (&'static str, gpui::Hsla), theme: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .gap_3()
        .child("Google Drive")
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_color(theme.muted_foreground)
                .child(status_dot(color))
                .child(word),
        )
}

/// Connect; once clicked, Cancel and the way back to Google's page.
fn connect_drive(shell: &Shell, url: Option<String>) -> Div {
    let servers = shell.servers.clone();
    let Some(url) = url else {
        return div().child(
            Button::new("connect-drive", "Connect")
                .icon(IconName::Cloud)
                .on_click(move |_event, _window, cx| {
                    let url = servers.update(cx, |servers, cx| servers.connect_drive(cx));
                    if let Some(url) = url {
                        cx.open_url(&url);
                    }
                }),
        );
    };
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(Button::new("cancel-drive", "Cancel").ghost().on_click(
            move |_event, _window, cx| {
                servers.update(cx, |servers, cx| servers.cancel_drive_sign_in(cx))
            },
        ))
        .child(
            Button::new("open-google", "Open Google")
                .icon(IconName::Out)
                .on_click(move |_event, _window, cx| cx.open_url(&url)),
        )
}

fn disconnect_drive_question(cx: &Context<Shell>) -> Div {
    let cancel = Button::new("disconnect-drive-cancel", "Cancel").on_click(cx.listener(
        |shell, _event, _window, cx| {
            shell.confirm = None;
            cx.notify();
        },
    ));
    let disconnect = Button::new("disconnect-drive", "Disconnect")
        .danger()
        .on_click(cx.listener(|shell, _event, _window, cx| {
            shell.confirm = None;
            shell
                .servers
                .update(cx, |servers, cx| servers.disconnect_drive(cx));
        }));
    row(
        "Backups stop going to Google Drive. The ones there stay.",
        // Cancel where "Disconnect" was, so that clicking there twice doesn't disconnect.
        div().flex().gap_2().child(disconnect).child(cancel),
    )
}

/// You: your name in Minecraft, and what Oreyard tells its makers.
fn you(shell: &Shell, cx: &Context<Shell>) -> Div {
    let theme = *Theme::of(cx);
    let servers = shell.servers.read(cx);
    let owner = servers.owner().unwrap_or_default().to_string();
    let change = Button::new("change-name", "Change name")
        .on_click(cx.listener(|shell, _event, window, cx| shell.open_setup(true, window, cx)));
    let name = div()
        .flex()
        .items_center()
        .gap_4()
        .child(Avatar::new(&owner, 48.))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(16.))
                .line_height(px(24.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(owner),
        );
    let share = {
        let servers = shell.servers.clone();
        Switch::new("share-numbers", servers.read(cx).sharing).on_toggle(
            move |on, _event, _window, cx| {
                servers.update(cx, |servers, cx| servers.set_sharing(on, cx));
            },
        )
    };
    let numbers = div()
        .flex()
        .items_center()
        .gap_3()
        .child("Share anonymous numbers")
        .child(
            Link::new("whats-sent", "What\u{2019}s sent")
                .quiet()
                .on_click(|_event, _window, cx| cx.open_url(numbers::WHATS_SENT)),
        );
    let help = div()
        .flex()
        .items_center()
        .gap_4()
        .child(
            Link::new("discord", "Discord")
                .icon(IconName::Chat)
                .on_click(|_event, _window, cx| cx.open_url(community::DISCORD)),
        )
        .child(
            Link::new("issues", "GitHub")
                .on_click(|_event, _window, cx| cx.open_url(community::ISSUES)),
        );
    rows(
        [
            row(name, change).py_4(),
            row(numbers, share),
            row("Help and ideas", help),
        ],
        &theme,
    )
}
