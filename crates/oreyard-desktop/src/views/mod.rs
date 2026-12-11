//! The app's screens. `shell` is the frame (sidebar, header, tabs) and the others fill it.

mod backups;
mod chat_page;
mod console_page;
mod delete_dialog;
mod friends;
mod home;
mod join_check;
mod memory_card;
mod oreyard_dialog;
mod people;
mod scenery;
mod settings;
mod setup;
mod shell;
pub(crate) mod status;
pub mod time;
mod today;
mod usage_chart;

pub use shell::{Page, Shell};
