//! The Settings tab: how the server looks in Minecraft's list, the game's rules, memory, and
//! deleting it. A few settings in plain words; everything else is in `server.properties`.

use std::path::PathBuf;

use gpui::{Context, Entity, FontWeight, Hsla, IntoElement, SharedString, div, prelude::*, px};
use oreyard_ui::{
    Button, Card, Icon, IconName, IconTile, Link, MenuItem, Segmented, Stepper, Switch, Theme,
    status_dot,
};

use crate::servers::Servers;
use crate::views::memory_card;
use crate::views::shell::{Confirm, Page, Shell};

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
const MAX_WIDTH: f32 = 960.;

/// The parts of the page, picked in the menu on its left.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Look,
    Game,
    Anywhere,
    Server,
}

impl Section {
    const ALL: [Section; 4] = [
        Section::Look,
        Section::Game,
        Section::Anywhere,
        Section::Server,
    ];

    fn label(self) -> &'static str {
        match self {
            Section::Look => "Look",
            Section::Game => "Game",
            Section::Anywhere => "From anywhere",
            Section::Server => "Server",
        }
    }

    fn icon(self) -> IconName {
        match self {
            Section::Look => IconName::Eye,
            Section::Game => IconName::Game,
            Section::Anywhere => IconName::Globe,
            Section::Server => IconName::Server,
        }
    }
}

