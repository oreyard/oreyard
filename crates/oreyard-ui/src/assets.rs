//! Files packed into the program itself: the fonts and the icons. Packing them in means the
//! app looks the same on every PC, whatever fonts it has installed.

use std::borrow::Cow;

use gpui::{App, AssetSource, Result, SharedString};

/// Inter, the font for everything (SIL Open Font License, `assets/fonts/Inter-OFL.txt`).
const INTER: &[u8] = include_bytes!("../assets/fonts/Inter.ttf");
/// JetBrains Mono, for the console (SIL Open Font License, `assets/fonts/JetBrainsMono-OFL.txt`).
const JETBRAINS_MONO: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono.ttf");

/// `include_bytes!` copies each file into the program when it's compiled.
const FILES: &[(&str, &[u8])] = &[
    ("icons/bell.svg", include_bytes!("../assets/icons/bell.svg")),
    (
        "icons/compass.svg",
        include_bytes!("../assets/icons/compass.svg"),
    ),
    (
        "icons/search.svg",
        include_bytes!("../assets/icons/search.svg"),
    ),
    (
        "icons/cloud.svg",
        include_bytes!("../assets/icons/cloud.svg"),
    ),
    (
        "icons/cloud-check.svg",
        include_bytes!("../assets/icons/cloud-check.svg"),
    ),
    (
        "icons/cloud-cross.svg",
        include_bytes!("../assets/icons/cloud-cross.svg"),
    ),
    (
        "icons/cloud-up.svg",
        include_bytes!("../assets/icons/cloud-up.svg"),
    ),
    ("icons/chat.svg", include_bytes!("../assets/icons/chat.svg")),
    ("icons/moon.svg", include_bytes!("../assets/icons/moon.svg")),
    ("icons/sun.svg", include_bytes!("../assets/icons/sun.svg")),
    ("icons/down.svg", include_bytes!("../assets/icons/down.svg")),
    ("icons/dots.svg", include_bytes!("../assets/icons/dots.svg")),
    (
        "icons/enter.svg",
        include_bytes!("../assets/icons/enter.svg"),
    ),
    ("icons/home.svg", include_bytes!("../assets/icons/home.svg")),
    ("icons/left.svg", include_bytes!("../assets/icons/left.svg")),
    (
        "icons/palette.svg",
        include_bytes!("../assets/icons/palette.svg"),
    ),
    (
        "icons/people.svg",
        include_bytes!("../assets/icons/people.svg"),
    ),
    (
        "icons/refresh.svg",
        include_bytes!("../assets/icons/refresh.svg"),
    ),
    (
        "icons/right.svg",
        include_bytes!("../assets/icons/right.svg"),
    ),
    ("icons/send.svg", include_bytes!("../assets/icons/send.svg")),
    (
        "icons/sliders.svg",
        include_bytes!("../assets/icons/sliders.svg"),
    ),
    (
        "icons/terminal.svg",
        include_bytes!("../assets/icons/terminal.svg"),
    ),
    ("icons/wifi.svg", include_bytes!("../assets/icons/wifi.svg")),
    (
        "icons/check.svg",
        include_bytes!("../assets/icons/check.svg"),
    ),
    (
        "icons/archive.svg",
        include_bytes!("../assets/icons/archive.svg"),
    ),
    (
        "icons/clock.svg",
        include_bytes!("../assets/icons/clock.svg"),
    ),
    ("icons/copy.svg", include_bytes!("../assets/icons/copy.svg")),
    (
        "icons/diamond.svg",
        include_bytes!("../assets/icons/diamond.svg"),
    ),
    (
        "icons/download.svg",
        include_bytes!("../assets/icons/download.svg"),
    ),
    (
        "icons/globe.svg",
        include_bytes!("../assets/icons/globe.svg"),
    ),
    (
        "icons/folder.svg",
        include_bytes!("../assets/icons/folder.svg"),
    ),
    ("icons/info.svg", include_bytes!("../assets/icons/info.svg")),
    (
        "icons/person.svg",
        include_bytes!("../assets/icons/person.svg"),
    ),
    ("icons/play.svg", include_bytes!("../assets/icons/play.svg")),
    ("icons/plus.svg", include_bytes!("../assets/icons/plus.svg")),
    (
        "icons/shield.svg",
        include_bytes!("../assets/icons/shield.svg"),
    ),
    (
        "icons/shield-empty.svg",
        include_bytes!("../assets/icons/shield-empty.svg"),
    ),
    (
        "icons/cross.svg",
        include_bytes!("../assets/icons/cross.svg"),
    ),
    ("icons/help.svg", include_bytes!("../assets/icons/help.svg")),
    (
        "icons/phone.svg",
        include_bytes!("../assets/icons/phone.svg"),
    ),
    ("icons/stop.svg", include_bytes!("../assets/icons/stop.svg")),
    ("icons/undo.svg", include_bytes!("../assets/icons/undo.svg")),
    ("icons/eye.svg", include_bytes!("../assets/icons/eye.svg")),
    ("icons/game.svg", include_bytes!("../assets/icons/game.svg")),
    (
        "icons/server.svg",
        include_bytes!("../assets/icons/server.svg"),
    ),
    ("icons/star.svg", include_bytes!("../assets/icons/star.svg")),
    ("icons/bolt.svg", include_bytes!("../assets/icons/bolt.svg")),
    ("icons/file.svg", include_bytes!("../assets/icons/file.svg")),
    (
        "icons/image.svg",
        include_bytes!("../assets/icons/image.svg"),
    ),
    ("icons/out.svg", include_bytes!("../assets/icons/out.svg")),
    (
        "icons/trash.svg",
        include_bytes!("../assets/icons/trash.svg"),
    ),
];

/// Hands GPUI the packed files when it asks for one by path. Give it to the app with
/// `application().with_assets(Assets)`.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(FILES
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(FILES
            .iter()
            .filter(|(name, _)| name.starts_with(path))
            .map(|(name, _)| SharedString::from(*name))
            .collect())
    }
}

pub(crate) fn load_fonts(cx: &mut App) {
    let fonts = vec![Cow::Borrowed(INTER), Cow::Borrowed(JETBRAINS_MONO)];
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        // The system's fonts still work, so this isn't worth stopping for.
        eprintln!("Couldn't load Oreyard's fonts: {error}");
    }
}
