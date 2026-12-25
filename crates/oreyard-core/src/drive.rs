//! Backups in the player's own Google Drive.
//!
//! Oreyard asks Google for one permission only, `drive.file`: it can see and change the files it
//! made itself, and nothing else in the Drive. Files go straight from this PC to Google; there is
//! no Oreyard server in between.
//!
//! - Signing in is the normal way for a desktop app (OAuth with PKCE): the browser opens Google's
//!   page, the player allows Oreyard, and Google sends the browser back to a one-off address on
//!   this PC (`http://127.0.0.1:<port>`), where Oreyard picks up a code and trades it for a key.
//! - The key (a "refresh token") is kept in `google/token.json`, readable only by this user, and
//!   is only ever sent back to Google.
//! - Backups go into `Oreyard backups/<world title>/`. Each file carries hidden labels
//!   ("app properties"): which world, when it was made, what kind, and whether the player pinned
//!   it. Oreyard finds its files by those labels.
//! - Uploads go in pieces (Google's "resumable upload"), so a dropped connection doesn't mean
//!   starting a big world from the beginning.
//!
//! Every call here waits for the network: run them on a thread of their own, never on the UI's.

use std::fs::{self, File};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use chrono::NaiveDateTime;
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::backup::{Backup, BackupKind, STAMP};
use crate::error::{Error, Result};
use crate::{Oreyard, World};

/// The one permission Oreyard asks for: only files Oreyard made.
pub const SCOPE: &str = "https://www.googleapis.com/auth/drive.file";
/// How many automatic backups of each world stay in Drive. Pinned ones ("Upload now") don't count.
pub const KEPT_IN_DRIVE: usize = 5;
/// The folder in the player's Drive that holds a folder per world.
pub const FOLDER_NAME: &str = "Oreyard backups";
/// Where a world from Drive is unpacked before it is brought (in the Oreyard folder).
const FROM_DRIVE_DIR: &str = ".from-drive";

const FOLDER_TYPE: &str = "application/vnd.google-apps.folder";
/// Google wants pieces in multiples of 256 KiB. 8 MiB: few requests, and not much lost if one
/// breaks off.
const CHUNK: usize = 8 * 1024 * 1024;
/// How long Oreyard waits for the player to finish on Google's page.
const SIGN_IN_TIME: Duration = Duration::from_secs(10 * 60);
/// A piece that fails is tried again this many times, waiting longer each time.
const TRIES: u32 = 6;
const USER_AGENT: &str = concat!(
    "oreyard/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/oreyard/oreyard)"
);

/// Oreyard's app ID with Google (from the "Oreyard app" desktop client). Google says a desktop
/// app can't keep the secret secret, and that's expected; it only names the app. It still never
/// goes in the repo: release builds get both from the build's secrets.
#[derive(Clone)]
pub struct GoogleApp {
    pub client_id: String,
    pub client_secret: String,
}

impl GoogleApp {
    /// The ID this copy was built with (`OREYARD_GOOGLE_CLIENT_ID` and
    /// `OREYARD_GOOGLE_CLIENT_SECRET` while building). Debug builds may instead read the JSON
    /// file Google gave, named by `OREYARD_DEV_GOOGLE_CLIENT=<path>`. None: no Drive in this copy.
    pub fn built_in() -> Option<GoogleApp> {
        if cfg!(debug_assertions)
            && let Some(path) = std::env::var_os("OREYARD_DEV_GOOGLE_CLIENT")
        {
            return fs::read_to_string(path)
                .ok()
                .and_then(|text| GoogleApp::from_json(&text));
        }
        match (
            option_env!("OREYARD_GOOGLE_CLIENT_ID"),
            option_env!("OREYARD_GOOGLE_CLIENT_SECRET"),
        ) {
            (Some(id), Some(secret)) if !id.is_empty() && !secret.is_empty() => Some(GoogleApp {
                client_id: id.to_string(),
                client_secret: secret.to_string(),
            }),
            _ => None,
        }
    }

    /// Reads the JSON file Google Cloud gives for a desktop client (`{"installed": {...}}`).
    pub fn from_json(text: &str) -> Option<GoogleApp> {
        let value: Value = serde_json::from_str(text).ok()?;
        let installed = value.get("installed")?;
        Some(GoogleApp {
            client_id: installed.get("client_id")?.as_str()?.to_string(),
            client_secret: installed.get("client_secret")?.as_str()?.to_string(),
        })
    }
}

/// Where Google is. Tests point these at a stand-in.
#[derive(Clone, Debug)]
pub struct Endpoints {
    pub auth: String,
    pub token: String,
    pub revoke: String,
    /// The Drive API, up to and including `/drive/v3`.
    pub api: String,
    /// Uploads, up to and including `/upload/drive/v3`.
    pub upload: String,
}

