//! Oreyard: run Minecraft servers on your own PC.

// On Windows, no black console window behind the app (kept in debug builds, for messages).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod commands;
mod community;
mod console_lines;
#[cfg(target_os = "linux")]
mod desktop_entry;
mod door;
mod faces;
mod invite;
mod logo;
#[cfg(target_os = "macos")]
mod mac;
mod notify;
mod numbers;
mod servers;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod single;
#[cfg(windows)]
mod terminal;
#[cfg(windows)]
mod title_bar;
mod tray;
mod updates;
mod views;

use std::ffi::OsString;
use std::process::ExitCode;
use std::rc::Rc;

use gpui::{
    App, AppContext, Application, Bounds, Entity, Global, QuitMode, TitlebarOptions, WindowBounds,
    WindowOptions, px, size,
};
use gpui_platform::application;

use oreyard_ui::Assets;

use oreyard_core::FriendChange;

use crate::servers::Servers;
use crate::tray::TrayState;
use crate::views::{Page, Shell};

/// The name the desktop knows Oreyard by: its launcher entry, icons and notifications.
pub const APP_ID: &str = "oreyard-desktop";

/// The app's one list of servers, reachable from anywhere through `cx.global`.
struct AppServers(Entity<Servers>);

impl Global for AppServers {}

/// Whether this desktop shows Oreyard's tray icon: without one, a closed window couldn't
/// come back, so closing it can't keep servers running. (A Mac always has one way back: the
/// Dock.)
pub struct HasTray(pub bool);

impl Global for HasTray {}

/// What the tray, notifications and the system ask the app to do. They live on other
/// threads, so they send these through a channel.
#[derive(Clone)]
pub enum AppAction {
    Show,
    /// Show a server on one of its tabs.
    Open {
        server: String,
        page: Page,
    },
    Start(String),
    Stop(String),
    CopyAddress(String),
    /// The address, plus a link that shows a friend how to join.
    CopyInvite(String),
    /// Someone who couldn't join, added from their notification.
    AddFriend {
        server: String,
        player: String,
    },
    SetNotifications(bool),
    Quit,
}

