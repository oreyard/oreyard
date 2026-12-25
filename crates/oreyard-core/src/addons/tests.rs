//! The mods code against a stand-in for Modrinth: a small web server on this PC with a few
//! made-up mods. Nothing here talks to the real Modrinth, except the ignored live test.

use std::sync::{Arc, Mutex};
use std::thread;

use serde_json::{Value, json};
use sha2::Digest;
use tiny_http::{Response, Server};

use super::*;
use crate::backup::BackupKind;
use crate::server::ServerConfig;
use crate::{CONFIG_FILE, Oreyard};

const GAME: &str = "26.3";

/// One made-up mod version: (project, version id, number, type, date, game, needs, clashes with).
struct Made {
    project: &'static str,
    id: &'static str,
    number: &'static str,
    kind: &'static str,
    date: &'static str,
    game: &'static str,
    needs: &'static [&'static str],
    clashes: &'static [&'static str],
}

#[derive(Default)]
struct State {
    versions: Vec<Value>,
    /// File name → its bytes.
    files: Vec<(String, Vec<u8>)>,
    /// File names served wrong, as if the download broke.
    spoiled: Vec<String>,
    /// Every address asked for, in order.
    asked: Vec<String>,
}

struct Fake {
    base: String,
    state: Arc<Mutex<State>>,
}

fn projects() -> Value {
    json!([
        project(
            FABRIC_API,
            "fabric-api",
            "Fabric API",
            "optional",
            "optional"
        ),
        project("LIB", "glitchcore", "GlitchCore", "required", "required"),
        project(
            "BOP",
            "biomes-o-plenty",
            "Biomes O' Plenty",
            "required",
            "required"
        ),
        project(
            "MAP",
            "xaeros-minimap",
            "Xaero's Minimap",
            "required",
            "unsupported"
        ),
        project("BAD", "bad-mod", "Bad Mod", "required", "required"),
        project("OLD", "old-mod", "Old Mod", "required", "required"),
        project("WAY", "waystones", "Waystones", "required", "required"),
    ])
}

fn project(id: &str, slug: &str, title: &str, client: &str, server: &str) -> Value {
    json!({
        "id": id, "slug": slug, "title": title, "client_side": client, "server_side": server,
        "description": format!("What {title} does"),
        "icon_url": format!("https://cdn.modrinth.com/{slug}.png"),
    })
}

impl Fake {
    fn start() -> Fake {
        let server = Server::http("127.0.0.1:0").unwrap();
        let base = format!("http://{}", server.server_addr().to_ip().unwrap());
        let fake = Fake {
            base: base.clone(),
            state: Arc::new(Mutex::new(State::default())),
        };
        for made in [
            Made {
                project: FABRIC_API,
                id: "fapi1",
                number: "0.140.0",
                kind: "release",
                date: "2026-12-01T00:00:00Z",
                game: GAME,
                needs: &[],
                clashes: &[],
            },
            Made {
                project: "LIB",
                id: "lib1",
                number: "1.0",
                kind: "release",
                date: "2026-11-01T00:00:00Z",
                game: GAME,
                needs: &[],
                clashes: &[],
            },
            // Newer and a beta: many mods mark nearly every build beta, so it's the one.
            Made {
                project: "LIB",
                id: "lib2",
                number: "1.1-beta",
                kind: "beta",
                date: "2026-12-01T00:00:00Z",
                game: GAME,
                needs: &[],
                clashes: &[],
            },
            Made {
                project: "BOP",
                id: "bop1",
                number: "1.0",
                kind: "release",
                date: "2026-12-02T00:00:00Z",
                game: GAME,
                needs: &["LIB"],
                clashes: &[],
            },
            // Newer, but an alpha: only taken when there's nothing else.
            Made {
                project: "BOP",
                id: "bop2",
                number: "2.0-alpha",
                kind: "alpha",
                date: "2026-12-10T00:00:00Z",
                game: GAME,
                needs: &["LIB"],
                clashes: &[],
            },
            // Newer and a release, but for another Minecraft.
            Made {
                project: "BOP",
                id: "bop3",
                number: "3.0",
                kind: "release",
                date: "2026-12-11T00:00:00Z",
                game: "26.4",
                needs: &["LIB"],
                clashes: &[],
            },
            Made {
                project: "MAP",
                id: "map1",
                number: "25.0",
                kind: "release",
                date: "2026-12-01T00:00:00Z",
                game: GAME,
                needs: &[],
                clashes: &[],
            },
            Made {
                project: "BAD",
                id: "bad1",
                number: "1.0",
                kind: "release",
                date: "2026-12-01T00:00:00Z",
                game: GAME,
                needs: &[],
                clashes: &["BOP"],
            },
            Made {
                project: "OLD",
                id: "old1",
                number: "1.0",
                kind: "release",
                date: "2026-01-01T00:00:00Z",
                game: "1.20.4",
                needs: &[],
                clashes: &[],
            },
            // Says itself that it needs Fabric API, before another mod.
            Made {
                project: "WAY",
                id: "way1",
                number: "1.0",
                kind: "release",
                date: "2026-12-01T00:00:00Z",
                game: GAME,
                needs: &[FABRIC_API, "LIB"],
                clashes: &[],
            },
        ] {
            fake.add(made);
        }
        let state = fake.state.clone();
        thread::spawn(move || {
            for request in server.incoming_requests() {
                let url = request.url().to_string();
                let mut state = state.lock().unwrap();
                state.asked.push(url.clone());
                let (status, body) = answer(&state, &url);
                let _ = request.respond(Response::from_data(body).with_status_code(status));
            }
        });
        fake
    }

