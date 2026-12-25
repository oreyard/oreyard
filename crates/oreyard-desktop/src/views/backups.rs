//! The Backups page: your world is safe, and any evening can be had back.

use chrono::{Days, Local, NaiveDate, NaiveDateTime};
use gpui::{
    AnyElement, App, ClickEvent, Context, Div, FontWeight, IntoElement, KeyDownEvent, SharedString,
    Window, div, prelude::*, px,
};
use oreyard_core::{
    Activity, AfterStop, Backup, BackupKind, BackupRules, DriveBackup, FeedItem, FeedKind, KeepFor,
    Timestamp,
};
use oreyard_ui::{Button, Icon, IconName, Segmented, Theme, fade, tip};

use crate::servers::{Cloud, Mark, ServerEntry, Task};
use crate::views::shell::{Confirm, Shell};
use crate::views::{people, status, time};

/// The banner shows which of this many last days have a backup.
const DAYS_SHOWN: usize = 14;
/// A page this wide has room for the rules next to the list, in a column this wide.
const ROOMY: f32 = 1000.;
const RULES_WIDTH: f32 = 304.;
/// On a page narrower than this, everything is a bit tighter.
const NARROW: f32 = 800.;
/// On a page lower than this, the whole page scrolls instead of only the list.
const LOW: f32 = 480.;
const ROW: f32 = 44.;
/// The column for a backup's Google Drive mark.
const MARK: f32 = 32.;
/// At most this many faces on one line.
const FACES: usize = 4;
const AFTER_STOP: [(&str, AfterStop); 3] = [
    ("If played", AfterStop::IfPlayed),
    ("Always", AfterStop::Always),
    ("Never", AfterStop::Never),
];
const KEEP_FOR: [(&str, KeepFor); 3] = [
    ("1 week", KeepFor::Week),
    ("2 weeks", KeepFor::TwoWeeks),
    ("1 month", KeepFor::Month),
];

/// `width` and `height`: the page's.
pub fn render(
    shell: &mut Shell,
    width: f32,
    height: f32,
    cx: &mut Context<Shell>,
) -> impl IntoElement + use<> {
    let Some(name) = shell.selected_name(cx) else {
        return div().into_any_element();
    };
    let Some(entry) = shell.servers.read(cx).entry(&name) else {
        return div().into_any_element();
    };
    let narrow = width < NARROW;
    let only_in_drive = !drive_only(shell, entry, cx).is_empty();
    let nothing = entry.backups.is_empty() && !only_in_drive;
    let beside = width >= ROOMY;
    let list_scrolls = height >= LOW || nothing;

    let banner = banner(shell, entry, narrow, cx);
    let rules = rules(shell, entry, beside, narrow, cx);
    let list = match nothing {
        true => none_yet(shell, entry, cx).into_any_element(),
        false => list(shell, entry, list_scrolls, narrow, cx).into_any_element(),
    };
    let columns = div()
        .flex()
        .when(!beside, |columns| columns.flex_col())
        .when(list_scrolls, |columns| columns.flex_1().min_h_0())
        .gap(px(if beside { 24. } else { 16. }))
        .child(
            div()
                .when(beside || nothing, |column| column.flex_1())
                .when(list_scrolls, |column| column.min_h_0())
                .min_w_0()
                .flex()
                .flex_col()
                .child(list),
        )
        .child(rules);
    let page = div()
        .flex()
        .flex_col()
        .gap_4()
        .children(banner)
        .child(columns);
    if list_scrolls {
        return div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(page.flex_1().min_h_0())
            .into_any_element();
    }
    div()
        .id("backups")
        .flex_1()
        .min_h_0()
        // Room for the ring around whatever the keyboard is on.
        .m(px(-4.))
        .p_1()
        .overflow_y_scroll()
        .child(page)
        .into_any_element()
}

