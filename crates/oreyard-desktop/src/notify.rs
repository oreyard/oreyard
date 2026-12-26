//! Desktop notifications: the small boxes the system shows in a corner ("Riya joined Sunny
//! Hills"). Oreyard only sends them while its window isn't in front, and never the same one
//! twice in a short while: they're a nudge, not noise.

use std::sync::OnceLock;

use async_channel::Sender;
use gpui::App;

use crate::AppAction;
use crate::views::Page;

/// The "Add as friend" button's name. On Windows, clicking it after Oreyard has closed may
/// start Oreyard with this word after its name, which must open the app, not the command.
pub const LET_IN: &str = "let-in";

/// Where clicks on a notification go: the app's own channel, set once at start.
static ACTIONS: OnceLock<Sender<AppAction>> = OnceLock::new();

/// Lets clicks on notifications reach the app.
pub fn init(actions: Sender<AppAction>, cx: &mut App) {
    let _ = ACTIONS.set(actions);
    #[cfg(any(windows, target_os = "macos"))]
    listen(cx);
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = cx;
}

/// One notification: what it says, and where a click on it leads.
pub struct Notice {
    pub summary: String,
    pub body: String,
    /// The server a click opens, and on which tab.
    pub server: String,
    pub page: Page,
    /// The player it's about, if any: nobody is announced twice in a short while.
    pub player: Option<String>,
    /// They couldn't join: the notification offers to add them as a friend.
    pub let_in: bool,
}

impl Notice {
    /// What a click on it does.
    fn open(&self) -> AppAction {
        AppAction::Open {
            server: self.server.clone(),
            page: self.page,
        }
    }

    /// What its "Add as friend" button does.
    fn add_friend(&self) -> Option<AppAction> {
        Some(AppAction::AddFriend {
            server: self.server.clone(),
            player: self.player.clone()?,
        })
    }
}

/// Shows a notification. It runs on its own thread, which waits for a click and ends when
/// the notification goes away.
#[cfg(target_os = "linux")]
pub fn show(notice: Notice, _cx: &mut App) {
    use notify_rust::{Hint, Notification};

    std::thread::spawn(move || {
        let mut notification = Notification::new();
        notification
            .appname("Oreyard")
            .summary(&notice.summary)
            .body(&notice.body)
            // The logo, from the icons Oreyard installs for the launcher.
            .icon(crate::APP_ID)
            .hint(Hint::DesktopEntry(crate::APP_ID.into()))
            // A click on the notification itself.
            .action("default", "Open");
        if notice.let_in {
            notification.action(LET_IN, "Add as friend");
        }
        let Ok(handle) = notification.show() else {
            return; // No notification service on this desktop: nothing to do.
        };
        handle.wait_for_action(|action| {
            let Some(actions) = ACTIONS.get() else {
                return;
            };
            let action = match action {
                "default" => Some(notice.open()),
                LET_IN => notice.add_friend(),
                _ => None,
            };
            if let Some(action) = action {
                let _ = actions.send_blocking(action);
            }
        });
    });
}

// ----- Windows and macOS: GPUI shows notifications there itself -----
//
// On a Mac only from the real app (Oreyard.app), which has the name macOS knows it by; a
// program started on its own shows none. macOS asks the person the first time.

/// The notifications shown so far, by the tag GPUI gives back when one is clicked.
#[cfg(any(windows, target_os = "macos"))]
#[derive(Default)]
struct Shown(std::collections::HashMap<gpui::SharedString, Notice>);

#[cfg(any(windows, target_os = "macos"))]
impl gpui::Global for Shown {}

/// Says who the notifications are from, and waits for clicks on them. (On a Mac, the app's
/// Info.plist says who they're from; GPUI skips the name given here.)
#[cfg(any(windows, target_os = "macos"))]
fn listen(cx: &mut App) {
    cx.set_app_identity("Oreyard.Desktop", "Oreyard");
    cx.on_system_notification_response(|response, cx| {
        let Some(notice) = cx.default_global::<Shown>().0.remove(&response.tag) else {
            return;
        };
        let action = match response.action_id.as_deref() {
            Some(LET_IN) => notice.add_friend(),
            _ => Some(notice.open()),
        };
        if let (Some(actions), Some(action)) = (ACTIONS.get(), action) {
            let _ = actions.try_send(action);
        }
    });
}

/// Shows a notification.
#[cfg(any(windows, target_os = "macos"))]
pub fn show(notice: Notice, cx: &mut App) {
    // The same one again takes the place of the one before.
    let tag = gpui::SharedString::from(format!("{}: {}", notice.server, notice.summary));
    cx.show_system_notification(gpui::SystemNotification {
        tag: tag.clone(),
        title: notice.summary.clone().into(),
        body: notice.body.clone().into(),
        actions: if notice.let_in {
            vec![gpui::SystemNotificationAction {
                id: LET_IN.into(),
                label: "Add as friend".into(),
            }]
        } else {
            Vec::new()
        },
    });
    cx.default_global::<Shown>().0.insert(tag, notice);
}
