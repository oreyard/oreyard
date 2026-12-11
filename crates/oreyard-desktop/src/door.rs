//! Who tried to join a server and couldn't, so the Friends page can say who and why.

use oreyard_core::{Timestamp, TurnedAway};

/// How many are kept. Strangers' programs try addresses all day; they shouldn't fill the page.
const MOST: usize = 20;

/// Someone who couldn't join.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Visitor {
    pub player: String,
    pub why: TurnedAway,
    pub first: Timestamp,
    pub last: Timestamp,
    pub times: u32,
}

/// Everyone who couldn't join a server since it started, the latest first.
#[derive(Debug, Default)]
pub struct Door {
    visitors: Vec<Visitor>,
    /// Not to be shown again: "Ignore" was pressed.
    ignored: Vec<String>,
}

impl Door {
    pub fn visitors(&self) -> &[Visitor] {
        &self.visitors
    }

    /// Someone couldn't join. Gives back whether that's worth showing.
    pub fn turned_away(&mut self, player: &str, why: TurnedAway, now: Timestamp) -> bool {
        if self.ignored.iter().any(|p| p.eq_ignore_ascii_case(player)) {
            return false;
        }
        let before = self.visitors.iter().position(|visitor| is(visitor, player));
        let visitor = match before.map(|index| self.visitors.remove(index)) {
            Some(before) => Visitor {
                why,
                last: now,
                times: before.times + 1,
                ..before
            },
            None => Visitor {
                player: player.to_string(),
                why,
                first: now,
                last: now,
                times: 1,
            },
        };
        self.visitors.insert(0, visitor);
        self.visitors.truncate(MOST);
        true
    }

    /// They joined, or were just added: nothing's in their way anymore.
    pub fn solved(&mut self, player: &str) {
        self.visitors.retain(|visitor| !is(visitor, player));
        self.ignored.retain(|p| !p.eq_ignore_ascii_case(player));
    }

    /// "Ignore": don't show them again.
    pub fn ignore(&mut self, player: &str) {
        self.solved(player);
        self.ignored.push(player.to_string());
    }

    /// The server starts again: what happened last time doesn't count anymore.
    pub fn open(&mut self) {
        self.visitors.clear();
    }
}

fn is(visitor: &Visitor, player: &str) -> bool {
    visitor.player.eq_ignore_ascii_case(player)
}

#[cfg(test)]
mod tests {
    use super::*;
    use TurnedAway::*;

    fn names(door: &Door) -> Vec<&str> {
        let visitors = door.visitors().iter();
        visitors.map(|visitor| visitor.player.as_str()).collect()
    }

    #[test]
    fn counts_the_tries_and_puts_the_latest_first() {
        let mut door = Door::default();
        assert!(door.turned_away("Kabir", NotOnList, 100));
        door.turned_away("Zoe", NotOnList, 110);
        door.turned_away("kabir", Full, 120);
        assert_eq!(names(&door), ["Kabir", "Zoe"]);
        let kabir = &door.visitors()[0];
        assert_eq!((kabir.first, kabir.last, kabir.times), (100, 120, 2));
        assert_eq!(kabir.why, Full);
        for n in 0..50 {
            door.turned_away(&format!("bot{n}"), NotOnList, 200);
        }
        assert_eq!(door.visitors().len(), MOST);
    }

    #[test]
    fn forgets_whoever_got_in_or_is_ignored() {
        let mut door = Door::default();
        door.turned_away("Kabir", NotOnList, 100);
        door.turned_away("Zoe", NotOnList, 100);
        door.solved("kabir");
        assert_eq!(names(&door), ["Zoe"]);
        door.ignore("Zoe");
        assert!(!door.turned_away("zoe", NotOnList, 110));
        assert!(door.visitors().is_empty());
        // Added after all: the next time counts again.
        door.solved("Zoe");
        assert!(door.turned_away("Zoe", NotOnList, 120));
        door.open();
        assert!(door.visitors().is_empty());
    }
}