/// Instead of all that: no backup yet, and the button that makes one.
fn none_yet(shell: &Shell, entry: &ServerEntry, cx: &Context<Shell>) -> Div {
    let theme = *Theme::of(cx);
    div()
        .flex_1()
        .min_h(px(240.))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .bg(theme.card)
        .child(
            Icon::new(IconName::ShieldEmpty)
                .size(px(48.))
                .color(theme.busy),
        )
        .child(headline("No backup yet").mt_3())
        .child(back_up_now(shell, entry, true).mt_5())
}

/// What the page says about your world.
fn headline(words: &'static str) -> Div {
    div()
        .text_size(px(24.))
        .line_height(px(32.))
        .font_weight(FontWeight::SEMIBOLD)
        .whitespace_nowrap()
        .child(words)
}

/// The button that makes a backup, as wide whatever it says.
/// `solid`: the one thing to do on the page. With the world off that's Start, in the bar.
fn back_up_now(shell: &Shell, entry: &ServerEntry, solid: bool) -> Div {
    let backing_up = entry.task == Some(Task::BackingUp);
    let words = match backing_up {
        true => "Backing up\u{2026}",
        false => "Back up now",
    };
    let (servers, name) = (shell.servers.clone(), entry.name().to_string());
    div().w(px(128.)).flex_none().child(
        Button::new("backup-now", words)
            .when(solid, Button::primary)
            .large()
            .full_width()
            .busy(backing_up)
            .disabled(entry.task.is_some())
            .on_click(move |_event, _window, cx| {
                servers.update(cx, |servers, cx| servers.backup_now(&name, cx))
            }),
    )
}

/// The top of the page: the world is safe, which days have a backup, and the button that
/// makes one. `None` without any backup.
fn banner(shell: &Shell, entry: &ServerEntry, narrow: bool, cx: &Context<Shell>) -> Option<Div> {
    let theme = *Theme::of(cx);
    let last = entry.backups.first()?;
    let made: Vec<NaiveDateTime> = entry.backups.iter().map(|backup| backup.created).collect();

    let coming_down = shell
        .servers
        .read(cx)
        .cloud()
        .and_then(|cloud| cloud.moving.clone())
        .filter(|moving| !moving.up && moving.world == entry.name());
    let line = match (entry.task, coming_down) {
        (Some(Task::Restoring), Some(moving)) => {
            format!("Getting it from Google Drive\u{2026} {}%", moving.percent())
        }
        (Some(Task::Restoring), None) => "Putting your world back\u{2026}".to_string(),
        _ if entry.zipping.is_some() => {
            let percent = entry.zipping.unwrap_or(0);
            format!("Saving as a .zip\u{2026} {percent}%")
        }
        _ => {
            let ago = time::ago(time::timestamp_of(last.created), time::now());
            format!("Backed up {ago}")
        }
    };
    let words = div()
        .flex_1()
        .min_w_0()
        .child(headline("Your world is safe"))
        .child(
            div()
                .truncate()
                .text_color(theme.muted_foreground)
                .child(line),
        );
    let banner = div()
        .flex_none()
        .h(px(88.))
        .px(px(if narrow { 16. } else { 24. }))
        .flex()
        .items_center()
        .gap(px(if narrow { 12. } else { 20. }))
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .bg(theme.card)
        .child(Icon::new(IconName::Shield).size(px(32.)).color(theme.live))
        .child(words)
        .child(last_days(&made, narrow, &theme))
        .child(back_up_now(shell, entry, entry.can_stop()).when(!narrow, |button| button.ml_1()));
    Some(banner)
}

