//! Makes Linux desktops know Oreyard: its name and logo in the app launcher, the taskbar and
//! the window switcher.
//!
//! A desktop finds an app through a `.desktop` file named after the window's app ID
//! (`oreyard-desktop`), and its icon through the icon folders. A package (AUR, .deb, Flatpak)
//! puts both in place from `packaging/linux`. A plain download has nobody to do that, so the
//! app does it itself at every start, in the user's own folder: written when missing, and
//! again when the app has moved. Nothing happens when a package already did it.

use std::path::{Path, PathBuf};
use std::{env, fs, io};

/// The window's app ID, which is also the name of the `.desktop` file and the icon.
pub const APP_ID: &str = "oreyard-desktop";

const ICONS: [(u32, &[u8]); 4] = [
    (32, include_bytes!("../assets/logo/oreyard-32.png")),
    (64, include_bytes!("../assets/logo/oreyard-64.png")),
    (128, include_bytes!("../assets/logo/oreyard-128.png")),
    (256, include_bytes!("../assets/logo/oreyard-256.png")),
];

/// Puts the `.desktop` file and the icons in place, unless a package already did. Runs on a
/// background thread; a failure only means the desktop shows a generic icon, so it's printed
/// and otherwise ignored.
pub fn install_in_background() {
    std::thread::spawn(|| {
        if let Err(error) = install() {
            eprintln!("Couldn't tell the desktop about Oreyard: {error}");
        }
    });
}

fn install() -> io::Result<()> {
    // Inside a Flatpak, Flatpak itself does this.
    if env::var_os("FLATPAK_ID").is_some() || installed_by_package() {
        return Ok(());
    }
    let Some(data) = user_data_dir() else {
        return Ok(());
    };
    // An AppImage runs from a folder that's gone once it closes: the file to open is the
    // AppImage itself.
    let program = match env::var_os("APPIMAGE") {
        Some(path) => PathBuf::from(path),
        None => env::current_exe()?,
    };
    write_entry(&data, &program)
}

/// Writes the icons and the `.desktop` file into `data` (the user's `~/.local/share`), each
/// only if it isn't already there as it should be.
fn write_entry(data: &Path, program: &Path) -> io::Result<()> {
    for (size, png) in ICONS {
        let dir = data.join(format!("icons/hicolor/{size}x{size}/apps"));
        write_if_changed(&dir, &format!("{APP_ID}.png"), png)?;
    }
    let entry = entry_text(program);
    write_if_changed(
        &data.join("applications"),
        &format!("{APP_ID}.desktop"),
        entry.as_bytes(),
    )
}

/// The `.desktop` file for the program at `program`.
fn entry_text(program: &Path) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Oreyard\n\
         Comment=Play Minecraft with your friends, on your own PC\n\
         Exec={}\n\
         Icon={APP_ID}\n\
         Terminal=false\n\
         Categories=Game;\n\
         StartupWMClass={APP_ID}\n",
        exec_value(program)
    )
}

/// The program's path written the way `.desktop` files want it: in double quotes when it has
/// spaces or other special characters, with `"`, `` ` ``, `$` and `\` escaped inside them;
/// `%` doubled; and every `\` doubled once more, because the whole value is read as a string.
fn exec_value(program: &Path) -> String {
    let path = program.to_string_lossy().replace('%', "%%");
    let plain = path
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "/._-+,:@=".contains(c));
    let quoted = if plain {
        path
    } else {
        let mut out = String::from("\"");
        for c in path.chars() {
            if matches!(c, '"' | '`' | '$' | '\\') {
                out.push('\\');
            }
            out.push(c);
        }
        out.push('"');
        out
    };
    quoted.replace('\\', "\\\\")
}

fn write_if_changed(dir: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    let path = dir.join(name);
    if fs::read(&path).is_ok_and(|old| old == bytes) {
        return Ok(());
    }
    fs::create_dir_all(dir)?;
    // Written next to it, then moved over it: a desktop reading the file never sees half of it.
    let temp = dir.join(format!(".{name}.tmp"));
    fs::write(&temp, bytes)?;
    fs::rename(&temp, &path)
}

/// `~/.local/share`, or wherever `XDG_DATA_HOME` says.
fn user_data_dir() -> Option<PathBuf> {
    env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
}

/// Did a package put a `.desktop` file for Oreyard in a system folder?
fn installed_by_package() -> bool {
    let dirs = env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|dirs| !dirs.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_string());
    dirs.split(':').any(|dir| {
        Path::new(dir)
            .join("applications")
            .join(format!("{APP_ID}.desktop"))
            .is_file()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_the_entry_and_icons_and_keeps_them_up_to_date() {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path();
        write_entry(data, Path::new("/opt/oreyard/oreyard-desktop")).unwrap();

        let entry = fs::read_to_string(data.join("applications/oreyard-desktop.desktop")).unwrap();
        assert!(entry.contains("Exec=/opt/oreyard/oreyard-desktop\n"));
        assert!(entry.contains("Icon=oreyard-desktop\n"));
        assert!(
            data.join("icons/hicolor/256x256/apps/oreyard-desktop.png")
                .is_file()
        );

        // The app moved: the entry follows.
        write_entry(data, Path::new("/home/me/Apps/oreyard-desktop")).unwrap();
        let entry = fs::read_to_string(data.join("applications/oreyard-desktop.desktop")).unwrap();
        assert!(entry.contains("Exec=/home/me/Apps/oreyard-desktop\n"));
    }

    #[test]
    fn paths_with_spaces_are_quoted() {
        assert_eq!(
            exec_value(Path::new("/home/me/My Apps/oreyard-desktop")),
            "\"/home/me/My Apps/oreyard-desktop\""
        );
        assert_eq!(exec_value(Path::new("/a/100%/b")), "\"/a/100%%/b\"");
    }
}
