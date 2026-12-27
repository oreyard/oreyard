//! Oreyard's own components, drawn with GPUI's basic pieces (`div`, text, lists).
//!
//! Every component takes its colours, fonts and sizes from one [`Theme`], so the whole app
//! looks like one thing and a colour changes in one place.

mod assets;
mod avatar;
mod badge;
mod button;
mod card;
mod checkbox;
mod choice;
mod console;
mod control;
mod dialog;
mod fade;
mod field;
mod glide;
mod icon;
mod icon_tile;
mod input;
mod label;
mod link;
mod menu_item;
mod motion;
mod nav;
mod pill;
mod portion;
mod progress;
mod segmented;
mod slider;
mod stepper;
mod switch;
mod tab;
mod tag;
mod theme;
mod toast;
mod tooltip;

pub use assets::Assets;
pub use avatar::{Avatar, color_of, face_blocks, figure, set_face, set_figure};
pub use badge::Badge;
pub use button::Button;
pub use card::Card;
pub use checkbox::Checkbox;
pub use choice::ChoiceCard;
pub use console::{Console, ConsoleLine, Tone};
pub use control::focus_ring;
pub use dialog::{dialog, dialog_title, hold_focus};
pub use fade::fade;
pub use field::Field;
pub use icon::{Icon, IconName};
pub use icon_tile::IconTile;
pub use input::{InputEvent, InputKey, TextInput};

/// What a text field does with the clipboard, for an app's Edit menu (macOS has one).
pub mod edit {
    pub use crate::input::{Copy, Cut, Paste, SelectAll};
}
pub use label::{section_label, status_dot};
pub use link::Link;
pub use menu_item::{Menu, MenuItem};
pub use motion::{GLIDE, NEAR, POP, SNAP};
pub use nav::{Nav, NavItem};
pub use pill::Pill;
pub use portion::PortionSlider;
pub use progress::ProgressBar;
pub use segmented::Segmented;
pub use slider::Slider;
pub use stepper::Stepper;
pub use switch::Switch;
pub use tab::Tab;
pub use tag::Tag;
pub use theme::{Sky, Theme, ThemeId, blend, wear};
pub use toast::Toast;
pub use tooltip::tip;

/// Sets up everything the components need: the fonts, the theme and the text field's keys.
/// The app must also be started with `.with_assets(Assets)`, for the icons.
pub fn init(cx: &mut gpui::App) {
    assets::load_fonts(cx);
    cx.set_global(ThemeId::default().theme());
    control::bind_keys(cx);
    input::bind_keys(cx);
}
