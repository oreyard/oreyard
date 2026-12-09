//! The icon in the system tray (the area with the clock), which keeps Oreyard reachable
//! while its window is closed and a server keeps running.

use async_channel::Sender;

/// What a click in the tray asks the app to do.
pub enum TrayAction {
    Show,
    Quit,
}

/// Starts the tray icon. `None` if this desktop has no tray to put it in.
#[cfg(target_os = "linux")]
pub fn start(actions: Sender<TrayAction>) -> Option<impl Sized> {
    // On Linux the tray is a D-Bus service (StatusNotifierItem) that the desktop's panel
    // shows. `ksni` speaks that protocol in plain Rust, with no GTK needed.
    use ksni::blocking::TrayMethods;

    struct OreyardTray {
        actions: Sender<TrayAction>,
    }

    impl ksni::Tray for OreyardTray {
        fn id(&self) -> String {
            "oreyard-desktop".into()
        }

        fn title(&self) -> String {
            "Oreyard".into()
        }

        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            crate::logo::tray_icons()
        }

        /// A left click shows the window.
        fn activate(&mut self, _x: i32, _y: i32) {
            let _ = self.actions.send_blocking(TrayAction::Show);
        }

        fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
            use ksni::menu::StandardItem;
            vec![
                StandardItem {
                    label: "Show Oreyard".into(),
                    activate: Box::new(|tray: &mut Self| {
                        let _ = tray.actions.send_blocking(TrayAction::Show);
                    }),
                    ..Default::default()
                }
                .into(),
                ksni::MenuItem::Separator,
                StandardItem {
                    label: "Quit".into(),
                    activate: Box::new(|tray: &mut Self| {
                        let _ = tray.actions.send_blocking(TrayAction::Quit);
                    }),
                    ..Default::default()
                }
                .into(),
            ]
        }
    }

    match (OreyardTray { actions }).spawn() {
        Ok(handle) => Some(handle),
        Err(error) => {
            eprintln!("No tray icon: {error}");
            None
        }
    }
}

/// Windows gets its tray icon in step 7 of the plan.
#[cfg(not(target_os = "linux"))]
pub fn start(_actions: Sender<TrayAction>) -> Option<()> {
    None
}