/// `narrow`: the window is small, so the menu is a row on top instead of a column on the left.
pub fn render(
    shell: &mut Shell,
    narrow: bool,
    cx: &mut Context<Shell>,
) -> impl IntoElement + use<> {
    let theme = Theme::of(cx).clone();
    let Some(name) = shell.selected_name(cx) else {
        return div();
    };
    let servers = shell.servers.read(cx);
    let (Some(entry), Some(oreyard)) = (servers.entry(&name), servers.oreyard()) else {
        return div();
    };
    let property = |key: &str| entry.property(key).map(str::to_string);
    let motd = property("motd").unwrap_or_else(|| DEFAULT_MOTD.to_string());
    let difficulty = property("difficulty").unwrap_or_else(|| "easy".into());
    let gamemode = property("gamemode").unwrap_or_else(|| "survival".into());
    let pvp = property("pvp").as_deref() != Some("false");
    let max_players: u32 = property("max-players")
        .and_then(|value| value.parse().ok())
        .unwrap_or(20);
    let memory = memory_card::render(
        card_with(
            "Memory",
            entry
                .needs_restart()
                .then(|| restart(&shell.servers, &name, &theme)),
        ),
        entry,
        servers.pc_usage.back().copied(),
        &theme,
        cx,
    );
    let internet = (
        servers.internet.linked,
        servers.internet.linking.clone().map(|(url, _)| url),
        servers.internet.online,
        servers.internet_address(entry),
        servers.internet.problems.get(&name).cloned(),
    );
    let title = entry.server.title().to_string();
    let folder = oreyard.server_dir(&name);
    let world = property("level-name").filter(|level| !level.is_empty());
    let world = world.unwrap_or_else(|| "world".into());
    let online = entry.activity.online().len();
    let icon = crate::views::people::server_icon(entry, 64., px(6.), &theme);

    // The message box starts with this server's message (once per server shown).
    shell.load_motd(&name, &motd, cx);
    // Switches and steppers hand over their new value as well as the click, so they reach the
    // shell through a weak handle (one that doesn't keep the window alive).
    let this = cx.entity().downgrade();

    // How it looks in Minecraft's server list.
    let preview = div()
        .flex()
        .items_center()
        .gap_3()
        .p_3()
        .rounded(theme.radius)
        .bg(gpui::rgb(0x0f1115))
        .font_family(theme.mono_font.clone())
        .text_size(px(14.))
        .line_height(px(22.))
        .child(icon)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .child(
                            div()
                                .text_color(gpui::white())
                                .truncate()
                                .child(title.clone()),
                        )
                        .child(
                            div()
                                .text_color(theme.text_muted)
                                .child(format!("{online}/{max_players}")),
                        ),
                )
                .child(
                    div()
                        .text_color(theme.text_muted)
                        .truncate()
                        .child(motd.clone()),
                ),
        );
    let motd_input = shell.motd.clone();
    let motd_from = shell.motd.clone();
    // Enter saves the message; a Save button shows too while it differs from the saved one.
    let edited = shell.motd.read(cx).text() != motd;
    let looks = card("In Minecraft's server list").child(preview).child(
        div()
            .flex()
            .gap(px(10.))
            .child(div().flex_1().min_w_0().child(motd_input))
            .when(edited, |row| {
                row.child(
                    Button::new("save-motd", "Save")
                        .primary()
                        .on_click(cx.listener(move |shell, _event, _window, cx| {
                            let text = motd_from.read(cx).text().to_string();
                            shell.set_property("motd", &text, cx);
                        })),
                )
            })
            .child(
                Button::new("change-icon", "Change icon")
                    .on_click(cx.listener(|shell, _event, _window, cx| shell.pick_icon(cx))),
            ),
    );

    // The rules of the game.
    let row = |label: &'static str, control: gpui::AnyElement| {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .min_h(px(60.))
            .py(px(10.))
            .border_t_1()
            .border_color(theme.surface_raised)
            // The label gives way (it wraps); the control keeps its size.
            .child(div().flex_1().min_w_0().text_size(px(15.)).child(label))
            .child(div().flex_none().child(control))
    };
    let pick =
        |choices: &[(&str, &str)], value: &str| choices.iter().position(|(_, v)| *v == value);
    let rules = div()
        .flex()
        .flex_col()
        .child(row(
            "Difficulty",
            Segmented::new(
                "difficulty",
                DIFFICULTIES.iter().map(|(label, _)| *label),
                pick(&DIFFICULTIES, &difficulty),
            )
            .on_select(choice_handler("difficulty", &DIFFICULTIES, cx))
            .into_any_element(),
        ))
        .child(row(
            "Game mode for new friends",
            Segmented::new(
                "gamemode",
                GAME_MODES.iter().map(|(label, _)| *label),
                pick(&GAME_MODES, &gamemode),
            )
            .on_select(choice_handler("gamemode", &GAME_MODES, cx))
            .into_any_element(),
        ))
        .child(row(
            "Friends can hurt each other",
            Switch::new("pvp", pvp)
                .on_toggle({
                    let this = this.clone();
                    move |on, _event, _window, cx| {
                        let value = if on { "true" } else { "false" };
                        let _ = this.update(cx, |shell, cx| shell.set_property("pvp", value, cx));
                    }
                })
                .into_any_element(),
        ))
        .child(row(
            "Most players at once",
            Stepper::new("max-players", max_players.to_string())
                .limits(max_players > 1, max_players < MAX_PLAYERS)
                .on_step({
                    let this = this.clone();
                    move |step, _event, _window, cx| {
                        let value = max_players
                            .saturating_add_signed(step)
                            .clamp(1, MAX_PLAYERS);
                        let _ = this.update(cx, |shell, cx| {
                            shell.set_property("max-players", &value.to_string(), cx)
                        });
                    }
                })
                .into_any_element(),
        ));
    let game = card("Game").pb_2().child(rules);

    // Friends on other networks, through playit.gg.
    let anywhere = from_anywhere(shell, &name, internet, &theme, cx);

    let files = card("Files").child(
        div()
            .flex()
            .flex_wrap()
            .gap_3()
            .child(file_tile(
                "Server folder",
                (IconName::Folder, theme.accent_hover),
                folder.clone(),
                &theme,
                cx,
            ))
            .child(file_tile(
                "server.properties",
                (IconName::File, theme.blue),
                folder.join("server.properties"),
                &theme,
                cx,
            ))
            .child(file_tile(
                "World folder",
                (IconName::Image, theme.success),
                folder.join(world),
                &theme,
                cx,
            )),
    );
    let section = shell.section;
    let content = div().flex().flex_col().gap_4().max_w(px(MAX_WIDTH));
    let content = match section {
        Section::Look => content.child(looks),
        Section::Game => content.child(game),
        Section::Anywhere => content.child(anywhere),
        Section::Server => content
            .child(memory)
            .child(files)
            .child(delete_card(shell, &name, &theme, cx)),
    };
    let menu = Section::ALL.into_iter().map(|part| {
        MenuItem::new(part.label(), part.icon(), part.label(), part == section).on_click(
            cx.listener(move |shell, _event, _window, cx| {
                shell.section = part;
                shell.confirm = None;
                cx.notify();
            }),
        )
    });
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .when(narrow, |page| page.flex_col().gap_4())
        .when(!narrow, |page| page.gap_6())
        .child(
            div()
                .flex_none()
                .flex()
                .gap_1()
                .when(narrow, |menu| menu.flex_wrap())
                .when(!narrow, |menu| menu.flex_col().w(px(212.)))
                .children(menu),
        )
        // The menu stays; what's picked in it scrolls when the window is short.
        .child(
            div()
                .id(section.label())
                .flex_1()
                .min_w_0()
                .min_h_0()
                .overflow_y_scroll()
                .child(content),
        )
}