    /// Puts a made-up version on the stand-in, with a file made up for it.
    fn add(&self, made: Made) {
        let file_name = format!("{}-{}.jar", made.project.to_lowercase(), made.id);
        let bytes = format!("pretend jar {}", made.id).into_bytes();
        let sha512 = hex::encode(sha2::Sha512::digest(&bytes));
        let dependencies: Vec<Value> = made
            .needs
            .iter()
            .map(|p| json!({"project_id": p, "version_id": null, "dependency_type": "required"}))
            .chain(made.clashes.iter().map(
                |p| json!({"project_id": p, "version_id": null, "dependency_type": "incompatible"}),
            ))
            .collect();
        let version = json!({
            "id": made.id, "project_id": made.project, "version_number": made.number,
            "version_type": made.kind, "date_published": made.date,
            "game_versions": [made.game], "loaders": ["fabric"],
            "files": [{
                "hashes": {"sha512": sha512, "sha1": "0123456789abcdef0123456789abcdef01234567"},
                "url": format!("{}/files/{file_name}", self.base),
                "filename": file_name, "primary": true, "size": bytes.len(),
            }],
            "dependencies": dependencies,
        });
        let mut state = self.state.lock().unwrap();
        state.versions.push(version);
        state.files.push((file_name, bytes));
    }

    fn modrinth(&self) -> Modrinth {
        Modrinth::at(&format!("{}/v2", self.base))
    }
}

/// The stand-in's answer to one request: (status, body).
fn answer(state: &State, url: &str) -> (u16, Vec<u8>) {
    let path = url.split('?').next().unwrap_or("");
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    let json = |value: Value| (200, value.to_string().into_bytes());
    match parts.as_slice() {
        // Modrinth filters by loader and version too; Oreyard checks them itself as well, so
        // the stand-in gives all of them.
        ["v2", "project", id_or_slug, "version"] => {
            // Like Modrinth, a slug works too.
            let projects = projects();
            let id = projects
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["slug"] == *id_or_slug)
                .map_or(*id_or_slug, |p| p["id"].as_str().unwrap());
            json(Value::Array(
                state
                    .versions
                    .iter()
                    .filter(|v| v["project_id"] == id)
                    .cloned()
                    .collect(),
            ))
        }
        ["v2", "version", id] => match state.versions.iter().find(|v| v["id"] == *id) {
            Some(version) => json(version.clone()),
            None => (404, Vec::new()),
        },
        ["v2", "projects"] => json(projects()),
        ["v2", "search"] => json(json!({
            "hits": [{
                "project_id": "BOP", "slug": "biomes-o-plenty", "title": "Biomes O' Plenty",
                "description": "Adds biomes", "author": "Forstride", "icon_url": "",
                "downloads": 40154570, "client_side": "required", "server_side": "required",
                "some_new_field": true,
            }],
            "total_hits": 143, "offset": 0, "limit": 20,
        })),
        ["icons", name] => (200, format!("picture of {name}").into_bytes()),
        ["files", name] => match state.files.iter().find(|(n, _)| n == name) {
            Some((_, bytes)) if state.spoiled.iter().any(|s| s == name) => {
                (200, [bytes.as_slice(), b" but changed"].concat())
            }
            Some((_, bytes)) => (200, bytes.clone()),
            None => (404, Vec::new()),
        },
        _ => (404, Vec::new()),
    }
}

