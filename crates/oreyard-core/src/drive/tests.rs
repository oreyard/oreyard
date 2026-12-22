//! The Drive code against a stand-in for Google: a small web server on this PC that answers
//! like Google's sign-in and Drive do, for the parts Oreyard uses. Nothing here talks to Google.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::thread;

use chrono::NaiveDate;
use serde_json::{Map, Value, json};
use tiny_http::{Header, Method, Response, Server};

use super::*;

const EMAIL: &str = "player@example.com";
const CODE: &str = "good-code";

#[derive(Clone)]
struct FakeFile {
    id: String,
    name: String,
    mime: String,
    parents: Vec<String>,
    labels: Map<String, Value>,
    data: Vec<u8>,
}

#[derive(Default)]
struct State {
    files: Vec<FakeFile>,
    /// Upload sessions: the metadata, the full size, what's arrived.
    sessions: HashMap<String, (Value, u64, Vec<u8>)>,
    next: u32,
    /// The PKCE challenge from the sign-in address, to check the verifier against.
    challenge: String,
    /// Upload pieces seen so far, and which one to drop (as if the connection broke).
    pieces: u32,
    drop_piece: Option<u32>,
    /// Refresh tokens Google no longer accepts.
    revoked: Vec<String>,
}

struct Fake {
    base: String,
    state: Arc<Mutex<State>>,
}

impl Fake {
    fn start() -> Fake {
        let server = Server::http("127.0.0.1:0").unwrap();
        let base = format!("http://{}", server.server_addr().to_ip().unwrap());
        let state = Arc::new(Mutex::new(State::default()));
        let shared = state.clone();
        let here = base.clone();
        thread::spawn(move || {
            for mut request in server.incoming_requests() {
                let mut body = Vec::new();
                request.as_reader().read_to_end(&mut body).unwrap();
                let header = |name: &str| {
                    request
                        .headers()
                        .iter()
                        .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name))
                        .map(|h| h.value.as_str().to_string())
                };
                let (status, headers, reply) = answer(
                    &mut shared.lock().unwrap(),
                    &here,
                    request.method(),
                    request.url(),
                    &header,
                    body,
                );
                let mut response = Response::from_data(reply).with_status_code(status);
                for (name, value) in headers {
                    response
                        .add_header(Header::from_bytes(name.as_bytes(), value.as_bytes()).unwrap());
                }
                let _ = request.respond(response);
            }
        });
        Fake { base, state }
    }

    fn endpoints(&self) -> Endpoints {
        Endpoints::under(&self.base)
    }

    fn drive(&self, dir: &Path) -> Drive {
        let mut drive = Drive::new(dir, app(), self.endpoints());
        drive.chunk = 256 * 1024;
        drive
    }

    fn files(&self) -> Vec<FakeFile> {
        self.state.lock().unwrap().files.clone()
    }
}

type Answer = (u16, Vec<(String, String)>, Vec<u8>);

fn reply(status: u16, value: Value) -> Answer {
    (
        status,
        vec![("Content-Type".into(), "application/json".into())],
        value.to_string().into_bytes(),
    )
}

fn form(body: &[u8]) -> HashMap<String, String> {
    String::from_utf8_lossy(body)
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .map(|(k, v)| (decode(k), decode(v)))
        .collect()
}

fn as_json(file: &FakeFile) -> Value {
    json!({
        "id": file.id,
        "name": file.name,
        "mimeType": file.mime,
        "size": file.data.len().to_string(),
        "parents": file.parents,
        "appProperties": file.labels,
    })
}

/// The labels a Drive search asks for: every `key='…' and value='…'`.
fn wanted_labels(query: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut rest = query;
    while let Some(at) = rest.find("key='") {
        rest = &rest[at + 5..];
        let key_end = rest.find('\'').unwrap();
        let key = rest[..key_end].to_string();
        let value_at = rest.find("value='").unwrap() + 7;
        let value_end = value_at + rest[value_at..].find('\'').unwrap();
        found.push((key, rest[value_at..value_end].to_string()));
        rest = &rest[value_end..];
    }
    found
}