/// The last two weeks, a square each: green for a day with a backup.
fn last_days(made: &[NaiveDateTime], narrow: bool, theme: &Theme) -> Div {
    let today = Local::now().date_naive();
    let (size, gap) = if narrow { (12., 3.) } else { (16., 4.) };
    let first = today - Days::new(DAYS_SHOWN as u64 - 1);
    let squares = days_with_backup(made, today)
        .into_iter()
        .zip(first.iter_days())
        .enumerate()
        .map(|(index, (count, day))| {
            let backups = match count {
                0 => "no backup".to_string(),
                1 => "1 backup".to_string(),
                n => format!("{n} backups"),
            };
            let color = match count {
                0 => theme.selected,
                _ => theme.live,
            };
            div()
                .id(("day", index))
                .size(px(size))
                .rounded(px(4.))
                .bg(color)
                .tooltip(tip(format!("{}, {backups}", time::day_name(day, today))))
        });
    div()
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(div().flex().gap(px(gap)).children(squares))
        .child(
            div()
                .flex()
                .justify_between()
                .text_size(px(12.))
                .line_height(px(16.))
                .text_color(theme.muted_foreground)
                .child(first.format("%-d %b").to_string())
                .child("Today"),
        )
}

/// How many backups each of the last days has, oldest first, today last.
fn days_with_backup(made: &[NaiveDateTime], today: NaiveDate) -> [usize; DAYS_SHOWN] {
    let mut days = [0; DAYS_SHOWN];
    for backup in made {
        let ago = (today - backup.date()).num_days();
        if let Ok(ago) = usize::try_from(ago)
            && ago < DAYS_SHOWN
        {
            days[DAYS_SHOWN - 1 - ago] += 1;
        }
    }
    days
}

/// Every backup, newest first, by day.
fn list(
    shell: &Shell,
    entry: &ServerEntry,
    scrolls: bool,
    narrow: bool,
    cx: &Context<Shell>,
) -> impl IntoElement + use<> {
    let theme = *Theme::of(cx);
    let today = Local::now().date_naive();
    let who = who_played_before(&entry.backups, &visits(&entry.activity, time::now()));
    let servers = shell.servers.read(cx);
    let cloud = servers.cloud();
    // What's on this PC, and what's only in Google Drive, newest first.
    let mut items: Vec<(NaiveDateTime, &str, AnyElement)> = Vec::new();
    for (backup, who) in entry.backups.iter().zip(who) {
        let mark = cloud.map_or(Mark::Off, |cloud| {
            cloud.mark(entry.name(), &backup.file_name)
        });
        let item = Item {
            file_name: &backup.file_name,
            made: backup.created,
            kind: backup.kind,
            size: backup.size,
            mark,
        };
        items.push((
            backup.created,
            &backup.file_name,
            item_row(shell, entry, item, &who, narrow, today, cx),
        ));
    }
    for backup in drive_only(shell, entry, cx) {
        let item = Item {
            file_name: &backup.file_name,
            made: backup.made,
            kind: backup.kind,
            size: backup.size,
            mark: Mark::OnlyThere,
        };
        items.push((
            backup.made,
            &backup.file_name,
            item_row(shell, entry, item, &[], narrow, today, cx),
        ));
    }
    items.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(a.1)));
    let rows: Vec<(NaiveDate, AnyElement)> = items
        .into_iter()
        .map(|(made, _, row)| (made.date(), row))
        .collect();
    let mut days: Vec<(NaiveDate, Vec<AnyElement>)> = Vec::new();
    for (day, row) in rows {
        match days.last_mut() {
            Some((last, rows)) if *last == day => rows.push(row),
            _ => days.push((day, vec![row])),
        }
    }
    let days = days.into_iter().enumerate().map(|(index, (day, rows))| {
        div()
            .py_1()
            .when(index > 0, |day| day.border_t_1().border_color(theme.border))
            .flex()
            .child(
                div()
                    .flex_none()
                    .w(px(if narrow { 104. } else { 120. }))
                    .h(px(ROW))
                    .pl_3()
                    .flex()
                    .items_center()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(time::day_name(day, today)),
            )
            .child(div().flex_1().min_w_0().flex().flex_col().children(rows))
    });
    div()
        .flex()
        .flex_col()
        .when(scrolls, |card| card.min_h_0())
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .bg(theme.card)
        .child(
            div()
                .id("backup-list")
                .px_2()
                .when(scrolls, |list| list.min_h_0().overflow_y_scroll())
                // One child, so that rows keep their height instead of being squeezed.
                .child(div().flex_none().py_1().flex().flex_col().children(days)),
        )
}