impl Endpoints {
    /// Everything under one address, the way a stand-in for Google lays it out:
    /// `/auth`, `/token`, `/revoke`, `/drive/v3`, `/upload/drive/v3`.
    pub fn under(base: &str) -> Endpoints {
        Endpoints {
            auth: format!("{base}/auth"),
            token: format!("{base}/token"),
            revoke: format!("{base}/revoke"),
            api: format!("{base}/drive/v3"),
            upload: format!("{base}/upload/drive/v3"),
        }
    }
}

impl Default for Endpoints {
    fn default() -> Self {
        Endpoints {
            auth: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            token: "https://oauth2.googleapis.com/token".into(),
            revoke: "https://oauth2.googleapis.com/revoke".into(),
            api: "https://www.googleapis.com/drive/v3".into(),
            upload: "https://www.googleapis.com/upload/drive/v3".into(),
        }
    }
}

/// One backup in Drive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveBackup {
    /// Google's ID for the file.
    pub id: String,
    pub file_name: String,
    /// The server name of the world it belongs to.
    pub world: String,
    /// The world's name as people see it ("Sky Islands"). Backups uploaded before this was
    /// kept give the server name.
    pub title: String,
    pub size: u64,
    /// When the backup was made, in the PC's local time (as in its file name).
    pub made: NaiveDateTime,
    pub kind: BackupKind,
    /// Put there with "Upload now": never removed by Oreyard on its own.
    pub pinned: bool,
}

/// What's kept in `google/token.json`.
#[derive(Serialize, Deserialize, Default)]
struct Saved {
    refresh_token: String,
    /// The connected account's address, to show which one it is.
    email: String,
}

/// Talks to the player's Google Drive. Keep one around: it reuses connections and the
/// short-lived access key between calls.
pub struct Drive {
    dir: PathBuf,
    app: GoogleApp,
    at: Endpoints,
    agent: ureq::Agent,
    /// Google's short-lived key for API calls, and when it stops working.
    access: Mutex<Option<(String, Instant)>>,
    chunk: usize,
}

impl Oreyard {
    /// Google Drive for this Oreyard folder, with Google's real addresses. Debug builds may
    /// talk to a stand-in instead, named by `OREYARD_DEV_GOOGLE_API=<address>`.
    pub fn drive(&self, app: GoogleApp) -> Drive {
        let mut at = Endpoints::default();
        if cfg!(debug_assertions)
            && let Ok(base) = std::env::var("OREYARD_DEV_GOOGLE_API")
        {
            at = Endpoints::under(base.trim_end_matches('/'));
        }
        Drive::new(&self.root.join("google"), app, at)
    }

