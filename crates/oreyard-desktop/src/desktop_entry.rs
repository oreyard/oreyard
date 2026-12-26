//! Makes Linux desktops know Oreyard: its name and logo in the app launcher, the taskbar and
//! the window switcher.
//!
//! A desktop finds an app through a `.desktop` file named after the window's app ID
//! (`oreyard-desktop`), and its icon through the icon folders. A package (AUR, .deb, Flatpak)
//! puts both in place from `packaging/linux`. A plain download has nobody to do that, so the
//! app does it itself at every start, in the user's own folder: written when missing, and
//! again when the app has moved. Nothing happens when a package already did it.
//!
//! The AppImage also makes the `oreyard` command: the same program, typed in a terminal with
//! words after it. It puts a link to itself at `~/.local/bin/oreyard`.

use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

/// The window's app ID, which is also the name of the `.desktop` file and the icon.
use crate::APP_ID;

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
    let appimage = running_appimage();
    let program = match &appimage {
        Some(path) => path.clone(),
        None => env::current_exe()?,
    };
    let entry = write_entry(&data, &program);
    if let (Some(appimage), Some(bin)) = (appimage, user_bin_dir())
        && let Err(error) = link_command(&bin, &appimage)
    {
        eprintln!("Couldn't make the oreyard command: {error}");
    }
    entry
}

/// The AppImage this program runs from. AppImages tell the programs they start which file
/// they are (`APPIMAGE`), and every program started from those programs inherits it: Oreyard
/// started from another app's AppImage (an editor's terminal, a game launcher) would see that
/// app's file. So it counts only when this program really is inside the AppImage's folder
/// (`APPDIR`).
fn running_appimage() -> Option<PathBuf> {
    appimage_of(
        env::var_os("APPIMAGE")?.into(),
        &fs::canonicalize(env::var_os("APPDIR")?).ok()?,
        &env::current_exe().ok()?,
    )
}

/// `appimage`, when `program` runs from inside its folder `appdir`.
fn appimage_of(appimage: PathBuf, appdir: &Path, program: &Path) -> Option<PathBuf> {
    (appimage.is_absolute() && program.starts_with(appdir)).then_some(appimage)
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

/// What to do about `~/.local/bin/oreyard`.
#[derive(Debug, PartialEq)]
enum LinkStep {
    /// Nothing is there yet: make the link.
    Make,
    /// It's our link, to this AppImage already.
    Keep,
    /// It's our link to another Oreyard AppImage (an older one, or one somewhere else; a
    /// one-click update changes the file's name), or a link to a file that's gone (an AppImage
    /// that was renamed, moved or deleted, whatever its name was): point it here instead.
    Replace,
    /// It's someone else's, like the `oreyard` command people downloaded on its own up to
    /// 0.1.9, or a link they made to something else: never touch it.
    LeaveAlone,
}

/// Puts the link `bin/oreyard` → `appimage` in place, if it's ours to put there.
fn link_command(bin: &Path, appimage: &Path) -> io::Result<()> {
    let link = bin.join("oreyard");
    match link_step(&link, appimage) {
        LinkStep::Keep => Ok(()),
        LinkStep::LeaveAlone => {
            eprintln!(
                "{} isn't Oreyard's own link, so it's left as it is: the oreyard command there may \
                 not be this Oreyard",
                link.display()
            );
            Ok(())
        }
        LinkStep::Make => {
            fs::create_dir_all(bin)?;
            symlink(appimage, &link)
        }
        LinkStep::Replace => {
            // Made next to it, then moved over it: the command is never missing for a moment.
            let temp = bin.join(".oreyard.tmp");
            let _ = fs::remove_file(&temp);
            symlink(appimage, &temp)?;
            fs::rename(&temp, &link)
        }
    }
}

fn link_step(link: &Path, appimage: &Path) -> LinkStep {
    match fs::symlink_metadata(link) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => LinkStep::Make,
        Ok(found) if found.file_type().is_symlink() => match fs::read_link(link) {
            Ok(target) if target == appimage => LinkStep::Keep,
            // `link.exists()` follows the link: false when what it points at is gone.
            Ok(target) if is_oreyard_appimage(&target) || !link.exists() => LinkStep::Replace,
            _ => LinkStep::LeaveAlone,
        },
        _ => LinkStep::LeaveAlone,
    }
}

/// Whether a file is an Oreyard AppImage, by its name: `Oreyard-0.1.9-x86_64.AppImage`, or the
/// like when someone renamed it.
fn is_oreyard_appimage(file: &Path) -> bool {
    file.file_name()
        .and_then(|name| name.to_str())
        .map(str::to_ascii_lowercase)
        .is_some_and(|name| name.contains("oreyard") && name.ends_with(".appimage"))
}