/// A backup in the list: on this PC, in Google Drive, or both.
struct Item<'a> {
    file_name: &'a str,
    made: NaiveDateTime,
    kind: BackupKind,
    size: u64,
    mark: Mark,
}

/// The backups only in Google Drive (made on another PC, or gone from this one), newest first.
fn drive_only<'a>(
    shell: &Shell,
    entry: &ServerEntry,
    cx: &'a Context<Shell>,
) -> Vec<&'a DriveBackup> {
    let Some(cloud) = shell
        .servers
        .read(cx)
        .cloud()
        .filter(|cloud| cloud.connected())
    else {
        return Vec::new();
    };
    cloud
        .of(entry.name())
        .iter()
        .filter(|there| {
            !entry
                .backups
                .iter()
                .any(|here| here.file_name == there.file_name)
        })
        .collect()
}

/// A backup's row, or the question before going back to it.
fn item_row(
    shell: &Shell,
    entry: &ServerEntry,
    item: Item,
    who: &[String],
    narrow: bool,
    today: NaiveDate,
    cx: &Context<Shell>,
) -> AnyElement {
    match shell.confirm == Some(Confirm::Restore(item.file_name.to_string())) {
        true => question(shell, entry, item.file_name, item.made, today, cx),
        false => row(shell, entry, item, who, narrow, cx),
    }
}

/// One backup: when, why, who had played, whether it's in Google Drive, how big, and the way
/// back to it.
fn row(
    shell: &Shell,
    entry: &ServerEntry,
    backup: Item,
    who: &[String],
    narrow: bool,
    cx: &Context<Shell>,
) -> AnyElement {
    let theme = *Theme::of(cx);
    let file = backup.file_name.to_string();
    let mark = cloud_mark(shell, entry, &backup, cx);
    // Only a backup on this PC can become a zip.
    let zip = (backup.mark != Mark::OnlyThere).then(|| {
        let file = file.clone();
        Button::only_icon(
            SharedString::from(format!("zip-{file}")),
            IconName::Archive,
            "Save as .zip",
        )
        .quiet()
        .small()
        .disabled(entry.zipping.is_some())
        .on_click(cx.listener(move |shell, _event, _window, cx| shell.save_zip(file.clone(), cx)))
    });
    let wash = theme.hover;
    div()
        .id(SharedString::from(format!("backup-{file}")))
        .h(px(ROW))
        .flex_none()
        .pl_3()
        .pr(px(6.))
        .flex()
        .items_center()
        .gap(px(if narrow { 12. } else { 16. }))
        .rounded(theme.radius_small)
        .hover(move |row| row.bg(wash))
        .child(
            div()
                .w(px(48.))
                .flex_none()
                .font_weight(FontWeight::MEDIUM)
                .child(backup.made.format("%H:%M").to_string()),
        )
        .child(
            div()
                .w(px(128.))
                .flex_none()
                .text_color(theme.muted_foreground)
                .child(why(backup.kind)),
        )
        .children(people::faces(who, 24., FACES, &theme))
        .child(div().flex_1())
        .children(mark)
        .child(
            div()
                .flex_none()
                .text_color(theme.muted_foreground)
                .child(status::size(backup.size)),
        )
        .children(zip)
        .child(
            Button::new(SharedString::from(format!("restore-{file}")), "Restore")
                .small()
                .quiet()
                .disabled(entry.task.is_some())
                .on_click(cx.listener(move |shell, _event, window, cx| {
                    shell.confirm = Some(Confirm::Restore(file.clone()));
                    // For Escape.
                    window.focus(&shell.dialog_focus, cx);
                    cx.notify();
                })),
        )
        .into_any_element()
}

