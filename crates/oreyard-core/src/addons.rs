//! Mods from Modrinth for Fabric worlds, and plugins for Paper worlds: finding them, putting them
//! in with what they need, updating them and taking them out again. Plugins work the same way as
//! mods (the same list, the same functions), into `plugins/` instead of `mods/`.
//!
//! What Oreyard put in is listed in `oreyard-addons.json` in the server's folder. Files someone
//! put in `mods/` or `plugins/` by hand are left alone. Every change is refused while the server runs (Java
//! holds the files open, and a mod only loads when the server starts), and the world is backed
//! up first, so a mod that breaks it can be undone with Restore.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use chrono::{DateTime, FixedOffset};
use serde::{Deserialize, Serialize};

use crate::Oreyard;
use crate::backup::Backup;
use crate::catalog::{Catalog, Checksum};
use crate::error::{Error, Result};
use crate::platform;
use crate::run::Lock;
use crate::server::ServerKind;

/// The list of what Oreyard put in, in the server's folder.
pub const ADDONS_FILE: &str = "oreyard-addons.json";
/// Where Fabric looks for mods, in the server's folder.
pub const MODS_DIR: &str = "mods";
/// Where Paper looks for plugins, in the server's folder.
pub const PLUGINS_DIR: &str = "plugins";
/// Fabric API's project on Modrinth. Almost every Fabric mod needs it, and some forget to say
/// so: Oreyard puts it in with the first mod.
pub const FABRIC_API: &str = "P7dR8mSH";

/// New files are downloaded here first, and moved into `mods/` once every one of them is in
/// and checked. So a download that fails halfway never leaves half a set of mods behind.
const INCOMING_DIR: &str = ".oreyard-incoming";
const MODRINTH_API: &str = "https://api.modrinth.com/v2";
const LOADER: &str = "fabric";

/// What a world takes from Modrinth: Fabric mods, or Paper plugins. Vanilla takes neither.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flavor {
    Mods,
    Plugins,
}

impl Flavor {
    pub fn of(kind: ServerKind) -> Option<Flavor> {
        match kind {
            ServerKind::Fabric => Some(Flavor::Mods),
            ServerKind::Paper => Some(Flavor::Plugins),
            ServerKind::Vanilla => None,
        }
    }

    /// The folder in the server they go in.
    pub fn dir(self) -> &'static str {
        match self {
            Flavor::Mods => MODS_DIR,
            Flavor::Plugins => PLUGINS_DIR,
        }
    }

    /// Modrinth's loaders whose files work here. Paper runs Spigot's and Bukkit's plugins too.
    fn loaders(self) -> &'static [&'static str] {
        match self {
            Flavor::Mods => &[LOADER],
            Flavor::Plugins => &["paper", "spigot", "bukkit"],
        }
    }

    /// Its name in "has no … version".
    fn loader_name(self) -> &'static str {
        match self {
            Flavor::Mods => "Fabric",
            Flavor::Plugins => "Paper",
        }
    }

    /// What goes in with the first one: Fabric API for mods.
    fn comes_first(self) -> Option<&'static str> {
        match self {
            Flavor::Mods => Some(FABRIC_API),
            Flavor::Plugins => None,
        }
    }
}
/// Mods per page of search results.
pub const PAGE_SIZE: u32 = 20;
/// Mod pictures are kept here, in Oreyard's folder.
const ICONS_DIR: &str = "mod-icons";
/// A mod's picture is at most this big.
const MAX_ICON_BYTES: u64 = 1024 * 1024;

/// Whether a mod is needed on one side: in the server, or in each player's Minecraft.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Required,
    Optional,
    /// Doesn't run there.
    Unsupported,
    /// Modrinth said something Oreyard doesn't know yet.
    #[serde(other)]
    Unknown,
}

/// One mod in the search results.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Found {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    pub icon_url: Option<String>,
    #[serde(default)]
    pub downloads: u64,
    #[serde(rename = "client_side")]
    pub client: Side,
    #[serde(rename = "server_side")]
    pub server: Side,
}

/// One page of search results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchPage {
    pub found: Vec<Found>,
    /// How many mods match, on all pages together.
    pub total: u32,
}

