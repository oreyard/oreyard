//! The Settings tab: how the server looks in Minecraft's list, the game's rules, backups,
//! memory, and deleting it. A few settings in plain words; everything else is in `server.properties`.

use gpui::{Context, FontWeight, IntoElement, SharedString, div, prelude::*, px};
use oreyard_core::{AfterStop, BackupRules, KeepFor, MIN_MEMORY_MB, max_server_memory_mb};
use oreyard_ui::{
    Button, Card, IconName, Link, Segmented, Slider, Stepper, Switch, Theme, section_label,
    status_dot,
};

use crate::views::shell::{Confirm, Page, Shell};
use crate::views::status;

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
const AFTER_STOP: [(&str, AfterStop); 3] = [
    ("If someone played", AfterStop::IfPlayed),
    ("Every time", AfterStop::Always),
    ("Never", AfterStop::Never),
];
const KEEP_FOR: [(&str, KeepFor); 3] = [
    ("1 week", KeepFor::Week),
    ("2 weeks", KeepFor::TwoWeeks),
    ("1 month", KeepFor::Month),
];
const MEMORY_STEP_MB: u32 = 512;
/// The slider's top when the PC's memory can't be found out.
const DEFAULT_MAX_MEMORY_MB: u32 = 8192;
const MAX_PLAYERS: u32 = 100;

