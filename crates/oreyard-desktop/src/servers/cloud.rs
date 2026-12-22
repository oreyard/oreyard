//! Backups in the player's own Google Drive: connecting their account, the newest backup of
//! each day going up by itself, "Upload now", and getting a backup back from Drive.
//!
//! One thing moves at a time (an upload, a download, a look at what's there), on a thread of
//! its own, so a big world going up never slows the window or the server.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use chrono::NaiveDate;
use gpui::Context;
use oreyard_core::{Backup, Drive, DriveBackup, Error, GoogleApp, KEPT_IN_DRIVE, Oreyard};

use super::{Servers, Task, sentence};
use crate::notify::Notice;
use crate::views::Page;

/// After this many uploads in a row fail, Oreyard stops trying by itself and says so.
const GIVE_UP_AFTER: u32 = 3;

/// Google Drive, as far as the screens are concerned.
pub struct Cloud {
    drive: Arc<Drive>,
    /// The connected Google account's address, or `None` when not connected.
    pub email: Option<String>,
    /// Waiting for the person to allow Oreyard in the browser: Google's page, and the switch
    /// that stops the wait.
    pub signing_in: Option<(String, Arc<AtomicBool>)>,
    /// What's in Drive, by world (newest first). `None` until Drive was asked.
    pub files: Option<BTreeMap<String, Vec<DriveBackup>>>,
    /// What's going up or coming down right now.
    pub moving: Option<Moving>,
    /// Backups that couldn't go up, and why, by world and file name.
    pub failed: BTreeMap<(String, String), String>,
    /// Something's wrong with Drive as a whole (couldn't read it, signed out), in words.
    pub problem: Option<String>,
    queue: VecDeque<Job>,
    busy: bool,
    /// Uploads that failed since the last one that worked.
    in_a_row: u32,
}

/// An upload or download in progress.
#[derive(Clone)]
pub struct Moving {
    pub world: String,
    pub file_name: String,
    pub done: u64,
    pub total: u64,
    /// Going up (else coming down).
    pub up: bool,
}

impl Moving {
    pub fn percent(&self) -> u8 {
        match self.total {
            0 => 0,
            total => (self.done * 100 / total).min(100) as u8,
        }
    }
}

/// How a backup stands with Google Drive, for its mark in the list.
#[derive(Clone, PartialEq, Eq)]
pub enum Mark {
    /// Not connected: no mark.
    Off,
    InDrive,
    /// Going up: how far, in percent.
    Uploading(u8),
    /// Will go up after what's going up now.
    Waiting,
    /// Couldn't go up: why.
    Failed(String),
    /// Only here. "Upload now" puts it there.
    NotThere,
    /// Only in Drive, not on this PC.
    OnlyThere,
}

enum Job {
    List,
    Upload {
        world: String,
        title: String,
        backup: Backup,
        pinned: bool,
    },
    Thin(String),
    Fetch {
        world: String,
        backup: DriveBackup,
    },
}

impl Job {
    fn is_upload_of(&self, world: &str, file_name: &str) -> bool {
        matches!(self, Job::Upload { world: w, backup, .. } if w == world && backup.file_name == file_name)
    }
}

/// What a finished job hands back.
enum Done {
    Listed(Result<Vec<DriveBackup>, Error>),
    Uploaded {
        world: String,
        file_name: String,
        result: Result<DriveBackup, Error>,
    },
    Thinned(String, Result<Vec<DriveBackup>, Error>),
    Fetched {
        world: String,
        file_name: String,
        result: Result<Backup, Error>,
    },
}

/// What the job's thread tells the app.
enum Message {
    Progress(u64, u64),
    Done(Done),
}

impl Cloud {
    /// Google Drive, if this copy of Oreyard was built with its Google app ID.
    pub(super) fn new(oreyard: &Oreyard) -> Option<Cloud> {
        let drive = oreyard.drive(GoogleApp::built_in()?);
        Some(Cloud {
            email: drive.connected(),
            drive: Arc::new(drive),
            signing_in: None,
            files: None,
            moving: None,
            failed: BTreeMap::new(),
            problem: None,
            queue: VecDeque::new(),
            busy: false,
            in_a_row: 0,
        })
    }