/// A mod Oreyard put in, as it's kept in `oreyard-addons.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Addon {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    /// What the mod does, in its own words (one line). Empty in lists from before it was kept.
    #[serde(default)]
    pub description: String,
    pub icon_url: Option<String>,
    pub version_id: String,
    /// The mod's own name for its version, e.g. "0.7.4+26.3".
    pub version_number: String,
    pub file_name: String,
    /// Where the file comes from: the friends' pack downloads it from here too.
    pub url: String,
    pub sha512: String,
    /// Its SHA-1 too: a modpack file lists both. Empty in lists from before it was kept.
    #[serde(default)]
    pub sha1: String,
    pub size: u64,
    pub client: Side,
    pub server: Side,
    /// Picked by the owner. If not, it's here because another mod needs it, and it goes when
    /// nothing needs it any more.
    pub picked: bool,
    /// The projects this mod needs.
    #[serde(default)]
    pub needs: Vec<String>,
}

impl Addon {
    /// Whether its file goes in the server's `mods/`. A mod only for players' Minecraft (a
    /// minimap, say) is kept on the list, for the friends' pack, but not put in the server.
    pub fn on_server(&self) -> bool {
        self.server != Side::Unsupported
    }

    /// Whether `project` (an id or a slug, like "biomes-o-plenty") is this mod.
    pub fn is(&self, project: &str) -> bool {
        self.project_id == project || self.slug == project
    }
}

/// What a change did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModChange {
    pub added: Vec<Addon>,
    /// Updated mods, as they are now.
    pub updated: Vec<Addon>,
    pub removed: Vec<Addon>,
    /// The backup made first (none when the newest backup already holds the world as it is,
    /// or there's no world yet).
    pub backup: Option<Backup>,
}

/// A newer version of a mod that's in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModUpdate {
    pub project_id: String,
    pub title: String,
    pub from: String,
    pub to: String,
}

/// Talks to Modrinth (modrinth.com), where the mods come from. Free, and needs no key.
pub struct Modrinth {
    catalog: Catalog,
    api: String,
    /// Fabric's list of versions, for the Fabric Loader a shader's players need.
    fabric_meta: String,
}

impl Default for Modrinth {
    fn default() -> Self {
        Modrinth::new()
    }
}

impl Modrinth {
    pub fn new() -> Modrinth {
        Modrinth::at(MODRINTH_API)
    }

    /// Modrinth at another address: the tests' stand-in.
    pub(crate) fn at(api: &str) -> Modrinth {
        Modrinth {
            catalog: Catalog::new(),
            api: api.trim_end_matches('/').to_string(),
            fabric_meta: crate::catalog::FABRIC_META.to_string(),
        }
    }

    /// With Fabric's list at another address: the tests' stand-in.
    #[cfg(test)]
    pub(crate) fn with_fabric_meta(mut self, meta: &str) -> Modrinth {
        self.fabric_meta = meta.trim_end_matches('/').to_string();
        self
    }

    /// Fabric mods for Minecraft `version` that do something in the server, best match first.
    /// An empty `query` gives the most downloaded ones. `kind`: only mods of this Modrinth
    /// category ("worldgen", "food", "storage"…). `offset`: how many to skip, for the pages
    /// after the first.
    ///
    /// Left out: libraries (a mod that needs one brings it along) and mods that only run in
    /// players' Minecraft (they'd do nothing here). Both can still be added by id or slug.
    /// Looking around without a query shows only mods the server needs.
    pub fn search(
        &self,
        query: &str,
        version: &str,
        kind: Option<&str>,
        offset: u32,
    ) -> Result<SearchPage> {
        // Looking around (nothing typed): only mods the server itself needs, so the ones that
        // change the game for everyone. A minimap says "optional" for the server, and fills
        // the most-downloaded list otherwise. A name typed finds anything a server can run.
        let server_side = if query.trim().is_empty() {
            "server_side:required"
        } else {
            "server_side!=unsupported"
        };
        let mut facets = serde_json::json!([
            ["project_type:mod"],
            [format!("categories:{LOADER}")],
            [format!("versions:{version}")],
            [server_side],
            ["categories!=library"],
        ]);
        if let Some(kind) = kind.filter(|kind| is_category(kind)) {
            facets
                .as_array_mut()
                .expect("a list")
                .push(serde_json::json!([format!("categories:{kind}")]));
        }
        self.search_with(query, &facets, offset)
    }

