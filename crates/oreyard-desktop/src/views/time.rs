//! Times in the words people use: "48 min", "yesterday", "Today, 16:12".

use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, TimeZone};
use oreyard_core::Timestamp;

pub fn now() -> Timestamp {
    Local::now().timestamp()
}

/// The start of today (midnight, local time), for "what happened today".
pub fn start_of_today() -> Timestamp {
    let midnight = Local::now().date_naive().and_hms_opt(0, 0, 0);
    midnight
        .and_then(|midnight| Local.from_local_datetime(&midnight).earliest())
        .map_or(0, |midnight| midnight.timestamp())
}

fn local(time: Timestamp) -> Option<DateTime<Local>> {
    Local.timestamp_opt(time, 0).single()
}

/// How long someone has been on: "just joined", "48 min", "2 h 5 min".
pub fn playing_for(secs: i64) -> String {
    let minutes = secs.max(0) / 60;
    match minutes {
        0..=1 => "just joined".into(),
        2..=59 => format!("{minutes} min"),
        _ if minutes % 60 == 0 => format!("{} h", minutes / 60),
        _ => format!("{} h {} min", minutes / 60, minutes % 60),
    }
}

/// "just now", "5 minutes ago", "2 hours ago", "yesterday", "3 days ago".
pub fn ago(then: Timestamp, now: Timestamp) -> String {
    let secs = (now - then).max(0);
    let (minutes, hours) = (secs / 60, secs / 3600);
    let days = day_of(now)
        .zip(day_of(then))
        .map_or(0, |(today, day)| (today - day).num_days());
    match () {
        _ if minutes < 1 => "just now".into(),
        _ if minutes == 1 => "a minute ago".into(),
        _ if minutes < 60 => format!("{minutes} minutes ago"),
        _ if days == 0 && hours == 1 => "an hour ago".into(),
        _ if days == 0 => format!("{hours} hours ago"),
        _ if days == 1 => "yesterday".into(),
        _ => format!("{days} days ago"),
    }
}

/// The same, shorter, for big numbers: "just now", "12 min ago", "2 h ago", "yesterday".
pub fn ago_short(then: Timestamp, now: Timestamp) -> String {
    let secs = (now - then).max(0);
    let (minutes, hours) = (secs / 60, secs / 3600);
    let days = day_of(now)
        .zip(day_of(then))
        .map_or(0, |(today, day)| (today - day).num_days());
    match () {
        _ if minutes < 1 => "just now".into(),
        _ if minutes < 60 => format!("{minutes} min ago"),
        _ if days == 0 => format!("{hours} h ago"),
        _ if days == 1 => "yesterday".into(),
        _ => format!("{days} days ago"),
    }
}

fn day_of(time: Timestamp) -> Option<NaiveDate> {
    local(time).map(|time| time.date_naive())
}

/// How long someone has played in all: "0 min", "48 min", "2 h 5 min", "31 h".
pub fn played(secs: u64) -> String {
    let minutes = secs.div_ceil(60);
    let (hours, rest) = (minutes / 60, minutes % 60);
    match hours {
        0 => format!("{rest} min"),
        1..10 if rest > 0 => format!("{hours} h {rest} min"),
        _ => format!("{hours} h"),
    }
}

/// "Today, 16:12", "Yesterday, 21:40", "6 Dec, 20:31".
pub fn day_and_time(time: NaiveDateTime, today: NaiveDate) -> String {
    let day = match (today - time.date()).num_days() {
        0 => "Today".to_string(),
        1 => "Yesterday".to_string(),
        _ => time.format("%-d %b").to_string(),
    };
    format!("{day}, {}", time.format("%H:%M"))
}

/// How long something took or has gone on: "1 min", "48 min", "2 h 14 min", "3 days".
pub fn duration(secs: i64) -> String {
    let minutes = (secs.max(0) / 60).max(1);
    let (hours, minutes) = (minutes / 60, minutes % 60);
    match () {
        _ if hours == 0 => format!("{minutes} min"),
        _ if hours >= 48 => format!("{} days", hours / 24),
        _ if minutes == 0 => format!("{hours} h"),
        _ => format!("{hours} h {minutes} min"),
    }
}

/// The day of a moment: "Today", "Yesterday", "7 Dec".
pub fn day(time: Timestamp) -> String {
    let (Some(then), Some(today)) = (local(time), local(now())) else {
        return String::new();
    };
    match (today.date_naive() - then.date_naive()).num_days() {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        _ => then.format("%-d %b").to_string(),
    }
}

