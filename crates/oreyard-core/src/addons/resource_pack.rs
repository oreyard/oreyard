//! A world's resource pack: textures, sounds and fonts that Minecraft offers each player when
//! they join ("This server recommends a custom resource pack"), and downloads by itself. So
//! nobody installs anything and nothing is hosted: `server.properties` names the pack's address
//! on Modrinth and its SHA-1 (Minecraft checks the download against it). Players can say no.
//!
//! The server only reads `server.properties` when it starts, so picking one is refused while it
//! runs, like a mod.

use super::*;

/// Modrinth's loader for resource packs that plain Minecraft opens.
const RESOURCE_LOADER: &str = "minecraft";
const PACK_KEY: &str = "resource-pack";
const SHA1_KEY: &str = "resource-pack-sha1";
/// Minecraft keeps downloaded packs by this id, so a new pack needs a new one.
const ID_KEY: &str = "resource-pack-id";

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
        self.search_with(query, &facets, offset)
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
    #[test]
    fn a_packs_id_is_a_uuid_from_its_sha1() {
        assert_eq!(
            super::pack_id("96932a034fff4cd0cad08ba12db730450c4772da"),
            "96932a03-4fff-5cd0-8ad0-8ba12db73045"
        );
    }
}
