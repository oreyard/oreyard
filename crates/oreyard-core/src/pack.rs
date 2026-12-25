//! The friends' pack: a `.mrpack` file (Modrinth's modpack format) with a Fabric world's
//! Minecraft version, its Fabric Loader and the mods friends need in their own Minecraft. They
//! open it in the Modrinth App or Prism Launcher, which download everything from Modrinth
//! themselves: the file only says where each mod comes from, so it's a few kilobytes.

use std::collections::HashSet;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use serde_json::json;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::Oreyard;
use crate::addons::{Addon, Modrinth, Side};
use crate::error::{Error, Result};
use crate::{fabric, platform};

/// What a friends' pack file ends in.
pub const PACK_EXTENSION: &str = "mrpack";
/// The list inside a pack.
const INDEX_FILE: &str = "modrinth.index.json";

/// A friends' pack that was saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FriendsPack {
    /// How many mods are in it.
    pub mods: usize,
}

impl Oreyard {
    /// The mods friends need in their own Minecraft: every mod that runs there, and whatever
    /// those need (even a library that says it's optional). Mods only for the server are left
    /// out. In the order they went in.
    pub fn friends_mods(&self, name: &str) -> Result<Vec<Addon>> {
        self.fabric_world(name)?;
        Ok(mods_for_friends(&self.mods(name)?))
    }

    /// The version of Fabric Loader a Fabric world runs, e.g. "0.20.1".
    pub fn fabric_loader(&self, name: &str) -> Result<String> {
        let (dir, _) = self.fabric_world(name)?;
        fabric::loader(&dir)
    }

    /// Writes the friends' pack to `file` (it should end in `.mrpack`). `modrinth` is only
    /// asked for the SHA-1 of mods put in before Oreyard kept it.
    pub fn save_friends_pack(
        &self,
        name: &str,
        modrinth: &Modrinth,
        file: &Path,
    ) -> Result<FriendsPack> {
        let (dir, game) = self.fabric_world(name)?;
        let loader = fabric::loader(&dir)?;
        let server = self.server(name)?;
        let mods = mods_for_friends(&self.mods(name)?);
        let needed: HashSet<&str> = mods
            .iter()
            .flat_map(|addon| addon.needs.iter().map(String::as_str))
            .collect();
        let mut files = Vec::new();
        for addon in &mods {
            let sha1 = match addon.sha1.is_empty() {
                false => addon.sha1.clone(),
                true => modrinth
                    .sha1_of(&addon.version_id, &addon.file_name)?
                    .ok_or_else(|| Error::BadModFile {
                        name: addon.title.clone(),
                    })?,
            };
            let client = match addon.client {
                Side::Required => "required",
                _ if needed.contains(addon.project_id.as_str()) => "required",
                _ => "optional",
            };
            let server = match addon.server {
                Side::Required => "required",
                Side::Unsupported => "unsupported",
                Side::Optional | Side::Unknown => "optional",
            };
            files.push(json!({
                "path": format!("mods/{}", addon.file_name),
                "hashes": {"sha1": sha1, "sha512": addon.sha512},
                "env": {"client": client, "server": server},
                "downloads": [addon.url],
                "fileSize": addon.size,
            }));
        }
        let index = json!({
            "formatVersion": 1,
            "game": "minecraft",
            "versionId": chrono::Local::now().format("%Y.%m.%d").to_string(),
            "name": server.title(),
            "files": files,
            "dependencies": {"minecraft": game, "fabric-loader": loader},
        });
        let text = serde_json::to_string_pretty(&index).expect("a pack's list is always JSON");
        write_pack(file, &text)?;
        Ok(FriendsPack { mods: mods.len() })
    }
}

/// The mods that go in the friends' pack, out of a world's list (see [`Oreyard::friends_mods`]).
pub fn mods_for_friends(mods: &[Addon]) -> Vec<Addon> {
    let mut wanted: HashSet<&str> = mods
        .iter()
        .filter(|addon| addon.client != Side::Unsupported)
        .map(|addon| addon.project_id.as_str())
        .collect();
    // Whatever a wanted mod needs is wanted too, and so on.
    loop {
        let more: Vec<&str> = mods
            .iter()
            .filter(|addon| wanted.contains(addon.project_id.as_str()))
            .flat_map(|addon| addon.needs.iter().map(String::as_str))
            .filter(|need| !wanted.contains(need))
            .filter(|need| mods.iter().any(|addon| addon.project_id == *need))
            .collect();
        if more.is_empty() {
            break;
        }
        wanted.extend(more);
    }
    mods.iter()
        .filter(|addon| wanted.contains(addon.project_id.as_str()))
        .cloned()
        .collect()
}