    /// Downloads a backup from Drive into the world's backups folder, where it then shows up
    /// like any other backup (and can be restored with [`Oreyard::restore`]).
    pub fn fetch_from_drive(
        &self,
        drive: &Drive,
        backup: &DriveBackup,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<Backup> {
        let dir = self.backups_dir(&backup.world);
        let dest = dir.join(&backup.file_name);
        if !dest.exists() {
            drive.download(backup, &dest, progress)?;
        }
        self.find_backup(&backup.world, &backup.file_name)
    }

    /// A world from Drive for "Bring a world" on a PC that doesn't have it: its backup is
    /// downloaded and unpacked into a folder of its own (emptied first), and the world in it
    /// opened, with the name it has in Drive. Call [`Oreyard::clear_from_drive`] once it has
    /// been brought.
    pub fn world_from_drive(
        &self,
        drive: &Drive,
        backup: &DriveBackup,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<World> {
        self.clear_from_drive();
        let dir = self.root.join(FROM_DRIVE_DIR);
        let archive = dir.join(&backup.file_name);
        drive.download(backup, &archive, progress)?;
        let unpacked = dir.join("world");
        crate::backup::unpack(&archive, &unpacked)?;
        // Only the unpacked world is needed from here on.
        let _ = fs::remove_file(&archive);
        let mut world = World::open(&unpacked)?;
        world.title = backup.title.clone();
        Ok(world)
    }

    /// Removes what [`Oreyard::world_from_drive`] downloaded.
    pub fn clear_from_drive(&self) {
        let _ = fs::remove_dir_all(self.root.join(FROM_DRIVE_DIR));
    }
}

impl Drive {
    /// `dir` holds the key (`token.json`).
    pub fn new(dir: &Path, app: GoogleApp, at: Endpoints) -> Drive {
        let config = ureq::Agent::config_builder()
            .user_agent(USER_AGENT)
            .timeout_connect(Some(Duration::from_secs(20)))
            // Google's answers are read here, errors included, and its "keep going" answer to
            // an upload piece is a 308 that must not be followed like a redirect.
            .http_status_as_error(false)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .build();
        Drive {
            dir: dir.to_path_buf(),
            app,
            at,
            agent: config.into(),
            access: Mutex::new(None),
            chunk: CHUNK,
        }
    }

    /// The connected account's email address, or None when Drive isn't connected.
    pub fn connected(&self) -> Option<String> {
        self.load().map(|saved| saved.email)
    }

    /// Starts connecting: opens a one-off address on this PC for Google to come back to.
    /// Open [`SignIn::url`] in the browser, then call [`SignIn::finish`].
    pub fn begin_sign_in(&self) -> Result<SignIn> {
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| Error::Drive(e.to_string()))?;
        let port = listener
            .local_addr()
            .map_err(|e| Error::Drive(e.to_string()))?
            .port();
        let redirect = format!("http://127.0.0.1:{port}");
        let verifier = random_text(64);
        let state = random_text(24);
        let challenge = base64_url(&Sha256::digest(verifier.as_bytes()));
        let query = [
            ("client_id", self.app.client_id.as_str()),
            ("redirect_uri", redirect.as_str()),
            ("response_type", "code"),
            ("scope", SCOPE),
            ("code_challenge", challenge.as_str()),
            ("code_challenge_method", "S256"),
            ("state", state.as_str()),
            // A key that lasts (refresh token), given again even if the account allowed
            // Oreyard before.
            ("access_type", "offline"),
            ("prompt", "consent"),
        ];
        let url = format!("{}?{}", self.at.auth, encode_query(&query));
        Ok(SignIn {
            url,
            listener,
            redirect,
            verifier,
            state,
        })
    }

    /// Forgets the account: tells Google to cancel the key, then deletes it here. Files already
    /// in Drive stay there.
    pub fn disconnect(&self) -> Result<()> {
        if let Some(saved) = self.load() {
            // If Google can't be reached, the key is still deleted here; the player can also
            // remove Oreyard in their Google account.
            let _ = self
                .agent
                .post(&self.at.revoke)
                .send_form([("token", saved.refresh_token.as_str())]);
        }
        *self.access.lock().unwrap() = None;
        match fs::remove_file(self.token_path()) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            Err(source) => Err(Error::Write {
                path: self.token_path(),
                source,
            }),
        }
    }

    /// The backups of one world in Drive, newest first.
    pub fn list(&self, world: &str) -> Result<Vec<DriveBackup>> {
        self.find(&format!(
            "appProperties has {{ key='oreyard_world' and value='{}' }} and trashed=false",
            quoted(world)
        ))
    }

    /// Every Oreyard backup in Drive, of every world, newest first: what a new PC can bring back.
    pub fn list_all(&self) -> Result<Vec<DriveBackup>> {
        self.find("appProperties has { key='oreyard' and value='backup' } and trashed=false")
    }

