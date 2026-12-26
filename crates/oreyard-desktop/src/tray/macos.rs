//! The icon in the Mac's menu bar (at the top right, by the clock). `tray-icon` puts it there
//! with macOS's own status bar.
//!
//! Unlike on Linux and Windows, it lives on the main thread, not a thread of its own: macOS
//! only lets that thread touch the menu bar. GPUI runs the app there, so `start` and
//! [`Tray::show`] are called from the app itself.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use async_channel::Sender;
use tray_icon::menu::{
    CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu,
};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};

use super::{Item, TrayState};
use crate::{AppAction, logo};

/// The picture's size in pixels. Drawn at two pixels a point, it's 18 points tall, like
/// macOS's own icons up there.
const PIXELS: u32 = 36;

/// What each line of the menu does, by the line's id. Filled again with every new menu.
type Actions = Arc<Mutex<HashMap<MenuId, AppAction>>>;

/// The running menu bar icon.
pub struct Tray {
    icon: TrayIcon,
    actions: Actions,
}

impl Tray {
    /// Shows the new state.
    pub fn show(&self, state: TrayState) {
        if let Some(picture) = picture(state.any_on()) {
            let _ = self.icon.set_icon(Some(picture));
        }
        let _ = self.icon.set_tooltip(Some(state.summary()));
        self.icon
            .set_menu(Some(Box::new(menu(&state, &self.actions))));
    }
}

/// Starts the menu bar icon. `None` if macOS wouldn't take it.
pub fn start(sender: Sender<AppAction>, state: TrayState) -> Option<Tray> {
    let actions = Actions::default();
    let icon = TrayIconBuilder::new()
        .with_tooltip(state.summary())
        .with_menu(Box::new(menu(&state, &actions)))
        // A click opens the menu, like every other icon up there.
        .with_menu_on_left_click(true);
    let icon = match picture(state.any_on()) {
        Some(picture) => icon.with_icon(picture),
        None => icon.with_title("Oreyard"),
    };
    let icon = match icon.build() {
        Ok(icon) => icon,
        Err(error) => {
            eprintln!("No menu bar icon: {error}");
            return None;
        }
    };
    // A click in the menu: do what that line says.
    let on_click = actions.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        let action = lock(&on_click).get(&event.id).cloned();
        if let Some(action) = action {
            let _ = sender.try_send(action);
        }
    })));
    // The pointer moving over the icon isn't used. Without a handler, every move would be
    // kept in a list that nobody reads.
    TrayIconEvent::set_event_handler(Some(|_event: TrayIconEvent| {}));
    Some(Tray { icon, actions })
}

/// The logo, with a green dot while a server is on.
fn picture(on: bool) -> Option<Icon> {
    let picture = logo::tray_picture(PIXELS, on)?;
    let (width, height) = picture.dimensions();
    Icon::from_rgba_with_scale(picture.into_raw(), width, height, 2.0).ok()
}

/// The menu for this state. What each line does goes into `actions`, in place of the old
/// menu's lines.
fn menu(state: &TrayState, actions: &Actions) -> Menu {
    let mut actions = lock(actions);
    actions.clear();
    let menu = Menu::new();
    for item in state.menu() {
        let _ = menu.append(line(item, &mut actions).as_ref());
    }
    menu
}

/// One line of the menu, as `tray-icon` wants it.
fn line(item: Item, actions: &mut HashMap<MenuId, AppAction>) -> Box<dyn IsMenuItem> {
    match item {
        Item::Action { label, action } => {
            let line = MenuItem::new(words(&label), true, None);
            actions.insert(line.id().clone(), action);
            Box::new(line)
        }
        Item::Check {
            label,
            checked,
            action,
        } => {
            let line = CheckMenuItem::new(words(&label), true, checked, None);
            actions.insert(line.id().clone(), action);
            Box::new(line)
        }
        Item::Submenu { label, items } => {
            let submenu = Submenu::new(words(&label), true);
            for item in items {
                let _ = submenu.append(line(item, actions).as_ref());
            }
            Box::new(submenu)
        }
        Item::Separator => Box::new(PredefinedMenuItem::separator()),
    }
}

/// The words of a line. `tray-icon` drops a single `&` (Windows marks a line's key with it),
/// so a world called "Tom & Jerry" needs it twice.
fn words(label: &str) -> String {
    label.replace('&', "&&")
}

fn lock(actions: &Actions) -> std::sync::MutexGuard<'_, HashMap<MenuId, AppAction>> {
    actions.lock().unwrap_or_else(PoisonError::into_inner)
}