/// A Fabric server called "modded", with a world unless `world` is false.
fn fabric_server(world: bool) -> (tempfile::TempDir, Oreyard, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let oreyard = Oreyard::at(temp.path());
    let dir = oreyard.create_test_server("modded").unwrap();
    ServerConfig {
        kind: ServerKind::Fabric,
        version: GAME.to_string(),
        memory_mb: 2048,
        java: 25,
        title: None,
        backups: Default::default(),
    }
    .save(&dir.join(CONFIG_FILE))
    .unwrap();
    if world {
        fs::create_dir_all(dir.join("world")).unwrap();
        fs::write(dir.join("world/level.dat"), "pretend world").unwrap();
    }
    (temp, oreyard, dir)
}

fn ids(addons: &[Addon]) -> Vec<&str> {
    addons.iter().map(|a| a.project_id.as_str()).collect()
}

fn files_in_mods(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir.join(MODS_DIR))
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

#[test]
fn a_mod_comes_with_what_it_needs_and_fabric_api() {
    let fake = Fake::start();
    let (_temp, oreyard, dir) = fabric_server(true);
    let mut last = (0, 0);
    let change = oreyard
        .add_mod("modded", "BOP", &fake.modrinth(), |done, total| {
            last = (done, total)
        })
        .unwrap();

    assert_eq!(ids(&change.added), ["BOP", FABRIC_API, "LIB"]);
    let bop = &change.added[0];
    // Not the newer alpha, nor the release for another Minecraft.
    assert_eq!(bop.version_number, "1.0");
    // The newer beta over the older release.
    assert_eq!(change.added[2].version_number, "1.1-beta");
    assert!(bop.picked);
    assert_eq!(bop.needs, ["LIB", FABRIC_API]);
    assert_eq!(bop.title, "Biomes O' Plenty");
    assert!(change.added[1..].iter().all(|a| !a.picked));
    assert_eq!(
        files_in_mods(&dir),
        ["bop-bop1.jar", "lib-lib2.jar", "p7dr8msh-fapi1.jar"]
    );
    assert_eq!(
        fs::read(dir.join("mods/bop-bop1.jar")).unwrap(),
        b"pretend jar bop1"
    );
    assert_eq!(last.0, last.1);
    assert!(last.1 > 0);
    assert_eq!(oreyard.mods("modded").unwrap(), change.added);
    assert!(!dir.join(INCOMING_DIR).exists());
}

#[test]
fn the_world_is_backed_up_once_before_mods_change() {
    let fake = Fake::start();
    let (_temp, oreyard, _dir) = fabric_server(true);
    let first = oreyard
        .add_mod("modded", "BOP", &fake.modrinth(), |_, _| {})
        .unwrap();
    let backup = first.backup.expect("a backup before the first change");
    assert_eq!(backup.kind, BackupKind::BeforeMods);
    // The world hasn't changed since: no second backup.
    let second = oreyard
        .add_mod("modded", "MAP", &fake.modrinth(), |_, _| {})
        .unwrap();
    assert_eq!(second.backup, None);
    assert_eq!(oreyard.backups("modded").unwrap().len(), 1);
}