fn main() -> ExitCode {
    // `oreyard list`, `oreyard --help`: with words after its name, this program is the
    // `oreyard` command. It runs the command and ends, before anything of the app starts (no
    // window, tray, single-instance door, desktop entry or update check).
    let args: Vec<OsString> = std::env::args_os().collect();
    if is_command(&args) {
        #[cfg(windows)]
        terminal::attach();
        return oreyard_cli::run(args);
    }
    // Typed with no words over SSH or on a server: there's no window to open, and waiting for
    // one would only hang. Say so and stop, like the command does when it's missing its words.
    #[cfg(target_os = "linux")]
    if !has_screen() {
        eprintln!(
            "There's no screen here, so Oreyard can't open its window. For the oreyard command, \
             type: oreyard --help"
        );
        return ExitCode::from(2);
    }
    // Opened a second time: the Oreyard that's already there shows its window instead.
    #[cfg(windows)]
    if tray::show_if_open() {
        return ExitCode::SUCCESS;
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    let door = match single::start() {
        single::Start::First(door) => door,
        single::Start::AlreadyOpen => return ExitCode::SUCCESS,
    };
    #[cfg(target_os = "macos")]
    mac::before_start();
    // `Explicit`: closing the window doesn't quit, so servers keep running and the tray icon
    // brings the window back. Quitting goes through `quit`, which stops servers first.
    back_from_the_dock(application())
        .with_assets(Assets)
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| {
            oreyard_ui::init(cx);
            // The launcher, taskbar and window switcher show Oreyard's name and logo.
            #[cfg(target_os = "linux")]
            desktop_entry::install_in_background();
            // The tray and notifications talk to the app through a channel.
            let (sender, receiver) = async_channel::unbounded();
            notify::init(sender.clone(), cx);
            let servers = cx.new(Servers::new);
            cx.set_global(AppServers(servers));
            open_window(cx);
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            if let Some(door) = door {
                door.listen(sender.clone());
            }

            // When the system asks the app to close (logging out, shutting down, Ctrl+C in a
            // terminal), quit the same safe way as the tray's Quit. Without this the servers
            // would be left running with nothing to stop them. A second signal while quitting
            // changes nothing: the servers are already stopping.
            let on_signal = sender.clone();
            if let Err(error) = ctrlc::set_handler(move || {
                let _ = on_signal.send_blocking(AppAction::Quit);
            }) {
                eprintln!("Couldn't listen for the system's quit signal: {error}");
            }
            let servers = cx.global::<AppServers>().0.clone();
            // The menus at the top of the screen, and quitting from the Dock.
            #[cfg(target_os = "macos")]
            mac::start(sender.clone(), &servers, cx);
            cx.on_app_quit({
                let servers = servers.clone();
                move |cx| {
                    servers.read(cx).stop_sharing();
                    async {}
                }
            })
            .detach();
            let tray = tray::start(sender, TrayState::of(servers.read(cx)));
            cx.set_global(HasTray(tray.is_some() || cfg!(target_os = "macos")));
            // Keep the tray showing what's on. It's told only when what it shows changed.
            if let Some(tray) = tray {
                let tray = Rc::new(tray);
                #[cfg(windows)]
                cx.on_app_quit({
                    let tray = tray.clone();
                    move |_cx| {
                        tray.remove();
                        async {}
                    }
                })
                .detach();
                let mut shown = TrayState::of(servers.read(cx));
                cx.observe(&servers, move |servers, cx| {
                    let state = TrayState::of(servers.read(cx));
                    if state != shown {
                        shown = state.clone();
                        tray.show(state);
                    }
                })
                .detach();
            }
            // The window closed with nothing running: Oreyard is done. (With a server
            // running, the window only closes when "Keep running in the tray" was chosen.)
            cx.on_window_closed(|cx, _window| {
                let servers = cx.global::<AppServers>().0.clone();
                if cx.windows().is_empty() && servers.read(cx).running() == 0 {
                    quit(cx);
                }
            })
            .detach();
            cx.spawn(async move |cx| {
                while let Ok(action) = receiver.recv().await {
                    cx.update(|cx| act(action, cx));
                }
            })
            .detach();
        });
    ExitCode::SUCCESS
}

/// Whether the program was started as the `oreyard` command: with anything at all after its
/// name. The app itself is always started with nothing there: by the app menu and its
/// `.desktop` file, a double-click, the Windows installer's "open Oreyard" (also after a
/// one-click update) and the Linux update's restart. One word is the app's too: a Windows
/// notification's button clicked after Oreyard has closed starts it with the button's name,
/// and Finder may start a Mac app with a word of its own (`-psn_0_12345`).
fn is_command(args: &[OsString]) -> bool {
    match args {
        [] | [_] => false,
        [_, word] => word != notify::LET_IN && !(cfg!(target_os = "macos") && from_finder(word)),
        _ => true,
    }
}

/// The word older macOS adds when Finder opens an app: its "process serial number".
fn from_finder(word: &OsString) -> bool {
    word.to_str().is_some_and(|word| word.starts_with("-psn_"))
}

/// On a Mac, clicking Oreyard in the Dock (or opening it again from Finder) while its window
/// is closed brings the window back.
fn back_from_the_dock(app: Application) -> Application {
    #[cfg(target_os = "macos")]
    app.on_reopen(show_window);
    app
}

/// Whether there's a screen to open the window on: a Wayland or an X11 desktop.
#[cfg(target_os = "linux")]
fn has_screen() -> bool {
    ["WAYLAND_DISPLAY", "DISPLAY"]
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
}

fn open_window(cx: &mut App) {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            window_size(),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some("Oreyard".into()),
            ..Default::default()
        }),
        // On Linux this names the app to the desktop (taskbar icon, window rules).
        app_id: Some("oreyard-desktop".into()),
        icon: logo::window_icon(),
        window_min_size: Some(size(px(800.), px(560.))),
        ..Default::default()
    };
    let servers = cx.global::<AppServers>().0.clone();
    let opened = cx.open_window(options, |window, cx| {
        cx.new(|cx| {
            #[cfg(windows)]
            title_bar::follow_theme(window, cx);
            Shell::new(servers, window, cx)
        })
    });
    if let Err(error) = opened {
        eprintln!("Couldn't open the window: {error}");
        quit(cx);
    }
}

