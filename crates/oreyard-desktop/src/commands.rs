//! Suggestions for the console's command box: the commands people use most, each with a
//! line in plain words, completed word by word (Tab), with player names, items and effects
//! filled in where a command needs them.
//!
//! A command is written as a pattern of words:
//! - a plain word must be typed as it is (`time`, `set`);
//! - `a|b|c` is one of those words (`peaceful|easy|normal|hard`);
//! - `<player>`, `<item>` and `<effect>` are one name from a list;
//! - anything else in `<…>` is typed freely; when it's last (`<message>`), it's the rest of
//!   the line, spaces and all.

/// The most suggestions shown at once.
pub const MAX_SUGGESTIONS: usize = 6;

/// The commands, most used first, with what they do.
const COMMANDS: &[(&str, &str)] = &[
    ("time set day", "Make it day"),
    ("time set night", "Make it night"),
    ("time set noon", "Sun at its highest"),
    ("time set midnight", "The middle of the night"),
    ("weather clear", "Stop the rain"),
    ("weather rain", "Make it rain"),
    ("weather thunder", "A thunderstorm"),
    ("say <message>", "Say something to everyone"),
    ("msg <player> <message>", "Whisper to one player"),
    ("list", "Who's online?"),
    ("save-all", "Save the world now"),
    ("gamemode survival <player>", "Back to normal play"),
    (
        "gamemode creative <player>",
        "Fly, with every block there is",
    ),
    (
        "gamemode adventure <player>",
        "Play without breaking blocks",
    ),
    ("gamemode spectator <player>", "Fly through walls and watch"),
    ("tp <player> <player>", "Move a player to another one"),
    ("give <player> <item> <count>", "Give someone items"),
    ("effect give <player> <effect>", "Give a power, like speed"),
    ("effect clear <player>", "Take every power away"),
    ("xp add <player> <count> levels", "Give experience levels"),
    ("clear <player>", "Empty someone's inventory"),
    ("kill <player>", "Defeat a player at once"),
    (
        "difficulty peaceful|easy|normal|hard",
        "How dangerous monsters are",
    ),
    (
        "defaultgamemode survival|creative|adventure|spectator",
        "Game mode for new players",
    ),
    (
        "kick <player> <reason>",
        "Send someone out (they can come back)",
    ),
    ("ban <player> <reason>", "Keep someone out for good"),
    ("pardon <player>", "Let a banned player back in"),
    ("banlist", "Who's banned?"),
    ("op <player>", "Make someone an admin"),
    ("deop <player>", "Take admin away"),
    ("whitelist add <player>", "Put a friend on the list"),
    ("whitelist remove <player>", "Take a friend off the list"),
    ("whitelist list", "Who's on the list?"),
    (
        "spawnpoint <player>",
        "Where someone comes back after dying",
    ),
    ("seed", "The world's seed"),
];

/// Items people give most often.
const ITEMS: &[&str] = &[
    "diamond",
    "diamond_sword",
    "diamond_pickaxe",
    "diamond_axe",
    "diamond_shovel",
    "diamond_helmet",
    "diamond_chestplate",
    "diamond_leggings",
    "diamond_boots",
    "netherite_ingot",
    "netherite_sword",
    "netherite_pickaxe",
    "iron_ingot",
    "gold_ingot",
    "emerald",
    "coal",
    "redstone",
    "lapis_lazuli",
    "torch",
    "oak_log",
    "oak_planks",
    "cobblestone",
    "stone",
    "glass",
    "obsidian",
    "crafting_table",
    "furnace",
    "chest",
    "red_bed",
    "bread",
    "cooked_beef",
    "golden_apple",
    "enchanted_golden_apple",
    "ender_pearl",
    "elytra",
    "firework_rocket",
    "bow",
    "arrow",
    "crossbow",
    "trident",
    "mace",
    "shield",
    "totem_of_undying",
    "experience_bottle",
    "enchanting_table",
    "anvil",
    "bookshelf",
    "book",
    "tnt",
    "flint_and_steel",
    "water_bucket",
    "lava_bucket",
    "saddle",
    "name_tag",
    "lead",
    "spyglass",
    "compass",
    "clock",
    "map",
    "shulker_box",
    "beacon",
];

