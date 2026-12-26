//! Looks for a newer Oreyard: when the app opens and twice a day after that. The sidebar then
//! shows a button. On Windows, and in an AppImage on Linux, one click downloads the new version
//! (checked against GitHub's SHA-256) and a second restarts into it; anywhere else it opens the
//! release page. Nothing is downloaded or installed without a click.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use gpui::{AsyncApp, Context, WeakEntity};
use oreyard_core::{Catalog, NewVersion, UpdateFile};

use crate::servers::Servers;

const CURRENT: &str = env!("CARGO_PKG_VERSION");
const RELEASES: &str = "https://api.github.com/repos/oreyard/oreyard/releases";
const RELEASE_PAGES: &str = "https://github.com/oreyard/oreyard/releases/tag";
/// Where Windows keeps the installer it downloaded, in the temporary folder.
const WINDOWS_FOLDER: &str = "oreyard-update";

const LOOK_EVERY: Duration = Duration::from_secs(12 * 60 * 60);
/// Sooner after a look that failed: the PC was probably offline.
const LOOK_AGAIN: Duration = Duration::from_secs(60 * 60);

/// Where an update is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Updating {
    /// Coming down: how far (0 to 100).
    Downloading(u8),
    /// Downloaded and checked: restarting installs it.
    Ready(PathBuf),
    /// The download didn't work; clicking again tries again.
    Failed,
}

/// The page where a version can be downloaded.
pub fn page(new: &NewVersion) -> String {
    format!("{RELEASE_PAGES}/{}", new.tag)
}

/// Starts looking, for as long as the app runs. Not when a package manager put Oreyard on this
/// PC (the AUR's `oreyard-bin`, say): it updates Oreyard, and a button that opened GitHub would
/// only get in its way.
pub fn watch(cx: &mut Context<Servers>) {
    if std::env::current_exe().is_ok_and(|exe| by_package_manager(&exe)) {
        return;
    }
    // The installer from the last update has done its work.
    if cfg!(windows) {
        let _ = fs::remove_dir_all(std::env::temp_dir().join(WINDOWS_FOLDER));
    }
    cx.spawn(async move |servers, cx| {
        loop {
            let wait = match look(&servers, cx).await {
                Some(()) => LOOK_EVERY,
                None => LOOK_AGAIN,
            };
            cx.background_executor().timer(wait).await;
        }
    })
    .detach();
}

/// Looks once. `None` if it didn't work out; that's nothing to bother anyone with.
async fn look(servers: &WeakEntity<Servers>, cx: &mut AsyncApp) -> Option<()> {
    let (sender, receiver) = async_channel::bounded(1);
    // Waiting for the internet happens on a thread, so the app never freezes.
    thread::spawn(move || {
        let _ = sender.send_blocking(Catalog::new().newer_version(&releases(), CURRENT));
    });
    let newer = receiver.recv().await.ok()?.ok()?;
    servers
        .update(cx, |servers, cx| {
            if servers.newer != newer {
                // Another version came out meanwhile: what was downloaded is old.
                if servers.newer.as_ref().map(|new| &new.version)
                    != newer.as_ref().map(|new| &new.version)
                {
                    servers.updating = None;
                }
                servers.newer = newer;
                cx.notify();
            }
        })
        .ok()
}

/// Where the list of releases is. Debug builds take `OREYARD_DEV_RELEASES=<url>`, to try a
/// release that doesn't exist.
fn releases() -> String {
    #[cfg(debug_assertions)]
    if let Ok(url) = std::env::var("OREYARD_DEV_RELEASES") {
        return url;
    }
    RELEASES.to_string()
}

/// Whether the program at `exe` was put there by a package manager: those install into `/usr`,
/// where nothing else may write. An AppImage runs from a mount in `/tmp`; Windows never counts.
fn by_package_manager(exe: &Path) -> bool {
    cfg!(target_os = "linux") && exe.starts_with("/usr/")
}