/// How a backup stands with Google Drive: a small cloud, the same width whatever it says.
/// `None` when Google Drive isn't connected.
fn cloud_mark(
    shell: &Shell,
    entry: &ServerEntry,
    backup: &Item,
    cx: &Context<Shell>,
) -> Option<AnyElement> {
    let theme = *Theme::of(cx);
    let id = |what: &str| SharedString::from(format!("{what}-{}", backup.file_name));
    let icon = |name: IconName, color| Icon::new(name).color(color);
    let shown = |id: SharedString, inside: AnyElement, words: String| {
        div()
            .id(id)
            .w(px(MARK))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .child(inside)
            .tooltip(tip(words))
            .into_any_element()
    };
    let (servers, name, file) = (
        shell.servers.clone(),
        entry.name().to_string(),
        backup.file_name.to_string(),
    );
    let mark = match &backup.mark {
        Mark::Off => return None,
        Mark::InDrive => shown(
            id("in-drive"),
            icon(IconName::CloudCheck, theme.muted_foreground).into_any_element(),
            "In Google Drive".into(),
        ),
        Mark::OnlyThere => shown(
            id("only-drive"),
            icon(IconName::Cloud, theme.muted_foreground).into_any_element(),
            "Only in Google Drive".into(),
        ),
        Mark::Waiting => shown(
            id("waiting"),
            icon(IconName::CloudUp, theme.busy).into_any_element(),
            "Waiting to upload".into(),
        ),
        Mark::Uploading(percent) => shown(
            id("uploading"),
            div()
                .text_size(px(12.))
                .line_height(px(16.))
                .text_color(theme.busy)
                .child(format!("{percent}%"))
                .into_any_element(),
            "Uploading to Google Drive".into(),
        ),
        Mark::Failed(why) => div()
            .w(px(MARK))
            .flex_none()
            .child(
                Button::only_icon(
                    id("retry"),
                    IconName::CloudCross,
                    format!("{why} Try again"),
                )
                .quiet()
                .small()
                .icon_color(theme.danger)
                .on_click(move |_event, _window, cx| {
                    servers.update(cx, |servers, cx| servers.upload_now(&name, &file, cx))
                }),
            )
            .into_any_element(),
        Mark::NotThere => div()
            .w(px(MARK))
            .flex_none()
            .child(
                Button::only_icon(id("upload"), IconName::CloudUp, "Upload to Google Drive")
                    .quiet()
                    .small()
                    .disabled(entry.task.is_some())
                    .on_click(move |_event, _window, cx| {
                        servers.update(cx, |servers, cx| servers.upload_now(&name, &file, cx))
                    }),
            )
            .into_any_element(),
    };
    Some(mark)
}

/// What made a backup.
fn why(kind: BackupKind) -> &'static str {
    match kind {
        BackupKind::AfterStop => "When it stopped",
        BackupKind::Manual => "By you",
        BackupKind::BeforeRestore => "Before going back",
        BackupKind::BeforeMods => "Before mods",
    }
}

