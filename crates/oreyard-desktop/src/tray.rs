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
            vec![icon(32)]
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

/// A placeholder icon until the real one is packed in: an orange diamond, like the ore in
/// the logo. Pixels are ARGB, 4 bytes each, row by row.
#[cfg(target_os = "linux")]
fn icon(size: i32) -> ksni::Icon {
    let mut data = Vec::with_capacity((size * size * 4) as usize);
    let middle = size / 2;
    for y in 0..size {
        for x in 0..size {
            let inside = (x - middle).abs() + (y - middle).abs() < middle - 1;
            let pixel = if inside {
                [0xff, 0xf0, 0x75, 0x2b]
            } else {
                [0, 0, 0, 0]
            };
            data.extend_from_slice(&pixel);
        }
    }
    ksni::Icon {
        width: size,
        height: size,
        data,
    }
}