/// The AppImage this Oreyard runs from, if it does. Debug builds take
/// `OREYARD_DEV_APPIMAGE=<file>`, to try updating one.
fn running_appimage() -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(path) = std::env::var_os("OREYARD_DEV_APPIMAGE") {
        return Some(PathBuf::from(path));
    }
    std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .filter(|path| path.is_file())
}

/// Where the new version's file goes, if this Oreyard can update itself: Windows' installer
/// in the temporary folder, an AppImage next to the one that's running. `None` when it can't
/// (the release has no checked file for this PC, or Oreyard wasn't installed from one).
fn place_for(file: &UpdateFile) -> Option<PathBuf> {
    if cfg!(windows) {
        return Some(std::env::temp_dir().join(WINDOWS_FOLDER).join(&file.name));
    }
    Some(running_appimage()?.parent()?.join(&file.name))
}

/// The update button: downloads the new version on a background thread, or opens its page
/// when this Oreyard can't update itself.
pub fn start(servers: &mut Servers, cx: &mut Context<Servers>) {
    let Some(new) = servers.newer.clone() else {
        return;
    };
    if matches!(
        servers.updating,
        Some(Updating::Downloading(_) | Updating::Ready(_))
    ) {
        return;
    }
    let (Some(file), Some(dest)) = (new.file.clone(), new.file.as_ref().and_then(place_for)) else {
        cx.open_url(&page(&new));
        return;
    };
    servers.updating = Some(Updating::Downloading(0));
    let (sender, receiver) = async_channel::unbounded();
    thread::spawn(move || {
        let mut shown = 0;
        let result = (|| {
            if let Some(folder) = dest.parent() {
                fs::create_dir_all(folder).ok()?;
            }
            Catalog::new()
                .download_update(&file, &dest, |done| {
                    let percent = (done.saturating_mul(100) / file.size.max(1)).min(99) as u8;
                    if percent != shown {
                        shown = percent;
                        let _ = sender.send_blocking(Updating::Downloading(percent));
                    }
                })
                .ok()?;
            make_runnable(&dest).ok()?;
            Some(dest)
        })();
        let _ = sender.send_blocking(result.map_or(Updating::Failed, Updating::Ready));
    });
    cx.spawn(async move |servers, cx| {
        while let Ok(news) = receiver.recv().await {
            let over = !matches!(news, Updating::Downloading(_));
            let _ = servers.update(cx, |servers, cx| {
                servers.updating = Some(news);
                cx.notify();
            });
            if over {
                break;
            }
        }
    })
    .detach();
    cx.notify();
}

