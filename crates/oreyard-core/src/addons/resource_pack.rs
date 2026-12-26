//! A world's resource pack: textures, sounds and fonts that Minecraft offers each player when
//! they join ("This server recommends a custom resource pack"), and downloads by itself. So
//! nobody installs anything and nothing is hosted: `server.properties` names the pack's address
//! on Modrinth and its SHA-1 (Minecraft checks the download against it). Players can say no.
//!
//! The server only reads `server.properties` when it starts, so picking one is refused while it
//! runs, like a mod.
//!
//! Some packs only work with mods in players' Minecraft (OptiFine and the mods that copy it:
//! Entity Model Features for Fresh Animations, custom skies), and Modrinth doesn't say so.
//! Their files do: Oreyard reads a pack's list of files (only the end of the `.zip`, where the
//! list is) and leaves out packs made mostly for those mods.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use super::*;

/// Modrinth's loader for resource packs that plain Minecraft opens.
const RESOURCE_LOADER: &str = "minecraft";
const PACK_KEY: &str = "resource-pack";
const SHA1_KEY: &str = "resource-pack-sha1";
/// Minecraft keeps downloaded packs by this id, so a new pack needs a new one.
const ID_KEY: &str = "resource-pack-id";

/// Folders only mods read, anywhere in a pack's `assets/`.
const MOD_FOLDERS: [&str; 7] = [
    "/optifine/",
    "/mcpatcher/",
    "/emf/",
    "/etf/",
    "/polytone/",
    "/fabricskyboxes/",
    "/nostalgic_tweaks/",
];
/// A pack with at least this share of its files in those folders is made for mods…
const MOD_SHARE: f64 = 0.4;
/// …unless it still changes this many of Minecraft's own files (a big texture pack with
/// extras for OptiFine works without it).
const STILL_PLAIN: usize = 1000;
/// The end of a `.zip` read first: its last record, and the comment that may follow it.
const ZIP_TAIL: u64 = 22 + 65_535;
/// A pack's list of files is read only up to this size.
const MAX_LIST: u64 = 8 << 20;

/// What was found out about each pack file (by its address), while Oreyard runs.
static CHECKED: LazyLock<Mutex<HashMap<String, bool>>> = LazyLock::new(Default::default);

/// A world's resource pack, as it's kept in `oreyard-addons.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourcePack {
    /// The pack: its `url` and `sha1` are what `server.properties` holds.
    pub pack: Addon,
    /// The Minecraft version it was picked for.
    pub game: String,
}

