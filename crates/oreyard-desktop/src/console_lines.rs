//! Turns a raw line of server output into a console line with a time and a colour, so chat
//! stands out from routine messages and problems are easy to spot.

use oreyard_ui::{ConsoleLine, Tone};

/// Understands both log formats:
/// - Paper: `[18:30:02 INFO]: Done (9.2s)! …`
/// - Vanilla: `[18:30:02] [Server thread/INFO]: Done (9.2s)! …`
///
/// Anything else (like the lines of an error's stack trace) is shown whole.
pub fn classify(raw: &str) -> ConsoleLine {
    let Some((prefix, message)) = raw.split_once("]: ") else {
        let tone = if raw.contains("Exception") || raw.trim_start().starts_with("at ") {
            Tone::Bad
        } else {
            Tone::Muted
        };
        return line(None, raw, tone);
    };

    // The time is the first 8 characters after `[`, when they look like 18:30:02.
    let time = prefix
        .strip_prefix('[')
        .and_then(|rest| rest.get(..8))
        .filter(|time| {
            time.as_bytes().get(2) == Some(&b':') && time.as_bytes().get(5) == Some(&b':')
        });

    // Newer servers start command replies with "System chat: ", which says nothing to a player.
    let (message, reply) = match message.strip_prefix("System chat: ") {
        Some(reply) => (reply, true),
        None => (message, false),
    };

    let tone = if prefix.contains("ERROR") || prefix.contains("FATAL") {
        Tone::Bad
    } else if prefix.contains("WARN") {
        Tone::Warn
    } else if reply || message.starts_with('<') {
        Tone::Normal // A player said something, or the server answered a command.
    } else if message.ends_with(" joined the game")
        || message.starts_with("Done (")
        || message.contains("has made the advancement")
    {
        Tone::Good
    } else {
        Tone::Muted
    };
    line(time, message, tone)
}

fn line(time: Option<&str>, text: &str, tone: Tone) -> ConsoleLine {
    ConsoleLine {
        time: time.map(|time| time.to_string().into()),
        text: text.to_string().into(),
        tone,
    }
}

/// A command typed in Oreyard, shown in the console like `> time set day`.
/// How far a starting server has got, from one of its lines: what it's doing in plain
/// words, and roughly how much of the start is done (0 to 100). `None` for other lines.
pub fn startup_step(raw: &str) -> Option<(&'static str, u8)> {
    let message = raw
        .split_once("]: ")
        .map_or(raw, |(_, message)| message)
        .trim();
    if message.starts_with("Preparing level") {
        Some(("Creating the world", 30))
    } else if message.starts_with("Selecting spawn point") {
        Some(("Choosing where everyone starts", 45))
    } else if let Some(rest) = message.strip_prefix("Preparing spawn area: ") {
        let percent: u8 = rest.trim_end_matches('%').trim().parse().ok()?;
        Some(("Preparing the land around spawn", 50 + percent.min(100) / 2))
    } else if message.starts_with("Prepared spawn area")
        || message.starts_with("Done preparing level")
    {
        Some(("Almost ready", 98))
    } else {
        None
    }
}

pub fn command(text: &str) -> ConsoleLine {
    line(None, &format!("> {text}"), Tone::Command)
}

#[cfg(test)]
mod startup_tests {
    use super::startup_step;

    #[test]
    fn startup_lines() {
        assert_eq!(
            startup_step("[11:02:03] [Server thread/INFO]: Preparing level \"world\""),
            Some(("Creating the world", 30))
        );
        assert_eq!(
            startup_step("[11:02:04 INFO]: Preparing spawn area: 62%"),
            Some(("Preparing the land around spawn", 81))
        );
        assert_eq!(
            startup_step("[11:02:04 INFO]: <Riya> Preparing level"),
            None
        );
        assert_eq!(
            startup_step("[11:02:05 INFO]: Done (5.2s)! For help, type \"help\""),
            None
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paper_and_vanilla_lines() {
        let paper = classify("[18:30:12 INFO]: Done (9.2s)! For help, type \"help\"");
        assert_eq!(paper.time.as_deref(), Some("18:30:12"));
        assert_eq!(paper.text.as_ref(), "Done (9.2s)! For help, type \"help\"");
        assert_eq!(paper.tone, Tone::Good);

        let vanilla = classify("[18:40:09] [Server thread/INFO]: <Riya> we found diamonds!!");
        assert_eq!(vanilla.time.as_deref(), Some("18:40:09"));
        assert_eq!(vanilla.text.as_ref(), "<Riya> we found diamonds!!");
        assert_eq!(vanilla.tone, Tone::Normal);
    }

    #[test]
    fn tones() {
        assert_eq!(
            classify("[18:41:00 INFO]: Kabir joined the game").tone,
            Tone::Good
        );
        assert_eq!(classify("[18:35:17 WARN]: Can't keep up!").tone, Tone::Warn);
        assert_eq!(
            classify("[18:35:17] [Server thread/ERROR]: Oops").tone,
            Tone::Bad
        );
        assert_eq!(classify("[18:35:17 INFO]: Saving chunks").tone, Tone::Muted);
        assert_eq!(
            classify("java.lang.NullPointerException: boom").tone,
            Tone::Bad
        );
        assert_eq!(
            classify("\tat net.minecraft.Server.run(Server.java:1)").tone,
            Tone::Bad
        );
        // Chat can't pretend to be the server joining someone.
        assert_eq!(
            classify("[18:41:00 INFO]: <Aman> Kabir joined the game").tone,
            Tone::Normal
        );
    }

    #[test]
    fn command_replies_are_plain_and_bright() {
        let reply = classify(
            "[00:09:51] [Server thread/INFO]: System chat: There are 0 of a max of 20 players online:",
        );
        assert_eq!(
            reply.text.as_ref(),
            "There are 0 of a max of 20 players online:"
        );
        assert_eq!(reply.tone, Tone::Normal);
    }

    #[test]
    fn odd_lines_are_kept_whole() {
        let line = classify("Starting net.minecraft.server.Main");
        assert_eq!(line.time, None);
        assert_eq!(line.text.as_ref(), "Starting net.minecraft.server.Main");
    }
}
