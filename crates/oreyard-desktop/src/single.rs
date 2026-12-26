//! Only one Oreyard at a time, on Linux and macOS: opening it again shows the window of the
//! one that's already open (maybe only in the tray). On Windows, `tray/windows.rs` does this.
//!
//! The first Oreyard listens on a "socket", a little door with a name that other programs on
//! this PC can knock on. A second one finds the name taken, so it knocks and ends. On Linux
//! the door disappears with the program that made it, even after a crash. On a Mac the door
//! is a file in the user's own temporary folder: one left behind by a crash answers nobody,
//! so the next Oreyard takes its place.
//!
//! (A Mac opened from Finder or the Dock already keeps one Oreyard; the door is for the
//! program started another way, like `oreyard` typed with no words.)

#[cfg(target_os = "linux")]
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Read, Write};
#[cfg(target_os = "linux")]
use std::os::linux::net::SocketAddrExt;
#[cfg(target_os = "linux")]
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};
use std::time::Duration;
use std::{env, thread};

use async_channel::Sender;

use crate::AppAction;

/// What the first Oreyard answers to a knock.
const ANSWER: &[u8] = b"oreyard";
/// It answers once its window is open, so give it a moment.
const PATIENCE: Duration = Duration::from_secs(5);

/// The door of the one Oreyard.
pub struct Door(UnixListener);

pub enum Start {
    /// This is the first one. (Without a door, when one couldn't be made: then a second
    /// Oreyard just opens too.)
    First(Option<Door>),
    /// One is open already, and shows its window now.
    AlreadyOpen,
}

/// Is this the first Oreyard?
pub fn start() -> Start {
    match door_name() {
        Ok(name) => start_at(&name),
        Err(_) => Start::First(None),
    }
}

/// On Linux the door has a name of its own, outside every folder ("abstract").
#[cfg(target_os = "linux")]
fn start_at(name: &str) -> Start {
    let Ok(address) = SocketAddr::from_abstract_name(name) else {
        return Start::First(None);
    };
    match UnixListener::bind_addr(&address) {
        Ok(listener) => Start::First(Some(Door(listener))),
        Err(error) if error.kind() == io::ErrorKind::AddrInUse && knock(&address).is_ok() => {
            Start::AlreadyOpen
        }
        // Nobody answers: better a second Oreyard than none.
        Err(_) => Start::First(None),
    }
}

/// On a Mac the door is a file in the user's own temporary folder (macOS has no doors
/// outside folders). It's short enough for a door's name, unlike a path in
/// `~/Library/Application Support`.
#[cfg(target_os = "macos")]
fn start_at(name: &str) -> Start {
    let path = env::temp_dir().join(format!("{name}.sock"));
    let Ok(address) = SocketAddr::from_pathname(&path) else {
        return Start::First(None);
    };
    match UnixListener::bind_addr(&address) {
        Ok(listener) => return Start::First(Some(Door(listener))),
        Err(error) if error.kind() != io::ErrorKind::AddrInUse => return Start::First(None),
        Err(_) => {}
    }
    match knock(&address) {
        Ok(()) => Start::AlreadyOpen,
        // Left behind by an Oreyard that crashed: nobody listens there. Take its place.
        Err(error) if error.kind() == io::ErrorKind::ConnectionRefused => {
            let _ = std::fs::remove_file(&path);
            Start::First(UnixListener::bind_addr(&address).ok().map(Door))
        }
        // Nobody answers: better a second Oreyard than none.
        Err(_) => Start::First(None),
    }
}

/// The door's name: each user of this PC has their own Oreyard, and so does each data folder
/// (`OREYARD_HOME`). So does each version, so that a new one opens while the old one is
/// still in the tray.
#[cfg(target_os = "linux")]
fn door_name() -> io::Result<String> {
    let user = fs::metadata("/proc/self")?.uid();
    let version = env!("CARGO_PKG_VERSION");
    Ok(format!("oreyard-desktop-{version}-{user}-{:x}", home()))
}

/// The door's name. A Mac's temporary folder is the user's own, so the user isn't in it.
#[cfg(target_os = "macos")]
fn door_name() -> io::Result<String> {
    let version = env!("CARGO_PKG_VERSION");
    Ok(format!("oreyard-desktop-{version}-{:x}", home()))
}

/// A short number for the data folder (`OREYARD_HOME`), if one is set.
fn home() -> u64 {
    let mut hasher = DefaultHasher::new();
    env::var_os("OREYARD_HOME").hash(&mut hasher);
    hasher.finish()
}

/// Asks the Oreyard that's open to show itself, and waits for its answer.
fn knock(address: &SocketAddr) -> io::Result<()> {
    let mut stream = UnixStream::connect_addr(address)?;
    stream.set_read_timeout(Some(PATIENCE))?;
    let mut answer = [0; ANSWER.len()];
    stream.read_exact(&mut answer)?;
    if answer == ANSWER {
        Ok(())
    } else {
        Err(io::ErrorKind::InvalidData.into())
    }
}

impl Door {
    /// Shows the window whenever someone knocks.
    pub fn listen(self, actions: Sender<AppAction>) {
        thread::spawn(move || {
            for mut visitor in self.0.incoming().flatten() {
                if actions.send_blocking(AppAction::Show).is_err() {
                    return; // Oreyard is ending.
                }
                let _ = visitor.write_all(ANSWER);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_one_shows_the_first() {
        let name = format!("oreyard-test-{}", std::process::id());
        let Start::First(Some(door)) = start_at(&name) else {
            panic!("nobody else is there");
        };
        let (sender, receiver) = async_channel::unbounded();
        door.listen(sender);
        assert!(matches!(start_at(&name), Start::AlreadyOpen));
        assert!(matches!(receiver.try_recv(), Ok(AppAction::Show)));
    }

    #[test]
    fn the_door_goes_away_with_its_oreyard() {
        let name = format!("oreyard-test-gone-{}", std::process::id());
        drop(start_at(&name));
        assert!(matches!(start_at(&name), Start::First(Some(_))));
    }
}