impl Modrinth {
    /// Resource packs for Minecraft `version`, best match first. Packs made for mods (they
    /// show nothing in plain Minecraft) are left out.
    pub fn search_resource_packs(
        &self,
        query: &str,
        version: &str,
        offset: u32,
    ) -> Result<SearchPage> {
        let facets = serde_json::json!([
            ["project_type:resourcepack"],
            [format!("versions:{version}")],
            ["categories!=modded"],
        ]);
        let (hits, total) = self.search_hits(query, &facets, offset)?;
        // Each result's newest version: which file to look into. (The one Oreyard would pick
        // is looked into again before it's used.)
        let ids: Vec<String> = (hits.iter())
            .map(|(_, version)| version.clone())
            .filter(|id| is_plain_id(id))
            .collect();
        let files: HashMap<String, (String, u64)> = self
            .versions(&ids)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|version| {
                let file = (version.files.iter().find(|f| f.primary))
                    .or(version.files.first())
                    .filter(|f| is_trusted(f, ".zip"))?;
                Some((version.id, (file.url.clone(), file.size)))
            })
            .collect();
        let for_mods: Vec<bool> = std::thread::scope(|scope| {
            let looks: Vec<_> = (hits.iter())
                .map(|(_, version)| {
                    let file = files.get(version);
                    scope.spawn(move || {
                        file.is_some_and(|(url, size)| self.made_for_mods(url, *size))
                    })
                })
                .collect();
            looks
                .into_iter()
                .map(|look| look.join().unwrap_or(false))
                .collect()
        });
        let found = (hits.into_iter().zip(for_mods))
            .filter(|(_, for_mods)| !for_mods)
            .map(|((found, _), _)| found)
            .collect();
        Ok(SearchPage { found, total })
    }

    /// Whether the pack at `url` (`size` bytes) is made for mods, from its list of files. A
    /// pack whose list can't be read counts as fine: Minecraft itself checks it on joining.
    fn made_for_mods(&self, url: &str, size: u64) -> bool {
        if let Some(known) = CHECKED.lock().ok().and_then(|c| c.get(url).copied()) {
            return known;
        }
        let Ok(Some(names)) = self.file_names(url, size) else {
            return false;
        };
        let for_mods = made_for_mods(&names);
        if let Ok(mut checked) = CHECKED.lock() {
            checked.insert(url.to_string(), for_mods);
        }
        for_mods
    }

    /// The names in a `.zip` on the web, from its central directory (read with two requests
    /// for parts of the file). `None` for a zip this doesn't read (zip64, or not a zip).
    fn file_names(&self, url: &str, size: u64) -> Result<Option<Vec<String>>> {
        if size < 22 {
            return Ok(None);
        }
        let start = size.saturating_sub(ZIP_TAIL);
        let tail = self.catalog.get_range(url, start, size - 1)?;
        let Some(end) = tail.windows(4).rposition(|w| w == b"PK\x05\x06") else {
            return Ok(None);
        };
        let Some(record) = tail.get(end..end + 22) else {
            return Ok(None);
        };
        let read_u32 = |at: usize| u32::from_le_bytes(record[at..at + 4].try_into().unwrap());
        let (list_size, list_at) = (u64::from(read_u32(12)), u64::from(read_u32(16)));
        if list_at == u64::from(u32::MAX) || list_size > MAX_LIST || list_at + list_size > size {
            return Ok(None);
        }
        let list = match list_size {
            0 => Vec::new(),
            n => self.catalog.get_range(url, list_at, list_at + n - 1)?,
        };
        let mut names = Vec::new();
        let mut at = 0;
        while list.get(at..at + 4) == Some(b"PK\x01\x02") {
            let Some(head) = list.get(at..at + 46) else {
                break;
            };
            let read_u16 =
                |from: usize| usize::from(u16::from_le_bytes([head[from], head[from + 1]]));
            let (name, extra, comment) = (read_u16(28), read_u16(30), read_u16(32));
            let Some(bytes) = list.get(at + 46..at + 46 + name) else {
                break;
            };
            names.push(String::from_utf8_lossy(bytes).into_owned());
            at += 46 + name + extra + comment;
        }
        Ok(Some(names))
    }

    /// The resource pack `project` (an id or a slug) for Minecraft `game`.
    fn resource_pack(&self, project: &str, game: &str) -> Result<ResourcePack> {
        let version = self
            .best_version_for(project, game, &[RESOURCE_LOADER])?
            .ok_or_else(|| Error::NoModVersion {
                title: self.title_of(project),
                loader: "resource pack",
                version: game.to_string(),
            })?;
        if (version.dependencies.iter()).any(|d| d.dependency_type == "required") {
            return Err(Error::PackNeedsMods {
                title: self.title_of(&version.project_id),
            });
        }
        let pack = self.players_file(&version, ".zip")?;
        // Minecraft checks the download by its SHA-1: without one, a pack can't be offered.
        if pack.sha1.is_empty() {
            return Err(Error::BadModFile { name: pack.title });
        }
        if self.made_for_mods(&pack.url, pack.size) {
            return Err(Error::PackNeedsMods { title: pack.title });
        }
        Ok(ResourcePack {
            pack,
            game: game.to_string(),
        })
    }
}

impl Oreyard {
    /// The world's resource pack, if one is picked.
    pub fn resource_pack(&self, name: &str) -> Result<Option<ResourcePack>> {
        self.server(name)?;
        Ok(read_list(&self.server_dir(name))?.resource_pack)
    }

    /// Makes `project` (its id or slug) the pack the world offers, in place of the one before
    /// (also one set in `server.properties` by hand). Refused while the server runs.
    pub fn set_resource_pack(
        &self,
        name: &str,
        project: &str,
        modrinth: &Modrinth,
    ) -> Result<ResourcePack> {
        let server = self.server(name)?;
        let dir = self.server_dir(name);
        let _lock = Lock::claim(&dir, name)?;
        let picked = modrinth.resource_pack(project, &server.config.version)?;
        self.set_server_property(name, PACK_KEY, &picked.pack.url)?;
        self.set_server_property(name, SHA1_KEY, &picked.pack.sha1)?;
        self.set_server_property(name, ID_KEY, &pack_id(&picked.pack.sha1))?;
        let mut list = read_list(&dir)?;
        list.resource_pack = Some(picked.clone());
        write_list(&dir, &list)?;
        Ok(picked)
    }