fn answer(
    state: &mut State,
    base: &str,
    method: &Method,
    url: &str,
    header: &dyn Fn(&str) -> Option<String>,
    body: Vec<u8>,
) -> Answer {
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let query: HashMap<String, String> = query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .map(|(k, v)| (decode(k), decode(v)))
        .collect();
    let signed_in =
        header("Authorization").is_some_and(|value| value.starts_with("Bearer access-"));

    match (method, path) {
        (Method::Post, "/token") => {
            let fields = form(&body);
            match fields["grant_type"].as_str() {
                "authorization_code" => {
                    let verifier = &fields["code_verifier"];
                    let ok = fields["code"] == CODE
                        && base64_url(&Sha256::digest(verifier.as_bytes())) == state.challenge;
                    if !ok {
                        return reply(400, json!({ "error": "invalid_grant" }));
                    }
                    reply(
                        200,
                        json!({ "access_token": "access-1", "expires_in": 3599, "refresh_token": "refresh-1" }),
                    )
                }
                "refresh_token" if state.revoked.contains(&fields["refresh_token"]) => reply(
                    400,
                    json!({ "error": "invalid_grant", "error_description": "Token has been expired or revoked." }),
                ),
                "refresh_token" => reply(
                    200,
                    json!({ "access_token": "access-2", "expires_in": 3599 }),
                ),
                _ => reply(400, json!({ "error": "unsupported_grant_type" })),
            }
        }
        (Method::Post, "/revoke") => {
            let token = form(&body).remove("token").unwrap_or_default();
            state.revoked.push(token);
            reply(200, json!({}))
        }
        _ if !signed_in && path != "/auth" && !path.starts_with("/session/") => reply(
            401,
            json!({ "error": { "message": "Invalid Credentials" } }),
        ),
        (Method::Get, "/drive/v3/about") => {
            reply(200, json!({ "user": { "emailAddress": EMAIL } }))
        }
        (Method::Get, "/drive/v3/files") => {
            let q = query.get("q").cloned().unwrap_or_default();
            let folders_only = q.contains(&format!("mimeType='{FOLDER_TYPE}'"));
            let labels = wanted_labels(&q);
            let files: Vec<Value> = state
                .files
                .iter()
                .filter(|f| !folders_only || f.mime == FOLDER_TYPE)
                .filter(|f| {
                    labels
                        .iter()
                        .all(|(k, v)| f.labels.get(k).and_then(Value::as_str) == Some(v))
                })
                .map(as_json)
                .collect();
            reply(200, json!({ "files": files }))
        }
        (Method::Post, "/drive/v3/files") => {
            let meta: Value = serde_json::from_slice(&body).unwrap();
            state.next += 1;
            let file = FakeFile {
                id: format!("folder-{}", state.next),
                name: meta["name"].as_str().unwrap().into(),
                mime: meta["mimeType"].as_str().unwrap_or_default().into(),
                parents: serde_json::from_value(meta["parents"].clone()).unwrap_or_default(),
                labels: meta["appProperties"]
                    .as_object()
                    .cloned()
                    .unwrap_or_default(),
                data: Vec::new(),
            };
            let made = as_json(&file);
            state.files.push(file);
            reply(200, made)
        }
        (Method::Post, "/upload/drive/v3/files") => {
            let meta: Value = serde_json::from_slice(&body).unwrap();
            let size: u64 = header("X-Upload-Content-Length").unwrap().parse().unwrap();
            state.next += 1;
            let session = format!("s{}", state.next);
            state
                .sessions
                .insert(session.clone(), (meta, size, Vec::new()));
            (
                200,
                vec![("Location".into(), format!("{base}/session/{session}"))],
                Vec::new(),
            )
        }
        (Method::Put, session) if session.starts_with("/session/") => {
            let id = &session["/session/".len()..];
            let range = header("Content-Range").unwrap();
            state.pieces += 1;
            let drop_this =
                state.drop_piece == Some(state.pieces) && !range.starts_with("bytes */");
            let Some((meta, size, data)) = state.sessions.get_mut(id) else {
                return reply(404, json!({ "error": { "message": "No such upload" } }));
            };
            let size = *size;
            if !drop_this && !range.starts_with("bytes */") {
                let start: usize = range["bytes ".len()..]
                    .split('-')
                    .next()
                    .unwrap()
                    .parse()
                    .unwrap();
                if start == data.len() {
                    data.extend_from_slice(&body);
                }
            }
            if drop_this {
                return (503, Vec::new(), b"busy".to_vec());
            }
            if data.len() as u64 == size {
                let meta = meta.clone();
                let data = std::mem::take(data);
                state.sessions.remove(id);
                state.next += 1;
                let file = FakeFile {
                    id: format!("file-{}", state.next),
                    name: meta["name"].as_str().unwrap().into(),
                    mime: "application/octet-stream".into(),
                    parents: serde_json::from_value(meta["parents"].clone()).unwrap_or_default(),
                    labels: meta["appProperties"]
                        .as_object()
                        .cloned()
                        .unwrap_or_default(),
                    data,
                };
                let made = as_json(&file);
                state.files.push(file);
                return reply(200, made);
            }
            let headers = if data.is_empty() {
                Vec::new()
            } else {
                vec![("Range".into(), format!("bytes=0-{}", data.len() - 1))]
            };
            (308, headers, Vec::new())
        }
        (method, file) if file.starts_with("/drive/v3/files/") => {
            let id = &file["/drive/v3/files/".len()..];
            let Some(at) = state.files.iter().position(|f| f.id == id) else {
                return reply(404, json!({ "error": { "message": "File not found" } }));
            };
            match method {
                Method::Get => (200, Vec::new(), state.files[at].data.clone()),
                Method::Delete => {
                    state.files.remove(at);
                    (204, Vec::new(), Vec::new())
                }
                Method::Patch => {
                    let meta: Value = serde_json::from_slice(&body).unwrap();
                    state.files[at].name = meta["name"].as_str().unwrap().into();
                    reply(200, as_json(&state.files[at]))
                }
                _ => reply(405, json!({})),
            }
        }
        _ => reply(404, json!({ "error": { "message": format!("no {path}") } })),
    }
}