    /// Uploads a backup into `Oreyard backups/<title>/`. `pinned`: "Upload now", never removed
    /// by Oreyard on its own. `progress` gets bytes sent and the total.
    pub fn upload(
        &self,
        world: &str,
        title: &str,
        backup: &Backup,
        pinned: bool,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<DriveBackup> {
        let folder = self.world_folder(world, title)?;
        let made = backup.created.format(STAMP).to_string();
        let metadata = json!({
            "name": backup.file_name,
            "parents": [folder],
            "appProperties": {
                "oreyard": "backup",
                "oreyard_world": world,
                "oreyard_title": title,
                "oreyard_made": made,
                "oreyard_kind": kind_word(backup.kind),
                "oreyard_pinned": if pinned { "1" } else { "0" },
            },
        });
        let file = self.upload_file(&backup.path, &metadata, progress)?;
        to_backup(&file).ok_or_else(|| Error::Drive("Google sent back an odd answer".into()))
    }

    /// Downloads a backup to `dest` (through a `.part` file, so a broken download never looks
    /// like a backup).
    pub fn download(
        &self,
        backup: &DriveBackup,
        dest: &Path,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<()> {
        let url = format!("{}/files/{}", self.at.api, backup.id);
        let response = self.send(|token| {
            self.agent
                .get(&url)
                .query("alt", "media")
                .header("Authorization", format!("Bearer {token}"))
                .call()
        })?;
        let write = |source| Error::Write {
            path: dest.to_path_buf(),
            source,
        };
        if let Some(dir) = dest.parent() {
            fs::create_dir_all(dir).map_err(write)?;
        }
        let part = dest.with_extension("part");
        let mut out = File::create(&part).map_err(write)?;
        let mut body = response.into_body().into_reader();
        let mut buffer = vec![0; 256 * 1024];
        let mut done = 0;
        loop {
            let read = body.read(&mut buffer).map_err(|source| Error::Download {
                url: url.clone(),
                source,
            })?;
            if read == 0 {
                break;
            }
            out.write_all(&buffer[..read]).map_err(write)?;
            done += read as u64;
            progress(done, backup.size);
        }
        out.sync_all().map_err(write)?;
        drop(out);
        if backup.size != 0 && done != backup.size {
            let _ = fs::remove_file(&part);
            return Err(Error::Drive("the download broke off; try again".into()));
        }
        fs::rename(&part, dest).map_err(write)
    }

    /// Deletes one backup from Drive (into nowhere: Oreyard made it, Oreyard removes it).
    pub fn delete(&self, backup: &DriveBackup) -> Result<()> {
        let url = format!("{}/files/{}", self.at.api, backup.id);
        match self.send(|token| {
            self.agent
                .delete(&url)
                .header("Authorization", format!("Bearer {token}"))
                .call()
        }) {
            Ok(_) => Ok(()),
            // Already gone (maybe deleted by hand in Drive): that's what was wanted.
            Err(Error::Drive(message)) if message.contains("404") => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// Removes the automatic backups of a world that Drive no longer needs to keep: the newest
    /// of each day stays, and of those the newest [`KEPT_IN_DRIVE`]. Returns what was removed.
    pub fn thin(&self, world: &str) -> Result<Vec<DriveBackup>> {
        let all = self.list(world)?;
        let going: Vec<DriveBackup> = to_remove(&all).into_iter().cloned().collect();
        for backup in &going {
            self.delete(backup)?;
        }
        Ok(going)
    }

    // ---- inside ----

    fn token_path(&self) -> PathBuf {
        self.dir.join("token.json")
    }

    fn load(&self) -> Option<Saved> {
        let text = fs::read_to_string(self.token_path()).ok()?;
        let saved: Saved = serde_json::from_str(&text).ok()?;
        (!saved.refresh_token.is_empty()).then_some(saved)
    }

    /// Keeps the key where only this user can read it: it opens Oreyard's files in the Drive.
    fn save(&self, saved: &Saved) -> Result<()> {
        let path = self.token_path();
        let write = |source| Error::Write {
            path: path.clone(),
            source,
        };
        fs::create_dir_all(&self.dir).map_err(write)?;
        // Made private before the key goes in, so it's never readable by others, even briefly.
        fs::write(&path, "").map_err(write)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).map_err(write)?;
        }
        let text = serde_json::to_string_pretty(saved).expect("the key always turns into JSON");
        fs::write(&path, text).map_err(write)
    }

    /// A working access key: the one held, or a new one from the refresh token.
    fn access_token(&self) -> Result<String> {
        if let Some((token, until)) = self.access.lock().unwrap().as_ref()
            && *until > Instant::now() + Duration::from_secs(60)
        {
            return Ok(token.clone());
        }
        let saved = self.load().ok_or(Error::DriveNotConnected)?;
        let answer = self.token_request(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", saved.refresh_token.as_str()),
        ])?;
        let token = answer.access_token.clone();
        *self.access.lock().unwrap() = Some((token.clone(), answer.until()));
        Ok(token)
    }

    fn token_request(&self, fields: &[(&str, &str)]) -> Result<TokenAnswer> {
        let mut form = vec![
            ("client_id", self.app.client_id.as_str()),
            ("client_secret", self.app.client_secret.as_str()),
        ];
        form.extend_from_slice(fields);
        let mut response = self
            .agent
            .post(&self.at.token)
            .send_form(form)
            .map_err(|source| http_error(&self.at.token, source))?;
        let status = response.status().as_u16();
        let text = response.body_mut().read_to_string().unwrap_or_default();
        if status == 200 {
            return serde_json::from_str(&text)
                .map_err(|_| Error::Drive("Google sent back an odd answer".into()));
        }
        // The key was cancelled (Disconnect elsewhere, the account removed Oreyard, or the
        // password changed): it's no use any more.
        if text.contains("invalid_grant") {
            let _ = fs::remove_file(self.token_path());
            return Err(Error::DriveSignedOut);
        }
        Err(Error::Drive(google_message(status, &text)))
    }

    /// Makes an API call with a fresh access key, once more with a new one if Google says the
    /// key stopped working, and turns Google's errors into ours.
    fn send(
        &self,
        call: impl Fn(&str) -> std::result::Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    ) -> Result<ureq::http::Response<ureq::Body>> {
        for attempt in 0..2 {
            let token = self.access_token()?;
            let mut response = call(&token).map_err(|source| http_error(&self.at.api, source))?;
            let status = response.status().as_u16();
            if (200..300).contains(&status) {
                return Ok(response);
            }
            let text = response.body_mut().read_to_string().unwrap_or_default();
            if status == 401 && attempt == 0 {
                *self.access.lock().unwrap() = None;
                continue;
            }
            return Err(drive_error(status, &text));
        }
        unreachable!("the loop always returns")
    }

    fn json(
        &self,
        call: impl Fn(&str) -> std::result::Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    ) -> Result<Value> {
        let mut response = self.send(call)?;
        response
            .body_mut()
            .read_json()
            .map_err(|_| Error::Drive("Google sent back an odd answer".into()))
    }

    /// Every file matching a Drive search, newest first.
    fn find(&self, query: &str) -> Result<Vec<DriveBackup>> {
        let url = format!("{}/files", self.at.api);
        let mut found = Vec::new();
        let mut page = String::new();
        loop {
            let answer = self.json(|token| {
                let mut request = self
                    .agent
                    .get(&url)
                    .query("q", query)
                    .query("pageSize", "100")
                    .query(
                        "fields",
                        "nextPageToken,files(id,name,size,mimeType,appProperties)",
                    )
                    .header("Authorization", format!("Bearer {token}"));
                if !page.is_empty() {
                    request = request.query("pageToken", &page);
                }
                request.call()
            })?;
            for file in answer["files"].as_array().into_iter().flatten() {
                if file["mimeType"] != FOLDER_TYPE
                    && let Some(backup) = to_backup(file)
                {
                    found.push(backup);
                }
            }
            match answer["nextPageToken"].as_str() {
                Some(next) if !next.is_empty() => page = next.to_string(),
                _ => break,
            }
        }
        found.sort_by(|a, b| {
            b.made
                .cmp(&a.made)
                .then_with(|| b.file_name.cmp(&a.file_name))
        });
        Ok(found)
    }

    /// The ID of a folder made by Oreyard, found by its labels; made if there isn't one yet.
    /// A world's folder is renamed when its title changed.
    fn folder(&self, labels: &[(&str, &str)], name: &str, parent: Option<&str>) -> Result<String> {
        let mut query = format!("mimeType='{FOLDER_TYPE}' and trashed=false");
        for (key, value) in labels {
            query.push_str(&format!(
                " and appProperties has {{ key='{key}' and value='{}' }}",
                quoted(value)
            ));
        }
        let url = format!("{}/files", self.at.api);
        let answer = self.json(|token| {
            self.agent
                .get(&url)
                .query("q", &query)
                .query("fields", "files(id,name)")
                .header("Authorization", format!("Bearer {token}"))
                .call()
        })?;
        if let Some(found) = answer["files"].as_array().and_then(|files| files.first()) {
            let id = found["id"].as_str().unwrap_or_default().to_string();
            if found["name"] != name {
                let rename = format!("{}/files/{id}", self.at.api);
                self.json(|token| {
                    self.agent
                        .patch(&rename)
                        .header("Authorization", format!("Bearer {token}"))
                        .send_json(json!({ "name": name }))
                })?;
            }
            return Ok(id);
        }
        let properties: serde_json::Map<String, Value> = labels
            .iter()
            .map(|(key, value)| (key.to_string(), Value::from(*value)))
            .collect();
        let mut metadata = json!({
            "name": name,
            "mimeType": FOLDER_TYPE,
            "appProperties": properties,
        });
        if let Some(parent) = parent {
            metadata["parents"] = json!([parent]);
        }
        let made = self.json(|token| {
            self.agent
                .post(&url)
                .query("fields", "id")
                .header("Authorization", format!("Bearer {token}"))
                .send_json(&metadata)
        })?;
        made["id"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| Error::Drive("Google didn't make the folder".into()))
    }

    fn world_folder(&self, world: &str, title: &str) -> Result<String> {
        let top = self.folder(&[("oreyard", "folder")], FOLDER_NAME, None)?;
        let name = if title.trim().is_empty() {
            world
        } else {
            title.trim()
        };
        self.folder(&[("oreyard_world_folder", world)], name, Some(&top))
    }

    /// Google's resumable upload: ask for an upload address, then send the file in pieces.
    /// After a piece fails, Google is asked how much it already has, and it carries on from there.
    fn upload_file(
        &self,
        path: &Path,
        metadata: &Value,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<Value> {
        let read = |source| Error::Read {
            path: path.to_path_buf(),
            source,
        };
        let mut file = File::open(path).map_err(read)?;
        let size = file.metadata().map_err(read)?.len();
        let start = format!("{}/files", self.at.upload);
        let session = {
            let response = self.send(|token| {
                self.agent
                    .post(&start)
                    .query("uploadType", "resumable")
                    .query("fields", "id,name,size,mimeType,appProperties")
                    .header("Authorization", format!("Bearer {token}"))
                    .header("X-Upload-Content-Type", "application/octet-stream")
                    .header("X-Upload-Content-Length", size.to_string())
                    .send_json(metadata)
            })?;
            response
                .headers()
                .get("location")
                .and_then(|value| value.to_str().ok())
                .map(str::to_string)
                .ok_or_else(|| Error::Drive("Google gave no upload address".into()))?
        };

        let mut sent = 0u64;
        let mut failures = 0u32;
        let mut buffer = vec![0u8; self.chunk];
        loop {
            let length = (size - sent).min(self.chunk as u64) as usize;
            let range = if size == 0 {
                "bytes */0".to_string()
            } else {
                format!("bytes {sent}-{}/{size}", sent + length as u64 - 1)
            };
            file.seek(SeekFrom::Start(sent)).map_err(read)?;
            file.read_exact(&mut buffer[..length]).map_err(read)?;
            // Read out as it's sent, so the bar moves inside a piece too: on a slow connection
            // one piece can take a minute.
            let mut piece = Counting {
                left: &buffer[..length],
                sent,
                total: size,
                progress: &mut *progress,
            };
            let answer = self
                .agent
                .put(&session)
                .header("Content-Range", range)
                .header("Content-Length", length.to_string())
                .send(ureq::SendBody::from_reader(&mut piece));
            match self.after_piece(answer, size)? {
                Piece::Done(file) => {
                    progress(size, size);
                    return Ok(file);
                }
                Piece::Next(have) => {
                    sent = have;
                    failures = 0;
                    progress(sent, size);
                }
                Piece::Failed => {
                    failures += 1;
                    if failures >= TRIES {
                        return Err(Error::Drive(
                            "the upload kept breaking off; it will be tried again later".into(),
                        ));
                    }
                    std::thread::sleep(Duration::from_secs(1 << failures.min(5)));
                    // How much did Google get?
                    let asked = self
                        .agent
                        .put(&session)
                        .header("Content-Range", format!("bytes */{size}"))
                        .send(&b""[..]);
                    match self.after_piece(asked, size)? {
                        Piece::Done(file) => return Ok(file),
                        Piece::Next(have) => sent = have,
                        Piece::Failed => {}
                    }
                }
            }
        }
    }

    /// What Google's answer to an upload piece means.
    fn after_piece(
        &self,
        answer: std::result::Result<ureq::http::Response<ureq::Body>, ureq::Error>,
        size: u64,
    ) -> Result<Piece> {
        let Ok(mut response) = answer else {
            return Ok(Piece::Failed); // the connection broke: ask and carry on
        };
        let status = response.status().as_u16();
        match status {
            200 | 201 => response
                .body_mut()
                .read_json()
                .map(Piece::Done)
                .map_err(|_| Error::Drive("Google sent back an odd answer".into())),
            308 => {
                // "Range: bytes=0-N": Google has everything up to N.
                let have = response
                    .headers()
                    .get("range")
                    .and_then(|value| value.to_str().ok())
                    .and_then(|range| range.rsplit('-').next())
                    .and_then(|end| end.parse::<u64>().ok())
                    .map_or(0, |end| end + 1);
                Ok(Piece::Next(have.min(size)))
            }
            404 | 410 => Err(Error::Drive(
                "the upload ran out of time; it will be tried again later".into(),
            )),
            500..=599 | 429 | 408 => Ok(Piece::Failed),
            _ => {
                let text = response.body_mut().read_to_string().unwrap_or_default();
                Err(drive_error(status, &text))
            }
        }
    }
}

/// A piece of an upload, telling how far it got as it's read.
struct Counting<'a> {
    left: &'a [u8],
    /// Bytes of the file sent before this piece, then as they go.
    sent: u64,
    total: u64,
    progress: &'a mut dyn FnMut(u64, u64),
}

impl Read for Counting<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let read = self.left.read(buffer)?;
        if read > 0 {
            self.sent += read as u64;
            (self.progress)(self.sent, self.total);
        }
        Ok(read)
    }
}