#[test]
fn a_server_without_a_world_yet_gets_mods_without_a_backup() {
    let fake = Fake::start();
    let (_temp, oreyard, _dir) = fabric_server(false);
    let change = oreyard
        .add_mod("modded", "BOP", &fake.modrinth(), |_, _| {})
        .unwrap();
    assert_eq!(change.backup, None);
    assert_eq!(change.added.len(), 3);
}

#[test]
fn removing_a_mod_takes_what_only_it_needed() {
    let fake = Fake::start();
    let (_temp, oreyard, dir) = fabric_server(false);
    let modrinth = fake.modrinth();
    oreyard
        .add_mod("modded", "BOP", &modrinth, |_, _| {})
        .unwrap();

    let refused = oreyard.remove_mod("modded", "LIB").unwrap_err();
    assert!(
        matches!(&refused, Error::ModNeeded { title, by } if title == "GlitchCore" && by == "Biomes O' Plenty"),
        "{refused:?}"
    );

    // By slug: the same mod, so nothing new.
    let again = oreyard
        .add_mod("modded", "biomes-o-plenty", &modrinth, |_, _| {})
        .unwrap();
    assert_eq!(again, ModChange::default());

    let change = oreyard.remove_mod("modded", "biomes-o-plenty").unwrap();
    let mut removed = ids(&change.removed);
    removed.sort();
    assert_eq!(removed, ["BOP", "LIB", FABRIC_API]);
    assert!(oreyard.mods("modded").unwrap().is_empty());
    assert!(files_in_mods(&dir).is_empty());
}

#[test]
fn a_mod_picked_after_it_came_as_needed_stays_when_the_other_goes() {
    let fake = Fake::start();
    let (_temp, oreyard, _dir) = fabric_server(false);
    let modrinth = fake.modrinth();
    oreyard
        .add_mod("modded", "BOP", &modrinth, |_, _| {})
        .unwrap();
    let change = oreyard
        .add_mod("modded", "LIB", &modrinth, |_, _| {})
        .unwrap();
    assert_eq!(change, ModChange::default());

    oreyard.remove_mod("modded", "BOP").unwrap();
    // GlitchCore was picked, so it stays, and Fabric API with it.
    let mut left: Vec<String> = oreyard
        .mods("modded")
        .unwrap()
        .into_iter()
        .map(|a| a.project_id)
        .collect();
    left.sort();
    assert_eq!(left, ["LIB", FABRIC_API]);
}

#[test]
fn files_someone_put_in_by_hand_are_left_alone() {
    let fake = Fake::start();
    let (_temp, oreyard, dir) = fabric_server(false);
    fs::create_dir_all(dir.join(MODS_DIR)).unwrap();
    fs::write(dir.join("mods/my-own.jar"), "mine").unwrap();
    let modrinth = fake.modrinth();
    oreyard
        .add_mod("modded", "BOP", &modrinth, |_, _| {})
        .unwrap();
    oreyard.remove_mod("modded", "BOP").unwrap();
    assert_eq!(files_in_mods(&dir), ["my-own.jar"]);
}

#[test]
fn a_mod_only_for_players_is_listed_but_not_put_in_the_server() {
    let fake = Fake::start();
    let (_temp, oreyard, dir) = fabric_server(false);
    // By its slug, as people type it.
    let change = oreyard
        .add_mod("modded", "xaeros-minimap", &fake.modrinth(), |_, _| {})
        .unwrap();
    assert_eq!(ids(&change.added), ["MAP", FABRIC_API]);
    let map = &change.added[0];
    assert!(map.picked);
    assert!(!map.on_server());
    assert_eq!(files_in_mods(&dir), ["p7dr8msh-fapi1.jar"]);
}

#[test]
fn a_file_that_doesnt_match_its_checksum_changes_nothing() {
    let fake = Fake::start();
    fake.state
        .lock()
        .unwrap()
        .spoiled
        .push("lib-lib2.jar".to_string());
    let (_temp, oreyard, dir) = fabric_server(false);
    let error = oreyard
        .add_mod("modded", "BOP", &fake.modrinth(), |_, _| {})
        .unwrap_err();
    assert!(matches!(error, Error::ChecksumMismatch { .. }), "{error:?}");
    assert!(files_in_mods(&dir).is_empty());
    assert!(oreyard.mods("modded").unwrap().is_empty());
    assert!(!dir.join(INCOMING_DIR).exists());
}