/// Powers `effect give` can grant.
const EFFECTS: &[&str] = &[
    "speed",
    "haste",
    "strength",
    "jump_boost",
    "regeneration",
    "resistance",
    "fire_resistance",
    "water_breathing",
    "night_vision",
    "invisibility",
    "slow_falling",
    "saturation",
    "absorption",
    "health_boost",
    "luck",
    "glowing",
    "levitation",
    "dolphins_grace",
    "conduit_power",
    "slowness",
];

/// One suggestion under the box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    /// What the box holds after Tab. The same as what's typed when there's nothing to fill in
    /// yet, only something to type (then `hint` says what).
    pub fill: String,
    /// What still comes after `fill`, e.g. `<item> <count>`.
    pub hint: String,
    /// What the command does, in plain words.
    pub about: &'static str,
}

impl Suggestion {
    /// Does Tab change anything?
    pub fn fills(&self, text: &str) -> bool {
        self.fill != text
    }
}

/// Suggestions for what's typed so far. `players`: names to offer where a command needs one.
pub fn suggest(text: &str, players: &[String]) -> Vec<Suggestion> {
    // A leading `/` is fine (the server takes commands with or without it) and stays.
    let (slash, body) = match text.strip_prefix('/') {
        Some(body) => ("/", body),
        None => ("", text),
    };
    if body.trim().is_empty() {
        return Vec::new();
    }
    let mut done: Vec<&str> = body.split_whitespace().collect();
    let partial = if body.ends_with(char::is_whitespace) {
        ""
    } else {
        done.pop().unwrap_or_default()
    };

    let mut out: Vec<Suggestion> = Vec::new();
    for (pattern, about) in COMMANDS {
        let tokens: Vec<&str> = pattern.split(' ').collect();
        if !fits(&tokens, &done) {
            continue;
        }
        let Some(token) = tokens.get(done.len()) else {
            continue;
        };
        let words = choices(token, players);
        if words.is_empty() {
            // Nothing to pick from (a message, a number): say what to type next.
            if partial.is_empty() {
                push(
                    &mut out,
                    Suggestion {
                        fill: text.to_string(),
                        hint: tokens[done.len()..].join(" "),
                        about,
                    },
                );
            }
            continue;
        }
        for word in words {
            if !starts_with_ignoring_case(word, partial) {
                continue;
            }
            let mut filled: Vec<&str> = done.clone();
            filled.push(word);
            // Plain words that follow come along (`time` → `time set day`).
            let mut next = done.len() + 1;
            while let Some(token) = tokens.get(next).filter(|token| is_plain(token)) {
                filled.push(token);
                next += 1;
            }
            let hint = tokens[next..].join(" ");
            let mut fill = format!("{slash}{}", filled.join(" "));
            if !hint.is_empty() {
                fill.push(' ');
            }
            // Already all typed: nothing to suggest.
            if hint.is_empty() && fill.eq_ignore_ascii_case(text.trim_end()) {
                continue;
            }
            push(&mut out, Suggestion { fill, hint, about });
        }
    }

    // Nothing starts that way: look for the word in what the commands do ("day", "rain").
    if out.is_empty() && done.is_empty() && partial.len() >= 2 {
        let word = partial.to_lowercase();
        for (pattern, about) in COMMANDS {
            let tokens: Vec<&str> = pattern.split(' ').collect();
            let plain = tokens.iter().take_while(|token| is_plain(token)).count();
            let found = about
                .to_lowercase()
                .split_whitespace()
                .any(|w| w.starts_with(&word))
                || tokens
                    .iter()
                    .flat_map(|token| token.split('|'))
                    .any(|w| w.starts_with(&word));
            if !found || plain == 0 {
                continue;
            }
            let hint = tokens[plain..].join(" ");
            let mut fill = format!("{slash}{}", tokens[..plain].join(" "));
            if !hint.is_empty() {
                fill.push(' ');
            }
            push(&mut out, Suggestion { fill, hint, about });
        }
    }
    out.truncate(MAX_SUGGESTIONS);
    out
}