enum Piece {
    Done(Value),
    Next(u64),
    Failed,
}

/// A connection in progress: Google's page is open in the browser.
pub struct SignIn {
    /// Open this in the browser.
    pub url: String,
    listener: TcpListener,
    redirect: String,
    verifier: String,
    state: String,
}

impl SignIn {
    /// Waits until the browser comes back from Google (up to 10 minutes, or until `cancel` is
    /// set), then keeps the key. Returns the connected account's email address.
    pub fn finish(self, drive: &Drive, cancel: &AtomicBool) -> Result<String> {
        let code = self.wait_for_code(cancel)?;
        let answer = drive.token_request(&[
            ("grant_type", "authorization_code"),
            ("code", code.as_str()),
            ("code_verifier", self.verifier.as_str()),
            ("redirect_uri", self.redirect.as_str()),
        ])?;
        let refresh_token = answer
            .refresh_token
            .clone()
            .ok_or_else(|| Error::Drive("Google gave no lasting key".into()))?;
        *drive.access.lock().unwrap() = Some((answer.access_token.clone(), answer.until()));
        // Which account it is, to show in Settings. Drive tells this with the same permission.
        let about = drive.json(|token| {
            drive
                .agent
                .get(&format!("{}/about", drive.at.api))
                .query("fields", "user(emailAddress)")
                .header("Authorization", format!("Bearer {token}"))
                .call()
        });
        // That call used the short-lived key from just now; the lasting one is saved next.
        let email = about
            .ok()
            .and_then(|value| value["user"]["emailAddress"].as_str().map(str::to_string))
            .unwrap_or_default();
        drive.save(&Saved {
            refresh_token,
            email: email.clone(),
        })?;
        Ok(email)
    }