/// The same row, asking first. Cancel is where the button was that asked: somebody who
/// clicks twice doesn't lose an evening.
fn question(
    shell: &Shell,
    entry: &ServerEntry,
    file_name: &str,
    made: NaiveDateTime,
    today: NaiveDate,
    cx: &Context<Shell>,
) -> AnyElement {
    let theme = *Theme::of(cx);
    let what_happens = match entry.is_running() {
        true => "What you have now is saved first, then your world restarts.",
        false => "What you have now is saved first.",
    };
    let (servers, name) = (shell.servers.clone(), entry.name().to_string());
    let file = file_name.to_string();
    let words = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_wrap()
        .gap_x_2()
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .child(format!("Go back to {}?", day_and_time(made, today))),
        )
        .child(div().text_color(theme.muted_foreground).child(what_happens));
    let cancel = Button::new("restore-no", "Cancel")
        .small()
        .ghost()
        .on_click(cx.listener(|shell, _event, _window, cx| {
            shell.confirm = None;
            cx.notify();
        }));
    let restore = Button::new("restore-yes", "Restore")
        .small()
        .on_click(cx.listener(move |shell, _event, _window, cx| {
            shell.confirm = None;
            let file = file.clone();
            servers.update(cx, |servers, cx| servers.restore_backup(&name, file, cx));
        }));
    let row = div()
        .min_h(px(ROW))
        .py_1()
        .flex_none()
        .pl_3()
        .pr(px(6.))
        .flex()
        .items_center()
        .gap_4()
        .rounded(theme.radius_small)
        .bg(theme.selected)
        .track_focus(&shell.dialog_focus)
        .on_key_down(cx.listener(|shell, event: &KeyDownEvent, _window, cx| {
            if event.keystroke.key == "escape" {
                shell.confirm = None;
                cx.notify();
            }
        }))
        .child(words)
        .child(
            div()
                .flex()
                .flex_none()
                .gap_1()
                .child(restore)
                .child(cancel),
        );
    fade(format!("question-{file_name}"), row).into_any_element()
}

/// "today, 12:59", "Wednesday, 23:06", "2 Dec, 20:31", inside a sentence.
fn day_and_time(made: NaiveDateTime, today: NaiveDate) -> String {
    let day = match (today - made.date()).num_days() {
        0 => "today".to_string(),
        1 => "yesterday".to_string(),
        _ => time::day_name(made.date(), today),
    };
    format!("{day}, {}", made.format("%H:%M"))
}

/// When backups are made by themselves, how long they're kept, and how much room they take.
fn rules(
    shell: &Shell,
    entry: &ServerEntry,
    beside: bool,
    narrow: bool,
    cx: &Context<Shell>,
) -> Div {
    let theme = *Theme::of(cx);
    let rules: BackupRules = entry.server.config.backups;
    let this = cx.entity().downgrade();
    // What a click on a choice does: `change` makes the new rules from the old ones.
    let set = |change: fn(BackupRules, usize) -> Option<BackupRules>| {
        let this = this.clone();
        move |index: usize, _: &ClickEvent, _: &mut Window, cx: &mut App| {
            if let Some(rules) = change(rules, index) {
                let _ = this.update(cx, |shell, cx| shell.set_backup_rules(rules, cx));
            }
        }
    };
    let rule = |label: &'static str, choices: Segmented| {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .when(!beside, |rule| {
                rule.flex_none().w(px(if narrow { 236. } else { 264. }))
            })
            .child(div().font_weight(FontWeight::MEDIUM).child(label))
            .child(choices)
    };
    let when = rule(
        "Back up when it stops",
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
    );
    let keep = rule(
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
    );
    let nothing = entry.backups.is_empty();
    let total: u64 = entry.backups.iter().map(|backup| backup.size).sum();
    let space = div()
        .flex()
        .when(beside, |space| space.justify_between())
        .when(!beside, |space| space.flex_col().gap_2())
        .child(div().font_weight(FontWeight::MEDIUM).child("Space used"))
        .child(
            div()
                .text_color(theme.muted_foreground)
                // In the middle of the line the controls beside it are on.
                .when(!beside, |size| size.h(px(38.)).flex().items_center())
                .child(status::size(total)),
        );
    // A narrow bar has no room for it: each row's cloud says how it's doing, and Settings
    // has Connect.
    let drive = match narrow {
        true => None,
        false => drive_line(shell, entry, beside, cx),
    };
    let folder = shell
        .servers
        .read(cx)
        .oreyard()
        .map(|oreyard| oreyard.backups_dir(entry.name()))
        .map(|folder| {
            // In the bar, with Google Drive beside it, only its icon fits.
            let small = narrow || (!beside && drive.is_some());
            let button = match small {
                true => Button::only_icon("open-backups", IconName::Folder, "Open folder"),
                false => Button::new("open-backups", "Open folder").icon(IconName::Folder),
            };
            let button = if beside { button.full_width() } else { button };
            button.on_click(move |_event, _window, cx| {
                let _ = std::fs::create_dir_all(&folder);
                cx.open_with_system(&folder)
            })
        });
    if beside {
        return div()
            .w(px(RULES_WIDTH))
            .flex_none()
            .pt_1()
            .flex()
            .flex_col()
            .gap_5()
            .child(when)
            .child(keep)
            .when(!nothing, |column| {
                column.child(div().h(px(1.)).bg(theme.border)).child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_4()
                        .child(space)
                        .children(drive)
                        .children(folder),
                )
            });
    }
    div()
        .flex_none()
        .w_full()
        .flex()
        .items_end()
        .gap(px(if narrow { 12. } else { 24. }))
        .child(when)
        .child(keep)
        .child(div().flex_1())
        .when(!nothing, |bar| {
            bar.child(space).children(drive).children(folder)
        })
}