/// `narrow`: the window is small, so the cards stack in one column instead of two.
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
    let memory = entry.server.config.memory_mb;
    let rules = entry.server.config.backups;
    let internet = (
        servers.internet.linked,
        servers.internet.linking.clone().map(|(url, _)| url),
        servers.internet.online,
        servers.internet_address(entry),
        servers.internet.problems.get(&name).cloned(),
    );
    // The name people see (its title), next to `name`, the folder name the code works with.
    let title = entry.server.title().to_string();
    let busy = entry.task.is_some();
    let running = entry.is_running();
    let backup_count = entry.backups.len();
    let its_backups = match backup_count {
        1 => "its backup".to_string(),
        n => format!("its {n} backups"),
    };
    let properties_file = oreyard.server_dir(&name).join("server.properties");
    let online = entry.activity.online().len();
    let icon = crate::views::people::server_icon(entry, 48., px(4.), &theme);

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
        .p_2()
        .rounded(px(6.))
        .bg(gpui::rgb(0x0f1115))
        .font_family(theme.mono_font.clone())
        .text_size(px(13.))
        .line_height(px(18.))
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
    let looks = Card::new()
        .gap_3()
        .child(section_label("How friends see it in Minecraft", cx))
        .child(preview)
        .child(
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
            .py(px(10.))
            .border_t_1()
            .border_color(theme.surface_raised)
            // The label gives way (it wraps); the control keeps its size.
            .child(div().flex_1().min_w_0().text_sm().child(label))
            .child(div().flex_none().child(control))
    };
    let pick =
        |choices: &[(&str, &str)], value: &str| choices.iter().position(|(_, v)| *v == value);
    let game = Card::new()
        .child(div().pb_2().child(section_label("The game", cx)))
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

    // Backups made by themselves: when, and for how long they're kept.
    let set_rules = |change: fn(BackupRules, usize) -> Option<BackupRules>| {
        let this = this.clone();
        move |index: usize, _: &gpui::ClickEvent, _: &mut gpui::Window, cx: &mut gpui::App| {
            if let Some(rules) = change(rules, index) {
                let _ = this.update(cx, |shell, cx| shell.set_backup_rules(rules, cx));
            }
        }
    };
    let backups = Card::new()
        .child(div().pb_2().child(section_label("Backups", cx)))
        .child(row(
            "Back up when it stops",
            Segmented::new(
                "after-stop",
                AFTER_STOP.iter().map(|(label, _)| *label),
                AFTER_STOP.iter().position(|(_, v)| *v == rules.after_stop),
            )
            .on_select(set_rules(|rules, index| {
                let (_, after_stop) = AFTER_STOP.get(index)?;
                Some(BackupRules {
                    after_stop: *after_stop,
                    ..rules
                })
            }))
            .into_any_element(),
        ))
        .child(row(
            "Keep them for",
            Segmented::new(
                "keep-for",
                KEEP_FOR.iter().map(|(label, _)| *label),
                KEEP_FOR.iter().position(|(_, v)| *v == rules.keep_for),
            )
            .on_select(set_rules(|rules, index| {
                let (_, keep_for) = KEEP_FOR.get(index)?;
                Some(BackupRules {
                    keep_for: *keep_for,
                    ..rules
                })
            }))
            .into_any_element(),
        ));

    // Friends on other networks, through playit.gg.
    let anywhere = from_anywhere(shell, &name, internet, &theme, cx);

    // Memory: a slider in half-gigabyte steps, from the least that works to half the PC.
    let max_memory = max_server_memory_mb()
        .unwrap_or(DEFAULT_MAX_MEMORY_MB)
        .max(memory);
    let steps = ((max_memory - MIN_MEMORY_MB) / MEMORY_STEP_MB + 1) as usize;
    let at = (memory.saturating_sub(MIN_MEMORY_MB) / MEMORY_STEP_MB) as usize;
    let memory_card = Card::new()
        .gap_2()
        .child(section_label("Memory", cx))
        .child(
            div()
                .text_size(px(15.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(status::memory(memory)),
        )
        .child(Slider::new("memory", at, steps).on_change({
            let this = this.clone();
            move |step, _window, cx| {
                let value = MIN_MEMORY_MB + step as u32 * MEMORY_STEP_MB;
                let _ = this.update(cx, |shell, cx| shell.set_memory(value, cx));
            }
        }))
        .when(running, |card| {
            card.child(
                div()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child("Used from the next start."),
            )
        });

    // Everything else, and deleting.
    let confirm = shell.confirm.clone();
    let delete_area = match confirm {
        Some(Confirm::Delete) => {
            let keep = shell.servers.clone();
            let server = name.clone();
            div()
                .flex()
                .flex_col()
                .gap_3()
                .p_3()
                .rounded(theme.radius_small)
                .border_1()
                .border_color(theme.danger)
                .child(div().text_sm().child(if backup_count > 0 {
                    format!("Delete {title}? This deletes its world. You can keep {its_backups}, so you could bring it back.")
                } else {
                    format!("Delete {title}? This deletes its world, and it has no backups.")
                }))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            Button::new(
                                "delete-keep",
                                if backup_count > 0 { "Delete, keep backups" } else { "Delete" },
                            )
                            .danger()
                            .small()
                            .on_click(cx.listener(move |shell, _event, _window, cx| {
                                shell.confirm = None;
                                keep.update(cx, |servers, cx| servers.delete(&server, false, cx));
                                // Land somewhere calm, not on another server's Delete button.
                                shell.page = Page::Overview;
                            })),
                        )
                        .when(backup_count > 0, |buttons| {
                            buttons.child(
                                Button::new("delete-all-ask", "Delete with backups…")
                                    .small()
                                    .on_click(cx.listener(|shell, _event, _window, cx| {
                                        shell.confirm = Some(Confirm::DeleteEverything);
                                        cx.notify();
                                    })),
                            )
                        })
                        .child(cancel_button(cx)),
                )
        }
        Some(Confirm::DeleteEverything) => {
            let servers = shell.servers.clone();
            let server = name.clone();
            div()
                .flex()
                .flex_col()
                .gap_3()
                .p_3()
                .rounded(theme.radius_small)
                .border_1()
                .border_color(theme.danger)
                .child(div().text_sm().child(format!(
                    "Also delete {its_backups}? Then {title} can never be brought back."
                )))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            Button::new("delete-all", "Delete everything")
                                .danger()
                                .small()
                                .on_click(cx.listener(move |shell, _event, _window, cx| {
                                    shell.confirm = None;
                                    servers.update(cx, |servers, cx| {
                                        servers.delete(&server, true, cx)
                                    });
                                    shell.page = Page::Overview;
                                })),
                        )
                        .child(cancel_button(cx)),
                )
        }
        _ => div().child(
            Button::new("delete", "Delete this server…")
                .danger()
                .full_width()
                .disabled(busy || running)
                .on_click(cx.listener(|shell, _event, _window, cx| {
                    shell.confirm = Some(Confirm::Delete);
                    cx.notify();
                })),
        ),
    };
    let rest = Card::new()
        .gap(px(10.))
        .child(section_label("Everything else", cx))
        .child(
            Link::new("open-properties", "Open server.properties")
                .on_click(move |_event, _window, cx| cx.open_with_system(&properties_file)),
        );
    let delete = div()
        .flex()
        .flex_col()
        .gap_2()
        .child(delete_area)
        .when(running, |area| {
            area.child(
                div()
                    .text_size(px(13.))
                    .text_color(theme.text_muted)
                    .child("Stop the server to delete it."),
            )
        });

    // Scrolls when the window is short. (Wrapped in a plain box so every way out of this
    // function gives the same kind of element.)
    div().flex_1().min_h_0().flex().flex_col().child(
        div()
            .id("settings")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .when(narrow, |columns| columns.flex_col())
                    .gap_4()
                    .items_start()
                    .child(
                        div()
                            .flex_1()
                            .w_full()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .child(looks)
                            .child(game)
                            .child(backups)
                            .child(anywhere),
                    )
                    .child(
                        div()
                            .when(narrow, |column| column.w_full())
                            .when(!narrow, |column| column.w(px(260.)))
                            .flex_none()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .child(memory_card)
                            .child(rest)
                            .child(delete),
                    ),
            ),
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
            .py(px(10.))
            .border_t_1()
            .border_color(theme.surface_raised)
            .child(div().flex_1().min_w_0().text_sm().child(label))
            .child(div().flex_none().min_w_0().child(value))
    };
    let card = Card::new().child(div().pb_2().child(section_label("From anywhere", cx)));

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
        return card.child(row("Friends on other networks", action));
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
    card.child(row("playit.gg", status))
        .child(row("Address", address.into_any_element()))
        .child(div().pt_2().child(disconnect))
}