    /// One page of Modrinth's search: most downloaded first when nothing is typed.
    fn search_with(
        &self,
        query: &str,
        facets: &serde_json::Value,
        offset: u32,
    ) -> Result<SearchPage> {
        #[derive(Deserialize)]
        struct Answer {
            hits: Vec<Found>,
            total_hits: u32,
        }
        let index = if query.trim().is_empty() {
            "downloads"
        } else {
            "relevance"
        };
        let url = format!(
            "{}/search?query={}&facets={}&index={index}&limit={PAGE_SIZE}&offset={offset}",
            self.api,
            encode(query.trim()),
            encode(&facets.to_string()),
        );
        let answer: Answer = self.catalog.get_json(&url)?;
        let found = answer
            .hits
            .into_iter()
            .map(|mut found| {
                found.icon_url = found.icon_url.filter(|icon| !icon.is_empty());
                found
            })
            .collect();
        Ok(SearchPage {
            found,
            total: answer.total_hits,
        })
    }

    /// Plugins for a Paper world on Minecraft `version`, like [`Modrinth::search`] for mods.
    /// Left out besides libraries: plugins that need a mod in players' Minecraft too (voice
    /// chat, emotes), since friends of a Paper world join with plain Minecraft.
    pub fn search_plugins(
        &self,
        query: &str,
        version: &str,
        kind: Option<&str>,
        offset: u32,
    ) -> Result<SearchPage> {
        let loaders: Vec<String> = (Flavor::Plugins.loaders().iter())
            .map(|loader| format!("categories:{loader}"))
            .collect();
        let mut facets = serde_json::json!([
            ["project_type:plugin"],
            loaders,
            [format!("versions:{version}")],
            ["server_side!=unsupported"],
            ["client_side!=required"],
            ["categories!=library"],
        ]);
        if let Some(kind) = kind.filter(|kind| is_category(kind)) {
            facets
                .as_array_mut()
                .expect("a list")
                .push(serde_json::json!([format!("categories:{kind}")]));
        }
        let mut page = self.search_with(query, &facets, offset)?;
        // Modrinth's search doesn't always know a project needs players' Minecraft (seen with
        // Emotecraft, 2026-12-25), but each result says it.
        page.found.retain(|found| found.client != Side::Required);
        Ok(page)
    }

    /// The version of `project` to put in a Fabric world on Minecraft `game` (see [`best_of`]).
    fn best_version(&self, project: &str, game: &str) -> Result<Option<ModVersion>> {
        self.best_version_for(project, game, &[LOADER])
    }

    /// The version of `project` to put in a world of this flavor on Minecraft `game`.
    fn best_version_in(
        &self,
        project: &str,
        game: &str,
        flavor: Flavor,
    ) -> Result<Option<ModVersion>> {
        self.best_version_for(project, game, flavor.loaders())
    }

    /// The version of `project` for any of `loaders` ("fabric"; "paper", "spigot"…; "iris" for
    /// shaders) on `game`.
    fn best_version_for(
        &self,
        project: &str,
        game: &str,
        loaders: &[&str],
    ) -> Result<Option<ModVersion>> {
        if !is_plain_id(project) {
            return Err(Error::BadModFile {
                name: project.to_string(),
            });
        }
        let url = format!(
            "{}/project/{project}/version?loaders={}&game_versions={}",
            self.api,
            encode(&serde_json::json!(loaders).to_string()),
            encode(&serde_json::json!([game]).to_string()),
        );
        let versions: Vec<ModVersion> = self.catalog.get_json(&url)?;
        Ok(best_of(versions, game, loaders))
    }

    fn version(&self, id: &str) -> Result<ModVersion> {
        if !is_plain_id(id) {
            return Err(Error::BadModFile {
                name: id.to_string(),
            });
        }
        self.catalog.get_json(&format!("{}/version/{id}", self.api))
    }

    /// The SHA-1 of one file of a version, for mods put in before Oreyard kept it.
    pub(crate) fn sha1_of(&self, version_id: &str, file_name: &str) -> Result<Option<String>> {
        let version = self.version(version_id)?;
        Ok(version
            .files
            .into_iter()
            .find(|file| file.filename == file_name)
            .map(|file| file.hashes.sha1.to_ascii_lowercase())
            .filter(|sha1| sha1.len() == 40 && sha1.bytes().all(|b| b.is_ascii_hexdigit())))
    }