    pub fn connected(&self) -> bool {
        self.email.is_some()
    }

    /// Drive itself, for work done outside the queue (bringing a world to this PC).
    pub fn drive(&self) -> Arc<Drive> {
        self.drive.clone()
    }

    /// The backups of a world in Drive, newest first.
    pub fn of(&self, world: &str) -> &[DriveBackup] {
        self.files
            .as_ref()
            .and_then(|files| files.get(world))
            .map_or(&[], Vec::as_slice)
    }

    /// How a backup of this PC stands with Drive.
    pub fn mark(&self, world: &str, file_name: &str) -> Mark {
        if !self.connected() || self.files.is_none() {
            return Mark::Off;
        }
        if let Some(moving) = &self.moving
            && moving.up
            && moving.world == world
            && moving.file_name == file_name
        {
            return Mark::Uploading(moving.percent());
        }
        if self.of(world).iter().any(|b| b.file_name == file_name) {
            return Mark::InDrive;
        }
        if let Some(why) = self.failed.get(&(world.to_string(), file_name.to_string())) {
            return Mark::Failed(why.clone());
        }
        if self
            .queue
            .iter()
            .any(|job| job.is_upload_of(world, file_name))
        {
            return Mark::Waiting;
        }
        Mark::NotThere
    }

    /// Forgets everything about the account, after disconnecting or being signed out.
    fn forget(&mut self) {
        self.email = None;
        self.files = None;
        self.failed.clear();
        self.queue.clear();
        self.in_a_row = 0;
    }
}

/// The newest backup of each day, newest day first: what goes to Drive by itself.
fn newest_of_each_day(backups: &[Backup]) -> Vec<&Backup> {
    let mut days: Vec<NaiveDate> = Vec::new();
    let mut newest = Vec::new();
    // `backups` is newest first.
    for backup in backups {
        let day = backup.created.date();
        if !days.contains(&day) {
            days.push(day);
            newest.push(backup);
        }
    }
    newest
}

impl Servers {
    pub fn cloud(&self) -> Option<&Cloud> {
        self.cloud.as_ref()
    }

    /// Looks at what's in Drive, if connected (when Oreyard opens).
    pub(super) fn start_cloud(&mut self, cx: &mut Context<Servers>) {
        if let Some(cloud) = &mut self.cloud
            && cloud.connected()
        {
            cloud.queue.push_back(Job::List);
            self.next_job(cx);
        }
    }

