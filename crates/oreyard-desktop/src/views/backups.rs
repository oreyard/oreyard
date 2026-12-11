//! The Backups tab: the world's safety net. One made every time the server stops, more by
//! hand, and any of them can be put back.

use chrono::{Days, Local, NaiveDate, NaiveDateTime};
use gpui::{
    AnyElement, App, ClickEvent, Context, FontWeight, Hsla, IntoElement, SharedString, Window, div,
    linear_color_stop, linear_gradient, prelude::*, px, relative, rgb,
};
use oreyard_core::{AfterStop, Backup, BackupKind, BackupRules, KeepFor};
use oreyard_ui::{
    Button, Card, Icon, IconName, IconTile, Segmented, Tag, Theme, section_label, status_dot,
};

use crate::servers::Task;
use crate::views::shell::{Confirm, Shell};
use crate::views::{scenery, status, time};

/// The banner shows which of this many last days have a backup.
const DAYS_SHOWN: usize = 14;
/// The column next to the list: how wide it is, and how wide the page must be to have room.
const SIDE_WIDTH: f32 = 340.;
const SIDE_BY_SIDE: f32 = 800.;
/// How tall the window must be for the list to scroll by itself, and for the banner to show
/// everything even when that takes two lines.
const LIST_SCROLLS: f32 = 660.;
const TALL: f32 = 860.;
/// How wide the page must be for the banner to fit on one line.
const WIDE_BANNER: f32 = 1060.;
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
/// The dark green (and, without a backup, dark gold) the banner's landscape fades into.
const SAFE: u32 = 0x1e2b26;
const UNSAFE: u32 = 0x2e281d;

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
    let servers = shell.servers.read(cx);
    let Some(entry) = servers.entry(&name) else {
        return div().into_any_element();
    };
    let busy = entry.task.is_some();
    let running = entry.is_running();
    let folder = servers.oreyard().map(|oreyard| oreyard.backups_dir(&name));

    let made: Vec<NaiveDateTime> = entry.backups.iter().map(|backup| backup.created).collect();
    let backing_up = entry.task == Some(Task::BackingUp);
    let servers_handle = shell.servers.clone();
    let server = name.clone();
    let button = Button::new(
        "backup-now",
        if backing_up {
            "Backing up…"
        } else {
            "Back up now"
        },
    )
    .primary()
    .large()
    .icon(IconName::Shield)
    .disabled(busy)
    .on_click(move |_event, _window, cx| {
        servers_handle.update(cx, |servers, cx| servers.backup_now(&server, cx))
    });
    let compact = height < TALL && (SIDE_BY_SIDE..WIDE_BANNER).contains(&width);
    let banner = banner(&made, button, compact, &theme);

    let today = Local::now().date_naive();
    let backups = &entry.backups;
    let rows: Vec<AnyElement> = backups
        .iter()
        .enumerate()
        .map(|(index, backup)| {
            let day = backup.created.date();
            let starts_day = index == 0 || backups[index - 1].created.date() != day;
            let ends_day = backups
                .get(index + 1)
                .is_none_or(|next| next.created.date() != day);
            let when_in_sentence = time::backup_time_in_sentence(backup.created);
            let (icon, color, why) = kind_look(backup.kind, &theme);
            let file = backup.file_name.clone();
            let confirming = shell.confirm == Some(Confirm::Restore(file.clone()));
            let group = SharedString::from(format!("backup-{file}"));
            let line = div()
                .group(group.clone())
                .relative()
                .flex()
                .items_center()
                .gap_3()
                .px_3()
                .py_2()
                .rounded(theme.radius)
                .hover(|row| row.bg(theme.secondary))
                .child(IconTile::new(icon, color, 40.))
                // A line down to the next one of the same day.
                .when(!ends_day && !confirming, |row| {
                    row.child(
                        div()
                            .absolute()
                            .left(px(31.))
                            .top(px(50.))
                            .w(px(2.))
                            .h(px(12.))
                            .bg(theme.border),
                    )
                })
                .child(
                    div()
                        .w(px(52.))
                        .flex_none()
                        .text_size(px(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(backup.created.format("%H:%M").to_string()),
                )
                .child(Tag::new(why, color))
                .child(div().flex_1())
                .child(
                    div()
                        .flex_none()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(status::size(backup.size)),
                )
                .when(!confirming, |line| {
                    let file = file.clone();
                    // Quiet until the mouse is on its row: there's one on every row.
                    line.child(
                        div()
                            .opacity(0.55)
                            .group_hover(group, |button| button.opacity(1.))
                            .child(
                                Button::new(
                                    SharedString::from(format!("restore-{file}")),
                                    "Restore",
                                )
                                .small()
                                .icon(IconName::Undo)
                                .disabled(busy)
                                .on_click(cx.listener(
                                    move |shell, _event, _window, cx| {
                                        shell.confirm = Some(Confirm::Restore(file.clone()));
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                });
            // Asking first, right in the row: what happens, and that nothing gets lost.
            let ask = confirming.then(|| {
                let servers = shell.servers.clone();
                let server = name.clone();
                let file = file.clone();
                let stops = if running {
                    " The server restarts."
                } else {
                    ""
                };
                div()
                    .p_3()
                    .rounded(theme.radius_small)
                    .bg(theme.background)
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(div().text_sm().child(format!(
                        "Put the world back to {when_in_sentence}? Your world now is backed up first.{stops}"
                    )))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                Button::new("restore-yes", "Restore")
                                    .primary()
                                    .small()
                                    .on_click(cx.listener(move |shell, _event, _window, cx| {
                                        shell.confirm = None;
                                        let file = file.clone();
                                        servers.update(cx, |servers, cx| {
                                            servers.restore(&server, file, cx)
                                        });
                                    })),
                            )
                            .child(Button::new("restore-no", "Cancel").small().on_click(
                                cx.listener(|shell, _event, _window, cx| {
                                    shell.confirm = None;
                                    cx.notify();
                                }),
                            )),
                    )
            });
            div()
                .flex()
                .flex_col()
                .gap_2()
                .when(starts_day, |row| {
                    row.child(
                        section_label(time::day_name(day, today), cx)
                            .px_3()
                            .when(index > 0, |label| label.pt_3()),
                    )
                })
                .child(line)
                .children(ask)
                .into_any_element()
        })
        .collect();

    // When the next one comes, at the top: it's where it will show up.
    let next = match entry.server.config.backups.after_stop {
        AfterStop::IfPlayed => Some("Next one after someone plays"),
        AfterStop::Always => Some("Next one when the server stops"),
        AfterStop::Never => None,
    };
    let next = next.map(|when| {
        div()
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .when(!rows.is_empty(), |row| row.pb_3())
            .child(
                div()
                    .size(px(40.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(10.))
                    .border_1()
                    .border_dashed()
                    .border_color(theme.muted_foreground)
                    .child(
                        Icon::new(IconName::Clock)
                            .size(px(20.))
                            .color(theme.muted_foreground),
                    ),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(when),
            )
    });
    let list = (next.is_some() || !rows.is_empty()).then(|| {
        div()
            .flex_none()
            .flex()
            .flex_col()
            .children(next)
            .children(rows)
    });

    let open_folder = folder.map(|folder| {
        Button::new("open-backups", "Open folder")
            .icon(IconName::Folder)
            .full_width()
            .on_click(move |_event, _window, cx| {
                let _ = std::fs::create_dir_all(&folder);
                cx.open_with_system(&folder)
            })
    });

    let rules = rules_card(entry.server.config.backups, cx);
    let space =
        (!entry.backups.is_empty()).then(|| space_card(&entry.backups, open_folder, &theme, cx));
    let side_by_side = width >= SIDE_BY_SIDE;

    // The banner and the cards stay where they are and only the list scrolls, if there's room
    // for that. In a small window the whole page scrolls instead.
    let list_scrolls = side_by_side && height >= LIST_SCROLLS;
    let list = list.map(|rows| {
        Card::new().p_0().min_h_0().child(
            div()
                .id("backup-list")
                .min_h_0()
                .px_2()
                .py_4()
                .flex()
                .flex_col()
                .when(list_scrolls, |list| list.overflow_y_scroll())
                // One child, so that rows keep their height instead of being squeezed.
                .child(rows),
        )
    });
    let side = div()
        .id("backup-side")
        .flex_none()
        .flex()
        .flex_col()
        .gap_4()
        .map(|side| match side_by_side {
            true => side.w(px(SIDE_WIDTH)),
            false => side.w_full(),
        })
        // Only when its own cards don't fit.
        .when(list_scrolls, |side| side.max_h_full().overflow_y_scroll())
        .child(rules.flex_none())
        .children(space.map(|space| space.flex_none()));

    div()
        .id("backups")
        .flex_1()
        .min_h_0()
        .when(!list_scrolls, |page| page.overflow_y_scroll())
        .child(
            div()
                .when(list_scrolls, |page| page.h_full())
                .flex()
                .flex_col()
                .gap_4()
                .child(banner)
                // The list, and next to it (under it in a small window) the rest.
                .child(
                    div()
                        .flex()
                        .when(!side_by_side, |columns| columns.flex_col())
                        .when(list_scrolls, |columns| columns.flex_1().min_h_0())
                        .gap_4()
                        .child(
                            div()
                                .when(side_by_side, |column| column.flex_1())
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .children(list),
                        )
                        .child(side),
                ),
        )
        .into_any_element()
}

/// Every kind of backup, in the order their parts are shown in.
const KINDS: [BackupKind; 3] = [
    BackupKind::AfterStop,
    BackupKind::Manual,
    BackupKind::BeforeRestore,
];

/// How a kind of backup looks: its icon, its colour, and why it was made.
fn kind_look(kind: BackupKind, theme: &Theme) -> (IconName, Hsla, &'static str) {
    match kind {
        BackupKind::AfterStop => (IconName::Clock, theme.chart_2, "Automatic"),
        BackupKind::Manual => (IconName::Person, theme.primary_hover, "By you"),
        BackupKind::BeforeRestore => (IconName::Undo, theme.chart_3, "Before a restore"),
    }
}

/// The top of the page: is the world safe, which days have a backup, and the button to make
/// one now. `made`: when each backup was made, newest first. `compact`: without the days, for
/// a window with little height to spare.
fn banner(
    made: &[NaiveDateTime],
    button: Button,
    compact: bool,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let today = Local::now().date_naive();
    let last = made.first();
    let (color, shade, icon, title) = match last {
        Some(_) => (theme.live, SAFE, IconName::Shield, "Your world is safe"),
        None => (theme.busy, UNSAFE, IconName::Archive, "No backups yet"),
    };
    let words = div()
        .min_w_0()
        .flex()
        .flex_col()
        .child(
            div()
                .text_size(px(26.))
                .font_weight(FontWeight::BOLD)
                .child(title),
        )
        .children(last.map(|last| {
            let ago = time::ago(time::timestamp_of(*last), time::now());
            div()
                .text_size(px(15.))
                .text_color(theme.foreground.opacity(0.8))
                .child(format!("Backed up {ago}"))
        }));
    let first_day = today - Days::new(DAYS_SHOWN as u64 - 1);
    let days = div()
        .flex_none()
        .flex()
        .flex_col()
        .gap_2()
        .px_4()
        .pt(px(14.))
        .pb(px(10.))
        .rounded(theme.radius)
        .bg(theme.background.opacity(0.85))
        .child(
            div().flex().gap(px(6.)).children(
                days_with_backup(made, today)
                    .into_iter()
                    .enumerate()
                    .map(|(index, backed_up)| {
                        let is_today = index == DAYS_SHOWN - 1;
                        div()
                            .size(px(22.))
                            .rounded(px(6.))
                            .border_2()
                            .border_color(match (backed_up, is_today) {
                                (true, true) => theme.foreground,
                                (false, true) => theme.muted_foreground,
                                (true, false) => theme.live,
                                (false, false) => theme.secondary,
                            })
                            .when(backed_up, |day| day.bg(theme.live))
                    }),
            ),
        )
        .child(
            div()
                .flex()
                .justify_between()
                .text_xs()
                .text_color(theme.foreground.opacity(0.8))
                .child(first_day.format("%-d %b").to_string())
                .child("Today"),
        );

    div()
        .relative()
        .flex_none()
        .rounded(theme.radius)
        .border_1()
        .border_color(color.opacity(0.4))
        .overflow_hidden()
        .child(div().absolute().inset_0().child(scenery::scenery(
            &scenery::DAY,
            19,
            gpui::Corners::all(theme.radius),
        )))
        .child(
            // Dark on the left, where the words are, and clearer towards the right.
            div()
                .relative()
                .when(!compact, |banner| banner.min_h(px(180.)))
                .px(px(28.))
                .py(px(if compact { 20. } else { 28. }))
                .rounded(theme.radius)
                .bg(linear_gradient(
                    100.,
                    linear_color_stop(rgb(shade), 0.2),
                    linear_color_stop(theme.background.opacity(0.45), 1.),
                ))
                .flex()
                .flex_wrap()
                .items_center()
                .gap_6()
                .child(
                    div()
                        .flex_grow(1.)
                        .flex_shrink(1.)
                        .flex_basis(px(340.))
                        .flex()
                        .items_center()
                        .gap_6()
                        .child(
                            div()
                                .size(px(72.))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(18.))
                                .bg(color)
                                .child(
                                    Icon::new(icon)
                                        .size(px(40.))
                                        .color(theme.primary_foreground),
                                ),
                        )
                        .child(words),
                )
                .children((!compact).then_some(days))
                .child(button),
        )
}

/// When backups are made by themselves, and for how long they're kept.
fn rules_card(rules: BackupRules, cx: &Context<Shell>) -> Card {
    let shell = cx.entity().downgrade();
    // What a click on a choice does: `change` makes the new rules from the old ones.
    let set = |change: fn(BackupRules, usize) -> Option<BackupRules>| {
        let shell = shell.clone();
        move |index: usize, _: &ClickEvent, _: &mut Window, cx: &mut App| {
            if let Some(rules) = change(rules, index) {
                let _ = shell.update(cx, |shell, cx| shell.set_backup_rules(rules, cx));
            }
        }
    };
    let choice = |label: &'static str, choices: Segmented| {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(label),
            )
            .child(choices)
    };
    Card::new()
        .p_5()
        .gap_4()
        .child(section_label("Automatic backups", cx))
        .child(choice(
            "When it stops",
            Segmented::new(
                "after-stop",
                AFTER_STOP.iter().map(|(label, _)| *label),
                AFTER_STOP.iter().position(|(_, v)| *v == rules.after_stop),
            )
            .on_select(set(|rules, index| {
                let (_, after_stop) = AFTER_STOP.get(index)?;
                Some(BackupRules {
                    after_stop: *after_stop,
                    ..rules
                })
            })),
        ))
        .child(choice(
            "Keep for",
            Segmented::new(
                "keep-for",
                KEEP_FOR.iter().map(|(label, _)| *label),
                KEEP_FOR.iter().position(|(_, v)| *v == rules.keep_for),
            )
            .on_select(set(|rules, index| {
                let (_, keep_for) = KEEP_FOR.get(index)?;
                Some(BackupRules {
                    keep_for: *keep_for,
                    ..rules
                })
            })),
        ))
}

/// How much room the backups take: all of them, and each kind's part of it.
fn space_card(
    backups: &[Backup],
    open_folder: Option<Button>,
    theme: &Theme,
    cx: &Context<Shell>,
) -> Card {
    let total: u64 = backups.iter().map(|backup| backup.size).sum();
    let kinds: Vec<(Hsla, &str, u64)> = KINDS
        .into_iter()
        .map(|kind| {
            let (_, color, why) = kind_look(kind, theme);
            let of_kind = backups.iter().filter(|backup| backup.kind == kind);
            (color, why, of_kind.map(|backup| backup.size).sum())
        })
        .filter(|(_, _, size)| *size > 0)
        .collect();
    let bar = div()
        .flex()
        .gap(px(2.))
        .h(px(12.))
        .rounded_full()
        .bg(theme.background)
        .children(kinds.iter().enumerate().map(|(index, (color, _, size))| {
            div()
                .h_full()
                // Wide enough to see, however little it is.
                .min_w(px(6.))
                .flex_shrink(1.)
                .flex_basis(relative(*size as f32 / total as f32))
                .bg(*color)
                .when(index == 0, |part| part.rounded_l_full())
                .when(index + 1 == kinds.len(), |part| part.rounded_r_full())
        }));
    let legend = div()
        .flex()
        .flex_wrap()
        .gap_x_4()
        .gap_y_1()
        .text_size(px(13.))
        .text_color(theme.muted_foreground)
        .children(kinds.iter().map(|(color, why, _)| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(status_dot(*color))
                .child(*why)
        }));
    Card::new()
        .p_5()
        .gap_3()
        .child(section_label("Space used", cx))
        .map(|card| {
            let count = match backups.len() {
                1 => "1 backup".to_string(),
                n => format!("{n} backups"),
            };
            card.child(
                div()
                    .flex()
                    .items_end()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(30.))
                            .line_height(px(36.))
                            .font_weight(FontWeight::BOLD)
                            .child(status::size(total)),
                    )
                    .child(
                        div()
                            .pb(px(4.))
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(count),
                    ),
            )
            .child(bar)
            .child(legend)
        })
        .children(open_folder)
}

/// Which of the last days have a backup, oldest first, today last.
fn days_with_backup(made: &[NaiveDateTime], today: NaiveDate) -> [bool; DAYS_SHOWN] {
    let mut days = [false; DAYS_SHOWN];
    for backup in made {
        let ago = (today - backup.date()).num_days();
        if let Ok(ago) = usize::try_from(ago)
            && ago < DAYS_SHOWN
        {
            days[DAYS_SHOWN - 1 - ago] = true;
        }
    }
    days
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_that_have_a_backup() {
        let day = |day| NaiveDate::from_ymd_opt(2026, 12, day).unwrap();
        let at = |d| day(d).and_hms_opt(21, 0, 0).unwrap();
        // Today twice, two days ago, and one that's too long ago to show.
        let days = days_with_backup(&[at(20), at(20), at(18), at(2)], day(20));
        assert!(days[13] && !days[12] && days[11]);
        assert_eq!(days.iter().filter(|day| **day).count(), 2);
    }
}