    /// Names, pictures and sides of several projects at once.
    fn projects(&self, ids: &[String]) -> Result<HashMap<String, Project>> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let url = format!(
            "{}/projects?ids={}",
            self.api,
            encode(&serde_json::json!(ids).to_string())
        );
        let projects: Vec<Project> = self.catalog.get_json(&url)?;
        Ok(projects
            .into_iter()
            .map(|project| (project.id.clone(), project))
            .collect())
    }

    fn title_of(&self, project: &str) -> String {
        self.projects(&[project.to_string()])
            .ok()
            .and_then(|mut projects| projects.remove(project))
            .map(|project| project.title)
            .unwrap_or_else(|| project.to_string())
    }
}

#[derive(Debug, Clone, Deserialize)]
struct ModVersion {
    id: String,
    project_id: String,
    version_number: String,
    version_type: String,
    date_published: String,
    #[serde(default)]
    game_versions: Vec<String>,
    #[serde(default)]
    loaders: Vec<String>,
    files: Vec<ModFile>,
    #[serde(default)]
    dependencies: Vec<Dependency>,
}

#[derive(Debug, Clone, Deserialize)]
struct ModFile {
    hashes: Hashes,
    url: String,
    filename: String,
    #[serde(default)]
    primary: bool,
    size: u64,
}

#[derive(Debug, Clone, Deserialize)]
struct Hashes {
    sha512: String,
    #[serde(default)]
    sha1: String,
}

#[derive(Debug, Clone, Deserialize)]
struct Dependency {
    version_id: Option<String>,
    project_id: Option<String>,
    dependency_type: String,
}

#[derive(Debug, Clone, Deserialize)]
struct Project {
    id: String,
    slug: String,
    title: String,
    #[serde(default)]
    description: String,
    icon_url: Option<String>,
    client_side: Side,
    server_side: Side,
}

/// A mod about to go in: which version, and why.
struct Planned {
    version: ModVersion,
    picked: bool,
}

#[derive(Default, Serialize, Deserialize)]
struct AddonList {
    #[serde(default)]
    mods: Vec<Addon>,
    /// The world's shader, for players' Minecraft.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shader: Option<Shader>,
}

impl Oreyard {
    /// The mods Oreyard put in this server, in the order they went in.
    pub fn mods(&self, name: &str) -> Result<Vec<Addon>> {
        self.server(name)?;
        read_list(&self.server_dir(name)).map(|list| list.mods)
    }

    /// A mod's picture (from `icon_url` of a [`Found`] or an [`Addon`]): the file it's kept
    /// in, fetched the first time. Its bytes may be PNG, WebP, GIF or JPEG. `None` for an
    /// address that isn't Modrinth's.
    pub fn mod_icon(&self, url: &str) -> Result<Option<PathBuf>> {
        use sha2::{Digest, Sha256};
        if !is_icon_url(url) {
            return Ok(None);
        }
        let name: String = Sha256::digest(url.as_bytes())
            .iter()
            .take(16)
            .map(|b| format!("{b:02x}"))
            .collect();
        let dir = self.root().join(ICONS_DIR);
        let file = dir.join(name);
        if file.is_file() {
            return Ok(Some(file));
        }
        let bytes = Catalog::new().get_bytes(url, MAX_ICON_BYTES)?;
        create_dir(&dir)?;
        let part = file.with_extension("part");
        fs::write(&part, &bytes).map_err(|source| Error::Write {
            path: part.clone(),
            source,
        })?;
        platform::rename(&part, &file).map_err(|source| Error::Write {
            path: file.clone(),
            source,
        })?;
        Ok(Some(file))
    }

