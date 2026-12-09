//! The Settings tab: how the server looks in Minecraft's list, the game's rules, memory, and
//! deleting it. A few settings in plain words; everything else is in `server.properties`.

use gpui::{Context, FontWeight, IntoElement, SharedString, div, prelude::*, px};
use oreyard_core::{MIN_MEMORY_MB, max_server_memory_mb, total_memory_mb};
use oreyard_ui::{Button, Card, Segmented, Stepper, Switch, Theme, section_label};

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
const MEMORY_STEP_MB: u32 = 512;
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
    let property = |key: &str| oreyard.server_property(&name, key);
    let motd = property("motd").unwrap_or_else(|| DEFAULT_MOTD.to_string());
    let difficulty = property("difficulty").unwrap_or_else(|| "easy".into());
    let gamemode = property("gamemode").unwrap_or_else(|| "survival".into());
    let pvp = property("pvp").as_deref() != Some("false");
    let max_players: u32 = property("max-players")
        .and_then(|value| value.parse().ok())
        .unwrap_or(20);
    let memory = entry.server.config.memory_mb;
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

    // The message box starts with this server's message (once per server shown).
    shell.load_motd(&name, &motd, cx);
    // Switches and steppers hand over their new value as well as the click, so they reach the
    // shell through a weak handle (one that doesn't keep the window alive).
    let this = cx.entity().downgrade();

    // How it looks in Minecraft's server list.
    let preview = div()
        .flex()
        .gap_3()
        .p_3()
        .rounded(theme.radius_small)
        .bg(gpui::rgb(0x0f0f12))
        .font_family(theme.mono_font.clone())
        .child(
            div()
                .size(px(48.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .bg(theme.surface_raised)
                .text_xl()
                .font_weight(FontWeight::BOLD)
                .text_color(theme.accent)
                .child(
                    title
                        .chars()
                        .next()
                        .map(|c| c.to_uppercase().to_string())
                        .unwrap_or_default(),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .child(div().text_color(theme.text).truncate().child(title.clone()))
                        .child(
                            div()
                                .text_color(theme.text_muted)
                                .child(format!("{online}/{max_players}")),
                        ),
                )
                .child(div().text_color(theme.text_muted).truncate().child(motd)),
        );
    let motd_input = shell.motd.clone();
    let motd_from = shell.motd.clone();
    let looks = Card::new()
        .gap_3()
        .child(section_label("How friends see it in Minecraft", cx))
        .child(preview)
        .child(
            div()
                .text_size(px(13.))
                .text_color(theme.text_muted)
                .child("Message under the name"),
        )
        .child(
            div()
                .flex()
                .gap_2()
                .child(div().flex_1().child(motd_input))
                .child(Button::new("save-motd", "Save").on_click(cx.listener(
                    move |shell, _event, _window, cx| {
                        let text = motd_from.read(cx).text().to_string();
                        shell.set_property("motd", &text, cx);
                    },
                ))),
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

    // Memory.
    let max_memory = max_server_memory_mb();
    let pc = total_memory_mb()
        .map(|total| format!("of this PC's {}", status::memory(round_to_gb(total))))
        .unwrap_or_default();
    let memory_card = Card::new()
        .gap_3()
        .child(section_label("Memory for the server", cx))
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(
            Stepper::new("memory", status::memory(memory))
                .limits(
                    memory > MIN_MEMORY_MB,
                    max_memory.is_none_or(|max| memory + MEMORY_STEP_MB <= max),
                )
                .on_step({
                    let this = this.clone();
                    move |step, _event, _window, cx| {
                        let value = if step > 0 {
                            memory + MEMORY_STEP_MB
                        } else {
                            memory.saturating_sub(MEMORY_STEP_MB).max(MIN_MEMORY_MB)
                        };
                        let _ = this.update(cx, |shell, cx| shell.set_memory(value, cx));
                    }
                })
                )
                .child(div().text_sm().text_color(theme.text_muted).child(pc)),
        )
        .child(
            div()
                .text_size(px(13.))
                .text_color(theme.text_muted)
                .child(if running {
                    "Used from the next start. More helps with many friends; the PC itself needs room too."
                } else {
                    "More helps with many friends; the PC itself needs room too."
                }),
        );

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
                .small()
                .disabled(busy || running)
                .on_click(cx.listener(|shell, _event, _window, cx| {
                    shell.confirm = Some(Confirm::Delete);
                    cx.notify();
                })),
        ),
    };
    let rest = Card::new()
        .gap_3()
        .child(section_label("Everything else", cx))
        .child(
            div().child(
                Button::new("open-properties", "Open server.properties")
                    .small()
                    .on_click(move |_event, _window, cx| cx.open_with_system(&properties_file)),
            ),
        )
        .child(delete_area)
        .when(running, |card| {
            card.child(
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
                            .child(game),
                    )
                    .child(
                        div()
                            .when(narrow, |column| column.w_full())
                            .when(!narrow, |column| column.w(px(320.)))
                            .flex_none()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .child(memory_card)
                            .child(rest),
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

/// The PC's memory as the box says it ("16 GB"), not the slightly smaller amount the system
/// reports (15.5 GB, after what the graphics card takes).
fn round_to_gb(mb: u32) -> u32 {
    mb.div_ceil(1024) * 1024
}

#[cfg(test)]
mod tests {
    use super::round_to_gb;

    #[test]
    fn memory_as_on_the_box() {
        assert_eq!(round_to_gb(15_872), 16_384);
        assert_eq!(round_to_gb(16_384), 16_384);
    }
}