fn app() -> GoogleApp {
    GoogleApp {
        client_id: "test-id".into(),
        client_secret: "test-secret".into(),
    }
}

/// A Drive that's already connected, without going through the browser.
fn connected(fake: &Fake, dir: &Path) -> Drive {
    let drive = fake.drive(dir);
    drive
        .save(&Saved {
            refresh_token: "refresh-1".into(),
            email: EMAIL.into(),
        })
        .unwrap();
    drive
}

fn query_of(url: &str) -> HashMap<String, String> {
    url.split_once('?')
        .unwrap()
        .1
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .map(|(k, v)| (decode(k), decode(v)))
        .collect()
}

/// Plays the browser: goes back from "Google" to Oreyard's one-off address.
fn come_back(sign_in: &SignIn, fake: &Fake, extra: &str) -> thread::JoinHandle<()> {
    let fields = query_of(&sign_in.url);
    fake.state.lock().unwrap().challenge = fields["code_challenge"].clone();
    let url = format!(
        "{}/?{extra}&state={}",
        fields["redirect_uri"],
        encode(&fields["state"])
    );
    thread::spawn(move || {
        let _ = ureq::get(&url).call();
    })
}

fn backup_file(dir: &Path, file_name: &str, size: usize) -> Backup {
    let path = dir.join(file_name);
    let data: Vec<u8> = (0..size).map(|i| (i * 7 % 251) as u8).collect();
    fs::write(&path, &data).unwrap();
    let (kind, base) = BackupKind::from_file_name(file_name);
    Backup {
        file_name: file_name.into(),
        path,
        size: size as u64,
        kind,
        created: NaiveDateTime::parse_from_str(&base[base.len() - 19..], STAMP).unwrap(),
    }
}