/// Google Drive, beside the rules: Connect, or how this world's backups there are doing.
/// `None` in a copy of Oreyard without Google Drive.
fn drive_line(
    shell: &Shell,
    entry: &ServerEntry,
    beside: bool,
    cx: &Context<Shell>,
) -> Option<Div> {
    let theme = *Theme::of(cx);
    let cloud: &Cloud = shell.servers.read(cx).cloud()?;
    let state: AnyElement = match &cloud.email {
        None => {
            let servers = shell.servers.clone();
            let waiting = cloud.signing_in.is_some();
            Button::new("backups-connect-drive", "Connect")
                .small()
                .icon(IconName::Cloud)
                .busy(waiting)
                .on_click(move |_event, _window, cx| {
                    let url = servers.update(cx, |servers, cx| servers.connect_drive(cx));
                    if let Some(url) = url {
                        cx.open_url(&url);
                    }
                })
                .into_any_element()
        }
        Some(_) => {
            let moving = cloud
                .moving
                .as_ref()
                .filter(|m| m.up && m.world == entry.name());
            let failed = cloud.failed.keys().any(|(world, _)| world == entry.name());
            let there = cloud.of(entry.name()).len();
            let (words, color) = match (moving, failed, &cloud.files) {
                (Some(moving), _, _) => (format!("Uploading {}%", moving.percent()), theme.busy),
                (None, true, _) => ("Couldn't upload".to_string(), theme.danger),
                (None, false, None) => ("\u{2026}".to_string(), theme.muted_foreground),
                (None, false, Some(_)) => match there {
                    0 => ("None yet".to_string(), theme.muted_foreground),
                    1 => ("1 backup".to_string(), theme.muted_foreground),
                    n => (format!("{n} backups"), theme.muted_foreground),
                },
            };
            div()
                .w(px(112.))
                .when(beside, |state| state.flex().justify_end())
                .text_color(color)
                .child(words)
                .into_any_element()
        }
    };
    Some(
        div()
            .flex()
            .when(beside, |line| line.justify_between().items_center())
            .when(!beside, |line| line.flex_col().gap_2())
            .child(div().font_weight(FontWeight::MEDIUM).child("Google Drive"))
            .child(
                div()
                    // In the middle of the line the controls beside it are on.
                    .when(!beside, |state| state.h(px(38.)).flex().items_center())
                    .child(state),
            ),
    )
}

/// Somebody who was on, from when to when.
struct Visit {
    player: String,
    from: Timestamp,
    to: Timestamp,
}

/// Every visit that's still known.
fn visits(activity: &Activity, now: Timestamp) -> Vec<Visit> {
    let mut feed: Vec<&FeedItem> = activity.feed_since(0).collect();
    feed.reverse();
    visits_in(&feed, &activity.online(), now)
}