    /// Starts connecting a Google account; returns Google's page, to open in the browser.
    pub fn connect_drive(&mut self, cx: &mut Context<Servers>) -> Option<String> {
        let cloud = self.cloud.as_mut()?;
        if let Some((url, _)) = &cloud.signing_in {
            return Some(url.clone());
        }
        let sign_in = match cloud.drive.begin_sign_in() {
            Ok(sign_in) => sign_in,
            Err(error) => {
                cloud.problem = Some(sentence(&error.to_string()));
                cx.notify();
                return None;
            }
        };
        let url = sign_in.url.clone();
        let cancelled = Arc::new(AtomicBool::new(false));
        cloud.signing_in = Some((url.clone(), cancelled.clone()));
        cloud.problem = None;
        let drive = cloud.drive.clone();
        let (sender, receiver) = async_channel::bounded(1);
        thread::spawn(move || {
            let _ = sender.send_blocking(sign_in.finish(&drive, &cancelled));
        });
        cx.spawn(async move |servers, cx| {
            let Ok(result) = receiver.recv().await else {
                return;
            };
            let _ = servers.update(cx, |servers, cx| {
                let Some(cloud) = servers.cloud.as_mut() else {
                    return;
                };
                cloud.signing_in = None;
                match result {
                    Ok(email) => {
                        cloud.email = Some(email);
                        cloud.queue.push_back(Job::List);
                        servers.next_job(cx);
                    }
                    Err(Error::DriveCancelled) => {}
                    Err(error) => cloud.problem = Some(sentence(&error.to_string())),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
        Some(url)
    }

    /// Stops waiting for Google.
    pub fn cancel_drive_sign_in(&mut self, cx: &mut Context<Servers>) {
        if let Some(cloud) = &mut self.cloud
            && let Some((_, cancelled)) = cloud.signing_in.take()
        {
            cancelled.store(true, Ordering::Relaxed);
        }
        cx.notify();
    }

    /// Disconnects the Google account. What's in Drive stays there.
    pub fn disconnect_drive(&mut self, cx: &mut Context<Servers>) {
        let Some(cloud) = &mut self.cloud else {
            return;
        };
        cloud.forget();
        cloud.problem = None;
        let drive = cloud.drive.clone();
        // Telling Google takes a moment; the screens don't wait for it.
        thread::spawn(move || {
            if let Err(error) = drive.disconnect() {
                eprintln!("Couldn't disconnect Google Drive: {error}");
            }
        });
        cx.notify();
    }

    /// Queues the uploads a world needs: the newest backup of each of its last days, as many
    /// days as Drive keeps, that aren't there yet.
    pub(super) fn plan_uploads(&mut self, name: &str, cx: &mut Context<Servers>) {
        let Some(entry) = self.entries.iter().find(|e| e.server.name == name) else {
            return;
        };
        let Some(cloud) = &mut self.cloud else {
            return;
        };
        if !cloud.connected() || cloud.files.is_none() || cloud.in_a_row >= GIVE_UP_AFTER {
            return;
        }
        let title = entry.server.title().to_string();
        let mut added = false;
        for backup in newest_of_each_day(&entry.backups)
            .into_iter()
            .take(KEPT_IN_DRIVE)
        {
            if cloud.mark(name, &backup.file_name) == Mark::NotThere {
                cloud.queue.push_back(Job::Upload {
                    world: name.to_string(),
                    title: title.clone(),
                    backup: backup.clone(),
                    pinned: false,
                });
                added = true;
            }
        }
        if added {
            self.next_job(cx);
            cx.notify();
        }
    }

    /// "Upload now", and "Try again" after a failed upload: this backup goes up next. One put
    /// there by hand stays in Drive until it's deleted there.
    pub fn upload_now(&mut self, name: &str, file_name: &str, cx: &mut Context<Servers>) {
        let Some(entry) = self.entries.iter().find(|e| e.server.name == name) else {
            return;
        };
        let Some(backup) = entry.backups.iter().find(|b| b.file_name == file_name) else {
            return;
        };
        let title = entry.server.title().to_string();
        let backup = backup.clone();
        let Some(cloud) = &mut self.cloud else {
            return;
        };
        let key = (name.to_string(), file_name.to_string());
        let retry = cloud.failed.remove(&key).is_some();
        // Whoever tries again by hand gets Oreyard trying by itself again too.
        cloud.in_a_row = 0;
        cloud.queue.retain(|job| !job.is_upload_of(name, file_name));
        cloud.queue.push_front(Job::Upload {
            world: name.to_string(),
            title,
            backup,
            // "Try again" is for the one that went up by itself.
            pinned: !retry,
        });
        self.next_job(cx);
        cx.notify();
    }

    /// Restores a backup, from Drive first if it isn't on this PC.
    pub fn restore_backup(&mut self, name: &str, file_name: String, cx: &mut Context<Servers>) {
        let here = self
            .entry(name)
            .is_some_and(|entry| entry.backups.iter().any(|b| b.file_name == file_name));
        if here {
            return self.restore(name, file_name, cx);
        }
        if let Some(reason) = self.busy_reason(name) {
            return self.say(name, reason, false, cx);
        }
        let Some(cloud) = &mut self.cloud else {
            return;
        };
        let Some(backup) = cloud.of(name).iter().find(|b| b.file_name == file_name) else {
            return;
        };
        cloud.queue.push_front(Job::Fetch {
            world: name.to_string(),
            backup: backup.clone(),
        });
        if let Some(entry) = self.entry_mut(name) {
            entry.task = Some(Task::Restoring);
        }
        self.next_job(cx);
        cx.notify();
    }

    /// Starts the next job, unless one is running.
    fn next_job(&mut self, cx: &mut Context<Servers>) {
        let oreyard = self.oreyard.clone();
        let Some(cloud) = &mut self.cloud else {
            return;
        };
        if cloud.busy {
            return;
        }
        let Some(job) = cloud.queue.pop_front() else {
            return;
        };
        let Some(oreyard) = oreyard else {
            return;
        };
        cloud.busy = true;
        cloud.moving = match &job {
            Job::Upload { world, backup, .. } => Some(Moving {
                world: world.clone(),
                file_name: backup.file_name.clone(),
                done: 0,
                total: backup.size,
                up: true,
            }),
            Job::Fetch { world, backup } => Some(Moving {
                world: world.clone(),
                file_name: backup.file_name.clone(),
                done: 0,
                total: backup.size,
                up: false,
            }),
            _ => None,
        };
        let drive = cloud.drive.clone();
        let (sender, receiver) = async_channel::unbounded();
        thread::spawn(move || {
            // Only whole percents reach the window: a redraw for every piece is a waste.
            let mut last = None;
            let progress_sender = sender.clone();
            let mut progress = move |done: u64, total: u64| {
                let percent = (done * 100).checked_div(total);
                if percent != last {
                    last = percent;
                    let _ = progress_sender.send_blocking(Message::Progress(done, total));
                }
            };
            let done = match job {
                Job::List => Done::Listed(drive.list_all()),
                Job::Upload {
                    world,
                    title,
                    backup,
                    pinned,
                } => Done::Uploaded {
                    result: drive.upload(&world, &title, &backup, pinned, &mut progress),
                    world,
                    file_name: backup.file_name,
                },
                Job::Thin(world) => {
                    let result = drive.thin(&world);
                    Done::Thinned(world, result)
                }
                Job::Fetch { world, backup } => Done::Fetched {
                    result: oreyard.fetch_from_drive(&drive, &backup, &mut progress),
                    file_name: backup.file_name,
                    world,
                },
            };
            let _ = sender.send_blocking(Message::Done(done));
        });
        cx.spawn(async move |servers, cx| {
            while let Ok(message) = receiver.recv().await {
                let applied = servers.update(cx, |servers, cx| match message {
                    Message::Progress(done, total) => {
                        if let Some(moving) = servers.cloud.as_mut().and_then(|c| c.moving.as_mut())
                        {
                            moving.done = done;
                            moving.total = total;
                            cx.notify();
                        }
                    }
                    Message::Done(done) => servers.job_done(done, cx),
                });
                if applied.is_err() {
                    return;
                }
            }
        })
        .detach();
        cx.notify();
    }

    fn job_done(&mut self, done: Done, cx: &mut Context<Servers>) {
        let Some(cloud) = &mut self.cloud else {
            return;
        };
        cloud.busy = false;
        cloud.moving = None;
        // Disconnected meanwhile: what came back is about an account that's gone.
        if !cloud.connected() && !matches!(done, Done::Fetched { .. }) {
            return self.next_job(cx);
        }
        match done {
            Done::Listed(Ok(all)) => {
                let mut files: BTreeMap<String, Vec<DriveBackup>> = BTreeMap::new();
                for backup in all {
                    files.entry(backup.world.clone()).or_default().push(backup);
                }
                cloud.files = Some(files);
                cloud.problem = None;
                let names: Vec<String> =
                    self.entries.iter().map(|e| e.name().to_string()).collect();
                for name in names {
                    self.plan_uploads(&name, cx);
                }
            }
            Done::Listed(Err(error)) => self.drive_failed(None, error, cx),
            Done::Uploaded {
                world,
                result: Ok(backup),
                ..
            } => {
                cloud.in_a_row = 0;
                let there = cloud
                    .files
                    .get_or_insert_default()
                    .entry(world.clone())
                    .or_default();
                there.retain(|b| b.id != backup.id);
                there.push(backup);
                there.sort_by_key(|b| std::cmp::Reverse(b.made));
                // Once this world's uploads are done, what Drive no longer needs goes.
                let more = cloud.queue.iter().any(
                    |job| matches!(job, Job::Upload { world: w, .. } | Job::Thin(w) if *w == world),
                );
                if !more {
                    cloud.queue.push_back(Job::Thin(world));
                }
            }
            Done::Uploaded {
                world,
                file_name,
                result: Err(error),
            } => self.drive_failed(Some((world, file_name)), error, cx),
            Done::Thinned(world, Ok(gone)) => {
                if let Some(there) = cloud.files.as_mut().and_then(|files| files.get_mut(&world)) {
                    there.retain(|b| !gone.iter().any(|g| g.id == b.id));
                }
            }
            Done::Thinned(_, Err(error)) => self.drive_failed(None, error, cx),
            Done::Fetched {
                world,
                file_name,
                result,
            } => {
                if let Some(entry) = self.entry_mut(&world) {
                    entry.task = None;
                }
                self.reread(&world);
                match result {
                    Ok(_) => self.restore(&world, file_name, cx),
                    Err(error) => {
                        let words = sentence(&error.to_string());
                        self.say(&world, words, false, cx);
                        if matches!(error, Error::DriveSignedOut) {
                            self.signed_out(cx);
                        }
                    }
                }
            }
        }
        self.next_job(cx);
        cx.notify();
    }

    /// Something didn't work. `upload`: the backup that didn't go up, if that's what it was.
    fn drive_failed(
        &mut self,
        upload: Option<(String, String)>,
        error: Error,
        cx: &mut Context<Servers>,
    ) {
        if matches!(error, Error::DriveSignedOut | Error::DriveNotConnected) {
            return self.signed_out(cx);
        }
        let words = sentence(&error.to_string());
        let Some(cloud) = &mut self.cloud else {
            return;
        };
        let Some((world, file_name)) = upload else {
            cloud.problem = Some(words);
            return;
        };
        cloud
            .failed
            .insert((world.clone(), file_name), words.clone());
        cloud.in_a_row += 1;
        if cloud.in_a_row < GIVE_UP_AFTER {
            return;
        }
        // Stops trying by itself until somebody tries again by hand.
        cloud
            .queue
            .retain(|job| !matches!(job, Job::Upload { pinned: false, .. }));
        let title = self
            .entry(&world)
            .map_or(world.clone(), |entry| entry.server.title().to_string());
        self.say(&world, "Backups couldn't go to Google Drive.", false, cx);
        self.send_notices(
            vec![Notice {
                summary: format!("{title} couldn't back up to Google Drive"),
                body: words,
                server: world,
                page: Page::Backups,
                player: None,
                let_in: false,
            }],
            cx,
        );
    }

    /// Google no longer takes the key (the account removed Oreyard, or the password changed).
    fn signed_out(&mut self, cx: &mut Context<Servers>) {
        if let Some(cloud) = &mut self.cloud {
            cloud.forget();
            cloud.problem = Some("Google Drive signed you out. Connect again.".into());
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDateTime;
    use oreyard_core::BackupKind;

    fn backup(made: &str) -> Backup {
        Backup {
            file_name: format!("w-{made}.tar.zst"),
            path: format!("/tmp/w-{made}.tar.zst").into(),
            size: 1,
            kind: BackupKind::AfterStop,
            created: NaiveDateTime::parse_from_str(made, "%Y-%m-%d_%H-%M-%S").unwrap(),
        }
    }

    #[test]
    fn the_newest_backup_of_each_day_goes_up() {
        let backups = [
            backup("2026-12-21_22-00-00"),
            backup("2026-12-21_09-00-00"),
            backup("2026-12-19_18-00-00"),
            backup("2026-12-19_17-00-00"),
            backup("2026-12-18_12-00-00"),
        ];
        let names: Vec<&str> = newest_of_each_day(&backups)
            .into_iter()
            .map(|b| b.file_name.as_str())
            .collect();
        assert_eq!(
            names,
            [
                "w-2026-12-21_22-00-00.tar.zst",
                "w-2026-12-19_18-00-00.tar.zst",
                "w-2026-12-18_12-00-00.tar.zst",
            ]
        );
    }
}