/// A card with a heading.
fn card(title: &'static str) -> Card {
    card_with(title, None::<gpui::Div>)
}

/// A card with a heading, and something else at the end of that line.
fn card_with(title: &'static str, end: Option<impl IntoElement>) -> Card {
    Card::new().p_6().gap_4().child(
        div()
            // As tall as a small button, so one coming and going moves nothing.
            .min_h(px(36.))
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .text_size(px(18.))
                    .font_weight(FontWeight::BOLD)
                    .child(title),
            )
            .children(end),
    )
}

/// A file or folder of the server, opened with a click.
fn file_tile(
    label: &'static str,
    (icon, color): (IconName, Hsla),
    path: PathBuf,
    theme: &Theme,
    cx: &Context<Shell>,
) -> impl IntoElement + use<> {
    let hover = theme.surface_raised;
    div()
        .id(label)
        .flex_grow(1.)
        .flex_basis(px(220.))
        .flex()
        .items_center()
        .gap_3()
        .p_3()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .cursor_pointer()
        .hover(move |tile| tile.bg(hover))
        .child(IconTile::new(icon, color, 40.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(label),
        )
        .child(
            Icon::new(IconName::Out)
                .size(px(16.))
                .color(theme.text_muted),
        )
        .on_click(cx.listener(move |shell, _event, _window, cx| {
            if path.exists() {
                cx.open_with_system(&path);
            } else if let Some(name) = shell.selected_name(cx) {
                // Minecraft makes its files when it runs for the first time.
                shell.servers.update(cx, |servers, cx| {
                    servers.say(&name, "Start the server once, then it's there.", false, cx)
                });
            }
        }))
}

/// Deleting the server: what goes with it, and a question or two before it happens.
fn delete_card(
    shell: &Shell,
    name: &str,
    theme: &Theme,
    cx: &mut Context<Shell>,
) -> impl IntoElement + use<> {
    let servers = shell.servers.clone();
    let Some(entry) = servers.read(cx).entry(name) else {
        return div();
    };
    let title = entry.server.title().to_string();
    let (and_backups, its_backups) = match entry.backups.len() {
        0 => (String::new(), String::new()),
        1 => (" and 1 backup".to_string(), "its backup".to_string()),
        n => (format!(" and {n} backups"), format!("its {n} backups")),
    };
    let has_backups = !its_backups.is_empty();
    let running = entry.is_running();
    // Not in the middle of something, and not started from a terminal.
    let possible = entry.task.is_none() && (!running || entry.can_stop());
    let confirm = shell.confirm.clone();
    let asking = matches!(confirm, Some(Confirm::Delete | Confirm::DeleteEverything));

    let delete = |id: &'static str, label: &'static str, with_backups: bool| {
        let (servers, name) = (servers.clone(), name.to_string());
        Button::new(id, label)
            .danger()
            .small()
            .on_click(cx.listener(move |shell, _event, _window, cx| {
                shell.confirm = None;
                servers.update(cx, |servers, cx| servers.delete(&name, with_backups, cx));
                // Land somewhere calm, not on another server's Delete button.
                shell.page = Page::Overview;
            }))
    };
    let stops = if running { " It stops first." } else { "" };
    let question = match confirm {
        Some(Confirm::Delete) => Some((
            if has_backups {
                format!(
                    "This deletes its world.{stops} You can keep {its_backups}, so you could bring it back."
                )
            } else {
                format!("This deletes its world, and it has no backups.{stops}")
            },
            div()
                .child(if has_backups {
                    delete("delete-keep", "Delete, keep backups", false)
                } else {
                    delete("delete-keep", "Delete", false)
                })
                .when(has_backups, |buttons| {
                    buttons.child(
                        Button::new("delete-all-ask", "Delete with backups…")
                            .small()
                            .on_click(cx.listener(|shell, _event, _window, cx| {
                                shell.confirm = Some(Confirm::DeleteEverything);
                                cx.notify();
                            })),
                    )
                }),
        )),
        Some(Confirm::DeleteEverything) => Some((
            format!("Also delete {its_backups}? Then {title} can never be brought back."),
            div().child(delete("delete-all", "Delete everything", true)),
        )),
        _ => None,
    };

    div()
        .flex()
        .flex_col()
        .gap_4()
        .px_5()
        .py_4()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.danger.opacity(0.35))
        .bg(theme.danger.opacity(0.07))
        .child(
            div()
                .min_h(px(44.))
                .flex()
                .items_center()
                .gap_4()
                .child(IconTile::new(IconName::Trash, theme.danger, 44.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(15.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .truncate()
                                .child(format!("Delete {title}")),
                        )
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(theme.text_muted)
                                .child(format!("World{and_backups}")),
                        ),
                )
                .when(!asking, |row| {
                    row.child(
                        Button::new("delete", "Delete…")
                            .danger()
                            .disabled(!possible)
                            .on_click(cx.listener(|shell, _event, _window, cx| {
                                shell.confirm = Some(Confirm::Delete);
                                cx.notify();
                            })),
                    )
                }),
        )
        .children(question.map(|(text, buttons)| {
            div()
                .flex()
                .flex_col()
                .gap_3()
                .child(div().text_sm().child(text))
                .child(buttons.flex().flex_wrap().gap_2().child(cancel_button(cx)))
        }))
}