#[test]
fn a_mod_without_this_minecraft_version_says_so() {
    let fake = Fake::start();
    let (_temp, oreyard, dir) = fabric_server(false);
    let error = oreyard
        .add_mod("modded", "OLD", &fake.modrinth(), |_, _| {})
        .unwrap_err();
    assert!(
        matches!(&error, Error::NoModVersion { title, version } if title == "Old Mod" && version == GAME),
        "{error:?}"
    );
    assert!(files_in_mods(&dir).is_empty());
}

#[test]
fn mods_that_dont_work_together_are_refused() {
    let fake = Fake::start();
    let (_temp, oreyard, _dir) = fabric_server(false);
    let modrinth = fake.modrinth();
    oreyard
        .add_mod("modded", "BOP", &modrinth, |_, _| {})
        .unwrap();
    let error = oreyard
        .add_mod("modded", "BAD", &modrinth, |_, _| {})
        .unwrap_err();
    assert!(
        matches!(&error, Error::ModsClash { one, other } if one == "Bad Mod" && other == "Biomes O' Plenty"),
        "{error:?}"
    );
    assert_eq!(oreyard.mods("modded").unwrap().len(), 3);
}

#[test]
fn a_newer_release_is_offered_and_put_in() {
    let fake = Fake::start();
    let (_temp, oreyard, dir) = fabric_server(false);
    let modrinth = fake.modrinth();
    oreyard
        .add_mod("modded", "BOP", &modrinth, |_, _| {})
        .unwrap();
    assert!(oreyard.mod_updates("modded", &modrinth).unwrap().is_empty());

    fake.add(Made {
        project: "BOP",
        id: "bop4",
        number: "1.1",
        kind: "release",
        date: "2026-12-20T00:00:00Z",
        game: GAME,
        needs: &["LIB"],
        clashes: &[],
    });
    let updates = oreyard.mod_updates("modded", &modrinth).unwrap();
    assert_eq!(
        updates,
        [ModUpdate {
            project_id: "BOP".to_string(),
            title: "Biomes O' Plenty".to_string(),
            from: "1.0".to_string(),
            to: "1.1".to_string(),
        }]
    );

    let change = oreyard
        .update_mods("modded", &["BOP".to_string()], &modrinth, |_, _| {})
        .unwrap();
    assert_eq!(ids(&change.updated), ["BOP"]);
    assert!(change.added.is_empty());
    assert!(change.updated[0].picked);
    assert_eq!(
        files_in_mods(&dir),
        ["bop-bop4.jar", "lib-lib2.jar", "p7dr8msh-fapi1.jar"]
    );
    let list = oreyard.mods("modded").unwrap();
    assert_eq!(list.len(), 3);
    assert_eq!(list[0].version_number, "1.1");
}

#[test]
fn only_fabric_servers_take_mods() {
    let fake = Fake::start();
    let temp = tempfile::tempdir().unwrap();
    let oreyard = Oreyard::at(temp.path());
    oreyard.create_test_server("plain").unwrap();
    let error = oreyard
        .add_mod("plain", "BOP", &fake.modrinth(), |_, _| {})
        .unwrap_err();
    assert!(
        matches!(
            error,
            Error::NoMods {
                kind: ServerKind::Vanilla
            }
        ),
        "{error:?}"
    );
}

#[test]
fn search_reads_modrinths_results() {
    let fake = Fake::start();
    let page = fake.modrinth().search("biomes", GAME, None, 0).unwrap();
    assert_eq!(page.total, 143);
    assert_eq!(
        page.found,
        [Found {
            project_id: "BOP".to_string(),
            slug: "biomes-o-plenty".to_string(),
            title: "Biomes O' Plenty".to_string(),
            description: "Adds biomes".to_string(),
            author: "Forstride".to_string(),
            icon_url: None,
            downloads: 40154570,
            client: Side::Required,
            server: Side::Required,
        }]
    );
}

