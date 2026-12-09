//! Today's players in numbers: the most on at once and how many came, worked out from the
//! joins and leaves the app has seen.

use std::collections::BTreeSet;

use oreyard_core::{FeedItem, FeedKind, Timestamp};

#[derive(Debug, Clone, PartialEq)]
pub struct Today {
    /// The most on at once, and when that first happened.
    pub peak: usize,
    pub peak_at: Option<Timestamp>,
    /// How many different people joined today.
    pub came: usize,
}

impl Today {
    /// `feed`: today's feed, oldest first. `online_now`: who's on right now (0 when the
    /// server is off; a stop records everyone still on as gone).
    pub fn new(feed: &[&FeedItem], online_now: usize) -> Today {
        let is_join =
            |item: &&&FeedItem| matches!(item.kind, FeedKind::Joined | FeedKind::FirstJoin);
        let joins = feed.iter().filter(is_join).count();
        let leaves = feed
            .iter()
            .filter(|item| item.kind == FeedKind::Left)
            .count();
        // Who was on at midnight: whoever is on now, less today's joins, plus today's leaves.
        let mut count = (online_now + leaves).saturating_sub(joins);
        let (mut peak, mut peak_at) = (count, None);
        for item in feed {
            match item.kind {
                FeedKind::Joined | FeedKind::FirstJoin => count += 1,
                FeedKind::Left => count = count.saturating_sub(1),
                FeedKind::Chat(_) => continue,
            }
            if count > peak {
                (peak, peak_at) = (count, Some(item.time));
            }
        }
        let came = feed
            .iter()
            .filter(is_join)
            .map(|item| item.player.to_lowercase())
            .collect::<BTreeSet<_>>()
            .len();
        Today {
            peak,
            peak_at,
            came,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(time: Timestamp, player: &str, kind: FeedKind) -> FeedItem {
        FeedItem {
            time,
            player: player.into(),
            kind,
        }
    }

    #[test]
    fn counts_who_is_on_through_the_day() {
        let feed = [
            item(100, "Riya", FeedKind::FirstJoin),
            item(200, "Kabir", FeedKind::Joined),
            item(250, "Kabir", FeedKind::Chat("hi".into())),
            item(300, "Riya", FeedKind::Left),
            item(400, "Riya", FeedKind::Joined),
        ];
        let refs: Vec<&FeedItem> = feed.iter().collect();
        assert_eq!(
            Today::new(&refs, 2),
            Today {
                peak: 2,
                peak_at: Some(200),
                came: 2
            }
        );
    }

    #[test]
    fn someone_on_since_before_midnight() {
        // Aman was already on at midnight and left at 50.
        let feed = [item(50, "Aman", FeedKind::Left)];
        let refs: Vec<&FeedItem> = feed.iter().collect();
        let today = Today::new(&refs, 0);
        assert_eq!((today.peak, today.came), (1, 0));
    }
}