    /// Puts a mod in (`project`: its id or slug), with the mods it needs (and Fabric API). `on_progress(done, total)` in
    /// bytes. A mod that's already in only because another one needs it becomes picked.
    pub fn add_mod(
        &self,
        name: &str,
        project: &str,
        modrinth: &Modrinth,
        on_progress: impl FnMut(u64, u64),
    ) -> Result<ModChange> {
        let (dir, game, flavor) = self.addon_world(name)?;
        let _lock = Lock::claim(&dir, name)?;
        let mut list = read_list(&dir)?;
        if let Some(addon) = list.mods.iter_mut().find(|a| a.is(project)) {
            if !addon.picked {
                addon.picked = true;
                write_list(&dir, &list)?;
            }
            return Ok(ModChange::default());
        }
        let have: HashSet<String> = list.mods.iter().map(|a| a.project_id.clone()).collect();
        let planned = plan(
            modrinth,
            &game,
            flavor,
            vec![(project.to_string(), true, None)],
            &have,
        )?;
        let added = addons_for(modrinth, planned, flavor)?;
        let backup = self.backup_before_change(name, &dir)?;
        put_in(&dir, flavor, &added, &modrinth.catalog, on_progress)?;
        list.mods.extend(added.iter().cloned());
        write_list(&dir, &list)?;
        Ok(ModChange {
            added,
            backup,
            ..ModChange::default()
        })
    }

    /// Takes a mod out (`project`: its id or slug), and the mods that were only there for it. Refused while another mod
    /// needs it.
    pub fn remove_mod(&self, name: &str, project: &str) -> Result<ModChange> {
        let (dir, _, flavor) = self.addon_world(name)?;
        let _lock = Lock::claim(&dir, name)?;
        let mut list = read_list(&dir)?;
        let Some(target) = list.mods.iter().find(|a| a.is(project)).cloned() else {
            return Ok(ModChange::default());
        };
        let project = target.project_id.clone();
        let needed_by: Vec<&str> = list
            .mods
            .iter()
            .filter(|a| a.project_id != project && a.needs.contains(&project))
            .map(|a| a.title.as_str())
            .collect();
        if !needed_by.is_empty() {
            return Err(Error::ModNeeded {
                title: target.title,
                by: needed_by.join(", "),
            });
        }
        let backup = self.backup_before_change(name, &dir)?;
        let mut removed = vec![target];
        list.mods.retain(|a| a.project_id != project);
        // Then whatever nothing needs any more, until nothing more goes.
        loop {
            let needed: HashSet<&String> = list.mods.iter().flat_map(|a| &a.needs).collect();
            let (gone, kept): (Vec<Addon>, Vec<Addon>) = list
                .mods
                .iter()
                .cloned()
                .partition(|a| !a.picked && !needed.contains(&a.project_id));
            if gone.is_empty() {
                break;
            }
            list.mods = kept;
            removed.extend(gone);
        }
        let mods = dir.join(flavor.dir());
        for addon in removed.iter().filter(|a| a.on_server()) {
            remove_file(&mods.join(&addon.file_name))?;
        }
        write_list(&dir, &list)?;
        Ok(ModChange {
            removed,
            backup,
            ..ModChange::default()
        })
    }

    /// Mods that have a newer version for this world's Minecraft.
    pub fn mod_updates(&self, name: &str, modrinth: &Modrinth) -> Result<Vec<ModUpdate>> {
        let (dir, game, flavor) = self.addon_world(name)?;
        let mut updates = Vec::new();
        for addon in read_list(&dir)?.mods {
            let Some(best) = modrinth.best_version_in(&addon.project_id, &game, flavor)? else {
                continue;
            };
            if best.id != addon.version_id {
                updates.push(ModUpdate {
                    project_id: addon.project_id,
                    title: addon.title,
                    from: addon.version_number,
                    to: best.version_number,
                });
            }
        }
        Ok(updates)
    }

