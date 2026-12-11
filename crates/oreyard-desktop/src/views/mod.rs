//! The app's screens. `shell` is the window, `frame` what is around every page, and the others are
//! the pages.

mod backups;
mod camp;
mod chat_page;
mod console_page;
mod delete_dialog;
mod frame;
mod friends;
mod home;
mod join_check;
mod land;
mod memory_card;
mod oreyard_dialog;
mod pc;
mod people;
mod scenery;
mod settings;
mod setup;
mod shelf;
mod shell;
pub(crate) mod status;
pub mod time;
mod type_box;
mod usage_chart;

pub use shell::{Page, Shell};
