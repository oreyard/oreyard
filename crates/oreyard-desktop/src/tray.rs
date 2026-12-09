//! The icon in the system tray (the area with the clock): it shows at a glance whether a
//! server is on, and keeps Oreyard reachable while its window is closed.
//!
//! The tray runs on its own thread. The app sends it a [`TrayState`] whenever what it shows
//! changes; clicks in its menu come back as [`AppAction`]s.

use async_channel::Sender;
use oreyard_ui::Theme;

use crate::AppAction;
use crate::servers::Servers;
use crate::views::status;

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
    pub can_start: bool,
    pub can_stop: bool,
    /// It's running and has an address to give friends.
    pub can_invite: bool,
}

impl TrayState {
    pub fn of(servers: &Servers) -> TrayState {
        let theme = Theme::dark();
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
                    can_start: entry.can_start(),
                    can_stop: entry.can_stop(),
                    can_invite: entry.is_ours() && servers.invite_address(entry).is_some(),
                }
            })
            .collect();
        TrayState {
            servers: servers_shown,
            notifications: servers.notifications,
        }
    }
}

/// The running tray icon. Dropping it takes the icon away.
pub struct Tray {
    #[cfg(target_os = "linux")]
    handle: ksni::blocking::Handle<OreyardTray>,
}

impl Tray {
    /// Shows the new state, if it differs from what the tray shows now.
    pub fn show(&self, state: TrayState) {
        #[cfg(target_os = "linux")]
        self.handle.update(|tray| {
            if tray.state != state {
                tray.state = state;
            }
        });
        #[cfg(not(target_os = "linux"))]
        let _ = state;
    }
}

#[cfg(target_os = "linux")]
struct OreyardTray {
    actions: Sender<AppAction>,
    state: TrayState,
}

#[cfg(target_os = "linux")]
impl OreyardTray {
    fn send(&self, action: AppAction) {
        let _ = self.actions.send_blocking(action);
    }
}

// On Linux the tray is a D-Bus service (StatusNotifierItem) that the desktop's panel shows.
// `ksni` speaks that protocol in plain Rust, with no GTK needed.
#[cfg(target_os = "linux")]
impl ksni::Tray for OreyardTray {
    fn id(&self) -> String {
        crate::APP_ID.into()
    }

    fn title(&self) -> String {
        "Oreyard".into()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        let on = self.state.servers.iter().any(|server| server.on);
        crate::logo::tray_icons(on)
    }

    /// Shown when the pointer rests on the icon: which servers are on.
    fn tool_tip(&self) -> ksni::ToolTip {
        let on: Vec<String> = self
            .state
            .servers
            .iter()
            .filter(|server| server.on)
            .map(|server| format!("{}: {}", server.title, server.status))
            .collect();
        ksni::ToolTip {
            title: "Oreyard".into(),
            description: if on.is_empty() {
                "No server is on".into()
            } else {
                on.join("\n")
            },
            ..Default::default()
        }
    }

    /// A left click shows the window.
    fn activate(&mut self, _x: i32, _y: i32) {
        self.send(AppAction::Show);
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::MenuItem;
        use ksni::menu::{CheckmarkItem, StandardItem, SubMenu};

        fn item(
            label: impl Into<String>,
            action: impl Fn() -> AppAction + Send + 'static,
        ) -> MenuItem<OreyardTray> {
            StandardItem {
                label: label.into(),
                activate: Box::new(move |tray: &mut OreyardTray| tray.send(action())),
                ..Default::default()
            }
            .into()
        }

        let mut menu = vec![
            item("Show Oreyard", || AppAction::Show),
            MenuItem::Separator,
        ];
        // One entry per server, with what can be done to it right now.
        for server in &self.state.servers {
            let name = server.name.clone();
            let mut submenu = vec![{
                let name = name.clone();
                item("Open", move || AppAction::Open {
                    server: name.clone(),
                    page: crate::views::Page::Overview,
                })
            }];
            if server.can_invite {
                let name = name.clone();
                submenu.push(item("Copy invite", move || {
                    AppAction::CopyInvite(name.clone())
                }));
            }
            if server.can_start {
                let name = name.clone();
                submenu.push(item("Start", move || AppAction::Start(name.clone())));
            }
            if server.can_stop {
                let name = name.clone();
                submenu.push(item("Stop", move || AppAction::Stop(name.clone())));
            }
            menu.push(
                SubMenu {
                    label: format!("{}  ·  {}", server.title, server.status),
                    submenu,
                    ..Default::default()
                }
                .into(),
            );
        }
        if !self.state.servers.is_empty() {
            menu.push(MenuItem::Separator);
        }
        menu.push(
            CheckmarkItem {
                label: "Notifications".into(),
                checked: self.state.notifications,
                activate: Box::new(|tray: &mut Self| {
                    let on = !tray.state.notifications;
                    tray.state.notifications = on;
                    tray.send(AppAction::SetNotifications(on));
                }),
                ..Default::default()
            }
            .into(),
        );
        menu.push(MenuItem::Separator);
        menu.push(item("Quit", || AppAction::Quit));
        menu
    }
}

/// Starts the tray icon. `None` if this desktop has no tray to put it in.
#[cfg(target_os = "linux")]
pub fn start(actions: Sender<AppAction>, state: TrayState) -> Option<Tray> {
    use ksni::blocking::TrayMethods;

    match (OreyardTray { actions, state }).spawn() {
        Ok(handle) => Some(Tray { handle }),
        Err(error) => {
            eprintln!("No tray icon: {error}");
            None
        }
    }
}

/// Windows gets its tray icon in step 8 of the plan.
#[cfg(not(target_os = "linux"))]
pub fn start(_actions: Sender<AppAction>, _state: TrayState) -> Option<Tray> {
    None
}