    /// Updates these mods to their newest version, putting in anything new they need.
    pub fn update_mods(
        &self,
        name: &str,
        projects: &[String],
        modrinth: &Modrinth,
        on_progress: impl FnMut(u64, u64),
    ) -> Result<ModChange> {
        let (dir, game, flavor) = self.addon_world(name)?;
        let _lock = Lock::claim(&dir, name)?;
        let mut list = read_list(&dir)?;
        let mut wanted = Vec::new();
        for addon in list
            .mods
            .iter()
            .filter(|a| projects.contains(&a.project_id))
        {
            if let Some(best) = modrinth.best_version_in(&addon.project_id, &game, flavor)?
                && best.id != addon.version_id
            {
                wanted.push((addon.project_id.clone(), addon.picked, Some(best)));
            }
        }
        if wanted.is_empty() {
            return Ok(ModChange::default());
        }
        let updating: HashSet<String> = wanted.iter().map(|(p, _, _)| p.clone()).collect();
        let have: HashSet<String> = list
            .mods
            .iter()
            .map(|a| a.project_id.clone())
            .filter(|p| !updating.contains(p))
            .collect();
        let planned = plan(modrinth, &game, flavor, wanted, &have)?;
        let new = addons_for(modrinth, planned, flavor)?;
        let backup = self.backup_before_change(name, &dir)?;
        let old: Vec<Addon> = list
            .mods
            .iter()
            .filter(|a| updating.contains(&a.project_id))
            .cloned()
            .collect();
        put_in_replacing(&dir, flavor, &new, &old, &modrinth.catalog, on_progress)?;
        let (updated, added): (Vec<Addon>, Vec<Addon>) = new
            .into_iter()
            .partition(|a| updating.contains(&a.project_id));
        for addon in &updated {
            if let Some(slot) = list
                .mods
                .iter_mut()
                .find(|a| a.project_id == addon.project_id)
            {
                *slot = addon.clone();
            }
        }
        list.mods.extend(added.iter().cloned());
        write_list(&dir, &list)?;
        Ok(ModChange {
            added,
            updated,
            backup,
            ..ModChange::default()
        })
    }

    /// The server's folder, Minecraft version and what it takes, if it takes mods or plugins.
    pub(crate) fn addon_world(&self, name: &str) -> Result<(PathBuf, String, Flavor)> {
        let server = self.server(name)?;
        let flavor = Flavor::of(server.config.kind).ok_or(Error::NoMods {
            kind: server.config.kind,
        })?;
        Ok((self.server_dir(name), server.config.version, flavor))
    }

    /// The server's folder and Minecraft version, if it's a Fabric server.
    pub(crate) fn fabric_world(&self, name: &str) -> Result<(PathBuf, String)> {
        let server = self.server(name)?;
        if server.config.kind != ServerKind::Fabric {
            return Err(Error::NoMods {
                kind: server.config.kind,
            });
        }
        Ok((self.server_dir(name), server.config.version))
    }
}

/// Works out the versions to put in: the wanted projects, then the mods each of them needs,
/// and the mods those need, skipping projects in `have`. For mods Fabric API comes too, if it
/// isn't there yet. `wanted`: (project, picked, a version to use instead of the best one).
fn plan(
    modrinth: &Modrinth,
    game: &str,
    flavor: Flavor,
    wanted: Vec<(String, bool, Option<ModVersion>)>,
    have: &HashSet<String>,
) -> Result<Vec<Planned>> {
    let mut queue: VecDeque<(String, bool, Option<ModVersion>)> = wanted.into();
    if let Some(first) = flavor.comes_first() {
        queue.push_back((first.to_string(), false, None));
    }
    let mut planned: Vec<Planned> = Vec::new();
    let mut seen = HashSet::new();
    // (this project, one it doesn't work with)
    let mut clashes: Vec<(String, String)> = Vec::new();
    while let Some((project, picked, chosen)) = queue.pop_front() {
        if have.contains(&project) || !seen.insert(project.clone()) {
            continue;
        }
        let version = match chosen {
            Some(version) => version,
            None => modrinth
                .best_version_in(&project, game, flavor)?
                .ok_or_else(|| Error::NoModVersion {
                    title: modrinth.title_of(&project),
                    loader: flavor.loader_name(),
                    version: game.to_string(),
                })?,
        };
        // `project` may have been a slug: now the id is known, check again.
        if version.project_id != project
            && (have.contains(&version.project_id) || !seen.insert(version.project_id.clone()))
        {
            continue;
        }
        let project = version.project_id.clone();
        for dependency in &version.dependencies {
            let (other, fixed) = match (&dependency.project_id, &dependency.version_id) {
                (Some(project), _) => (project.clone(), None),
                // Only a version named: ask which project it belongs to.
                (None, Some(id)) => {
                    let fixed = modrinth.version(id)?;
                    (fixed.project_id.clone(), Some(fixed))
                }
                (None, None) => continue,
            };
            match dependency.dependency_type.as_str() {
                "required" => queue.push_back((other, false, fixed)),
                "incompatible" => clashes.push((project.clone(), other)),
                _ => {}
            }
        }
        planned.push(Planned { version, picked });
    }
    for (one, other) in clashes {
        let there = have.contains(&other) || planned.iter().any(|p| p.version.project_id == other);
        if there {
            return Err(Error::ModsClash {
                one: modrinth.title_of(&one),
                other: modrinth.title_of(&other),
            });
        }
    }
    Ok(planned)
}