/// `~/.local/bin`, where commands of the user's own go. Most Linux systems have it on the
/// `PATH` once it exists (some only from the next sign-in).
fn user_bin_dir() -> Option<PathBuf> {
    env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|home| home.is_absolute())
        .map(|home| home.join(".local/bin"))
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

    /// A folder with `~/.local/bin` (not made yet) and two Oreyard AppImages in it.
    fn bin_and_appimages() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf) {
        let temp = tempfile::tempdir().unwrap();
        let bin = temp.path().join(".local/bin");
        let old = temp.path().join("Oreyard-0.1.9-x86_64.AppImage");
        let new = temp.path().join("Oreyard-0.2.0-x86_64.AppImage");
        fs::write(&old, "old").unwrap();
        fs::write(&new, "new").unwrap();
        (temp, bin, old, new)
    }

    #[test]
    fn the_command_is_made_where_there_was_none() {
        let (_temp, bin, _old, new) = bin_and_appimages();
        let link = bin.join("oreyard");
        assert_eq!(link_step(&link, &new), LinkStep::Make);
        link_command(&bin, &new).unwrap();
        assert_eq!(fs::read_link(&link).unwrap(), new);
        assert_eq!(link_step(&link, &new), LinkStep::Keep);
    }

    #[test]
    fn our_link_to_this_appimage_is_kept() {
        let (_temp, bin, _old, new) = bin_and_appimages();
        fs::create_dir_all(&bin).unwrap();
        symlink(&new, bin.join("oreyard")).unwrap();
        assert_eq!(link_step(&bin.join("oreyard"), &new), LinkStep::Keep);
        link_command(&bin, &new).unwrap();
        assert_eq!(fs::read_link(bin.join("oreyard")).unwrap(), new);
    }

    #[test]
    fn our_link_to_an_older_appimage_follows_the_update() {
        let (_temp, bin, old, new) = bin_and_appimages();
        fs::create_dir_all(&bin).unwrap();
        symlink(&old, bin.join("oreyard")).unwrap();
        // The update removed the old AppImage: the link points at nothing now.
        fs::remove_file(&old).unwrap();
        assert_eq!(link_step(&bin.join("oreyard"), &new), LinkStep::Replace);
        link_command(&bin, &new).unwrap();
        assert_eq!(fs::read_link(bin.join("oreyard")).unwrap(), new);
        assert!(!bin.join(".oreyard.tmp").exists());
    }

    #[test]
    fn a_file_of_someone_elses_is_left_alone() {
        // Like the `oreyard` command downloaded on its own, up to 0.1.9.
        let (_temp, bin, _old, new) = bin_and_appimages();
        fs::create_dir_all(&bin).unwrap();
        fs::write(bin.join("oreyard"), "#!/bin/sh\n").unwrap();
        assert_eq!(link_step(&bin.join("oreyard"), &new), LinkStep::LeaveAlone);
        link_command(&bin, &new).unwrap();
        assert_eq!(
            fs::read_to_string(bin.join("oreyard")).unwrap(),
            "#!/bin/sh\n"
        );
    }

    #[test]
    fn a_link_to_a_renamed_appimage_follows_it() {
        // Opened first as `minecraft-server.AppImage`, which was then renamed or deleted.
        let (temp, bin, _old, new) = bin_and_appimages();
        fs::create_dir_all(&bin).unwrap();
        let gone = temp.path().join("apps/minecraft-server.AppImage");
        symlink(&gone, bin.join("oreyard")).unwrap();
        assert_eq!(link_step(&bin.join("oreyard"), &new), LinkStep::Replace);
        link_command(&bin, &new).unwrap();
        assert_eq!(fs::read_link(bin.join("oreyard")).unwrap(), new);
    }

    #[test]
    fn a_link_of_someone_elses_is_left_alone() {
        let (temp, bin, _old, new) = bin_and_appimages();
        fs::create_dir_all(&bin).unwrap();
        let theirs = temp.path().join("oreyard-core/target/release/oreyard");
        fs::create_dir_all(theirs.parent().unwrap()).unwrap();
        fs::write(&theirs, "theirs").unwrap();
        symlink(&theirs, bin.join("oreyard")).unwrap();
        assert_eq!(link_step(&bin.join("oreyard"), &new), LinkStep::LeaveAlone);
        link_command(&bin, &new).unwrap();
        assert_eq!(fs::read_link(bin.join("oreyard")).unwrap(), theirs);
    }

    #[test]
    fn oreyard_appimages_are_known_by_their_name() {
        assert!(is_oreyard_appimage(Path::new(
            "/home/me/Apps/Oreyard-0.1.9-x86_64.AppImage"
        )));
        assert!(is_oreyard_appimage(Path::new("/opt/oreyard.appimage")));
        assert!(!is_oreyard_appimage(Path::new("/opt/Oreyard-0.1.9.tar.gz")));
        assert!(!is_oreyard_appimage(Path::new("/opt/Other.AppImage")));
    }

    #[test]
    fn only_the_appimage_oreyard_runs_from_counts() {
        let ours = PathBuf::from("/home/me/Apps/Oreyard-0.2.0-x86_64.AppImage");
        let inside = Path::new("/tmp/.mount_OreyarAb12/usr/bin/oreyard-desktop");
        assert_eq!(
            appimage_of(ours.clone(), Path::new("/tmp/.mount_OreyarAb12"), inside),
            Some(ours)
        );
        // Started from another app's AppImage, whose `APPIMAGE` it inherited.
        assert_eq!(
            appimage_of(
                PathBuf::from("/home/me/Apps/Cursor.AppImage"),
                Path::new("/tmp/.mount_CursorXy34"),
                Path::new("/home/me/oreyard/target/debug/oreyard-desktop"),
            ),
            None
        );
        assert_eq!(
            appimage_of(
                PathBuf::from("Oreyard.AppImage"),
                Path::new("/tmp/.mount_OreyarAb12"),
                inside
            ),
            None
        );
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
