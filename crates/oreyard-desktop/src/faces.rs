//! Players' real faces, from Mojang and TLauncher, in place of the drawn ones.
//!
//! The core gets them and keeps them on disk (see `oreyard_core::Oreyard::face`); this asks for
//! one after the other in the back, so nothing ever waits for a picture.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui::Context;
use oreyard_core::Oreyard;

use crate::servers::Servers;

/// How often it looks for someone new.
const LOOK_EVERY: Duration = Duration::from_secs(2);
/// Without internet, a face is tried again after this long.
const TRY_AGAIN_AFTER: Duration = Duration::from_secs(10 * 60);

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
                if let Ok(Some(picture)) = face {
                    let _ = servers.update(cx, |_, cx| {
                        if oreyard_ui::set_face(&name, &picture, cx) {
                            cx.notify();
                        }
                    });
                }
            }
        }
    })
    .detach();
}

/// A player's face, as the bytes of a PNG. On a thread of its own: it may take seconds.
async fn fetch(
    oreyard: Oreyard,
    server: String,
    player: String,
) -> Result<Option<Vec<u8>>, String> {
    let (sender, receiver) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let face = oreyard
            .face(&server, &player)
            .map_err(|error| error.to_string())
            .map(|path| path.and_then(|path| std::fs::read(path).ok()));
        let _ = sender.send_blocking(face);
    });
    receiver
        .recv()
        .await
        .unwrap_or_else(|error| Err(error.to_string()))
}