#[test]
fn files_oreyard_wont_download() {
    let file = |name: &str, url: &str, sha512: &str| ModFile {
        hashes: Hashes {
            sha512: sha512.to_string(),
            sha1: String::new(),
        },
        url: url.to_string(),
        filename: name.to_string(),
        primary: true,
        size: 1,
    };
    let good = "a".repeat(128);
    assert!(is_trusted_file(&file(
        "mod.jar",
        "https://cdn.modrinth.com/mod.jar",
        &good
    )));
    assert!(!is_trusted_file(&file(
        "../mod.jar",
        "https://x/mod.jar",
        &good
    )));
    assert!(!is_trusted_file(&file(
        "a\\mod.jar",
        "https://x/mod.jar",
        &good
    )));
    assert!(!is_trusted_file(&file(
        ".hidden.jar",
        "https://x/m.jar",
        &good
    )));
    assert!(!is_trusted_file(&file(
        "mod.exe",
        "https://x/mod.exe",
        &good
    )));
    assert!(!is_trusted_file(&file(
        "mod.jar",
        "http://x/mod.jar",
        &good
    )));
    assert!(!is_trusted_file(&file(
        "mod.jar",
        "https://x/mod.jar",
        "abc"
    )));
    assert!(is_plain_id("P7dR8mSH"));
    assert!(is_plain_id("biomes-o-plenty"));
    assert!(!is_plain_id("../search"));
    assert!(!is_plain_id(""));
    assert_eq!(encode("[\"26.3\"] a&b"), "%5B%2226.3%22%5D%20a%26b");
}

/// Against the real Modrinth: a mod with things it needs, into a pretend Fabric server.
#[test]
#[ignore = "talks to modrinth.com"]
fn live_modrinth_puts_in_a_real_mod() {
    let (_temp, oreyard, dir) = fabric_server(false);
    let modrinth = Modrinth::new();
    let page = modrinth.search("biomes o plenty", GAME, None, 0).unwrap();
    assert!(page.total > 0);
    let bop = page
        .found
        .iter()
        .find(|f| f.slug == "biomes-o-plenty")
        .expect("Biomes O' Plenty is found");
    let change = oreyard
        .add_mod("modded", &bop.project_id, &modrinth, |_, _| {})
        .unwrap();
    let slugs: Vec<&str> = change.added.iter().map(|a| a.slug.as_str()).collect();
    for needed in [
        "biomes-o-plenty",
        "fabric-api",
        "glitchcore",
        "terrablender",
    ] {
        assert!(slugs.contains(&needed), "{needed} missing from {slugs:?}");
    }
    assert_eq!(files_in_mods(&dir).len(), change.added.len());
    assert!(oreyard.mod_updates("modded", &modrinth).unwrap().is_empty());
}

/// The search part of the address of the last search: its facets, as Modrinth reads them.
fn last_facets(fake: &Fake) -> Vec<Vec<String>> {
    let state = fake.state.lock().unwrap();
    let url = state
        .asked
        .iter()
        .rev()
        .find(|u| u.contains("/search?"))
        .unwrap();
    let facets = url
        .split(['?', '&'])
        .find_map(|part| part.strip_prefix("facets="))
        .unwrap();
    let decoded = percent_decode(facets);
    serde_json::from_str(&decoded).unwrap()
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            out.push(u8::from_str_radix(&text[i + 1..i + 3], 16).unwrap());
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap()
}

#[test]
fn search_leaves_out_libraries_and_mods_only_for_players() {
    let fake = Fake::start();
    fake.modrinth().search("map", GAME, None, 0).unwrap();
    let facets = last_facets(&fake);
    assert!(facets.contains(&vec!["server_side!=unsupported".to_string()]));
    assert!(facets.contains(&vec!["categories!=library".to_string()]));
    assert!(facets.contains(&vec![format!("versions:{GAME}")]));
    assert!(
        !facets
            .iter()
            .flatten()
            .any(|f| f.starts_with("categories:") && f != "categories:fabric")
    );
}

#[test]
fn looking_around_shows_mods_the_server_needs() {
    let fake = Fake::start();
    fake.modrinth().search("  ", GAME, None, 0).unwrap();
    let facets = last_facets(&fake);
    assert!(facets.contains(&vec!["server_side:required".to_string()]));
    assert!(!facets.contains(&vec!["server_side!=unsupported".to_string()]));
}

