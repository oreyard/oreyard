//! The tray icon on Linux: a D-Bus service (StatusNotifierItem) that the desktop's panel
//! shows. `ksni` speaks that protocol in plain Rust, with no GTK needed.

use async_channel::Sender;
use ksni::blocking::TrayMethods;
use ksni::menu::{CheckmarkItem, StandardItem, SubMenu};
use ksni::{Icon, MenuItem, ToolTip};

use super::{Item, TrayState};
use crate::{AppAction, logo};

/// The running tray icon.
pub struct Tray {
    handle: ksni::blocking::Handle<OreyardTray>,
}

impl Tray {
    /// Shows the new state, if it differs from what the tray shows now.
    pub fn show(&self, state: TrayState) {
        self.handle.update(|tray| {
            if tray.state != state {
                tray.state = state;
            }
        });
    }
}

/// Starts the tray icon. `None` if this desktop has no tray to put it in.
pub fn start(actions: Sender<AppAction>, state: TrayState) -> Option<Tray> {
    match (OreyardTray { actions, state }).spawn() {
        Ok(handle) => Some(Tray { handle }),
        Err(error) => {
            eprintln!("No tray icon: {error}");
            None
        }
    }
}

struct OreyardTray {
    actions: Sender<AppAction>,
    state: TrayState,
}

impl OreyardTray {
    fn send(&self, action: AppAction) {
        let _ = self.actions.send_blocking(action);
    }
}

impl ksni::Tray for OreyardTray {
    fn id(&self) -> String {
        crate::APP_ID.into()
    }

    fn title(&self) -> String {
        "Oreyard".into()
    }

    /// The logo in two sizes; the panel picks the one that fits.
    fn icon_pixmap(&self) -> Vec<Icon> {
        [32, 64]
            .into_iter()
            .filter_map(|size| logo::tray_picture(size, self.state.any_on()))
            .map(|picture| {
                let (width, height) = picture.dimensions();
                Icon {
                    width: width as i32,
                    height: height as i32,
                    // The panel wants the colours in another order.
                    data: picture
                        .pixels()
                        .flat_map(|pixel| {
                            let [r, g, b, a] = pixel.0;
                            [a, r, g, b]
                        })
                        .collect(),
                }
            })
            .collect()
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            title: "Oreyard".into(),
            description: self.state.summary(),
            ..Default::default()
        }
    }

    /// A left click shows the window.
    fn activate(&mut self, _x: i32, _y: i32) {
        self.send(AppAction::Show);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        self.state.menu().into_iter().map(menu_item).collect()
    }
}

/// One line of the menu, as `ksni` wants it.
fn menu_item(item: Item) -> MenuItem<OreyardTray> {
    match item {
        Item::Action { label, action } => StandardItem {
            label,
            activate: Box::new(move |tray: &mut OreyardTray| tray.send(action.clone())),
            ..Default::default()
        }
        .into(),
        Item::Check {
            label,
            checked,
            action,
        } => CheckmarkItem {
            label,
            checked,
            activate: Box::new(move |tray: &mut OreyardTray| tray.send(action.clone())),
            ..Default::default()
        }
        .into(),
        Item::Submenu { label, items } => SubMenu {
            label,
            submenu: items.into_iter().map(menu_item).collect(),
            ..Default::default()
        }
        .into(),
        Item::Separator => MenuItem::Separator,
    }
}
