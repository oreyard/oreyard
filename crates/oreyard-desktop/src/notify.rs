//! Desktop notifications: the small boxes the system shows in a corner ("Riya joined Sunny
//! Hills"). Oreyard only sends them while its window isn't in front, and never the same one
//! twice in a short while: they're a nudge, not noise.

use std::sync::OnceLock;

use async_channel::Sender;

use crate::AppAction;
use crate::views::Page;

/// Where clicks on a notification go: the app's own channel, set once at start.
static ACTIONS: OnceLock<Sender<AppAction>> = OnceLock::new();

/// Lets clicks on notifications reach the app.
pub fn init(actions: Sender<AppAction>) {
    let _ = ACTIONS.set(actions);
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

/// Shows a notification. It runs on its own thread, which waits for a click and ends when
/// the notification goes away.
#[cfg(target_os = "linux")]
pub fn show(notice: Notice) {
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
            notification.action("let-in", "Add as friend");
        }
        let Ok(handle) = notification.show() else {
            return; // No notification service on this desktop: nothing to do.
        };
        handle.wait_for_action(|action| {
            let Some(actions) = ACTIONS.get() else {
                return;
            };
            let server = notice.server.clone();
            let _ = match (action, notice.player.clone()) {
                ("default", _) => actions.send_blocking(AppAction::Open {
                    server,
                    page: notice.page,
                }),
                ("let-in", Some(player)) => {
                    actions.send_blocking(AppAction::AddFriend { server, player })
                }
                _ => Ok(()),
            };
        });
    });
}

/// Windows gets notifications in step 8 of the plan.
#[cfg(not(target_os = "linux"))]
pub fn show(_notice: Notice) {}
