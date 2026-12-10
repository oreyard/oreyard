//! Looks for a newer Oreyard: when the app opens and twice a day after that. The sidebar
//! shows a link to it; nothing is downloaded or installed by itself.

use std::thread;
use std::time::Duration;

use gpui::{AsyncApp, Context, WeakEntity};
use oreyard_core::{Catalog, NewVersion};

use crate::servers::Servers;

const CURRENT: &str = env!("CARGO_PKG_VERSION");
const RELEASES: &str = "https://api.github.com/repos/oreyard/oreyard-desktop/releases";
const RELEASE_PAGES: &str = "https://github.com/oreyard/oreyard-desktop/releases/tag";

const LOOK_EVERY: Duration = Duration::from_secs(12 * 60 * 60);
/// Sooner after a look that failed: the PC was probably offline.
const LOOK_AGAIN: Duration = Duration::from_secs(60 * 60);

/// The page where a version can be downloaded.
pub fn page(new: &NewVersion) -> String {
    format!("{RELEASE_PAGES}/{}", new.tag)
}

/// Starts looking, for as long as the app runs.
pub fn watch(cx: &mut Context<Servers>) {
    cx.spawn(async move |servers, cx| {
        loop {
            let wait = match look(&servers, cx).await {
                Some(()) => LOOK_EVERY,
                None => LOOK_AGAIN,
            };
            cx.background_executor().timer(wait).await;
        }
    })
    .detach();
}

/// Looks once. `None` if it didn't work out; that's nothing to bother anyone with.
async fn look(servers: &WeakEntity<Servers>, cx: &mut AsyncApp) -> Option<()> {
    let (sender, receiver) = async_channel::bounded(1);
    // Waiting for the internet happens on a thread, so the app never freezes.
    thread::spawn(move || {
        let _ = sender.send_blocking(Catalog::new().newer_version(&releases(), CURRENT));
    });
    let newer = receiver.recv().await.ok()?.ok()?;
    servers
        .update(cx, |servers, cx| {
            if servers.newer != newer {
                servers.newer = newer;
                cx.notify();
            }
        })
        .ok()
}

/// Where the list of releases is. Debug builds take `OREYARD_DEV_RELEASES=<url>`, to try a
/// release that doesn't exist.
fn releases() -> String {
    #[cfg(debug_assertions)]
    if let Ok(url) = std::env::var("OREYARD_DEV_RELEASES") {
        return url;
    }
    RELEASES.to_string()
}