#[cfg(unix)]
fn make_runnable(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn make_runnable(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

/// Restarts into the downloaded version: every world is stopped and saved the usual way
/// first, then [`install`] runs as Oreyard goes. The worlds that were on are written down, so
/// the new version starts them again ([`worlds_to_start_again`]).
pub fn restart(servers: &mut Servers, cx: &mut Context<Servers>) {
    if let Some(Updating::Ready(path)) = &servers.updating {
        let on: Vec<&str> = servers
            .entries
            .iter()
            .filter(|entry| entry.is_ours())
            .map(|entry| entry.name())
            .collect();
        if let Some(oreyard) = servers.oreyard() {
            let file = oreyard.root().join(START_AGAIN_FILE);
            // Without it the worlds just stay off, as before: not worth stopping the update for.
            let _ = if on.is_empty() {
                fs::remove_file(file)
            } else {
                fs::write(file, on.join("\n"))
            };
        }
        servers.install_on_quit = Some(path.clone());
        servers.quit(cx);
    }
}

/// The worlds that were on when Oreyard restarted to update, one name a line, in Oreyard's own
/// folder.
const START_AGAIN_FILE: &str = "start-after-update";

/// Older than this, the list is from an update that didn't come back (it failed, or the PC was
/// turned off): starting worlds then would surprise the owner.
const START_AGAIN_WITHIN: Duration = Duration::from_secs(15 * 60);

/// The worlds to start again after an update, read once: the list is removed as it's read.
pub fn worlds_to_start_again(oreyard_root: &Path) -> Vec<String> {
    let file = oreyard_root.join(START_AGAIN_FILE);
    let fresh = fs::metadata(&file)
        .and_then(|meta| meta.modified())
        .is_ok_and(|written| written.elapsed().is_ok_and(|age| age < START_AGAIN_WITHIN));
    let names = fs::read_to_string(&file).unwrap_or_default();
    let _ = fs::remove_file(&file);
    if !fresh {
        return Vec::new();
    }
    names
        .lines()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect()
}

/// Puts the new version in place, as the last thing before Oreyard quits. On Windows the
/// installer runs without asking anything and opens Oreyard again; on Linux a small helper
/// waits for this Oreyard to be gone, removes the old AppImage and opens the new one.
pub fn install(path: &Path) {
    let quiet = |command: &mut Command| {
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
    };
    if cfg!(windows) {
        let mut command = Command::new(path);
        command.args([
            "/VERYSILENT",
            "/SUPPRESSMSGBOXES",
            "/NORESTART",
            "/RELAUNCH=1",
        ]);
        quiet(&mut command);
        let _ = command.spawn();
        return;
    }
    // Only an older Oreyard AppImage in the same folder goes: never a file of anyone else's.
    let old = running_appimage().filter(|old| {
        old != path
            && old.parent() == path.parent()
            && old
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| {
                    name.starts_with("Oreyard-") && name.ends_with("-x86_64.AppImage")
                })
    });
    let script = r#"while kill -0 "$1" 2>/dev/null; do sleep 0.2; done
[ -n "$3" ] && rm -f -- "$3"
exec "$2""#;
    let mut command = Command::new("sh");
    command
        .args(["-c", script, "sh"])
        .arg(std::process::id().to_string())
        .arg(path)
        .arg(old.unwrap_or_default())
        // The old AppImage's own settings; the new one sets its own.
        .env_remove("APPIMAGE")
        .env_remove("APPDIR")
        .env_remove("ARGV0")
        .env_remove("OWD");
    quiet(&mut command);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Its own group, so it isn't stopped along with this Oreyard.
        command.process_group(0);
    }
    let _ = command.spawn();
}

#[cfg(test)]
mod start_again_tests {
    use super::*;

    #[test]
    fn worlds_on_before_an_update_start_again_once() {
        let home = tempfile::tempdir().unwrap();
        fs::write(
            home.path().join(START_AGAIN_FILE),
            "sunny-hills\nmod-world\n",
        )
        .unwrap();
        assert_eq!(
            worlds_to_start_again(home.path()),
            ["sunny-hills", "mod-world"]
        );
        // Read once: the next start of Oreyard starts nothing.
        assert!(worlds_to_start_again(home.path()).is_empty());
    }

    #[test]
    fn an_old_list_starts_nothing() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join(START_AGAIN_FILE);
        fs::write(&file, "sunny-hills").unwrap();
        let long_ago = std::time::SystemTime::now() - Duration::from_secs(3600);
        fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(long_ago)
            .unwrap();
        assert!(worlds_to_start_again(home.path()).is_empty());
        assert!(!file.exists());
    }
}

#[cfg(test)]
mod package_manager_tests {
    use super::by_package_manager;
    use std::path::Path;

    #[test]
    fn only_a_program_in_usr_is_left_to_the_package_manager() {
        let linux = cfg!(target_os = "linux");
        assert_eq!(
            by_package_manager(Path::new("/usr/bin/oreyard-desktop")),
            linux
        );
        assert!(!by_package_manager(Path::new(
            "/tmp/.mount_OreyarAb12/usr/bin/oreyard-desktop"
        )));
        assert!(!by_package_manager(Path::new(
            "/home/alex/Apps/oreyard-desktop"
        )));
        assert!(!by_package_manager(Path::new("/usrlocal/oreyard-desktop")));
    }
}