/// A day by its name: "Today", "Yesterday", "Tuesday" in the last week, "3 Dec" before that.
pub fn day_name(day: NaiveDate, today: NaiveDate) -> String {
    match (today - day).num_days() {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        2..=6 => day.format("%A").to_string(),
        _ => day.format("%-d %b").to_string(),
    }
}

/// The clock time of a moment: "18:42".
pub fn clock(time: Timestamp) -> String {
    local(time).map_or_else(String::new, |time| time.format("%H:%M").to_string())
}

/// The time of a backup, from its local date and time.
pub fn backup_time(time: NaiveDateTime) -> String {
    day_and_time(time, Local::now().date_naive())
}

/// The same, inside a sentence: "back to today, 14:20".
pub fn backup_time_in_sentence(time: NaiveDateTime) -> String {
    let text = backup_time(time);
    match text.strip_prefix("Today") {
        Some(rest) => format!("today{rest}"),
        None => match text.strip_prefix("Yesterday") {
            Some(rest) => format!("yesterday{rest}"),
            None => text,
        },
    }
}

/// A local date and time as a timestamp (for "backed up 2 hours ago").
pub fn timestamp_of(time: NaiveDateTime) -> Timestamp {
    Local
        .from_local_datetime(&time)
        .earliest()
        .map_or(0, |time| time.timestamp())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_read_naturally() {
        assert_eq!(duration(5), "1 min");
        assert_eq!(duration(48 * 60 + 30), "48 min");
        assert_eq!(duration(2 * 3600), "2 h");
        assert_eq!(duration(2 * 3600 + 14 * 60), "2 h 14 min");
        assert_eq!(duration(3 * 86_400 + 60), "3 days");
    }

    #[test]
    fn short_ago_for_big_numbers() {
        let now = 1_800_000_000;
        assert_eq!(ago_short(now - 20, now), "just now");
        assert_eq!(ago_short(now - 12 * 60, now), "12 min ago");
    }

    fn at(day: u32, hour: u32, minute: u32) -> Timestamp {
        let time = NaiveDate::from_ymd_opt(2026, 12, day)
            .unwrap()
            .and_hms_opt(hour, minute, 0)
            .unwrap();
        timestamp_of(time)
    }

    #[test]
    fn playing_time() {
        assert_eq!(playing_for(30), "just joined");
        assert_eq!(playing_for(48 * 60), "48 min");
        assert_eq!(playing_for(120 * 60), "2 h");
        assert_eq!(playing_for(125 * 60), "2 h 5 min");
    }

    #[test]
    fn how_long_ago() {
        let now = at(9, 18, 0);
        assert_eq!(ago(now - 20, now), "just now");
        assert_eq!(ago(at(9, 17, 55), now), "5 minutes ago");
        assert_eq!(ago(at(9, 16, 0), now), "2 hours ago");
        assert_eq!(ago(at(8, 23, 0), now), "yesterday");
        assert_eq!(ago(at(5, 12, 0), now), "4 days ago");
    }

    #[test]
    fn time_played() {
        assert_eq!(played(0), "0 min");
        assert_eq!(played(20), "1 min");
        assert_eq!(played(48 * 60), "48 min");
        assert_eq!(played(125 * 60), "2 h 5 min");
        assert_eq!(played(120 * 60), "2 h");
        assert_eq!(played(31 * 3600 + 40 * 60), "31 h");
    }

    #[test]
    fn names_of_days() {
        let day = |day| NaiveDate::from_ymd_opt(2026, 12, day).unwrap();
        let name = |of| day_name(day(of), day(10));
        assert_eq!(name(10), "Today");
        assert_eq!(name(9), "Yesterday");
        assert_eq!(name(8), "Tuesday");
        assert_eq!(name(4), "Friday");
        assert_eq!(name(3), "3 Dec");
    }

    #[test]
    fn days_by_name() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 9).unwrap();
        let time = |day, hour, minute| {
            NaiveDate::from_ymd_opt(2026, 12, day)
                .unwrap()
                .and_hms_opt(hour, minute, 0)
                .unwrap()
        };
        assert_eq!(day_and_time(time(9, 16, 12), today), "Today, 16:12");
        assert_eq!(day_and_time(time(8, 21, 40), today), "Yesterday, 21:40");
        assert_eq!(day_and_time(time(6, 20, 31), today), "6 Dec, 20:31");
    }
}
