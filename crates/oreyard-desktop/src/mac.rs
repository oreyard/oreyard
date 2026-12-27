//! What a Mac app has and GPUI leaves to the app: the menus at the top of the screen (Oreyard,
//! Edit, Window) with their keys, quitting that waits for the worlds, and a title bar in the
//! theme's light or dark.

mod appkit;

use async_channel::Sender;
use gpui::{
    App, AsyncApp, Context, Entity, KeyBinding, Menu, MenuItem, OsAction, SystemMenuType, Window,
    WindowAppearance, actions,
};
use oreyard_ui::{Theme, edit};

use crate::AppAction;
use crate::servers::Servers;
use crate::views::Shell;

actions!(
    oreyard,
    [
        About,
        Quit,
        Hide,
        HideOthers,
        ShowAll,
        CloseWindow,
        Minimize,
        Zoom
    ]
);

/// Before the app starts: quitting from the Dock, logging out and shutting down wait for the
/// worlds to stop and save, like Oreyard's own Quit.
pub fn before_start() {
    if !appkit::hook_quit() {
        eprintln!("Quitting from the Dock won't wait for the worlds to save.");
    }
}

/// Sets up the menus, their keys and the title bar, once the app has started.
pub fn start(actions: Sender<AppAction>, servers: &Entity<Servers>, cx: &mut App) {
    appkit::when_asked_to_quit(move || {
        let _ = actions.try_send(AppAction::Quit);
    });
    appkit::set_busy(servers.read(cx).running() > 0);
    cx.observe(servers, |servers, cx| {
        appkit::set_busy(servers.read(cx).running() > 0);
    })
    .detach();

    cx.on_action(|_: &About, _cx| appkit::show_about());
    cx.on_action(|_: &Quit, cx| crate::quit(cx));
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &CloseWindow, cx| {
        in_window(cx, |shell, window, cx| shell.close_window(window, cx));
    });
    cx.on_action(|_: &Minimize, cx| {
        in_window(cx, |_shell, window, _cx| window.minimize_window());
    });
    cx.on_action(|_: &Zoom, cx| {
        in_window(cx, |_shell, window, _cx| window.zoom_window());
    });
    // The keys go first: the menus show the keys bound to their actions.
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("cmd-w", CloseWindow, None),
        KeyBinding::new("cmd-m", Minimize, None),
    ]);
    cx.set_menus([
        // macOS shows the app's name over this one, whatever it's called.
        Menu::new("Oreyard").items([
            MenuItem::action("About Oreyard", About),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Hide Oreyard", Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            MenuItem::action("Quit Oreyard", Quit),
        ]),
        // For the text boxes; the lines are on only while one has the cursor.
        Menu::new("Edit").items([
            MenuItem::os_action("Cut", edit::Cut, OsAction::Cut),
            MenuItem::os_action("Copy", edit::Copy, OsAction::Copy),
            MenuItem::os_action("Paste", edit::Paste, OsAction::Paste),
            MenuItem::os_action("Select All", edit::SelectAll, OsAction::SelectAll),
        ]),
        Menu::new("Window").items([
            MenuItem::action("Minimize", Minimize),
            MenuItem::action("Zoom", Zoom),
            MenuItem::separator(),
            MenuItem::action("Close", CloseWindow),
        ]),
    ]);
    follow_theme(cx);
}

/// Every world has stopped and saved: quit. If macOS asked first (the Dock's Quit, logging
/// out), it's waiting for this answer.
pub fn quit(cx: &App) {
    if appkit::macos_is_waiting() {
        // The yes ends the app straight away, and GPUI's goodbye needs the app, which this
        // update still holds. So it's said just after, from the app's own queue.
        cx.spawn(async |_: &mut AsyncApp| appkit::say_yes())
            .detach();
    } else {
        appkit::set_done();
        cx.quit();
    }
}

/// Does something to the window in front. A menu's action may come from inside that window,
/// so it's done just after.
fn in_window(
    cx: &mut App,
    change: impl FnOnce(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
) {
    let Some(window) = cx
        .active_window()
        .and_then(|window| window.downcast::<Shell>())
    else {
        return;
    };
    cx.defer(move |cx| {
        let _ = window.update(cx, change);
    });
}

/// The title bar (and the menus and dialogs) light or dark with the theme, whatever the Mac's
/// own setting is.
fn follow_theme(cx: &mut App) {
    fn paint(cx: &App) {
        let appearance = if Theme::of(cx).light {
            WindowAppearance::Light
        } else {
            WindowAppearance::Dark
        };
        cx.set_window_appearance(Some(appearance));
    }
    paint(cx);
    cx.observe_global::<Theme>(|cx| paint(cx)).detach();
}
