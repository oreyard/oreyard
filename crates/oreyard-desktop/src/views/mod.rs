//! The app's screens. `shell` is the frame (sidebar, header, tabs) and the others fill it.

mod backups;
mod chat_page;
mod console_page;
mod friends;
mod home;
mod people;
mod settings;
mod setup;
mod shell;
pub(crate) mod status;
pub mod time;
mod today;
mod usage_chart;

pub use shell::{Page, Shell};

/// The message friends get, for WhatsApp or Discord: what to do, and the address.
pub(crate) fn invitation(title: &str, version: &str, address: &str) -> String {
    format!(
        "Come play in my Minecraft world, {title}! Be on my Wi-Fi and use Minecraft {version}, then go to Multiplayer → Add Server and paste: {address}"
    )
}