/// The list entries for planned versions, with their names and pictures from Modrinth.
fn addons_for(modrinth: &Modrinth, planned: Vec<Planned>, flavor: Flavor) -> Result<Vec<Addon>> {
    let ids: Vec<String> = planned
        .iter()
        .map(|p| p.version.project_id.clone())
        .collect();
    let mut projects = modrinth.projects(&ids)?;
    planned
        .into_iter()
        .map(|Planned { version, picked }| {
            let project =
                projects
                    .remove(&version.project_id)
                    .ok_or_else(|| Error::BadModFile {
                        name: version.project_id.clone(),
                    })?;
            let file = version
                .files
                .iter()
                .find(|f| f.primary)
                .or(version.files.first())
                .filter(|f| is_trusted_file(f))
                .ok_or_else(|| Error::BadModFile {
                    name: project.title.clone(),
                })?;
            let mut needs: Vec<String> = version
                .dependencies
                .iter()
                .filter(|d| d.dependency_type == "required")
                .filter_map(|d| d.project_id.clone())
                .collect();
            if let Some(first) = flavor.comes_first()
                && version.project_id != first
            {
                needs.push(first.to_string());
            }
            let mut seen = HashSet::new();
            needs.retain(|need| seen.insert(need.clone()));
            Ok(Addon {
                project_id: version.project_id,
                slug: project.slug,
                title: project.title,
                description: project.description,
                icon_url: project.icon_url.filter(|icon| !icon.is_empty()),
                version_id: version.id,
                version_number: version.version_number,
                file_name: file.filename.clone(),
                url: file.url.clone(),
                sha512: file.hashes.sha512.to_ascii_lowercase(),
                // Anything that isn't one is left out: the pack asks Modrinth again.
                sha1: Some(file.hashes.sha1.to_ascii_lowercase())
                    .filter(|sha1| sha1.len() == 40 && sha1.bytes().all(|b| b.is_ascii_hexdigit()))
                    .unwrap_or_default(),
                size: file.size,
                client: project.client_side,
                server: project.server_side,
                picked,
                needs,
            })
        })
        .collect()
}

/// Whether `kind` looks like one of Modrinth's category names ("worldgen", "game-mechanics").
fn is_category(kind: &str) -> bool {
    !kind.is_empty()
        && kind.len() <= 32
        && kind.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
}

/// Where Modrinth keeps pictures. A mod's picture is only fetched from there.
fn is_icon_url(url: &str) -> bool {
    url.starts_with("https://cdn.modrinth.com/")
        || cfg!(test) && url.starts_with("http://127.0.0.1:")
}

/// The version to use, from Modrinth's list for one project: only those for one of `loaders`
/// and this Minecraft version, and of those the newest release or beta (many mods mark nearly
/// every build "beta"), or if there are only alphas, the newest alpha.
fn best_of(versions: Vec<ModVersion>, game: &str, loaders: &[&str]) -> Option<ModVersion> {
    let published =
        |v: &ModVersion| DateTime::<FixedOffset>::parse_from_rfc3339(&v.date_published).ok();
    let fitting = versions
        .into_iter()
        .filter(|v| v.loaders.iter().any(|l| loaders.contains(&l.as_str())))
        .filter(|v| v.game_versions.iter().any(|g| g == game));
    let (alphas, others): (Vec<ModVersion>, Vec<ModVersion>) =
        fitting.partition(|v| v.version_type == "alpha");
    let newest = |list: Vec<ModVersion>| list.into_iter().max_by_key(published);
    newest(others).or_else(|| newest(alphas))
}

/// Downloads the files of `addons` that go in the server, checks them, and moves them into
/// `mods/` (or `plugins/`) together.
fn put_in(
    dir: &Path,
    flavor: Flavor,
    addons: &[Addon],
    catalog: &Catalog,
    on_progress: impl FnMut(u64, u64),
) -> Result<()> {
    put_in_replacing(dir, flavor, addons, &[], catalog, on_progress)
}

