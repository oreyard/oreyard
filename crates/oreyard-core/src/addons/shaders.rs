//! Shaders: how a world looks in each player's Minecraft (light, shadows, water, sky). They run
//! only there, through the Iris mod (and Sodium, which Iris needs), never in the server. So
//! picking one changes nothing in the server, needs no restart, and works for any kind of
//! world: a Vanilla or Paper server lets in players whose Minecraft runs Fabric. The friends'
//! pack brings the shader, Iris and Sodium, with the shader turned on.

use super::*;

/// Iris (modrinth.com/mod/iris): runs shaders in Fabric.
pub const IRIS: &str = "YL57xq9U";
/// Modrinth's name for shaders made for Iris.
const SHADER_LOADER: &str = "iris";
/// Where Minecraft keeps shaders, next to `mods/`.
pub const SHADERPACKS_DIR: &str = "shaderpacks";

/// A world's shader, as it's kept in `oreyard-addons.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shader {
    /// The shader itself: a `.zip` for each player's `shaderpacks/`.
    pub pack: Addon,
    /// Iris and the mods it needs, for players' Minecraft.
    pub with: Vec<Addon>,
    /// The Minecraft version these were picked for.
    pub game: String,
    /// The newest Fabric Loader for that version when it was picked: players' Minecraft runs
    /// it when the server itself doesn't run Fabric.
    pub loader: String,
}

impl Modrinth {
    /// Shaders that work with Iris on Minecraft `version`, best match first (most downloaded
    /// when `query` is empty). `offset`: how many to skip, for the pages after the first.
    pub fn search_shaders(&self, query: &str, version: &str, offset: u32) -> Result<SearchPage> {
        let facets = serde_json::json!([
            ["project_type:shader"],
            [format!("categories:{SHADER_LOADER}")],
            [format!("versions:{version}")],
        ]);
        self.search_with(query, &facets, offset)
    }

    /// The shader `project` (an id or a slug) for Minecraft `game`, with Iris and what Iris
    /// needs.
    fn shader(&self, project: &str, game: &str) -> Result<Shader> {
        let version = self
            .best_version_for(project, game, &[SHADER_LOADER])?
            .ok_or_else(|| Error::NoShaderVersion {
                title: self.title_of(project),
                version: game.to_string(),
            })?;
        let mut projects = self.projects(std::slice::from_ref(&version.project_id))?;
        let info = projects
            .remove(&version.project_id)
            .ok_or_else(|| Error::BadModFile {
                name: version.project_id.clone(),
            })?;
        let file = version
            .files
            .iter()
            .find(|f| f.primary)
            .or(version.files.first())
            .filter(|f| is_trusted(f, ".zip"))
            .ok_or_else(|| Error::BadModFile {
                name: info.title.clone(),
            })?;
        let pack = Addon {
            project_id: version.project_id.clone(),
            slug: info.slug,
            title: info.title,
            description: info.description,
            icon_url: info.icon_url.filter(|icon| !icon.is_empty()),
            version_id: version.id.clone(),
            version_number: version.version_number.clone(),
            file_name: file.filename.clone(),
            url: file.url.clone(),
            sha512: file.hashes.sha512.to_ascii_lowercase(),
            sha1: Some(file.hashes.sha1.to_ascii_lowercase())
                .filter(|sha1| sha1.len() == 40 && sha1.bytes().all(|b| b.is_ascii_hexdigit()))
                .unwrap_or_default(),
            size: file.size,
            client: Side::Required,
            server: Side::Unsupported,
            picked: true,
            needs: Vec::new(),
        };
        let with = self.iris(game)?;
        let loader = self
            .catalog
            .newest_fabric_loader(&self.fabric_meta, game)?
            .ok_or_else(|| Error::UnknownVersion {
                kind: ServerKind::Fabric,
                version: game.to_string(),
            })?;
        Ok(Shader {
            pack,
            with,
            game: game.to_string(),
            loader,
        })
    }

    /// Iris for Minecraft `game`, and the mods it needs (Sodium): the version of each that
    /// Iris names, when it names one.
    fn iris(&self, game: &str) -> Result<Vec<Addon>> {
        let mut queue: VecDeque<(String, Option<ModVersion>)> =
            VecDeque::from([(IRIS.to_string(), None)]);
        let mut seen = HashSet::new();
        let mut planned = Vec::new();
        while let Some((project, fixed)) = queue.pop_front() {
            if !seen.insert(project.clone()) {
                continue;
            }
            let version = match fixed {
                Some(version) => version,
                None => self
                    .best_version(&project, game)?
                    .ok_or_else(|| Error::NoModVersion {
                        title: self.title_of(&project),
                        loader: "Fabric",
                        version: game.to_string(),
                    })?,
            };
            for dependency in version
                .dependencies
                .iter()
                .filter(|d| d.dependency_type == "required")
            {
                match (&dependency.project_id, &dependency.version_id) {
                    (_, Some(id)) => {
                        let fixed = self.version(id)?;
                        queue.push_back((fixed.project_id.clone(), Some(fixed)));
                    }
                    (Some(project), None) => queue.push_back((project.clone(), None)),
                    (None, None) => {}
                }
            }
            planned.push(Planned {
                version,
                picked: false,
            });
        }
        let mut with = addons_for(self, planned, Flavor::Mods)?;
        let ids: HashSet<String> = with.iter().map(|a| a.project_id.clone()).collect();
        for addon in &mut with {
            // Only in players' Minecraft, whatever the mod says.
            addon.server = Side::Unsupported;
            addon.needs.retain(|need| ids.contains(need));
        }
        Ok(with)
    }
}

impl Oreyard {
    /// The world's shader, if one is picked.
    pub fn shader(&self, name: &str) -> Result<Option<Shader>> {
        self.server(name)?;
        Ok(read_list(&self.server_dir(name))?.shader)
    }

    /// Picks the world's shader (`project`: its id or slug), in place of the one before. Only
    /// Oreyard's list changes, so the world may be on.
    pub fn set_shader(&self, name: &str, project: &str, modrinth: &Modrinth) -> Result<Shader> {
        let server = self.server(name)?;
        let shader = modrinth.shader(project, &server.config.version)?;
        let dir = self.server_dir(name);
        let mut list = read_list(&dir)?;
        list.shader = Some(shader.clone());
        write_list(&dir, &list)?;
        Ok(shader)
    }

    /// Takes the world's shader away. Returns the one it was.
    pub fn remove_shader(&self, name: &str) -> Result<Option<Shader>> {
        self.server(name)?;
        let dir = self.server_dir(name);
        let mut list = read_list(&dir)?;
        let gone = list.shader.take();
        if gone.is_some() {
            write_list(&dir, &list)?;
        }
        Ok(gone)
    }

    /// The world's shader, picked again if the world's Minecraft version changed since.
    pub fn refresh_shader(&self, name: &str, modrinth: &Modrinth) -> Result<Option<Shader>> {
        let server = self.server(name)?;
        match self.shader(name)? {
            Some(shader) if shader.game != server.config.version => self
                .set_shader(name, &shader.pack.project_id, modrinth)
                .map(Some),
            shader => Ok(shader),
        }
    }
}