/// Adds a suggestion unless the same one is there already.
fn push(out: &mut Vec<Suggestion>, suggestion: Suggestion) {
    if !out
        .iter()
        .any(|s| s.fill.eq_ignore_ascii_case(&suggestion.fill))
    {
        out.push(suggestion);
    }
}

/// Do the words typed so far fit the start of the pattern?
fn fits(tokens: &[&str], done: &[&str]) -> bool {
    for (index, word) in done.iter().enumerate() {
        let Some(token) = tokens.get(index) else {
            return false;
        };
        // A free part at the end takes the rest of the line: nothing more to suggest.
        if index + 1 == tokens.len() && is_free(token) {
            return false;
        }
        let fits = if token.starts_with('<') {
            true
        } else {
            token.split('|').any(|w| w.eq_ignore_ascii_case(word))
        };
        if !fits {
            return false;
        }
    }
    true
}

/// The words to pick from at a place in a pattern (none for a free part).
fn choices<'a>(token: &'a str, players: &'a [String]) -> Vec<&'a str> {
    match token {
        "<player>" => players.iter().map(String::as_str).collect(),
        "<item>" => ITEMS.to_vec(),
        "<effect>" => EFFECTS.to_vec(),
        _ if is_free(token) => Vec::new(),
        _ => token.split('|').collect(),
    }
}

/// A word typed exactly as it is.
fn is_plain(token: &str) -> bool {
    !token.starts_with('<') && !token.contains('|')
}

/// Typed freely: no list to pick from.
fn is_free(token: &str) -> bool {
    token.starts_with('<') && !matches!(token, "<player>" | "<item>" | "<effect>")
}

fn starts_with_ignoring_case(word: &str, start: &str) -> bool {
    word.len() >= start.len()
        && word.is_char_boundary(start.len())
        && word[..start.len()].eq_ignore_ascii_case(start)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fills(text: &str, players: &[&str]) -> Vec<String> {
        let players: Vec<String> = players.iter().map(|p| p.to_string()).collect();
        suggest(text, &players)
            .into_iter()
            .map(|s| s.fill)
            .collect()
    }

    #[test]
    fn completes_the_first_word_and_the_plain_words_after_it() {
        assert_eq!(
            fills("ti", &[]),
            [
                "time set day",
                "time set night",
                "time set noon",
                "time set midnight"
            ]
        );
        assert_eq!(
            fills("time set n", &[]),
            ["time set night", "time set noon"]
        );
        assert!(fills("", &[]).is_empty());
        assert!(fills("time set day", &[]).is_empty(), "already complete");
    }

    #[test]
    fn offers_players_items_and_choices() {
        assert_eq!(
            fills("give ", &["Riya", "Kabir"]),
            ["give Riya ", "give Kabir "]
        );
        assert_eq!(fills("give k", &["Riya", "Kabir"]), ["give Kabir "]);
        assert_eq!(
            fills("give Riya diamond_s", &[]),
            ["give Riya diamond_sword ", "give Riya diamond_shovel "]
        );
        assert_eq!(fills("gamemode c", &[]), ["gamemode creative "]);
        assert_eq!(fills("/difficulty h", &[]), ["/difficulty hard"]);
    }

    #[test]
    fn says_what_to_type_where_nothing_can_be_picked() {
        let players: Vec<String> = vec!["Riya".into()];
        let hint = suggest("give Riya diamond ", &players);
        assert_eq!(hint.len(), 1);
        assert_eq!(hint[0].hint, "<count>");
        assert!(!hint[0].fills("give Riya diamond "));
        assert!(
            fills("say hello there", &[]).is_empty(),
            "inside the message"
        );
    }

    #[test]
    fn finds_a_command_by_what_it_does() {
        assert_eq!(fills("day", &[]), ["time set day"]);
        assert!(fills("rain", &[]).contains(&"weather rain".to_string()));
    }
}