/// Like [`put_in`], and once every new file is in, removes the files of `old`.
fn put_in_replacing(
    dir: &Path,
    flavor: Flavor,
    addons: &[Addon],
    old: &[Addon],
    catalog: &Catalog,
    mut on_progress: impl FnMut(u64, u64),
) -> Result<()> {
    let incoming = dir.join(INCOMING_DIR);
    let _ = fs::remove_dir_all(&incoming);
    create_dir(&incoming)?;
    let on_server: Vec<&Addon> = addons.iter().filter(|a| a.on_server()).collect();
    let total: u64 = on_server.iter().map(|a| a.size).sum();
    let mut done = 0;
    for addon in &on_server {
        let result = catalog.download_file(
            &addon.url,
            &Checksum::Sha512(addon.sha512.clone()),
            &incoming.join(&addon.file_name),
            |bytes| on_progress(done + bytes, total),
        );
        if let Err(error) = result {
            let _ = fs::remove_dir_all(&incoming);
            return Err(error);
        }
        done += addon.size;
    }
    let mods = dir.join(flavor.dir());
    create_dir(&mods)?;
    for addon in old.iter().filter(|a| a.on_server()) {
        remove_file(&mods.join(&addon.file_name))?;
    }
    for addon in &on_server {
        let to = mods.join(&addon.file_name);
        platform::rename(&incoming.join(&addon.file_name), &to)
            .map_err(|source| Error::Write { path: to, source })?;
    }
    let _ = fs::remove_dir_all(&incoming);
    Ok(())
}

fn read_list(dir: &Path) -> Result<AddonList> {
    let path = dir.join(ADDONS_FILE);
    match fs::read_to_string(&path) {
        Ok(text) => {
            serde_json::from_str(&text).map_err(|source| Error::BadAddonList { path, source })
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(AddonList::default()),
        Err(source) => Err(Error::Read { path, source }),
    }
}

/// Writes the list to a new file first, so a crash leaves the old list whole.
fn write_list(dir: &Path, list: &AddonList) -> Result<()> {
    let path = dir.join(ADDONS_FILE);
    let part = dir.join(format!("{ADDONS_FILE}.part"));
    let text = serde_json::to_string_pretty(list).map_err(|source| Error::BadAddonList {
        path: path.clone(),
        source,
    })?;
    fs::write(&part, text).map_err(|source| Error::Write {
        path: part.clone(),
        source,
    })?;
    platform::rename(&part, &path).map_err(|source| Error::Write { path, source })
}

fn create_dir(path: &Path) -> Result<()> {
    fs::create_dir_all(path).map_err(|source| Error::Write {
        path: path.to_path_buf(),
        source,
    })
}

/// Removes a file; one that's already gone is fine.
fn remove_file(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(source) => Err(Error::Write {
            path: path.to_path_buf(),
            source,
        }),
    }
}

/// A file Oreyard will download into `mods/`: a plain `.jar` name (so it can't land anywhere
/// else), from an https address, with a whole SHA-512 to check it by.
fn is_trusted_file(file: &ModFile) -> bool {
    is_trusted(file, ".jar")
}

/// Like [`is_trusted_file`], for a name ending in `ending`.
fn is_trusted(file: &ModFile, ending: &str) -> bool {
    let name = &file.filename;
    let plain_name = !name.is_empty()
        && !name.starts_with('.')
        && !name.contains(['/', '\\', ':'])
        && name.ends_with(ending);
    let https = file.url.starts_with("https://")
        || (cfg!(test) && file.url.starts_with("http://127.0.0.1:"));
    let sha512 = file.hashes.sha512.len() == 128
        && file.hashes.sha512.bytes().all(|b| b.is_ascii_hexdigit());
    plain_name && https && sha512
}

/// A project or version id (or a slug): letters, digits, `-` and `_`. It goes into addresses.
fn is_plain_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// `value` written so it can go in an address's `?…` part.
fn encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

mod shaders;
pub use shaders::{IRIS, SHADERPACKS_DIR, Shader};

#[cfg(test)]
mod tests;