/// `feed`: oldest first. `online`: who is on now, and since when.
fn visits_in(feed: &[&FeedItem], online: &[(String, Timestamp)], now: Timestamp) -> Vec<Visit> {
    let mut visits: Vec<Visit> = online
        .iter()
        .map(|(player, since)| Visit {
            player: player.clone(),
            from: *since,
            to: now,
        })
        .collect();
    for (index, item) in feed.iter().enumerate() {
        let of_this_player = |other: &&&FeedItem| other.player == item.player;
        let came = |other: &FeedItem| matches!(other.kind, FeedKind::Joined | FeedKind::FirstJoin);
        if item.kind == FeedKind::Left {
            // Too long ago to remember when they came: at least since the oldest thing known.
            let from = feed[..index]
                .iter()
                .filter(of_this_player)
                .rfind(|other| came(other))
                .map_or(feed[0].time, |other| other.time);
            visits.push(Visit {
                player: item.player.clone(),
                from,
                to: item.time,
            });
        }
    }
    visits
}

/// Who played in the time before each backup, since the one before it: whoever played
/// longest comes first. `backups`: newest first.
fn who_played_before(backups: &[Backup], visits: &[Visit]) -> Vec<Vec<String>> {
    let made = |backup: &Backup| time::timestamp_of(backup.created);
    (0..backups.len())
        .map(|index| {
            let since = backups.get(index + 1).map_or(0, made);
            who_played(visits, since, made(&backups[index]))
        })
        .collect()
}

fn who_played(visits: &[Visit], since: Timestamp, until: Timestamp) -> Vec<String> {
    let mut players: Vec<(Timestamp, &str)> = Vec::new();
    for visit in visits {
        let played = visit.to.min(until) - visit.from.max(since);
        if played <= 0 {
            continue;
        }
        match players.iter_mut().find(|(_, name)| *name == visit.player) {
            Some((total, _)) => *total += played,
            None => players.push((played, &visit.player)),
        }
    }
    players.sort_by_key(|(played, name)| (std::cmp::Reverse(*played), *name));
    players
        .into_iter()
        .map(|(_, name)| name.to_string())
        .collect()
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
        assert_eq!((days[13], days[12], days[11]), (2, 0, 1));
        assert_eq!(days.iter().sum::<usize>(), 3);
    }

    #[test]
    fn a_time_inside_a_sentence() {
        let day = |day| NaiveDate::from_ymd_opt(2026, 12, day).unwrap();
        let text = |d| day_and_time(day(d).and_hms_opt(23, 6, 0).unwrap(), day(11));
        assert_eq!(text(11), "today, 23:06");
        assert_eq!(text(10), "yesterday, 23:06");
        assert_eq!(text(9), "Wednesday, 23:06");
        assert_eq!(text(2), "2 Dec, 23:06");
    }

    fn item(time: Timestamp, player: &str, kind: FeedKind) -> FeedItem {
        FeedItem {
            time,
            player: player.into(),
            kind,
        }
    }

    #[test]
    fn who_played_is_whoever_was_on_between_two_backups() {
        let feed = [
            item(100, "Riya", FeedKind::Joined),
            // Somebody who came before the oldest thing that's still known.
            item(150, "Max", FeedKind::Left),
            item(200, "Kabir", FeedKind::FirstJoin),
            item(220, "Kabir", FeedKind::Chat("hi".into())),
            item(300, "Riya", FeedKind::Left),
            item(400, "Kabir", FeedKind::Left),
        ];
        let feed: Vec<&FeedItem> = feed.iter().collect();
        let visits = visits_in(&feed, &[("You".into(), 500)], 600);
        let who = |since, until| who_played(&visits, since, until);
        assert_eq!(who(0, 250), ["Riya", "Kabir", "Max"]);
        // Still on from before the first of the two backups.
        assert_eq!(who(250, 450), ["Kabir", "Riya"]);
        assert_eq!(who(450, 600), ["You"]);
        // Before anything that's known: nobody, rather than a guess.
        assert!(who(0, 90).is_empty());
    }
}