#[test]
fn signing_in_keeps_the_key_privately_and_knows_the_account() {
    let fake = Fake::start();
    let temp = tempfile::tempdir().unwrap();
    let drive = fake.drive(temp.path());
    assert_eq!(drive.connected(), None);

    let sign_in = drive.begin_sign_in().unwrap();
    let fields = query_of(&sign_in.url);
    assert!(sign_in.url.starts_with(&format!("{}/auth?", fake.base)));
    assert_eq!(fields["scope"], SCOPE);
    assert_eq!(fields["code_challenge_method"], "S256");
    assert_eq!(fields["access_type"], "offline");
    assert!(fields["redirect_uri"].starts_with("http://127.0.0.1:"));

    let browser = come_back(&sign_in, &fake, &format!("code={CODE}"));
    let email = sign_in.finish(&drive, &AtomicBool::new(false)).unwrap();
    browser.join().unwrap();
    assert_eq!(email, EMAIL);
    assert_eq!(drive.connected().as_deref(), Some(EMAIL));

    let saved = fs::read_to_string(temp.path().join("token.json")).unwrap();
    assert!(saved.contains("refresh-1"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(temp.path().join("token.json"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

#[test]
fn saying_no_on_googles_page_is_its_own_answer() {
    let fake = Fake::start();
    let temp = tempfile::tempdir().unwrap();
    let drive = fake.drive(temp.path());
    let sign_in = drive.begin_sign_in().unwrap();
    let browser = come_back(&sign_in, &fake, "error=access_denied");
    let result = sign_in.finish(&drive, &AtomicBool::new(false));
    browser.join().unwrap();
    assert!(matches!(result, Err(Error::DriveRefused)), "{result:?}");
    assert_eq!(drive.connected(), None);
}

#[test]
fn a_visit_without_this_sign_ins_answer_is_ignored() {
    let fake = Fake::start();
    let temp = tempfile::tempdir().unwrap();
    let drive = fake.drive(temp.path());
    let sign_in = drive.begin_sign_in().unwrap();
    let fields = query_of(&sign_in.url);
    fake.state.lock().unwrap().challenge = fields["code_challenge"].clone();
    let redirect = fields["redirect_uri"].clone();
    let good = format!("{redirect}/?code={CODE}&state={}", encode(&fields["state"]));
    let browser = thread::spawn(move || {
        // A reload with nothing after the address, and an answer meant for another
        // sign-in: both get a page, and the wait goes on.
        for stray in ["/", "/?code=stolen&state=someone-else"] {
            let page = ureq::get(&format!("{redirect}{stray}"))
                .call()
                .unwrap()
                .into_body()
                .read_to_string()
                .unwrap();
            assert!(page.contains("Not this sign-in"), "{page}");
        }
        let _ = ureq::get(&good).call();
    });
    let email = sign_in.finish(&drive, &AtomicBool::new(false)).unwrap();
    browser.join().unwrap();
    assert_eq!(email, EMAIL);
}

#[test]
fn stopping_the_wait_for_the_browser() {
    let fake = Fake::start();
    let temp = tempfile::tempdir().unwrap();
    let drive = fake.drive(temp.path());
    let sign_in = drive.begin_sign_in().unwrap();
    let result = sign_in.finish(&drive, &AtomicBool::new(true));
    assert!(matches!(result, Err(Error::DriveCancelled)));
}

#[test]
fn a_backup_goes_up_into_its_worlds_folder_and_comes_back_the_same() {
    let fake = Fake::start();
    let temp = tempfile::tempdir().unwrap();
    let drive = connected(&fake, &temp.path().join("google"));
    // Several pieces of 256 KiB, the last one shorter.
    let backup = backup_file(
        temp.path(),
        "survival-2026-12-20_19-30-05.stop.tar.zst",
        700 * 1024,
    );

    let mut seen = Vec::new();
    let up = drive
        .upload(
            "survival",
            "Sunny Hills",
            &backup,
            false,
            &mut |done, total| seen.push((done, total)),
        )
        .unwrap();
    assert_eq!(seen.last(), Some(&(backup.size, backup.size)));
    assert!(seen.windows(2).all(|w| w[0].0 <= w[1].0));
    assert_eq!(up.world, "survival");
    assert_eq!(up.title, "Sunny Hills");
    assert_eq!(up.file_name, backup.file_name);
    assert_eq!(up.kind, BackupKind::AfterStop);
    assert_eq!(up.made, backup.created);
    assert_eq!(up.size, backup.size);
    assert!(!up.pinned);

    // Oreyard backups / Sunny Hills / the file.
    let files = fake.files();
    let top = files.iter().find(|f| f.name == FOLDER_NAME).unwrap();
    let world = files.iter().find(|f| f.name == "Sunny Hills").unwrap();
    assert_eq!(world.parents, vec![top.id.clone()]);
    let file = files.iter().find(|f| f.id == up.id).unwrap();
    assert_eq!(file.parents, vec![world.id.clone()]);

    assert_eq!(drive.list("survival").unwrap(), vec![up.clone()]);
    assert_eq!(drive.list("someone-else").unwrap(), vec![]);
    assert_eq!(drive.list_all().unwrap(), vec![up.clone()]);

    let back = temp.path().join("back").join(&up.file_name);
    drive.download(&up, &back, &mut |_, _| {}).unwrap();
    assert_eq!(fs::read(&back).unwrap(), fs::read(&backup.path).unwrap());
    assert!(!back.with_extension("part").exists());
}

#[test]
fn an_upload_carries_on_after_a_piece_breaks_off() {
    let fake = Fake::start();
    let temp = tempfile::tempdir().unwrap();
    let drive = connected(&fake, &temp.path().join("google"));
    fake.state.lock().unwrap().drop_piece = Some(2);
    let backup = backup_file(
        temp.path(),
        "survival-2026-12-20_19-30-05.tar.zst",
        900 * 1024,
    );

    let up = drive
        .upload("survival", "Survival", &backup, true, &mut |_, _| {})
        .unwrap();
    assert!(up.pinned);
    let file = fake.files().into_iter().find(|f| f.id == up.id).unwrap();
    assert_eq!(file.data, fs::read(&backup.path).unwrap());
}

#[test]
fn the_same_folders_are_used_again_and_renamed_with_the_world() {
    let fake = Fake::start();
    let temp = tempfile::tempdir().unwrap();
    let drive = connected(&fake, &temp.path().join("google"));
    let first = backup_file(temp.path(), "survival-2026-12-19_10-00-00.tar.zst", 10);
    let second = backup_file(temp.path(), "survival-2026-12-20_10-00-00.tar.zst", 10);
    drive
        .upload("survival", "Survival", &first, false, &mut |_, _| {})
        .unwrap();
    drive
        .upload("survival", "Sunny Hills", &second, false, &mut |_, _| {})
        .unwrap();

    let folders: Vec<String> = fake
        .files()
        .into_iter()
        .filter(|f| f.mime == FOLDER_TYPE)
        .map(|f| f.name)
        .collect();
    assert_eq!(
        folders,
        vec![FOLDER_NAME.to_string(), "Sunny Hills".to_string()]
    );
}

#[test]
fn a_cancelled_key_means_connecting_again() {
    let fake = Fake::start();
    let temp = tempfile::tempdir().unwrap();
    let drive = connected(&fake, temp.path());
    fake.state.lock().unwrap().revoked.push("refresh-1".into());
    assert!(matches!(drive.list("survival"), Err(Error::DriveSignedOut)));
    assert_eq!(drive.connected(), None);
}

#[test]
fn disconnecting_cancels_the_key_and_forgets_it() {
    let fake = Fake::start();
    let temp = tempfile::tempdir().unwrap();
    let drive = connected(&fake, temp.path());
    drive.disconnect().unwrap();
    assert_eq!(drive.connected(), None);
    assert!(!temp.path().join("token.json").exists());
    assert_eq!(
        fake.state.lock().unwrap().revoked,
        vec!["refresh-1".to_string()]
    );
    assert!(matches!(
        drive.list("survival"),
        Err(Error::DriveNotConnected)
    ));
}

#[test]
fn thinning_keeps_the_newest_of_each_day_and_five_days() {
    let fake = Fake::start();
    let temp = tempfile::tempdir().unwrap();
    let drive = connected(&fake, &temp.path().join("google"));
    // Seven days, two backups each, plus one pinned from long ago.
    for day in 10..17 {
        for hour in [9, 21] {
            let name = format!("survival-2026-12-{day}_{hour:02}-00-00.stop.tar.zst");
            let backup = backup_file(temp.path(), &name, 10);
            drive
                .upload("survival", "Survival", &backup, false, &mut |_, _| {})
                .unwrap();
        }
    }
    let old = backup_file(temp.path(), "survival-2026-11-01_12-00-00.tar.zst", 10);
    drive
        .upload("survival", "Survival", &old, true, &mut |_, _| {})
        .unwrap();

    let removed = drive.thin("survival").unwrap();
    assert_eq!(removed.len(), 9);
    let left: Vec<String> = drive
        .list("survival")
        .unwrap()
        .into_iter()
        .map(|b| b.file_name)
        .collect();
    assert_eq!(
        left,
        vec![
            "survival-2026-12-16_21-00-00.stop.tar.zst",
            "survival-2026-12-15_21-00-00.stop.tar.zst",
            "survival-2026-12-14_21-00-00.stop.tar.zst",
            "survival-2026-12-13_21-00-00.stop.tar.zst",
            "survival-2026-12-12_21-00-00.stop.tar.zst",
            "survival-2026-11-01_12-00-00.tar.zst",
        ]
    );
}

#[test]
fn to_remove_never_touches_pinned_backups() {
    let day = |d: u32| {
        NaiveDate::from_ymd_opt(2026, 12, d)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap()
    };
    let backup = |d: u32, pinned: bool| DriveBackup {
        id: format!("{d}-{pinned}"),
        file_name: format!("w-{d}"),
        world: "w".into(),
        title: "W".into(),
        size: 1,
        made: day(d),
        kind: BackupKind::Manual,
        pinned,
    };
    let all: Vec<DriveBackup> = (1..=8).rev().map(|d| backup(d, d % 2 == 0)).collect();
    let going: Vec<&str> = to_remove(&all).into_iter().map(|b| b.id.as_str()).collect();
    // Unpinned: 7, 5, 3, 1. All four days fit in five, so nothing goes.
    assert!(going.is_empty());
    let more: Vec<DriveBackup> = (1..=12).rev().map(|d| backup(d, false)).collect();
    let going: Vec<&str> = to_remove(&more)
        .into_iter()
        .map(|b| b.file_name.as_str())
        .collect();
    assert_eq!(going, vec!["w-7", "w-6", "w-5", "w-4", "w-3", "w-2", "w-1"]);
}

#[test]
fn a_backup_from_drive_lands_among_the_worlds_backups() {
    let fake = Fake::start();
    let temp = tempfile::tempdir().unwrap();
    let oreyard = Oreyard::at(temp.path().join("oreyard"));
    let drive = connected(&fake, &temp.path().join("google"));
    let backup = backup_file(
        temp.path(),
        "survival-2026-12-20_19-30-05.stop.tar.zst",
        300 * 1024,
    );
    let up = drive
        .upload("survival", "Survival", &backup, false, &mut |_, _| {})
        .unwrap();

    let here = oreyard
        .fetch_from_drive(&drive, &up, &mut |_, _| {})
        .unwrap();
    assert_eq!(here.file_name, up.file_name);
    assert_eq!(here.kind, BackupKind::AfterStop);
    assert_eq!(here.created, up.made);
    assert_eq!(oreyard.backups("survival").unwrap(), vec![here]);
}

#[test]
fn a_world_from_drive_can_be_brought_to_a_new_pc() {
    let fake = Fake::start();
    let temp = tempfile::tempdir().unwrap();
    let drive = connected(&fake, &temp.path().join("google"));

    // The old PC: a world, backed up and uploaded.
    let old = Oreyard::at(temp.path().join("old"));
    let dir = old.server_dir("survival");
    fs::create_dir_all(dir.join("world/region")).unwrap();
    crate::ServerConfig {
        kind: crate::ServerKind::Vanilla,
        version: "1.21.10".into(),
        memory_mb: 2048,
        java: 21,
        title: Some("Sunny Hills".into()),
        backups: Default::default(),
    }
    .save(&dir.join(crate::CONFIG_FILE))
    .unwrap();
    fs::write(
        dir.join("world/level.dat"),
        crate::bring::tests::level_dat(&[]),
    )
    .unwrap();
    fs::write(dir.join("world/region/r.0.0.mca"), b"the land").unwrap();
    let backup = old.backup("survival").unwrap();
    let up = drive
        .upload("survival", "Sunny Hills", &backup, false, &mut |_, _| {})
        .unwrap();

    // The new PC has nothing yet.
    let new = Oreyard::at(temp.path().join("new"));
    let mut seen = 0;
    let world = new
        .world_from_drive(&drive, &up, &mut |done, _| seen = done)
        .unwrap();
    assert_eq!(seen, up.size);
    assert_eq!(world.title, "Sunny Hills");
    let unpacked = new.root().join(FROM_DRIVE_DIR);
    assert!(world.path().starts_with(unpacked.canonicalize().unwrap()));
    assert!(!unpacked.join(&up.file_name).exists());
    assert_eq!(
        fs::read(world.path().join("region/r.0.0.mca")).unwrap(),
        b"the land"
    );

    new.clear_from_drive();
    assert!(!unpacked.exists());
}

#[test]
fn googles_desktop_client_file_is_read() {
    let text = r#"{"installed":{"client_id":"123-abc.apps.googleusercontent.com","project_id":"oreyard","client_secret":"shh","redirect_uris":["http://localhost"]}}"#;
    let app = GoogleApp::from_json(text).unwrap();
    assert_eq!(app.client_id, "123-abc.apps.googleusercontent.com");
    assert_eq!(app.client_secret, "shh");
    assert!(GoogleApp::from_json(r#"{"web":{}}"#).is_none());
}

#[test]
fn pkce_challenge_matches_the_standards_example() {
    // RFC 7636, appendix B.
    let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
    assert_eq!(
        base64_url(&Sha256::digest(verifier.as_bytes())),
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
    assert_eq!(base64_url(b"f"), "Zg");
    assert_eq!(base64_url(b"fo"), "Zm8");
    assert_eq!(base64_url(b"foo"), "Zm9v");
}

#[test]
fn addresses_are_escaped_and_read_back() {
    assert_eq!(encode("a b/c?d=é"), "a%20b%2Fc%3Fd%3D%C3%A9");
    assert_eq!(decode("a%20b%2Fc%3Fd%3D%C3%A9"), "a b/c?d=é");
    assert_eq!(decode("4%2F0Ab+c"), "4/0Ab c");
    assert_eq!(quoted("it's"), "it\\'s");
}
