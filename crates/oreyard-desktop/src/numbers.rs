//! Shares anonymous numbers about how Oreyard is used (see the core's `stats.rs`, which
//! decides what's in them). Here: where they go, and noticing that Oreyard itself crashed.

use std::fs;
use std::panic;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use gpui::Context;
use oreyard_core::{Oreyard, Stats};

use crate::servers::Servers;

/// What's sent, in plain words, for anyone who wants to know.
pub const WHATS_SENT: &str = "https://github.com/oreyard/oreyard#anonymous-numbers";

/// How often to look whether something changed that nobody reports, like a server started
/// from a terminal.
const LOOK_EVERY: Duration = Duration::from_secs(30);

/// Left behind when Oreyard crashes, and found the next time it opens.
const CRASHED_FILE: &str = "crashed";

/// Starts sharing, for as long as the app runs.
pub fn start(oreyard: &Oreyard) -> Option<Stats> {
    let url = reports_url()?;
    let on = oreyard.stats_on();
    let stats = Stats::start(oreyard.clone(), url, env!("CARGO_PKG_VERSION"), on);
    let crashed = oreyard.root().join(CRASHED_FILE);
    if fs::remove_file(&crashed).is_ok() {
        stats.count("oreyard_crashed");
    }
    note_crashes(crashed);
    Some(stats)
}

/// Keeps the live numbers right.
pub fn watch(cx: &mut Context<Servers>) {
    cx.spawn(async move |servers, cx| {
        loop {
            cx.background_executor().timer(LOOK_EVERY).await;
            if servers
                .update(cx, |servers, _cx| servers.share_now())
                .is_err()
            {
                return;
            }
        }
    })
    .detach();
}

/// Where the numbers go. Debug builds share nothing, unless `OREYARD_DEV_STATS=<url>` says
/// where: developing Oreyard isn't using it.
fn reports_url() -> Option<String> {
    #[cfg(debug_assertions)]
    return std::env::var("OREYARD_DEV_STATS").ok();
    #[cfg(not(debug_assertions))]
    Some("https://oreyard.suraniharsh.com/api/v1/report".to_string())
}

/// If Oreyard crashes, leaves a note that it did: not why, nor anything else. The window
/// lives on the main thread, so a crash there is the end of it.
fn note_crashes(file: PathBuf) {
    let usual = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        if thread::current().name() == Some("main") {
            let _ = fs::write(&file, "");
        }
        usual(info);
    }));
}
