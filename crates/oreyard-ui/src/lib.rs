//! Oreyard's own components, drawn with GPUI's basic pieces (`div`, text, lists).
//!
//! Every component takes its colours, fonts and sizes from one [`Theme`], so the whole app
//! looks like one thing and a colour changes in one place.

mod button;
mod console;
mod input;
mod progress;
mod theme;

pub use button::Button;
pub use console::Console;
pub use input::{InputEvent, TextInput};
pub use progress::ProgressBar;
pub use theme::Theme;

/// Sets up everything the components need: the theme and the text input's keys.
pub fn init(cx: &mut gpui::App) {
    cx.set_global(Theme::dark());
    input::bind_keys(cx);
}