    fn wait_for_code(&self, cancel: &AtomicBool) -> Result<String> {
        self.listener
            .set_nonblocking(true)
            .map_err(|e| Error::Drive(e.to_string()))?;
        let until = Instant::now() + SIGN_IN_TIME;
        loop {
            if cancel.load(Ordering::Relaxed) || Instant::now() > until {
                return Err(Error::DriveCancelled);
            }
            match self.listener.accept() {
                Ok((stream, _)) => {
                    if let Some(result) = self.answer_browser(stream) {
                        return result;
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(150));
                }
                Err(e) => return Err(Error::Drive(e.to_string())),
            }
        }
    }

    /// Reads the browser's request and answers it with a small page. None: not Google's
    /// redirect (a favicon, say), keep waiting.
    fn answer_browser(&self, mut stream: TcpStream) -> Option<Result<String>> {
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let mut request = Vec::new();
        let mut buffer = [0u8; 4096];
        while !request.windows(4).any(|w| w == b"\r\n\r\n") && request.len() < 64 * 1024 {
            match stream.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(read) => request.extend_from_slice(&buffer[..read]),
            }
        }
        let text = String::from_utf8_lossy(&request);
        let target = text.lines().next()?.split_whitespace().nth(1)?.to_string();
        let (path, query) = target.split_once('?').unwrap_or((&target, ""));
        if path != "/" {
            let _ = stream.write_all(
                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            );
            return None;
        }
        let fields: Vec<(String, String)> = query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .map(|(k, v)| (decode(k), decode(v)))
            .collect();
        let get = |key: &str| {
            fields
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.as_str())
        };
        // Only Google's answer for this sign-in counts. Anything else (a reload, a visit
        // without it, an answer meant for another sign-in) gets a short page, and the wait
        // goes on.
        if get("state") != Some(self.state.as_str()) {
            let page = page(
                "Not this sign-in",
                "Go back to Oreyard and connect again from there.",
            );
            let _ = stream.write_all(html(&page).as_bytes());
            return None;
        }
        let result = if let Some(code) = get("code") {
            Ok(code.to_string())
        } else if get("error") == Some("access_denied") {
            Err(Error::DriveRefused)
        } else {
            Err(Error::Drive(
                get("error").unwrap_or("no answer").to_string(),
            ))
        };
        let (title, line) = match &result {
            Ok(_) => (
                "Connected",
                "Oreyard can now keep your backups in your Google Drive. You can close this tab.",
            ),
            Err(Error::DriveRefused) => (
                "Not connected",
                "Google Drive wasn't allowed. You can close this tab.",
            ),
            Err(_) => (
                "Something went wrong",
                "Go back to Oreyard and try again. You can close this tab.",
            ),
        };
        let _ = stream.write_all(html(&page(title, line)).as_bytes());
        Some(result)
    }
}

