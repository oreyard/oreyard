//! Oreyard Desktop: run Minecraft servers on your own PC.

mod commands;
mod console_lines;
#[cfg(target_os = "linux")]
mod desktop_entry;
mod logo;
mod servers;
mod tray;
mod views;

use gpui::{
    App, AppContext, Bounds, Entity, Global, QuitMode, TitlebarOptions, WindowBounds,
    WindowOptions, px, size,
};
use gpui_platform::application;

use oreyard_ui::Assets;

use crate::servers::Servers;
use crate::tray::TrayAction;
use crate::views::Shell;

/// The app's one list of servers, reachable from anywhere through `cx.global`.
struct AppServers(Entity<Servers>);

impl Global for AppServers {}

fn main() {
    // `Explicit`: closing the window doesn't quit, so servers keep running and the tray icon
    // brings the window back. Quitting goes through `quit`, which stops servers first.
    application()
        .with_assets(Assets)
        .with_quit_mode(QuitMode::Explicit)
        .run(|cx: &mut App| {
            oreyard_ui::init(cx);
            // The launcher, taskbar and window switcher show Oreyard's name and logo.
            #[cfg(target_os = "linux")]
            desktop_entry::install_in_background();
            let servers = cx.new(Servers::new);
            cx.set_global(AppServers(servers));
            open_window(cx);

            // The tray runs on its own thread and talks to the app through a channel.
            let (sender, receiver) = async_channel::unbounded();
            // When the system asks the app to close (logging out, shutting down, Ctrl+C in a
            // terminal), quit the same safe way as the tray's Quit. Without this the servers
            // would be left running with nothing to stop them. A second signal while quitting
            // changes nothing: the servers are already stopping.
            let on_signal = sender.clone();
            if let Err(error) = ctrlc::set_handler(move || {
                let _ = on_signal.send_blocking(TrayAction::Quit);
            }) {
                eprintln!("Couldn't listen for the system's quit signal: {error}");
            }
            let tray = tray::start(sender);
            if tray.is_none() {
                // No tray on this desktop: a closed window could never come back, so closing
                // it quits (safely).
                cx.on_window_closed(|cx, _window| {
                    if cx.windows().is_empty() {
                        quit(cx);
                    }
                })
                .detach();
            }
            cx.spawn(async move |cx| {
                let _tray = tray; // Keeps the tray icon alive as long as the app runs.
                while let Ok(action) = receiver.recv().await {
                    cx.update(|cx| match action {
                        TrayAction::Show => show_window(cx),
                        TrayAction::Quit => quit(cx),
                    });
                }
            })
            .detach();
        });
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
        cx.new(|cx| Shell::new(servers, window, cx))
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
fn quit(cx: &mut App) {
    let servers = cx.global::<AppServers>().0.clone();
    if servers.read(cx).running() > 0 && cx.windows().is_empty() {
        // Show the window, so it's clear why Oreyard hasn't gone yet.
        open_window(cx);
    }
    servers.update(cx, |servers, cx| servers.quit(cx));
}