#[test]
fn search_can_look_at_one_kind() {
    let fake = Fake::start();
    fake.modrinth().search("", GAME, Some("food"), 0).unwrap();
    assert!(last_facets(&fake).contains(&vec!["categories:food".to_string()]));
    // Anything that isn't a category's name is left out, not sent.
    fake.modrinth()
        .search("", GAME, Some("food\"],[\"x"), 0)
        .unwrap();
    let facets = last_facets(&fake);
    assert!(
        !facets
            .iter()
            .flatten()
            .any(|f| f.contains('x') && f.starts_with("categories:"))
    );
}

#[test]
fn a_mod_keeps_what_it_does() {
    let fake = Fake::start();
    let (_temp, oreyard, _dir) = fabric_server(true);
    oreyard
        .add_mod("modded", "BOP", &fake.modrinth(), |_, _| {})
        .unwrap();
    let mods = oreyard.mods("modded").unwrap();
    let bop = mods.iter().find(|m| m.is("BOP")).unwrap();
    assert_eq!(bop.description, "What Biomes O' Plenty does");
}

#[test]
fn lists_from_before_descriptions_still_read() {
    let (_temp, oreyard, dir) = fabric_server(true);
    let old = json!({"mods": [{
        "project_id": "BOP", "slug": "biomes-o-plenty", "title": "Biomes O' Plenty",
        "icon_url": null, "version_id": "bop1", "version_number": "1.0",
        "file_name": "bop.jar", "url": "https://cdn.modrinth.com/bop.jar",
        "sha512": "a", "size": 1, "client": "required", "server": "required",
        "picked": true, "needs": [],
    }]});
    fs::write(dir.join(ADDONS_FILE), old.to_string()).unwrap();
    let mods = oreyard.mods("modded").unwrap();
    assert_eq!(mods[0].description, "");
}

#[test]
fn a_mods_picture_is_fetched_once_and_kept() {
    let fake = Fake::start();
    let temp = tempfile::tempdir().unwrap();
    let oreyard = Oreyard::at(temp.path());
    let url = format!("{}/icons/bop.png", fake.base);
    let file = oreyard.mod_icon(&url).unwrap().unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"picture of bop.png");
    let again = oreyard.mod_icon(&url).unwrap().unwrap();
    assert_eq!(file, again);
    let asked = fake
        .state
        .lock()
        .unwrap()
        .asked
        .iter()
        .filter(|u| u.starts_with("/icons/"))
        .count();
    assert_eq!(asked, 1);
}

#[test]
fn pictures_only_come_from_modrinth() {
    let temp = tempfile::tempdir().unwrap();
    let oreyard = Oreyard::at(temp.path());
    assert!(
        oreyard
            .mod_icon("https://example.com/x.png")
            .unwrap()
            .is_none()
    );
    assert!(oreyard.mod_icon("file:///etc/passwd").unwrap().is_none());
    assert!(!temp.path().join(ICONS_DIR).exists());
}

#[test]
fn fabric_api_is_needed_only_once() {
    let fake = Fake::start();
    let (_temp, oreyard, _dir) = fabric_server(true);
    oreyard
        .add_mod("modded", "WAY", &fake.modrinth(), |_, _| {})
        .unwrap();
    let mods = oreyard.mods("modded").unwrap();
    let way = mods.iter().find(|m| m.is("WAY")).unwrap();
    assert_eq!(way.needs, [FABRIC_API, "LIB"]);
}

#[test]
fn a_mod_keeps_its_sha1_for_the_friends_pack() {
    let fake = Fake::start();
    let (_temp, oreyard, _dir) = fabric_server(true);
    oreyard
        .add_mod("modded", "BOP", &fake.modrinth(), |_, _| {})
        .unwrap();
    let mods = oreyard.mods("modded").unwrap();
    assert!(
        mods.iter()
            .all(|m| m.sha1 == "0123456789abcdef0123456789abcdef01234567")
    );
}