/// The window's size when it opens. Debug builds take `OREYARD_DEV_SIZE=800x560`, to check
/// how screens look when small.
fn window_size() -> gpui::Size<gpui::Pixels> {
    #[cfg(debug_assertions)]
    if let Some((w, h)) = std::env::var("OREYARD_DEV_SIZE").ok().and_then(|size| {
        let (w, h) = size.split_once('x')?;
        Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?))
    }) {
        return size(px(w), px(h));
    }
    size(px(1100.), px(720.))
}

/// Does what the tray, a notification or the system asked.
fn act(action: AppAction, cx: &mut App) {
    let servers = cx.global::<AppServers>().0.clone();
    match action {
        AppAction::Show => show_window(cx),
        AppAction::Open { server, page } => open_server(server, page, cx),
        AppAction::Start(name) => servers.update(cx, |servers, cx| servers.start(&name, cx)),
        AppAction::Stop(name) => servers.update(cx, |servers, cx| servers.stop(&name, cx)),
        AppAction::CopyAddress(name) => {
            let servers = servers.read(cx);
            let Some(entry) = servers.entry(&name) else {
                return;
            };
            if let Some(address) = servers.invite_address(entry) {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(address));
            }
        }
        AppAction::CopyInvite(name) => {
            let servers = servers.read(cx);
            let Some(entry) = servers.entry(&name) else {
                return;
            };
            if let Some(message) = servers.invite_for(entry) {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(message));
            }
        }
        AppAction::AddFriend { server, player } => {
            // Show the Friends tab, where they appear as "Adding…".
            open_server(server.clone(), Page::Friends, cx);
            servers.update(cx, |servers, cx| {
                servers.change_friends(&server, FriendChange::Add(player), cx);
            });
        }
        AppAction::SetNotifications(on) => {
            servers.update(cx, |servers, cx| servers.set_notifications(on, cx));
        }
        AppAction::Quit => quit(cx),
    }
}

/// Brings the window back and shows a server on one of its tabs.
fn open_server(server: String, page: Page, cx: &mut App) {
    show_window(cx);
    if let Some(window) = cx
        .windows()
        .first()
        .and_then(|window| window.downcast::<Shell>())
    {
        let _ = window.update(cx, |shell, _window, cx| shell.open(server, page, cx));
    }
}

/// Brings the window back, or opens a new one if it was closed.
fn show_window(cx: &mut App) {
    match cx.windows().first() {
        Some(window) => {
            let _ = window.update(cx, |_view, window, _cx| window.activate_window());
        }
        None => open_window(cx),
    }
    cx.activate(true);
}

/// Quits once every running server has stopped and saved its world.
pub fn quit(cx: &mut App) {
    let servers = cx.global::<AppServers>().0.clone();
    if servers.read(cx).running() > 0 && cx.windows().is_empty() {
        // Show the window, so it's clear why Oreyard hasn't gone yet.
        open_window(cx);
    }
    servers.update(cx, |servers, cx| servers.quit(cx));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_after_the_name_make_it_the_command() {
        let args = |words: &[&str]| words.iter().map(OsString::from).collect::<Vec<_>>();
        assert!(!is_command(&args(&["/usr/bin/oreyard-desktop"])));
        assert!(is_command(&args(&["oreyard", "list"])));
        assert!(is_command(&args(&["Oreyard.exe", "--version"])));
        assert!(is_command(&args(&["oreyard", ""])));
        assert!(!is_command(&args(&["Oreyard.exe", "let-in"])));
        assert!(is_command(&args(&["oreyard", "let-in", "x"])));
        let finder = args(&[
            "/Applications/Oreyard.app/Contents/MacOS/Oreyard",
            "-psn_0_1234",
        ]);
        assert_eq!(is_command(&finder), !cfg!(target_os = "macos"));
    }
}