/// "Restart to use it", for a change that counts from the next start.
fn restart(servers: &Entity<Servers>, name: &str, theme: &Theme) -> impl IntoElement + use<> {
    let servers = servers.clone();
    let name = name.to_string();
    div()
        .flex()
        .items_center()
        .gap_3()
        .text_size(px(13.))
        .text_color(theme.busy)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(Icon::new(IconName::Bolt).size(px(15.)).color(theme.busy))
                .child("Restart to use it"),
        )
        .child(
            Button::new("restart", "Restart")
                .small()
                .on_click(move |_event, _window, cx| {
                    servers.update(cx, |servers, cx| servers.restart(&name, cx))
                }),
        )
}

/// Saves the picked choice of a [`Segmented`] as a setting.
fn choice_handler(
    key: &'static str,
    choices: &'static [(&'static str, &'static str)],
    cx: &mut Context<Shell>,
) -> impl Fn(usize, &gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static {
    let shell = cx.entity().downgrade();
    move |index, _event, _window, cx| {
        let Some((_, value)) = choices.get(index) else {
            return;
        };
        let _ = shell.update(cx, |shell, cx| shell.set_property(key, value, cx));
    }
}

fn cancel_button(cx: &mut Context<Shell>) -> impl IntoElement + use<> {
    Button::new(SharedString::from("delete-cancel"), "Cancel")
        .small()
        .on_click(cx.listener(|shell, _event, _window, cx| {
            shell.confirm = None;
            cx.notify();
        }))
}

/// The "From anywhere" card: whether Oreyard is connected to playit.gg, this server's address
/// for friends on other networks, and connecting or disconnecting.
fn from_anywhere(
    shell: &Shell,
    name: &str,
    (linked, linking, online, address, problem): (
        bool,
        Option<String>,
        bool,
        Option<String>,
        Option<String>,
    ),
    theme: &Theme,
    cx: &mut Context<Shell>,
) -> impl IntoElement + use<> {
    let servers = shell.servers.clone();
    let row = |label: &'static str, value: gpui::AnyElement| {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .min_h(px(60.))
            .py(px(10.))
            .border_t_1()
            .border_color(theme.surface_raised)
            .child(div().flex_1().min_w_0().text_size(px(15.)).child(label))
            .child(div().flex_none().min_w_0().child(value))
    };
    let card = |rows: gpui::Div| card("From anywhere").child(rows.flex().flex_col());

    if !linked {
        let action = match linking {
            Some(url) => div()
                .flex()
                .items_center()
                .gap_3()
                .child(
                    Button::new("settings-approve-playit", "Approve on playit.gg")
                        .small()
                        .icon(IconName::Globe)
                        .on_click(move |_event, _window, cx| cx.open_url(&url)),
                )
                .child(
                    Link::new("settings-cancel-playit", "Cancel")
                        .small()
                        .quiet()
                        .on_click(move |_event, _window, cx| {
                            servers.update(cx, |servers, cx| servers.cancel_link(cx))
                        }),
                )
                .into_any_element(),
            None => {
                let name = name.to_string();
                Button::new("settings-connect-playit", "Connect playit.gg")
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
        };
        return card(div().child(row("Friends on other networks", action)));
    }

    let (word, color) = if online {
        ("Connected", theme.success)
    } else {
        ("Connecting…", theme.busy)
    };
    let status = div()
        .flex()
        .items_center()
        .gap_2()
        .text_sm()
        .text_color(color)
        .child(status_dot(color))
        .child(word)
        .into_any_element();
    let address = match (address, problem) {
        (Some(address), _) => div()
            .font_family(theme.mono_font.clone())
            .text_sm()
            .child(address),
        (None, Some(problem)) => div().text_sm().text_color(theme.danger).child(problem),
        (None, None) => div()
            .text_sm()
            .text_color(theme.text_muted)
            .child("Made when it starts"),
    };
    let disconnect = if matches!(shell.confirm, Some(Confirm::Unlink)) {
        let name = name.to_string();
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(
                div()
                    .text_sm()
                    .text_color(theme.text_muted)
                    .child("Friends outside your Wi-Fi can't join until you connect again."),
            )
            .child(
                Button::new("unlink-playit", "Disconnect")
                    .danger()
                    .small()
                    .on_click(cx.listener(move |shell, _event, _window, cx| {
                        shell.confirm = None;
                        shell
                            .servers
                            .update(cx, |servers, cx| servers.unlink_playit(&name, cx));
                    })),
            )
            .child(cancel_button(cx))
            .into_any_element()
    } else {
        Link::new("ask-unlink-playit", "Disconnect")
            .small()
            .quiet()
            .on_click(cx.listener(|shell, _event, _window, cx| {
                shell.confirm = Some(Confirm::Unlink);
                cx.notify();
            }))
            .into_any_element()
    };
    card(
        div()
            .child(row("playit.gg", status))
            .child(row("Address", address.into_any_element()))
            .child(div().pt_2().child(disconnect)),
    )
}