    /// Stops offering the world's resource pack. Returns the one it was. `server.properties`
    /// is only cleared while it still names that pack. Refused while the server runs.
    pub fn remove_resource_pack(&self, name: &str) -> Result<Option<ResourcePack>> {
        self.server(name)?;
        let dir = self.server_dir(name);
        let _lock = Lock::claim(&dir, name)?;
        let mut list = read_list(&dir)?;
        let Some(gone) = list.resource_pack.take() else {
            return Ok(None);
        };
        if self.server_property(name, PACK_KEY).as_deref() == Some(gone.pack.url.as_str()) {
            self.set_server_property(name, PACK_KEY, "")?;
            self.set_server_property(name, SHA1_KEY, "")?;
            self.set_server_property(name, ID_KEY, "")?;
        }
        write_list(&dir, &list)?;
        Ok(Some(gone))
    }
}

/// Whether a pack with these files is made for mods: most of what it has is for them, and it
/// changes little of Minecraft's own.
pub(crate) fn made_for_mods(names: &[String]) -> bool {
    let files: Vec<&String> = (names.iter())
        .filter(|name| !name.ends_with('/') && name.contains("assets/"))
        .collect();
    let for_mods = (files.iter())
        .filter(|name| {
            let name = format!("/{name}");
            MOD_FOLDERS.iter().any(|folder| name.contains(folder))
        })
        .count();
    let plain = files.len() - for_mods;
    !files.is_empty() && for_mods as f64 / files.len() as f64 >= MOD_SHARE && plain < STILL_PLAIN
}

/// The pack's id for `resource-pack-id`: a UUID made from its SHA-1 (40 hex digits), so each
/// version of a pack has its own, marked as a name-based UUID (version 5, as Minecraft's own
/// would be version 3).
fn pack_id(sha1: &str) -> String {
    let hex = sha1.to_ascii_lowercase();
    let variant = ["8", "9", "a", "b"][usize::from_str_radix(&hex[16..17], 16).unwrap_or(0) % 4];
    format!(
        "{}-{}-5{}-{variant}{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[13..16],
        &hex[17..20],
        &hex[20..32]
    )
}

#[cfg(test)]
mod tests {
    use super::made_for_mods;

    fn names(for_mods: usize, plain: usize) -> Vec<String> {
        let mut names = vec!["pack.mcmeta".to_string(), "assets/minecraft/".to_string()];
        names.extend((0..for_mods).map(|n| format!("assets/minecraft/optifine/cem/m{n}.jem")));
        names.extend((0..plain).map(|n| format!("assets/minecraft/textures/block/b{n}.png")));
        names
    }

    #[test]
    fn packs_made_mostly_for_mods_are_known() {
        // Fresh Animations, 26.1: 309 of 595 files for Entity Model Features.
        assert!(made_for_mods(&names(309, 286)));
        // Dramatic Skys: 37 of 79, OptiFine's skies.
        assert!(made_for_mods(&names(37, 42)));
        // Faithful 32x: OptiFine extras, but most of it is plain textures.
        assert!(!made_for_mods(&names(897, 4166)));
        // Patrix 32x: mostly OptiFine, but still 8,852 of Minecraft's own files.
        assert!(!made_for_mods(&names(26_858, 8_852)));
        assert!(!made_for_mods(&names(0, 14)));
        assert!(!made_for_mods(&[]));
        // Etf/emf folders anywhere under assets, in any namespace.
        let emf = vec![
            "assets/minecraft/emf/cem/a.jem".to_string(),
            "assets/x/etf/b.png".to_string(),
        ];
        assert!(made_for_mods(&emf));
    }

    #[test]
    fn a_packs_id_is_a_uuid_from_its_sha1() {
        assert_eq!(
            super::pack_id("96932a034fff4cd0cad08ba12db730450c4772da"),
            "96932a03-4fff-5cd0-8ad0-8ba12db73045"
        );
    }
}