/// The small page the browser shows after Google.
fn page(title: &str, line: &str) -> String {
    format!(
        "<!doctype html><meta charset=utf-8><title>Oreyard</title>\
         <body style=\"font:16px system-ui;background:#0c0f0e;color:#f2f5f2;display:grid;place-items:center;height:90vh\">\
         <div><h1 style=\"font-weight:600\">{title}</h1><p>{line}</p></div>"
    )
}

fn html(page: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
        page.len()
    )
}

#[derive(Deserialize)]
struct TokenAnswer {
    access_token: String,
    #[serde(default = "an_hour")]
    expires_in: u64,
    refresh_token: Option<String>,
}

fn an_hour() -> u64 {
    3600
}

impl TokenAnswer {
    fn until(&self) -> Instant {
        Instant::now() + Duration::from_secs(self.expires_in)
    }
}

/// Which automatic backups of one world to remove from Drive: keep the newest of each day, and
/// of those the newest [`KEPT_IN_DRIVE`]. Pinned ones are never removed. `all` is newest first.
pub fn to_remove(all: &[DriveBackup]) -> Vec<&DriveBackup> {
    let mut days_kept = Vec::new();
    let mut going = Vec::new();
    let mut automatic: Vec<&DriveBackup> = all.iter().filter(|b| !b.pinned).collect();
    automatic.sort_by(|a, b| {
        b.made
            .cmp(&a.made)
            .then_with(|| b.file_name.cmp(&a.file_name))
    });
    for backup in automatic {
        let day = backup.made.date();
        if days_kept.contains(&day) || days_kept.len() >= KEPT_IN_DRIVE {
            going.push(backup);
        } else {
            days_kept.push(day);
        }
    }
    going
}

