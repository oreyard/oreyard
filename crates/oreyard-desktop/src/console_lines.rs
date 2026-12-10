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

/// Is this the server saying it's too slow? ("Can't keep up! Is the server overloaded?")
pub fn is_lag_line(raw: &str) -> bool {
    raw.split_once("]: ")
        .is_some_and(|(_, message)| message.trim_start().starts_with("Can't keep up!"))
}

/// Why a server that's starting is about to fail, if this line says so: "memory", "port",
/// "java" or "world".
pub fn start_trouble(raw: &str) -> Option<&'static str> {
    const TROUBLE: [(&str, &str); 11] = [
        ("OutOfMemoryError", "memory"),
        ("Could not reserve enough space", "memory"),
        ("insufficient memory for the Java", "memory"),
        ("FAILED TO BIND TO PORT", "port"),
        ("Address already in use", "port"),
        ("UnsupportedClassVersionError", "java"),
        ("requires running the server with Java", "java"),
        ("Unrecognized VM option", "java"),
        ("session.lock", "world"),
        ("Failed to load level", "world"),
        ("Exception reading world", "world"),
    ];
    // Chat can't say these: nobody is on yet.
    TROUBLE
        .iter()
        .find(|(words, _)| raw.contains(words))
        .map(|(_, why)| *why)
}

/// The server confirming a change to its friends list.
#[derive(Debug, PartialEq, Eq)]
pub enum ListChange {
    Added(String),
    Removed(String),
    Admin(String, bool),
    WhitelistOn,
}

/// Is this the server confirming a change to its friends list? It says so at once, but
/// Minecraft 26 writes the list's file about a second later.
pub fn list_change(raw: &str) -> Option<ListChange> {
    let (_, message) = raw.split_once("]: ")?;
    // Minecraft 26 puts "System chat: " before what the console said.
    let message = message.trim();
    let message = message.strip_prefix("System chat: ").unwrap_or(message);
    let name = |text: &str| {
        let ok = !text.is_empty()
            && text.len() <= 16
            && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        ok.then(|| text.to_string())
    };
    if let Some(player) = message
        .strip_prefix("Added ")
        .and_then(|rest| rest.strip_suffix(" to the whitelist"))
    {
        return name(player).map(ListChange::Added);
    }
    if let Some(player) = message
        .strip_prefix("Removed ")
        .and_then(|rest| rest.strip_suffix(" from the whitelist"))
    {
        return name(player).map(ListChange::Removed);
    }
    if let Some(rest) = message.strip_prefix("Made ") {
        if let Some(player) = rest.strip_suffix(" no longer a server operator") {
            return name(player).map(|player| ListChange::Admin(player, false));
        }
        if let Some(player) = rest.strip_suffix(" a server operator") {
            return name(player).map(|player| ListChange::Admin(player, true));
        }
    }
    matches!(
        message,
        "Whitelist is now turned on" | "Whitelist is already turned on"
    )
    .then_some(ListChange::WhitelistOn)
}

/// Is this the server saying no to a friends-list command, because the name isn't a real
/// Minecraft player? ("That player does not exist")
pub fn is_refused_line(raw: &str) -> bool {
    raw.split_once("]: ").is_some_and(|(_, message)| {
        let message = message.trim();
        message == "That player does not exist" || message.starts_with("Unknown player")
    })
}

/// A command typed in Oreyard, shown in the console like `> time set day`.
pub fn command(text: &str) -> ConsoleLine {
    line(None, &format!("> {text}"), Tone::Command)
}

#[cfg(test)]
mod startup_tests {
    use super::startup_step;

    #[test]
    fn lag_lines() {
        use super::is_lag_line;
        assert!(is_lag_line(
            "[18:35:17] [Server thread/WARN]: Can't keep up! Is the server overloaded? Running 2034ms or 40 ticks behind"
        ));
        assert!(!is_lag_line(
            "[18:35:17] [Server thread/INFO]: <Riya> Can't keep up!"
        ));
    }

    #[test]
    fn list_change_lines() {
        use super::{ListChange, list_change};
        assert_eq!(
            list_change(
                "[12:37:28] [Server thread/INFO]: System chat: Added Meera to the whitelist"
            ),
            Some(ListChange::Added("Meera".into()))
        );
        assert_eq!(
            list_change("[12:37:28] [Server thread/INFO]: Removed Meera from the whitelist"),
            Some(ListChange::Removed("Meera".into()))
        );
        assert_eq!(
            list_change("[12:37:28] [Server thread/INFO]: Made Meera a server operator"),
            Some(ListChange::Admin("Meera".into(), true))
        );
        assert_eq!(
            list_change("[12:37:28] [Server thread/INFO]: Made Meera no longer a server operator"),
            Some(ListChange::Admin("Meera".into(), false))
        );
        assert_eq!(
            list_change("[12:37:28] [Server thread/INFO]: <Riya> Added Meera to the whitelist"),
            None,
            "chat isn't the server"
        );
    }

    #[test]
    fn refused_lines() {
        use super::is_refused_line;
        assert!(is_refused_line(
            "[18:35:17] [Server thread/INFO]: That player does not exist"
        ));
        assert!(!is_refused_line(
            "[18:35:17] [Server thread/INFO]: Added Riya to the whitelist"
        ));
        assert!(!is_refused_line(
            "[18:35:17] [Server thread/INFO]: <Riya> That player does not exist"
        ));
    }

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
    fn knows_why_a_start_fails() {
        for (line, why) in [
            (
                "[12:00:00] [Server thread/WARN]: **** FAILED TO BIND TO PORT!",
                Some("port"),
            ),
            (
                "Exception in thread \"main\" java.lang.OutOfMemoryError: Java heap space",
                Some("memory"),
            ),
            (
                "Error: LinkageError java.lang.UnsupportedClassVersionError: org/bukkit",
                Some("java"),
            ),
            (
                "[12:00:00] [Server thread/INFO]: Preparing level \"world\"",
                None,
            ),
        ] {
            assert_eq!(start_trouble(line), why, "{line}");
        }
    }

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
