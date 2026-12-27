//! The icon in the system tray (the area with the clock): it shows at a glance whether a
//! server is on, and keeps Oreyard reachable while its window is closed.
//!
//! The tray runs on its own thread. The app sends it a [`TrayState`] whenever what it shows
//! changes; clicks in its menu come back as [`AppAction`]s. What it shows is decided here;
//! `linux.rs`, `windows.rs` and `macos.rs` each know how to show it on their system. (On a
//! Mac it's the icon in the menu bar, and it runs on the app's own thread.)

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::start;
#[cfg(target_os = "macos")]
pub use macos::start;
#[cfg(windows)]
pub use windows::{show_if_open, start};

use crate::AppAction;
use crate::servers::Servers;
use crate::views::{Page, status};

/// Everything the tray shows. Compared with the last one sent, so the tray is only told
/// when something it shows changed (not on every console line).
#[derive(Clone, PartialEq, Default)]
pub struct TrayState {
    pub servers: Vec<TrayServer>,
    pub notifications: bool,
}

#[derive(Clone, PartialEq)]
pub struct TrayServer {
    pub name: String,
    pub title: String,
    /// "Running", "Off", "2 playing"…
    pub status: String,
    pub on: bool,
    /// Oreyard is running it or working on it, and has to finish that before quitting.
    #[cfg(windows)]
    pub ours: bool,
    pub can_start: bool,
    pub can_stop: bool,
    /// It's running and has an address to give friends.
    pub has_address: bool,
}

impl TrayState {
    pub fn of(servers: &Servers) -> TrayState {
        let theme = oreyard_ui::ThemeId::default().theme();
        let servers_shown = servers
            .entries
            .iter()
            .map(|entry| {
                let playing = entry.activity.online().len();
                let status = if entry.is_running() && playing > 0 {
                    format!("{playing} playing")
                } else {
                    status::entry_label(entry, &theme).0.to_string()
                };
                TrayServer {
                    name: entry.name().to_string(),
                    title: entry.server.title().to_string(),
                    status,
                    on: entry.is_running(),
                    #[cfg(windows)]
                    ours: entry.is_ours() || entry.task.is_some(),
                    can_start: entry.can_start(),
                    can_stop: entry.can_stop(),
                    has_address: entry.is_ours() && servers.invite_address(entry).is_some(),
                }
            })
            .collect();
        TrayState {
            servers: servers_shown,
            notifications: servers.notifications,
        }
    }

    /// Is any server on?
    fn any_on(&self) -> bool {
        self.servers.iter().any(|server| server.on)
    }

    /// What the tray says when the pointer rests on it: which servers are on.
    fn summary(&self) -> String {
        let on: Vec<String> = self
            .servers
            .iter()
            .filter(|server| server.on)
            .map(|server| format!("{}: {}", server.title, server.status))
            .collect();
        if on.is_empty() {
            "No world is on".into()
        } else {
            on.join("\n")
        }
    }

    /// The tray's menu: one submenu per server, with what can be done to it right now.
    fn menu(&self) -> Vec<Item> {
        let mut menu = vec![
            Item::action("Show Oreyard", AppAction::Show),
            Item::Separator,
        ];
        for server in &self.servers {
            let name = || server.name.clone();
            let mut items = vec![Item::action(
                "Open",
                AppAction::Open {
                    server: name(),
                    page: Page::Home,
                },
            )];
            if server.has_address {
                items.push(Item::action("Copy address", AppAction::CopyAddress(name())));
                items.push(Item::action("Copy invite", AppAction::CopyInvite(name())));
            }
            if server.can_start {
                items.push(Item::action("Start", AppAction::Start(name())));
            }
            if server.can_stop {
                items.push(Item::action("Stop", AppAction::Stop(name())));
            }
            menu.push(Item::Submenu {
                label: format!("{}  ·  {}", server.title, server.status),
                items,
            });
        }
        if !self.servers.is_empty() {
            menu.push(Item::Separator);
        }
        menu.push(Item::Check {
            label: "Notifications".into(),
            checked: self.notifications,
            action: AppAction::SetNotifications(!self.notifications),
        });
        menu.push(Item::Separator);
        menu.push(Item::action("Quit", AppAction::Quit));
        menu
    }
}

/// One line of the tray's menu.
enum Item {
    Action {
        label: String,
        action: AppAction,
    },
    Check {
        label: String,
        checked: bool,
        action: AppAction,
    },
    Submenu {
        label: String,
        items: Vec<Item>,
    },
    Separator,
}

impl Item {
    fn action(label: &str, action: AppAction) -> Item {
        Item::Action {
            label: label.into(),
            action,
        }
    }
}
