//! Players' real faces and skins, from Mojang and TLauncher, in place of the drawn ones.
//!
//! The core gets them and keeps them on disk (see `oreyard_core::Oreyard::face`); this asks for
//! one after the other in the back, so nothing ever waits for a picture.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gpui::{App, Context};
use oreyard_core::Oreyard;

use crate::servers::Servers;

/// How often it looks for someone new.
const LOOK_EVERY: Duration = Duration::from_secs(2);
/// Without internet, a face is tried again after this long.
const TRY_AGAIN_AFTER: Duration = Duration::from_secs(10 * 60);

/// Shows the faces from last time, before the first window opens: nobody's face changes in
/// front of your eyes.
pub fn show_kept(servers: &Servers, cx: &mut App) {
    let Some(oreyard) = servers.oreyard() else {
        return;
    };
    let before = servers.entries.iter().flat_map(|entry| {
        let players = entry.activity.players_by_last_seen();
        players.into_iter().map(|(name, _)| name.to_string())
    });
    let friends = servers.players().into_iter().map(|(_, name)| name);
    let everyone: BTreeSet<String> = friends.chain(before).collect();
    for player in everyone {
        if let Some(picture) = kept(oreyard.root(), &player) {
            oreyard_ui::set_face(&player, &picture, cx);
        }
        if let Some(figure) = kept_figure(oreyard.root(), &player) {
            oreyard_ui::set_figure(&player, &figure, cx);
        }
    }
}

/// Where the face that was shown last is kept. The core keeps faces too, but by account, and
/// only it knows whose is whose.
fn shown_file(root: &Path, player: &str) -> PathBuf {
    let file = format!("shown-{}.png", player.to_lowercase());
    root.join("faces").join(file)
}

/// Where the figure that was shown last is kept.
fn shown_figure_file(root: &Path, player: &str) -> PathBuf {
    let file = format!("shown-{}.figure.png", player.to_lowercase());
    root.join("faces").join(file)
}

/// A player's whole figure from last time.
fn kept_figure(root: &Path, player: &str) -> Option<Vec<u8>> {
    let by_name = format!("name-{}.figure.png", player.to_lowercase());
    [
        shown_figure_file(root, player),
        root.join("faces").join(by_name),
    ]
    .iter()
    .find_map(|file| std::fs::read(file).ok())
}

/// A player's face from last time.
fn kept(root: &Path, player: &str) -> Option<Vec<u8>> {
    // Without accounts to check, the core keeps faces by name as well.
    let by_name = format!("name-{}.png", player.to_lowercase());
    [shown_file(root, player), root.join("faces").join(by_name)]
        .iter()
        .find_map(|file| std::fs::read(file).ok())
}

/// Gets the faces of everyone on any friends list, and of whoever joins one, from now on.
pub fn watch(cx: &mut Context<Servers>) {
    cx.spawn(async move |servers, cx| {
        // Who was asked about (by server and name), and when to try again if it failed.
        let mut asked: HashMap<(String, String), Option<Instant>> = HashMap::new();
        loop {
            cx.background_executor().timer(LOOK_EVERY).await;
            let Ok((Some(oreyard), players)) = servers.read_with(cx, |servers, _| {
                (servers.oreyard().cloned(), servers.players())
            }) else {
                return;
            };
            for player in players {
                match asked.get(&player) {
                    None => {}
                    Some(Some(again)) if *again <= Instant::now() => {}
                    Some(_) => continue,
                }
                let (server, name) = player.clone();
                let face = fetch(oreyard.clone(), server, name.clone()).await;
                asked.insert(
                    player,
                    face.is_err().then(|| Instant::now() + TRY_AGAIN_AFTER),
                );
                if let Ok(Some((picture, figure))) = face {
                    let _ = servers.update(cx, |_, cx| {
                        let figure =
                            figure.is_some_and(|figure| oreyard_ui::set_figure(&name, &figure, cx));
                        if oreyard_ui::set_face(&name, &picture, cx) || figure {
                            cx.notify();
                        }
                    });
                }
            }
        }
    })
    .detach();
}

/// What's known of a player's look: their face, and their whole figure if it was kept.
type Look = (Vec<u8>, Option<Vec<u8>>);

/// A player's face and figure, as the bytes of PNGs. On a thread of its own: it may take
/// seconds.
async fn fetch(oreyard: Oreyard, server: String, player: String) -> Result<Option<Look>, String> {
    let (sender, receiver) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let face = oreyard
            .face(&server, &player)
            .map_err(|error| error.to_string())
            .map(|path| {
                let path = path?;
                let figure = std::fs::read(oreyard_core::figure_beside(&path)).ok();
                Some((std::fs::read(path).ok()?, figure))
            });
        if let Ok(Some((picture, figure))) = &face {
            // If it can't be kept, it's drawn again for a moment the next time: no harm.
            let root = oreyard.root();
            let _ = std::fs::write(shown_file(root, &player), picture);
            if let Some(figure) = figure {
                let _ = std::fs::write(shown_figure_file(root, &player), figure);
            }
        }
        let _ = sender.send_blocking(face);
    });
    receiver
        .recv()
        .await
        .unwrap_or_else(|error| Err(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_face_shown_last_comes_before_the_one_by_name() {
        let root = tempfile::tempdir().unwrap();
        let faces = root.path().join("faces");
        std::fs::create_dir(&faces).unwrap();
        assert_eq!(kept(root.path(), "Riya"), None);
        std::fs::write(faces.join("name-riya.png"), "by name").unwrap();
        assert_eq!(kept(root.path(), "Riya").unwrap(), b"by name");
        std::fs::write(shown_file(root.path(), "RIYA"), "shown").unwrap();
        assert_eq!(kept(root.path(), "Riya").unwrap(), b"shown");
    }
}