/// Writes the pack next to `file` first, then puts it in place: a pack that fails halfway
/// never looks finished.
fn write_pack(file: &Path, index: &str) -> Result<()> {
    let part = file.with_extension(format!("{PACK_EXTENSION}.part"));
    let write = || -> std::io::Result<()> {
        let mut zip = ZipWriter::new(BufWriter::new(File::create(&part)?));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file(INDEX_FILE, options)?;
        zip.write_all(index.as_bytes())?;
        zip.finish()?.flush()
    };
    write().map_err(|source| Error::Write {
        path: part.clone(),
        source,
    })?;
    platform::rename(&part, file).map_err(|source| Error::Write {
        path: file.to_path_buf(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::Read;

    use serde_json::Value;

    use super::*;
    use crate::addons::{ADDONS_FILE, FABRIC_API};
    use crate::server::{ServerConfig, ServerKind};
    use crate::{CONFIG_FILE, FABRIC_DIR};

    fn addon(id: &str, client: Side, server: Side, needs: &[&str]) -> Addon {
        Addon {
            project_id: id.to_string(),
            slug: id.to_lowercase(),
            title: format!("Mod {id}"),
            description: String::new(),
            icon_url: None,
            version_id: format!("{id}v1"),
            version_number: "1.0".to_string(),
            file_name: format!("{id}.jar"),
            url: format!("https://cdn.modrinth.com/data/{id}/{id}.jar"),
            sha512: "b".repeat(128),
            sha1: "c".repeat(40),
            size: 42,
            client,
            server,
            picked: true,
            needs: needs.iter().map(|n| n.to_string()).collect(),
        }
    }

    /// Biomes (both sides) needing a library that says it's optional for players, Lithium
    /// (optional both sides), an admin mod only for the server, and a minimap only for players.
    fn world_mods() -> Vec<Addon> {
        vec![
            addon("BOP", Side::Required, Side::Required, &["LIB", FABRIC_API]),
            addon("LIB", Side::Optional, Side::Required, &[FABRIC_API]),
            addon(FABRIC_API, Side::Optional, Side::Optional, &[]),
            addon("LITHIUM", Side::Optional, Side::Optional, &[FABRIC_API]),
            addon("ADMIN", Side::Unsupported, Side::Required, &["SRVLIB"]),
            addon("SRVLIB", Side::Unsupported, Side::Required, &[]),
            addon("MAP", Side::Required, Side::Unsupported, &[]),
        ]
    }

    #[test]
    fn friends_get_every_mod_that_runs_in_their_minecraft() {
        let ids: Vec<String> = mods_for_friends(&world_mods())
            .into_iter()
            .map(|addon| addon.project_id)
            .collect();
        assert_eq!(ids, ["BOP", "LIB", FABRIC_API, "LITHIUM", "MAP"]);
    }

    #[test]
    fn a_server_mod_another_player_mod_needs_goes_in_too() {
        let mods = vec![
            addon("A", Side::Required, Side::Required, &["S"]),
            addon("S", Side::Unsupported, Side::Required, &[]),
        ];
        assert_eq!(mods_for_friends(&mods).len(), 2);
    }

    fn fabric_world(mods: &[Addon], loader: bool) -> (tempfile::TempDir, Oreyard) {
        let temp = tempfile::tempdir().unwrap();
        let oreyard = Oreyard::at(temp.path());
        let dir = oreyard.create_test_server("modded").unwrap();
        ServerConfig {
            kind: ServerKind::Fabric,
            version: "26.3".to_string(),
            memory_mb: 2048,
            java: 25,
            title: Some("Riya & friends".to_string()),
            backups: Default::default(),
        }
        .save(&dir.join(CONFIG_FILE))
        .unwrap();
        fs::write(dir.join(ADDONS_FILE), json!({ "mods": mods }).to_string()).unwrap();
        if loader {
            fs::create_dir_all(dir.join(FABRIC_DIR)).unwrap();
            let launch = json!({
                "loader": "0.20.1", "main_class": "x", "jvm_args": [], "libraries": [],
            });
            fs::write(dir.join(FABRIC_DIR).join("launch.json"), launch.to_string()).unwrap();
        }
        (temp, oreyard)
    }

    fn read_index(file: &Path) -> Value {
        let mut zip = zip::ZipArchive::new(File::open(file).unwrap()).unwrap();
        assert_eq!(zip.len(), 1);
        let mut text = String::new();
        zip.by_name(INDEX_FILE)
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        serde_json::from_str(&text).unwrap()
    }

    #[test]
    fn the_pack_lists_minecraft_fabric_and_the_mods() {
        let (temp, oreyard) = fabric_world(&world_mods(), true);
        let file = temp.path().join("Riya.mrpack");
        let pack = oreyard
            .save_friends_pack("modded", &Modrinth::at("http://127.0.0.1:9"), &file)
            .unwrap();
        assert_eq!(pack.mods, 5);
        assert!(!temp.path().join("Riya.mrpack.part").exists());
        let index = read_index(&file);
        assert_eq!(index["formatVersion"], 1);
        assert_eq!(index["game"], "minecraft");
        assert_eq!(index["name"], "Riya & friends");
        assert_eq!(index["dependencies"]["minecraft"], "26.3");
        assert_eq!(index["dependencies"]["fabric-loader"], "0.20.1");
        let files = index["files"].as_array().unwrap();
        assert_eq!(files.len(), 5);
        let bop = &files[0];
        assert_eq!(bop["path"], "mods/BOP.jar");
        assert_eq!(bop["hashes"]["sha1"], "c".repeat(40));
        assert_eq!(bop["hashes"]["sha512"], "b".repeat(128));
        assert_eq!(
            bop["downloads"][0],
            "https://cdn.modrinth.com/data/BOP/BOP.jar"
        );
        assert_eq!(bop["fileSize"], 42);
        let env = |id: &str| {
            let file = files
                .iter()
                .find(|f| f["path"] == format!("mods/{id}.jar"))
                .unwrap();
            (
                file["env"]["client"].as_str().unwrap().to_string(),
                file["env"]["server"].as_str().unwrap().to_string(),
            )
        };
        // Needed by Biomes, so required, though it says optional.
        assert_eq!(env("LIB"), ("required".into(), "required".into()));
        assert_eq!(env("LITHIUM"), ("optional".into(), "optional".into()));
        assert_eq!(env("MAP"), ("required".into(), "unsupported".into()));
    }

    #[test]
    fn only_fabric_worlds_have_a_pack() {
        let temp = tempfile::tempdir().unwrap();
        let oreyard = Oreyard::at(temp.path());
        oreyard.create_test_server("plain").unwrap();
        let file = temp.path().join("x.mrpack");
        let error = oreyard
            .save_friends_pack("plain", &Modrinth::at("http://127.0.0.1:9"), &file)
            .unwrap_err();
        assert!(matches!(error, Error::NoMods { .. }), "{error:?}");
        assert!(!file.exists());
    }

    #[test]
    fn without_fabric_put_in_there_is_no_pack() {
        let (temp, oreyard) = fabric_world(&world_mods(), false);
        let file = temp.path().join("x.mrpack");
        let error = oreyard
            .save_friends_pack("modded", &Modrinth::at("http://127.0.0.1:9"), &file)
            .unwrap_err();
        assert!(matches!(error, Error::NoFabricLaunch { .. }), "{error:?}");
        assert!(!file.exists());
    }

    #[test]
    fn a_mod_from_before_sha1_was_kept_asks_modrinth() {
        let mut mods = world_mods();
        mods[0].sha1.clear();
        let (temp, oreyard) = fabric_world(&mods, true);
        let file = temp.path().join("x.mrpack");
        // Nobody answers there: the pack isn't made, rather than made wrong.
        assert!(
            oreyard
                .save_friends_pack("modded", &Modrinth::at("http://127.0.0.1:9"), &file)
                .is_err()
        );
        assert!(!file.exists());
    }
}