fn to_backup(file: &Value) -> Option<DriveBackup> {
    let labels = &file["appProperties"];
    let made = NaiveDateTime::parse_from_str(labels["oreyard_made"].as_str()?, STAMP).ok()?;
    let world = labels["oreyard_world"].as_str()?.to_string();
    Some(DriveBackup {
        id: file["id"].as_str()?.to_string(),
        file_name: file["name"].as_str()?.to_string(),
        title: labels["oreyard_title"]
            .as_str()
            .filter(|title| !title.trim().is_empty())
            .unwrap_or(&world)
            .to_string(),
        world,
        // Drive sends sizes as text.
        size: file["size"]
            .as_str()
            .and_then(|size| size.parse().ok())
            .or_else(|| file["size"].as_u64())
            .unwrap_or(0),
        made,
        kind: match labels["oreyard_kind"].as_str() {
            Some("stop") => BackupKind::AfterStop,
            Some("before-restore") => BackupKind::BeforeRestore,
            Some("before-mods") => BackupKind::BeforeMods,
            _ => BackupKind::Manual,
        },
        pinned: labels["oreyard_pinned"] == "1",
    })
}

fn kind_word(kind: BackupKind) -> &'static str {
    match kind {
        BackupKind::Manual => "manual",
        BackupKind::AfterStop => "stop",
        BackupKind::BeforeRestore => "before-restore",
        BackupKind::BeforeMods => "before-mods",
    }
}

/// Google's error, as one of ours. Its messages are English and fairly plain, so they're shown.
fn drive_error(status: u16, text: &str) -> Error {
    if status == 403 && (text.contains("storageQuotaExceeded") || text.contains("quotaExceeded")) {
        return Error::DriveFull;
    }
    Error::Drive(google_message(status, text))
}

fn google_message(status: u16, text: &str) -> String {
    let message = serde_json::from_str::<Value>(text).ok().and_then(|value| {
        value["error"]["message"]
            .as_str()
            .or_else(|| value["error_description"].as_str())
            .or_else(|| value["error"].as_str())
            .map(str::to_string)
    });
    match message {
        Some(message) => format!("{message} ({status})"),
        None => format!("Google answered {status}"),
    }
}

fn http_error(url: &str, source: ureq::Error) -> Error {
    Error::Http {
        url: url.to_string(),
        source: Box::new(source),
    }
}

/// Escapes a value for a Drive search (`'` and `\`).
fn quoted(value: &str) -> String {
    value.replace('\\', "\\\\").replace('\'', "\\'")
}

/// Letters and digits Google accepts in PKCE's verifier and in `state`.
fn random_text(length: usize) -> String {
    const ALLOWED: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~";
    let mut rng = rand::rng();
    (0..length)
        .map(|_| ALLOWED[rng.random_range(0..ALLOWED.len())] as char)
        .collect()
}

/// Base64 in its URL form, without `=` at the end (what PKCE asks for).
fn base64_url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = (chunk[0] as u32) << 16
            | (*chunk.get(1).unwrap_or(&0) as u32) << 8
            | *chunk.get(2).unwrap_or(&0) as u32;
        let chars = [18, 12, 6, 0].map(|shift| ALPHABET[(n >> shift & 63) as usize] as char);
        out.extend(&chars[..chunk.len() + 1]);
    }
    out
}

/// `key=value&…`, with everything but plain letters, digits and `-._~` escaped.
fn encode_query(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(key, value)| format!("{}={}", encode(key), encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (byte as char).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(byte) => {
                        out.push(byte);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            byte => out.push(byte),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests;
