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

fn is_trusted_file(file: &ModFile) -> bool {
    is_trusted(file, ".jar")
}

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
        project(IRIS, "iris", "Iris Shaders", "required", "unsupported"),
        // Says the server may have it: Oreyard keeps it for players anyway.
        project("SODIUM", "sodium", "Sodium", "required", "optional"),
        project("PLG", "chunky", "Chunky", "optional", "required"),
        project("DP", "terralith", "Terralith", "optional", "required"),
        project(
            "RP",
            "low-on-fire",
            "Low on Fire",
            "required",
            "unsupported"
        ),
        project(
            "RPM",
            "fresh-moves",
            "Fresh Moves",
            "required",
            "unsupported"
        ),
        project(
            "RPF",
            "fresh-looks",
            "Fresh Looks",
            "required",
            "unsupported"
        ),
        project(
            "PLIB",
            "plugin-lib",
            "Plugin Lib",
            "unsupported",
            "required"
        ),
        project(
            "FONLY",
            "fabric-only",
            "Fabric Only",
            "required",
            "required"
        ),
        project(
            "SHD",
            "complementary-reimagined",
            "Complementary Shaders - Reimagined",
            "required",
            "unsupported"
        ),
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
            Made {
                project: "SODIUM",
                id: "sod1",
                number: "0.9.4",
                kind: "release",
                date: "2026-12-01T00:00:00Z",
                game: GAME,
                needs: &[],
                clashes: &[],
            },
            // Newer, but Iris names the one before.
            Made {
                project: "SODIUM",
                id: "sod2",
                number: "0.9.5",
                kind: "release",
                date: "2026-12-05T00:00:00Z",
                game: GAME,
                needs: &[],
                clashes: &[],
            },
            Made {
                project: IRIS,
                id: "iris1",
                number: "1.12.3",
                kind: "release",
                date: "2026-12-02T00:00:00Z",
                game: GAME,
                needs: &[],
                clashes: &[],
            },
        ] {
            fake.add(made);
        }
        {
            // Iris names Sodium's version, like the real one.
            let mut state = fake.state.lock().unwrap();
            let iris = state
                .versions
                .iter_mut()
                .find(|v| v["id"] == "iris1")
                .unwrap();
            iris["dependencies"] = json!([
                {"project_id": "SODIUM", "version_id": "sod1", "dependency_type": "required"},
            ]);
        }
        let paper = |project, id, number, date, needs| Made {
            project,
            id,
            number,
            kind: "release",
            date,
            game: GAME,
            needs,
            clashes: &[],
        };
        fake.add_for(
            paper("PLG", "plg1", "1.4", "2026-12-01T00:00:00Z", &["PLIB"]),
            &["paper", "folia"],
        );
        // Newer, but for Fabric: not for a Paper world.
        fake.add(paper("PLG", "plg2", "1.5", "2026-12-09T00:00:00Z", &[]));
        fake.add_for(
            paper("PLIB", "plib1", "2.0", "2026-12-01T00:00:00Z", &[]),
            &["bukkit", "spigot"],
        );
        // Only for a loader Paper doesn't run.
        fake.add_for(
            paper("FONLY", "fon1", "1.0", "2026-12-01T00:00:00Z", &[]),
            &["folia"],
        );
        fake.add_for(
            paper("DP", "dp1", "2.6", "2026-12-01T00:00:00Z", &[]),
            &["datapack"],
        );
        // Newer, but the mod build: not for a world's datapacks/.
        fake.add(paper("DP", "dp2", "2.7", "2026-12-09T00:00:00Z", &[]));
        fake.add_for(
            paper("RP", "rp1", "26.3", "2026-12-01T00:00:00Z", &[]),
            &["minecraft"],
        );
        fake.add_for(
            paper("RPF", "rpf1", "1.0", "2026-12-01T00:00:00Z", &[]),
            &["minecraft"],
        );
        // Real .zips: a plain pack, and one made for Entity Model Features.
        fake.set_file("rp-rp1.zip", pack_zip(0, 14));
        fake.set_file("rpf-rpf1.zip", pack_zip(300, 280));
        fake.add_for(
            paper("RPM", "rpm1", "1.0", "2026-12-01T00:00:00Z", &["SODIUM"]),
            &["minecraft"],
        );
        fake.add_shader("shd1", "r5.10", "2026-11-01T00:00:00Z");
        fake.add_shader("shd2", "r5.10.1", "2026-12-01T00:00:00Z");
        let state = fake.state.clone();
        thread::spawn(move || {
            for request in server.incoming_requests() {
                let url = request.url().to_string();
                let range = (request.headers().iter())
                    .find(|h| h.field.equiv("Range"))
                    .and_then(|h| h.value.as_str().strip_prefix("bytes=").map(str::to_string))
                    .and_then(|r| {
                        let (from, to) = r.split_once('-')?;
                        Some((from.parse::<usize>().ok()?, to.parse::<usize>().ok()?))
                    });
                let mut state = state.lock().unwrap();
                state.asked.push(url.clone());
                let (mut status, mut body) = answer(&state, &url);
                // Like Modrinth's: parts of files on asking, and never "the last n bytes".
                if let (200, Some((from, to))) = (status, range)
                    && from <= to
                    && to < body.len()
                {
                    body = body[from..=to].to_vec();
                    status = 206;
                }
                let _ = request.respond(Response::from_data(body).with_status_code(status));
            }
        });
        fake
    }

    /// Puts a made-up Fabric version on the stand-in, with a file made up for it.
    fn add(&self, made: Made) {
        self.add_for(made, &["fabric"]);
    }

    /// Puts a made-up version for these loaders on the stand-in.
    fn add_for(&self, made: Made, loaders: &[&str]) {
        let ending = match loaders {
            ["datapack"] | ["minecraft"] => "zip",
            _ => "jar",
        };
        let file_name = format!("{}-{}.{ending}", made.project.to_lowercase(), made.id);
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
            "game_versions": [made.game], "loaders": loaders,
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

    /// A made-up version of the shader "SHD": a .zip, for Iris (and OptiFine).
    fn add_shader(&self, id: &str, number: &str, date: &str) {
        let file_name = format!("Complementary_{number}.zip");
        let bytes = format!("pretend shader {id}").into_bytes();
        let sha512 = hex::encode(sha2::Sha512::digest(&bytes));
        let version = json!({
            "id": id, "project_id": "SHD", "version_number": number,
            "version_type": "release", "date_published": date,
            "game_versions": ["1.21.11", GAME], "loaders": ["iris", "optifine"],
            "files": [{
                "hashes": {"sha512": sha512, "sha1": "fedcba9876543210fedcba9876543210fedcba98"},
                "url": format!("{}/files/{file_name}", self.base),
                "filename": file_name, "primary": true, "size": bytes.len(),
            }],
            "dependencies": [],
        });
        let mut state = self.state.lock().unwrap();
        state.versions.push(version);
        state.files.push((file_name, bytes));
    }

    /// Serves `bytes` as `name`, with the SHA-512 and size every version naming it says.
    fn set_file(&self, name: &str, bytes: Vec<u8>) {
        let sha512 = hex::encode(sha2::Sha512::digest(&bytes));
        let mut state = self.state.lock().unwrap();
        for version in &mut state.versions {
            for file in version["files"].as_array_mut().unwrap() {
                if file["filename"] == name {
                    file["hashes"]["sha512"] = json!(sha512);
                    file["size"] = json!(bytes.len());
                }
            }
        }
        state.files.retain(|(n, _)| n != name);
        state.files.push((name.to_string(), bytes));
    }

    fn modrinth(&self) -> Modrinth {
        Modrinth::at(&format!("{}/v2", self.base))
            .with_fabric_meta(&format!("{}/fabric", self.base))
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
        ["v2", "versions"] => json(Value::Array(
            (state.versions.iter())
                .filter(|v| url.contains(&format!("%22{}%22", v["id"].as_str().unwrap())))
                .cloned()
                .collect(),
        )),
        ["v2", "search"] if url.contains("resourcepack") => json(json!({
            "hits": [
                {"project_id": "RPF", "slug": "fresh-looks", "title": "Fresh Looks",
                 "icon_url": "", "client_side": "required", "server_side": "unsupported",
                 "latest_version": "rpf1"},
                {"project_id": "RP", "slug": "low-on-fire", "title": "Low on Fire",
                 "icon_url": "", "client_side": "required", "server_side": "unsupported",
                 "latest_version": "rp1"},
            ],
            "total_hits": 2, "offset": 0, "limit": 20,
        })),
        ["v2", "search"] => json(json!({
            "hits": [{
                "project_id": "BOP", "slug": "biomes-o-plenty", "title": "Biomes O' Plenty",
                "description": "Adds biomes", "author": "Forstride", "icon_url": "",
                "downloads": 40154570, "client_side": "required", "server_side": "required",
                "some_new_field": true,
            }],
            "total_hits": 143, "offset": 0, "limit": 20,
        })),
        // Fabric's loaders for a version: a newer one that isn't stable yet first, like Fabric.
        ["fabric", "versions", "loader", game] if *game == GAME => json(json!([
            {"loader": {"version": "0.20.2-beta", "stable": false}},
            {"loader": {"version": "0.20.1", "stable": true}},
        ])),
        ["fabric", "versions", "loader", _] => (400, b"[]".to_vec()),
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

/// A resource pack's `.zip`: `for_mods` files in OptiFine's folder, `plain` textures.
fn pack_zip(for_mods: usize, plain: usize) -> Vec<u8> {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    let mut put = |name: String| {
        zip.start_file(name, options).unwrap();
        zip.write_all(b"pretend").unwrap();
    };
    put("pack.mcmeta".to_string());
    (0..for_mods).for_each(|n| put(format!("assets/minecraft/optifine/cem/m{n}.jem")));
    (0..plain).for_each(|n| put(format!("assets/minecraft/textures/block/b{n}.png")));
    zip.finish().unwrap().into_inner()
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
        matches!(&error, Error::NoModVersion { title, loader: "Fabric", version } if title == "Old Mod" && version == GAME),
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
fn vanilla_servers_take_no_mods() {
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

/// A Vanilla server on the stand-in's Minecraft, called "plain".
fn vanilla_server() -> (tempfile::TempDir, Oreyard, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let oreyard = Oreyard::at(temp.path());
    let dir = oreyard.create_test_server("plain").unwrap();
    ServerConfig {
        kind: ServerKind::Vanilla,
        version: GAME.to_string(),
        memory_mb: 2048,
        java: 25,
        title: Some("Sunny hills".to_string()),
        backups: Default::default(),
    }
    .save(&dir.join(CONFIG_FILE))
    .unwrap();
    (temp, oreyard, dir)
}

#[test]
fn search_finds_shaders_for_iris_on_this_minecraft() {
    let fake = Fake::start();
    fake.modrinth().search_shaders("", GAME, 20).unwrap();
    assert_eq!(
        last_facets(&fake),
        [
            vec!["project_type:shader".to_string()],
            vec!["categories:iris".to_string()],
            vec![format!("versions:{GAME}")],
        ]
    );
    let state = fake.state.lock().unwrap();
    let url = state.asked.last().unwrap();
    assert!(
        url.contains("index=downloads") && url.contains("offset=20"),
        "{url}"
    );
}

#[test]
fn a_shader_comes_with_iris_and_the_sodium_iris_names() {
    let fake = Fake::start();
    let (_temp, oreyard, dir) = vanilla_server();
    let shader = oreyard
        .set_shader("plain", "complementary-reimagined", &fake.modrinth())
        .unwrap();
    assert_eq!(shader.pack.project_id, "SHD");
    assert_eq!(shader.pack.version_number, "r5.10.1");
    assert_eq!(shader.pack.file_name, "Complementary_r5.10.1.zip");
    assert_eq!(shader.pack.server, Side::Unsupported);
    assert_eq!(shader.pack.sha1.len(), 40);
    assert_eq!(ids(&shader.with), [IRIS, "SODIUM"]);
    assert_eq!(shader.with[1].version_id, "sod1");
    assert!(shader.with.iter().all(|a| !a.on_server()));
    // Iris needs Sodium; nothing that isn't there.
    assert_eq!(shader.with[0].needs, ["SODIUM"]);
    assert!(shader.with[1].needs.is_empty());
    assert_eq!(shader.game, GAME);
    // The newest stable loader, not the newer test one.
    assert_eq!(shader.loader, "0.20.1");
    assert_eq!(oreyard.shader("plain").unwrap(), Some(shader));
    // Nothing goes in the server.
    assert!(!dir.join(MODS_DIR).exists());
    assert!(!dir.join(SHADERPACKS_DIR).exists());
    assert!(oreyard.backups("plain").unwrap().is_empty());

    assert!(oreyard.remove_shader("plain").unwrap().is_some());
    assert_eq!(oreyard.shader("plain").unwrap(), None);
    assert_eq!(oreyard.remove_shader("plain").unwrap(), None);
}

#[test]
fn a_shader_stays_while_mods_come_and_go() {
    let fake = Fake::start();
    let (_temp, oreyard, _dir) = fabric_server(false);
    let modrinth = fake.modrinth();
    oreyard.set_shader("modded", "SHD", &modrinth).unwrap();
    oreyard
        .add_mod("modded", "BOP", &modrinth, |_, _| {})
        .unwrap();
    oreyard.remove_mod("modded", "BOP").unwrap();
    assert!(oreyard.shader("modded").unwrap().is_some());
}

#[test]
fn a_shader_without_this_minecraft_says_so() {
    let fake = Fake::start();
    let (_temp, oreyard, dir) = vanilla_server();
    let mut config = ServerConfig::load(&dir.join(CONFIG_FILE)).unwrap();
    config.version = "1.20.4".to_string();
    config.save(&dir.join(CONFIG_FILE)).unwrap();
    let error = oreyard
        .set_shader("plain", "SHD", &fake.modrinth())
        .unwrap_err();
    assert!(
        matches!(&error, Error::NoShaderVersion { version, .. } if version == "1.20.4"),
        "{error:?}"
    );
}

#[test]
fn friends_get_sodium_once_when_the_world_has_it_already() {
    let fake = Fake::start();
    let (_temp, oreyard, dir) = fabric_server(false);
    let modrinth = fake.modrinth();
    oreyard
        .add_mod("modded", "SODIUM", &modrinth, |_, _| {})
        .unwrap();
    oreyard.set_shader("modded", "SHD", &modrinth).unwrap();
    fs::create_dir_all(dir.join(crate::FABRIC_DIR)).unwrap();
    let launch = json!({"loader": "0.19.0", "main_class": "x", "jvm_args": [], "libraries": []});
    fs::write(
        dir.join(crate::FABRIC_DIR).join("launch.json"),
        launch.to_string(),
    )
    .unwrap();

    let friends = oreyard.for_friends("modded").unwrap();
    // The server's own Fabric, not the shader's.
    assert_eq!(friends.loader, "0.19.0");
    let sodium: Vec<&Addon> = friends.mods.iter().filter(|m| m.is("SODIUM")).collect();
    assert_eq!(sodium.len(), 1);
    // The world's own (the newest), not the one Iris named.
    assert_eq!(sodium[0].version_id, "sod2");
    assert!(friends.mods.iter().any(|m| m.is(IRIS)));
    assert_eq!(friends.shader.unwrap().project_id, "SHD");
}

#[test]
fn a_shader_for_another_minecraft_is_picked_again() {
    let fake = Fake::start();
    let (_temp, oreyard, dir) = vanilla_server();
    let modrinth = fake.modrinth();
    oreyard.set_shader("plain", "SHD", &modrinth).unwrap();
    // As if the world had been on another Minecraft when it was picked.
    let path = dir.join(ADDONS_FILE);
    let mut list: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    list["shader"]["game"] = json!("1.21.11");
    fs::write(&path, list.to_string()).unwrap();

    assert!(matches!(
        oreyard.for_friends("plain").unwrap_err(),
        Error::NoMods { .. }
    ));
    let shader = oreyard.refresh_shader("plain", &modrinth).unwrap().unwrap();
    assert_eq!(shader.game, GAME);
    assert!(oreyard.for_friends("plain").unwrap().shader.is_some());
}

/// Against the real Modrinth and Fabric: a real shader with Iris for a Vanilla world.
#[test]
#[ignore = "talks to modrinth.com"]
fn live_modrinth_gives_a_real_shader() {
    let (_temp, oreyard, _dir) = vanilla_server();
    let modrinth = Modrinth::new();
    let page = modrinth.search_shaders("complementary", GAME, 0).unwrap();
    let found = page
        .found
        .iter()
        .find(|f| f.slug == "complementary-reimagined")
        .expect("Complementary Reimagined is found");
    let shader = oreyard
        .set_shader("plain", &found.project_id, &modrinth)
        .unwrap();
    assert!(shader.pack.file_name.ends_with(".zip"));
    let slugs: Vec<&str> = shader.with.iter().map(|a| a.slug.as_str()).collect();
    assert_eq!(slugs, ["iris", "sodium"]);
    assert!(!shader.loader.is_empty());
}

/// A Paper server on the stand-in's Minecraft, called "paper".
fn paper_server() -> (tempfile::TempDir, Oreyard, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let oreyard = Oreyard::at(temp.path());
    let dir = oreyard.create_test_server("paper").unwrap();
    ServerConfig {
        kind: ServerKind::Paper,
        version: GAME.to_string(),
        memory_mb: 2048,
        java: 25,
        title: None,
        backups: Default::default(),
    }
    .save(&dir.join(CONFIG_FILE))
    .unwrap();
    (temp, oreyard, dir)
}

fn files_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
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
fn a_plugin_goes_in_plugins_with_what_it_needs_and_no_fabric_api() {
    let fake = Fake::start();
    let (_temp, oreyard, dir) = paper_server();
    let modrinth = fake.modrinth();
    let change = oreyard
        .add_mod("paper", "chunky", &modrinth, |_, _| {})
        .unwrap();
    assert_eq!(ids(&change.added), ["PLG", "PLIB"]);
    // The Paper one, not the newer Fabric one.
    assert_eq!(change.added[0].version_id, "plg1");
    assert_eq!(change.added[0].needs, ["PLIB"]);
    assert!(change.added[1].needs.is_empty());
    assert_eq!(
        files_in(&dir.join(PLUGINS_DIR)),
        ["plg-plg1.jar", "plib-plib1.jar"]
    );
    assert!(!dir.join(MODS_DIR).exists());
    assert!(oreyard.mod_updates("paper", &modrinth).unwrap().is_empty());

    oreyard.remove_mod("paper", "PLG").unwrap();
    assert!(files_in(&dir.join(PLUGINS_DIR)).is_empty());
    assert!(oreyard.mods("paper").unwrap().is_empty());
}

#[test]
fn a_plugin_without_a_paper_version_says_so() {
    let fake = Fake::start();
    let (_temp, oreyard, _dir) = paper_server();
    let error = oreyard
        .add_mod("paper", "FONLY", &fake.modrinth(), |_, _| {})
        .unwrap_err();
    assert!(
        matches!(
            &error,
            Error::NoModVersion {
                loader: "Paper",
                ..
            }
        ),
        "{error:?}"
    );
    assert_eq!(
        error.to_string(),
        format!("Fabric Only has no Paper version for Minecraft {GAME} yet")
    );
}

#[test]
fn search_finds_plugins_paper_runs_that_friends_need_nothing_for() {
    let fake = Fake::start();
    let page = fake
        .modrinth()
        .search_plugins("", GAME, Some("economy"), 0)
        .unwrap();
    // The stand-in's one result says players need it: left out, whatever the search thought.
    assert!(page.found.is_empty());
    assert_eq!(
        last_facets(&fake),
        [
            vec!["project_type:plugin".to_string()],
            vec![
                "categories:paper".to_string(),
                "categories:spigot".to_string(),
                "categories:bukkit".to_string()
            ],
            vec![format!("versions:{GAME}")],
            vec!["server_side!=unsupported".to_string()],
            vec!["client_side!=required".to_string()],
            vec!["categories!=library".to_string()],
            vec!["categories:economy".to_string()],
        ]
    );
}

/// Against the real Modrinth: a real plugin into a pretend Paper server.
#[test]
#[ignore = "talks to modrinth.com"]
fn live_modrinth_puts_in_a_real_plugin() {
    let (_temp, oreyard, dir) = paper_server();
    let modrinth = Modrinth::new();
    let page = modrinth.search_plugins("chunky", GAME, None, 0).unwrap();
    let chunky = page
        .found
        .iter()
        .find(|f| f.slug == "chunky")
        .expect("Chunky is found");
    let change = oreyard
        .add_mod("paper", &chunky.project_id, &modrinth, |_, _| {})
        .unwrap();
    assert!(!change.added.iter().any(|a| a.project_id == FABRIC_API));
    let files = files_in(&dir.join(PLUGINS_DIR));
    assert_eq!(files.len(), change.added.len(), "{files:?}");
    assert!(
        files.iter().any(|f| f.to_lowercase().contains("chunky")),
        "{files:?}"
    );
}

#[test]
fn a_data_pack_goes_in_the_worlds_own_folder_in_any_world() {
    let fake = Fake::start();
    let (_temp, oreyard, dir) = vanilla_server();
    fs::write(dir.join("server.properties"), "level-name=smp\n").unwrap();
    let modrinth = fake.modrinth();
    let change = oreyard
        .add_to("plain", Shelf::DataPacks, "terralith", &modrinth, |_, _| {})
        .unwrap();
    assert_eq!(ids(&change.added), ["DP"]);
    assert_eq!(change.added[0].version_id, "dp1");
    assert!(
        change.added[0].needs.is_empty(),
        "no Fabric API for data packs"
    );
    assert_eq!(
        files_in(&dir.join("smp").join(DATAPACKS_DIR)),
        ["dp-dp1.zip"]
    );
    assert!(oreyard.mods("plain").unwrap().is_empty());
    assert_eq!(
        ids(&oreyard.list_of("plain", Shelf::DataPacks).unwrap()),
        ["DP"]
    );
    assert!(
        oreyard
            .updates_in("plain", Shelf::DataPacks, &modrinth)
            .unwrap()
            .is_empty()
    );

    oreyard
        .remove_from("plain", Shelf::DataPacks, "DP")
        .unwrap();
    assert!(files_in(&dir.join("smp").join(DATAPACKS_DIR)).is_empty());
    assert!(
        oreyard
            .list_of("plain", Shelf::DataPacks)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn data_packs_and_mods_keep_their_own_lists() {
    let fake = Fake::start();
    let (_temp, oreyard, dir) = fabric_server(true);
    let modrinth = fake.modrinth();
    oreyard
        .add_mod("modded", "BOP", &modrinth, |_, _| {})
        .unwrap();
    oreyard
        .add_to("modded", Shelf::DataPacks, "DP", &modrinth, |_, _| {})
        .unwrap();
    assert!(!ids(&oreyard.mods("modded").unwrap()).contains(&"DP"));
    assert_eq!(
        ids(&oreyard.list_of("modded", Shelf::DataPacks).unwrap()),
        ["DP"]
    );
    assert_eq!(
        files_in(&dir.join("world").join(DATAPACKS_DIR)),
        ["dp-dp1.zip"]
    );
    assert!(
        !files_in(&dir.join(MODS_DIR))
            .iter()
            .any(|f| f.ends_with(".zip"))
    );
}

#[test]
fn a_level_name_that_leaves_the_folder_is_refused() {
    let fake = Fake::start();
    let (_temp, oreyard, dir) = vanilla_server();
    fs::write(dir.join("server.properties"), "level-name=..\n").unwrap();
    let error = oreyard
        .add_to("plain", Shelf::DataPacks, "DP", &fake.modrinth(), |_, _| {})
        .unwrap_err();
    assert!(matches!(error, Error::BadLevelName { .. }), "{error:?}");
}

#[test]
fn a_resource_pack_is_offered_through_server_properties() {
    let fake = Fake::start();
    let (_temp, oreyard, dir) = vanilla_server();
    fs::write(dir.join("server.properties"), "motd=hi\n").unwrap();
    let modrinth = fake.modrinth();
    let pack = oreyard
        .set_resource_pack("plain", "low-on-fire", &modrinth)
        .unwrap();
    assert_eq!(pack.pack.version_id, "rp1");
    assert_eq!(pack.game, GAME);
    let url = format!("{}/files/rp-rp1.zip", fake.base);
    assert_eq!(oreyard.server_property("plain", "resource-pack"), Some(url));
    assert_eq!(
        oreyard
            .server_property("plain", "resource-pack-sha1")
            .as_deref(),
        Some("0123456789abcdef0123456789abcdef01234567")
    );
    assert_eq!(
        oreyard.server_property("plain", "motd").as_deref(),
        Some("hi")
    );
    assert_eq!(
        oreyard
            .server_property("plain", "resource-pack-id")
            .as_deref(),
        Some("01234567-89ab-5def-8123-456789abcdef")
    );
    assert_eq!(oreyard.resource_pack("plain").unwrap(), Some(pack));
    // Nothing is downloaded into the server.
    assert!(!dir.join(INCOMING_DIR).exists());

    oreyard.remove_resource_pack("plain").unwrap();
    assert_eq!(
        oreyard.server_property("plain", "resource-pack").as_deref(),
        Some("")
    );
    assert_eq!(
        oreyard
            .server_property("plain", "resource-pack-sha1")
            .as_deref(),
        Some("")
    );
    assert_eq!(oreyard.resource_pack("plain").unwrap(), None);
}

#[test]
fn a_pack_set_by_hand_since_is_left_alone() {
    let fake = Fake::start();
    let (_temp, oreyard, _dir) = vanilla_server();
    oreyard
        .set_resource_pack("plain", "RP", &fake.modrinth())
        .unwrap();
    oreyard
        .set_server_property("plain", "resource-pack", "https://example.com/mine.zip")
        .unwrap();
    oreyard.remove_resource_pack("plain").unwrap();
    assert_eq!(
        oreyard.server_property("plain", "resource-pack").as_deref(),
        Some("https://example.com/mine.zip")
    );
}

#[test]
fn a_resource_pack_that_needs_mods_is_refused() {
    let fake = Fake::start();
    let (_temp, oreyard, _dir) = vanilla_server();
    let error = oreyard
        .set_resource_pack("plain", "RPM", &fake.modrinth())
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "Fresh Moves needs mods in players' Minecraft, so it can't be the world's resource pack"
    );
    assert_eq!(oreyard.server_property("plain", "resource-pack"), None);
}

#[test]
fn search_finds_data_packs_and_plain_resource_packs() {
    let fake = Fake::start();
    let modrinth = fake.modrinth();
    modrinth.search_datapacks("", GAME, 0).unwrap();
    assert_eq!(
        last_facets(&fake)[0..2],
        [
            vec!["project_type:datapack".to_string()],
            vec![format!("versions:{GAME}")],
        ]
    );
    modrinth.search_resource_packs("", GAME, 0).unwrap();
    assert_eq!(
        last_facets(&fake),
        [
            vec!["project_type:resourcepack".to_string()],
            vec![format!("versions:{GAME}")],
            vec!["categories!=modded".to_string()],
        ]
    );
}

/// Against the real Modrinth: a real data pack and resource pack for a pretend world.
#[test]
#[ignore = "talks to modrinth.com"]
fn live_modrinth_gives_a_real_data_pack_and_resource_pack() {
    let (_temp, oreyard, dir) = vanilla_server();
    let modrinth = Modrinth::new();
    let found = modrinth.search_datapacks("terralith", GAME, 0).unwrap();
    assert!(found.found.iter().any(|f| f.slug == "terralith"));
    oreyard
        .add_to("plain", Shelf::DataPacks, "terralith", &modrinth, |_, _| {})
        .unwrap();
    let files = files_in(&dir.join("world").join(DATAPACKS_DIR));
    assert!(
        files
            .iter()
            .any(|f| f.starts_with("Terralith") && f.ends_with(".zip")),
        "{files:?}"
    );
    let pack = oreyard
        .set_resource_pack("plain", "low-on-fire", &modrinth)
        .unwrap();
    assert!(pack.pack.url.starts_with("https://cdn.modrinth.com/"));
    assert_eq!(pack.pack.sha1.len(), 40);
}

#[test]
fn resource_packs_made_for_mods_are_left_out_of_search() {
    let fake = Fake::start();
    let page = fake.modrinth().search_resource_packs("", GAME, 0).unwrap();
    let ids: Vec<&str> = page.found.iter().map(|f| f.project_id.as_str()).collect();
    assert_eq!(ids, ["RP"]);
    let asked = fake.state.lock().unwrap().asked.clone();
    assert!(
        asked.iter().any(|a| a.starts_with("/v2/versions?ids=")),
        "{asked:?}"
    );
}

#[test]
fn a_resource_pack_made_for_mods_is_refused() {
    let fake = Fake::start();
    let (_temp, oreyard, _dir) = vanilla_server();
    let error = oreyard
        .set_resource_pack("plain", "fresh-looks", &fake.modrinth())
        .unwrap_err();
    assert!(matches!(error, Error::PackNeedsMods { .. }), "{error:?}");
    assert_eq!(oreyard.server_property("plain", "resource-pack"), None);
}

/// Against the real Modrinth: Fresh Animations is left out, and refused when asked for.
#[test]
#[ignore = "talks to modrinth.com"]
fn live_modrinth_leaves_out_packs_made_for_mods() {
    let modrinth = Modrinth::new();
    let page = modrinth.search_resource_packs("", GAME, 0).unwrap();
    let slugs: Vec<&str> = page.found.iter().map(|f| f.slug.as_str()).collect();
    assert!(!slugs.contains(&"fresh-animations"), "{slugs:?}");
    assert!(slugs.contains(&"low-on-fire"), "{slugs:?}");
    let (_temp, oreyard, _dir) = vanilla_server();
    let error = oreyard
        .set_resource_pack("plain", "fresh-animations", &modrinth)
        .unwrap_err();
    assert!(matches!(error, Error::PackNeedsMods { .. }), "{error:?}");
}
