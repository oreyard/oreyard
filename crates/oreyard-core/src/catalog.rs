//! Where server jars come from: Mojang's version data for Vanilla, PaperMC's Fill API for Paper,
//! and for Fabric, Mojang's jar plus Fabric's own files from its meta API.
//!
//! Checked against the live APIs on 2026-12-08:
//! - Mojang: <https://piston-meta.mojang.com/mc/game/version_manifest_v2.json>, then each
//!   version's own JSON, which has the server jar (with SHA-1) and the Java major version.
//! - Paper: <https://fill.papermc.io/v3/>. Its docs require a User-Agent naming the program
//!   and a contact URL, and say to use only STABLE builds.
//! - Fabric: <https://meta.fabricmc.net/v2/> (checked 2026-12-23). Its "server profile" lists
//!   the loader's libraries, most with SHA-256; for the others Fabric's Maven has a `.sha256`
//!   file next to the jar. Fabric's ready-made launcher jar has no checksum, so it isn't used.
//! - Java: Adoptium's API <https://api.adoptium.net/v3/> for Eclipse Temurin runtimes (JRE).
//!   When that fails, Azul's API <https://api.azul.com/metadata/v1/> for Azul Zulu ones (checked
//!   on 2026-12-24, while Adoptium's was offline).

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use sha1::Digest;

use crate::error::{Error, Result};
use crate::platform;
use crate::server::ServerKind;

const MOJANG_MANIFEST: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const PAPER_API: &str = "https://fill.papermc.io/v3/projects/paper";
pub(crate) const FABRIC_META: &str = "https://meta.fabricmc.net/v2";
const ADOPTIUM_API: &str = "https://api.adoptium.net/v3";
const AZUL_API: &str = "https://api.azul.com/metadata/v1/zulu/packages/";
const MOJANG_PROFILES: &str = "https://api.mojang.com/users/profiles/minecraft";
const MOJANG_SESSIONS: &str = "https://sessionserver.mojang.com/session/minecraft/profile";
/// TLauncher's skins, by player name: where TLauncher itself gets them.
const TLAUNCHER_SKINS: &str = "https://auth.tlauncher.org/skin/profile/texture/login";
/// The SHA-256 of the skin TLauncher gives players who haven't picked one. Showing it would
/// make them all look the same.
const TLAUNCHER_DEFAULT_SKIN: &str =
    "c6caec3fb1e84c20a319354a82a7adaebedcd81e41e8a3263a3a2ec79ea841e2";
/// How long a skin may take: it's only a picture.
const SKIN_TIMEOUT: Duration = Duration::from_secs(20);
/// A skin is a few kB. Anything much bigger isn't one.
const MAX_SKIN_BYTES: u64 = 1024 * 1024;
const USER_AGENT: &str = concat!(
    "oreyard/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/oreyard/oreyard)"
);

/// A server jar ready to download: where it is, how to check it, and which Java it needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerJar {
    pub kind: ServerKind,
    pub version: String,
    pub url: String,
    pub checksum: Checksum,
    /// Size in bytes, used for the progress bar.
    pub size: u64,
    /// The Java major version the server needs, e.g. 25.
    pub java: u32,
    /// For Fabric: its own files, which come on top of Mojang's jar, and how to start it.
    pub fabric: Option<FabricLaunch>,
}

impl ServerJar {
    /// How many bytes downloading it takes: the jar, plus Fabric's files.
    pub fn download_size(&self) -> u64 {
        let libraries = self.fabric.as_ref().map_or(0, |fabric| {
            fabric.libraries.iter().map(|library| library.size).sum()
        });
        self.size + libraries
    }
}

/// What Fabric adds to Mojang's server jar, and how to start the two together. Saved in the
/// server folder as `.fabric/launch.json`, so starting needs no internet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FabricLaunch {
    /// Fabric Loader's version, e.g. "0.20.1".
    pub loader: String,
    /// The Java class that starts it: Fabric's "Knot" for servers.
    pub main_class: String,
    /// Java options Fabric asks for, e.g. `-XX:+UnlockDiagnosticVMOptions`.
    pub jvm_args: Vec<String>,
    pub libraries: Vec<Library>,
}

/// One of Fabric's own jars.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Library {
    /// Where it goes, under `.fabric/libraries/`: Maven's own layout,
    /// e.g. "net/fabricmc/fabric-loader/0.20.1/fabric-loader-0.20.1.jar".
    pub path: String,
    pub url: String,
    pub sha256: String,
    /// Size in bytes; 0 when Fabric doesn't say.
    pub size: u64,
}

/// A Java runtime ready to download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JavaDownload {
    pub major: u32,
    /// Its maker's name for the release, e.g. "jdk-25.0.5.1+2".
    pub release: String,
    pub url: String,
    pub checksum: Checksum,
    /// Size in bytes, used for the progress bar.
    pub size: u64,
}

/// The expected hash of a download, as lowercase hex. Mojang publishes SHA-1, Paper SHA-256,
/// Modrinth SHA-512.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Checksum {
    Sha1(String),
    Sha256(String),
    /// Modrinth's.
    Sha512(String),
}

/// Talks to Mojang and PaperMC. Keep one around: it reuses connections between requests.
pub struct Catalog {
    agent: ureq::Agent,
}

impl Default for Catalog {
    fn default() -> Self {
        Catalog::new()
    }
}

impl Catalog {
    pub fn new() -> Catalog {
        let config = ureq::Agent::config_builder()
            .user_agent(USER_AGENT)
            .timeout_connect(Some(Duration::from_secs(15)))
            .build();
        Catalog {
            agent: config.into(),
        }
    }

    /// The newest full release of a server type (never a snapshot or release candidate).
    pub fn latest_version(&self, kind: ServerKind) -> Result<String> {
        match kind {
            ServerKind::Vanilla => Ok(self.mojang_manifest()?.latest.release),
            ServerKind::Fabric => {
                #[derive(Deserialize)]
                struct Game {
                    version: String,
                    stable: bool,
                }
                let games: Vec<Game> = self.get_json(&format!("{FABRIC_META}/versions/game"))?;
                games
                    .into_iter()
                    .find(|game| game.stable && is_full_release(&game.version))
                    .map(|game| game.version)
                    .ok_or(Error::NoLatestVersion(kind))
            }
            ServerKind::Paper => {
                // Paper lists versions newest first, pre-releases included. Pick the newest
                // full release that already has a stable build.
                let list: PaperVersionList = self.get_json(&format!("{PAPER_API}/versions"))?;
                for entry in list.versions {
                    let id = entry.version.id;
                    if is_full_release(&id) && self.paper_stable_build(&id)?.is_some() {
                        return Ok(id);
                    }
                }
                Err(Error::NoLatestVersion(kind))
            }
        }
    }

    /// Every full release of Minecraft, newest first ("26.4", "26.3", … "1.0"), from
    /// Mojang's list. Snapshots and old betas are left out.
    pub fn release_versions(&self) -> Result<Vec<String>> {
        Ok(releases(self.mojang_manifest()?))
    }

    /// Finds the server jar for one version, checking that the version exists.
    pub fn find_jar(&self, kind: ServerKind, version: &str) -> Result<ServerJar> {
        match kind {
            ServerKind::Vanilla => self.vanilla_jar(version),
            ServerKind::Paper => self.paper_jar(version),
            ServerKind::Fabric => self.fabric_jar(version),
        }
    }

    /// Downloads a server jar to `dest`. See [`Catalog::download_file`].
    pub fn download(
        &self,
        jar: &ServerJar,
        dest: &Path,
        on_progress: impl FnMut(u64),
    ) -> Result<()> {
        self.download_file(&jar.url, &jar.checksum, dest, on_progress)
    }

    /// Downloads `url` to `dest`, checking its checksum. Calls `on_progress(bytes_so_far)` as
    /// it goes. Writes to `<dest>.part` first, so `dest` only ever holds a complete, checked file.
    pub fn download_file(
        &self,
        url: &str,
        checksum: &Checksum,
        dest: &Path,
        on_progress: impl FnMut(u64),
    ) -> Result<()> {
        let mut response = self.agent.get(url).call().map_err(|e| http_error(url, e))?;
        let mut body = response.body_mut().as_reader();

        let mut part = dest.as_os_str().to_owned();
        part.push(".part");
        let part = PathBuf::from(part);
        let mut file = File::create(&part).map_err(|source| Error::Write {
            path: part.clone(),
            source,
        })?;

        let result = copy_verified(&mut body, &mut file, checksum, on_progress, url, &part)
            .and_then(|()| {
                platform::rename(&part, dest).map_err(|source| Error::Write {
                    path: dest.to_path_buf(),
                    source,
                })
            });
        if result.is_err() {
            let _ = fs::remove_file(&part);
        }
        result
    }

    /// Finds a Java runtime (JRE) of one major version for this computer: Eclipse Temurin's, or
    /// Azul Zulu's when Adoptium can't be reached or has none.
    pub fn find_java(&self, major: u32) -> Result<JavaDownload> {
        // If neither works, what went wrong with the first one says more.
        self.temurin_java(major)
            .or_else(|error| self.zulu_java(major).map_err(|_| error))
    }

    fn temurin_java(&self, major: u32) -> Result<JavaDownload> {
        let arch = java_arch()?;
        let os = JavaSystem::HERE.adoptium;
        let url = format!(
            "{ADOPTIUM_API}/assets/latest/{major}/hotspot?architecture={arch}&image_type=jre&os={os}&vendor=eclipse"
        );
        let assets: Vec<AdoptiumAsset> = self.get_json(&url)?;
        let asset = assets
            .into_iter()
            .next()
            .ok_or(Error::NoJavaDownload { major })?;
        let package = asset.binary.package;
        Ok(JavaDownload {
            major,
            release: asset.release_name,
            url: package.link,
            checksum: Checksum::Sha256(package.checksum),
            size: package.size,
        })
    }

    fn zulu_java(&self, major: u32) -> Result<JavaDownload> {
        let arch = java_arch()?;
        let JavaSystem {
            azul: os, archive, ..
        } = JavaSystem::HERE;
        let url = format!(
            "{AZUL_API}?java_version={major}&os={os}&arch={arch}&archive_type={archive}\
             &java_package_type=jre&javafx_bundled=false&crac_supported=false&latest=true\
             &release_status=ga&availability_types=CA&include_fields=sha256_hash,size"
        );
        newest_zulu(self.get_json(&url)?, major).ok_or(Error::NoJavaDownload { major })
    }

    fn vanilla_jar(&self, version: &str) -> Result<ServerJar> {
        let unknown = || Error::UnknownVersion {
            kind: ServerKind::Vanilla,
            version: version.to_string(),
        };
        let manifest = self.mojang_manifest()?;
        let entry = manifest
            .versions
            .into_iter()
            .find(|v| v.id == version && v.kind == "release")
            .ok_or_else(unknown)?;

        let details: MojangVersion = self.get_json(&entry.url)?;
        let server = details.downloads.server.ok_or_else(|| Error::NoServerJar {
            version: version.to_string(),
        })?;
        Ok(ServerJar {
            kind: ServerKind::Vanilla,
            version: version.to_string(),
            url: server.url,
            checksum: Checksum::Sha1(server.sha1),
            size: server.size,
            // Very old versions don't say; they all ran on Java 8.
            java: details.java_version.map_or(8, |j| j.major_version),
            fabric: None,
        })
    }

    fn paper_jar(&self, version: &str) -> Result<ServerJar> {
        let unknown = || Error::UnknownVersion {
            kind: ServerKind::Paper,
            version: version.to_string(),
        };
        let info: PaperVersionEntry = self
            .get_json(&format!("{PAPER_API}/versions/{version}"))
            .map_err(|e| if is_not_found(&e) { unknown() } else { e })?;
        let build = self
            .paper_stable_build(version)?
            .ok_or_else(|| Error::NoStableBuild {
                version: version.to_string(),
            })?;
        let file = build
            .downloads
            .get("server:default")
            .ok_or_else(|| Error::NoServerJar {
                version: version.to_string(),
            })?;
        Ok(ServerJar {
            kind: ServerKind::Paper,
            version: version.to_string(),
            url: file.url.clone(),
            checksum: Checksum::Sha256(file.checksums.sha256.clone()),
            size: file.size,
            java: info.version.java.version.minimum,
            fabric: None,
        })
    }

    /// Mojang's jar for `version`, with the newest stable Fabric Loader for it.
    fn fabric_jar(&self, version: &str) -> Result<ServerJar> {
        let unknown = || Error::UnknownVersion {
            kind: ServerKind::Fabric,
            version: version.to_string(),
        };
        let loader = self
            .newest_fabric_loader(FABRIC_META, version)?
            .ok_or_else(unknown)?;
        let profile: FabricProfile = self.get_json(&format!(
            "{FABRIC_META}/versions/loader/{version}/{loader}/server/json"
        ))?;
        let mut libraries = Vec::new();
        for library in profile.libraries {
            let (path, url) =
                maven_file(&library.name, &library.url).ok_or_else(|| Error::BadFabricLibrary {
                    name: library.name.clone(),
                })?;
            let sha256 = match library.sha256 {
                Some(sha256) => sha256,
                None => self.published_sha256(&url)?,
            };
            libraries.push(Library {
                path,
                url,
                sha256,
                size: library.size.unwrap_or(0),
            });
        }
        let vanilla = self.vanilla_jar(version)?;
        Ok(ServerJar {
            kind: ServerKind::Fabric,
            fabric: Some(FabricLaunch {
                loader,
                main_class: profile.main_class,
                jvm_args: profile.arguments.jvm,
                libraries,
            }),
            ..vanilla
        })
    }

    /// The newest stable Fabric Loader for Minecraft `version` (the newest of any, if none is
    /// stable), from Fabric's list at `meta`. `None` for a version Fabric doesn't know.
    pub(crate) fn newest_fabric_loader(&self, meta: &str, version: &str) -> Result<Option<String>> {
        #[derive(Deserialize)]
        struct Entry {
            loader: LoaderInfo,
        }
        #[derive(Deserialize)]
        struct LoaderInfo {
            version: String,
            stable: bool,
        }
        // Fabric answers a version it doesn't know with "400" and an empty list.
        let loaders: Vec<Entry> = match self.get_json(&format!("{meta}/versions/loader/{version}"))
        {
            Ok(loaders) => loaders,
            Err(e) if is_bad_request(&e) => return Ok(None),
            Err(e) => return Err(e),
        };
        Ok(loaders
            .iter()
            .find(|entry| entry.loader.stable)
            .or(loaders.first())
            .map(|entry| entry.loader.version.clone()))
    }

    /// The SHA-256 a Maven repository publishes next to a file, as `<file>.sha256`.
    fn published_sha256(&self, url: &str) -> Result<String> {
        let checksum_url = format!("{url}.sha256");
        let text = self
            .agent
            .get(&checksum_url)
            .call()
            .and_then(|mut response| {
                response
                    .body_mut()
                    .with_config()
                    .limit(1024)
                    .read_to_string()
            })
            .map_err(|e| http_error(&checksum_url, e))?;
        // Just the hex; some repositories add the file name after it.
        let hex = text
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if hex.len() == 64 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
            Ok(hex)
        } else {
            Err(Error::ChecksumMismatch {
                url: url.to_string(),
            })
        }
    }

    /// The newest STABLE build of a Paper version, if it has one.
    fn paper_stable_build(&self, version: &str) -> Result<Option<PaperBuild>> {
        let builds: Vec<PaperBuild> =
            self.get_json(&format!("{PAPER_API}/versions/{version}/builds"))?;
        Ok(newest_stable(builds))
    }

    fn mojang_manifest(&self) -> Result<MojangManifest> {
        self.get_json(MOJANG_MANIFEST)
    }

    /// Looks up a Minecraft account by name at Mojang: its exact name (with the right capital
    /// letters) and its ID, or `None` if no account has that name. This is what a server in
    /// online mode does itself when someone is added to its whitelist.
    pub fn lookup_player(&self, name: &str) -> Result<Option<(String, String)>> {
        #[derive(Deserialize)]
        struct Profile {
            id: String,
            name: String,
        }
        let url = format!("{MOJANG_PROFILES}/{name}");
        match self.agent.get(&url).call() {
            // Mojang answers "not found" with 404 (or, in the past, an empty 204).
            Ok(response) if response.status() == 204 => Ok(None),
            Ok(mut response) => {
                let profile: Profile = response
                    .body_mut()
                    .read_json()
                    .map_err(|e| http_error(&url, e))?;
                Ok(Some((profile.name, dashed_uuid(&profile.id))))
            }
            Err(ureq::Error::StatusCode(404)) => Ok(None),
            Err(e) => Err(http_error(&url, e)),
        }
    }

    /// A player's skin, as the bytes of its PNG, or `None` if the account is gone or has none.
    /// `uuid`: their account's ID.
    pub(crate) fn player_skin(&self, uuid: &str) -> Result<Option<Vec<u8>>> {
        let url = format!("{MOJANG_SESSIONS}/{}", uuid.replace('-', ""));
        let profile: SkinProfile = match self.agent.get(&url).call() {
            Ok(response) if response.status() == 204 => return Ok(None),
            Ok(mut response) => response
                .body_mut()
                .read_json()
                .map_err(|e| http_error(&url, e))?,
            Err(ureq::Error::StatusCode(404)) => return Ok(None),
            Err(e) => return Err(http_error(&url, e)),
        };
        match profile.skin_url() {
            Some(url) => self.download_skin(&url).map(Some),
            None => Ok(None),
        }
    }

    /// The skin of the TLauncher player with this name, as the bytes of its PNG, or `None` if
    /// there's no such player or they haven't picked one.
    pub(crate) fn tlauncher_skin(&self, name: &str) -> Result<Option<Vec<u8>>> {
        let url = format!("{TLAUNCHER_SKINS}/{name}");
        let answer: serde_json::Value = self
            .agent
            .get(&url)
            .config()
            .timeout_global(Some(SKIN_TIMEOUT))
            .build()
            .call()
            .and_then(|mut response| response.body_mut().read_json())
            .map_err(|e| http_error(&url, e))?;
        let Some(url) = tlauncher_skin_url(&answer) else {
            return Ok(None);
        };
        let skin = self.download_skin(&url)?;
        let default = hex::encode(sha2::Sha256::digest(&skin)) == TLAUNCHER_DEFAULT_SKIN;
        Ok((!default).then_some(skin))
    }

    fn download_skin(&self, url: &str) -> Result<Vec<u8>> {
        self.agent
            .get(url)
            .config()
            .timeout_global(Some(SKIN_TIMEOUT))
            .build()
            .call()
            .and_then(|mut response| {
                response
                    .body_mut()
                    .with_config()
                    .limit(MAX_SKIN_BYTES)
                    .read_to_vec()
            })
            .map_err(|e| http_error(url, e))
    }

    /// A small file (a picture, say), of at most `limit` bytes.
    pub(crate) fn get_bytes(&self, url: &str, limit: u64) -> Result<Vec<u8>> {
        self.agent
            .get(url)
            .config()
            .timeout_global(Some(SKIN_TIMEOUT))
            .build()
            .call()
            .and_then(|mut response| response.body_mut().with_config().limit(limit).read_to_vec())
            .map_err(|e| http_error(url, e))
    }

    /// Bytes `start` to `end` (both included) of the file at `url`, for a server that sends
    /// parts of files (Modrinth's does). One that sends more is refused by the limit.
    pub(crate) fn get_range(&self, url: &str, start: u64, end: u64) -> Result<Vec<u8>> {
        self.agent
            .get(url)
            .header("Range", &format!("bytes={start}-{end}"))
            .config()
            .timeout_global(Some(SKIN_TIMEOUT))
            .build()
            .call()
            .and_then(|mut response| {
                (response.body_mut().with_config())
                    .limit(end.saturating_sub(start) + 1)
                    .read_to_vec()
            })
            .map_err(|e| http_error(url, e))
    }

    pub(crate) fn get_json<T: serde::de::DeserializeOwned>(&self, url: &str) -> Result<T> {
        self.agent
            .get(url)
            .call()
            .and_then(|mut response| response.body_mut().read_json())
            .map_err(|e| http_error(url, e))
    }
}

/// Whether the file at `path` is the one `expected` describes. A file that can't be read isn't.
pub(crate) fn file_matches(path: &Path, expected: &Checksum) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut hasher = Hasher::new(expected);
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buf[..n]),
            Err(_) => return false,
        }
    }
    let wanted = match expected {
        Checksum::Sha1(hex) | Checksum::Sha256(hex) | Checksum::Sha512(hex) => hex,
    };
    hasher.finish_hex() == wanted.to_ascii_lowercase()
}

/// Copies `reader` into `writer` while hashing it, then checks the hash against `expected`.
fn copy_verified(
    reader: &mut impl Read,
    writer: &mut impl Write,
    expected: &Checksum,
    mut on_progress: impl FnMut(u64),
    url: &str,
    dest: &Path,
) -> Result<()> {
    let mut hasher = Hasher::new(expected);
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = reader.read(&mut buf).map_err(|source| Error::Download {
            url: url.to_string(),
            source,
        })?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        writer.write_all(&buf[..n]).map_err(|source| Error::Write {
            path: dest.to_path_buf(),
            source,
        })?;
        total += n as u64;
        on_progress(total);
    }
    writer.flush().map_err(|source| Error::Write {
        path: dest.to_path_buf(),
        source,
    })?;

    let wanted = match expected {
        Checksum::Sha1(hex) | Checksum::Sha256(hex) | Checksum::Sha512(hex) => hex,
    };
    if hasher.finish_hex() != wanted.to_ascii_lowercase() {
        return Err(Error::ChecksumMismatch {
            url: url.to_string(),
        });
    }
    Ok(())
}

/// What Mojang says about an account. Its pictures are in a property, as JSON in base64.
#[derive(Deserialize)]
struct SkinProfile {
    #[serde(default)]
    properties: Vec<SkinProperty>,
}

#[derive(Deserialize)]
struct SkinProperty {
    name: String,
    value: String,
}

impl SkinProfile {
    /// Where the account's skin is.
    fn skin_url(&self) -> Option<String> {
        let packed = self.properties.iter().find(|p| p.name == "textures")?;
        let json = base64::prelude::BASE64_STANDARD
            .decode(&packed.value)
            .ok()?;
        let json: serde_json::Value = serde_json::from_slice(&json).ok()?;
        let url = json.pointer("/textures/SKIN/url")?.as_str()?;
        https_from("textures.minecraft.net", url)
    }
}

/// Where a TLauncher player's skin is. Its answer is `{"SKIN": {"url": "http://…"}}`, or `{}`
/// when there is none.
fn tlauncher_skin_url(answer: &serde_json::Value) -> Option<String> {
    let url = answer.pointer("/SKIN/url")?.as_str()?;
    https_from("auth.tlauncher.org", url)
}

/// The same address over `https:`, if it's on that server. (Both Mojang and TLauncher still
/// write `http:`.)
fn https_from(host: &str, url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))?;
    let path = rest.strip_prefix(host)?.strip_prefix('/')?;
    Some(format!("https://{host}/{path}"))
}

/// Either hash, picked to match the checksum we have to compare against.
enum Hasher {
    Sha1(sha1::Sha1),
    Sha256(sha2::Sha256),
    Sha512(sha2::Sha512),
}

impl Hasher {
    fn new(expected: &Checksum) -> Hasher {
        match expected {
            Checksum::Sha1(_) => Hasher::Sha1(sha1::Sha1::new()),
            Checksum::Sha256(_) => Hasher::Sha256(sha2::Sha256::new()),
            Checksum::Sha512(_) => Hasher::Sha512(sha2::Sha512::new()),
        }
    }

    fn update(&mut self, bytes: &[u8]) {
        match self {
            Hasher::Sha1(h) => h.update(bytes),
            Hasher::Sha256(h) => h.update(bytes),
            Hasher::Sha512(h) => h.update(bytes),
        }
    }

    fn finish_hex(self) -> String {
        let bytes: Vec<u8> = match self {
            Hasher::Sha1(h) => h.finalize().to_vec(),
            Hasher::Sha256(h) => h.finalize().to_vec(),
            Hasher::Sha512(h) => h.finalize().to_vec(),
        };
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }
}

/// "26.3" and "1.21.4" are full releases; "26.4-rc-2" and "1.21.9-pre4" are not.
/// The releases in Mojang's list, in its order (newest first).
fn releases(manifest: MojangManifest) -> Vec<String> {
    manifest
        .versions
        .into_iter()
        .filter(|entry| entry.kind == "release")
        .map(|entry| entry.id)
        .collect()
}

fn is_full_release(version: &str) -> bool {
    !version.contains('-')
}

/// Builds come newest first; the first STABLE one is the one to use.
fn newest_stable(builds: Vec<PaperBuild>) -> Option<PaperBuild> {
    builds.into_iter().find(|b| b.channel == "STABLE")
}

/// How Adoptium and Azul name this computer's processor.
fn java_arch() -> Result<&'static str> {
    match std::env::consts::ARCH {
        "x86_64" => Ok("x64"),
        "aarch64" => Ok("aarch64"),
        other => Err(Error::UnsupportedPlatform(other.to_string())),
    }
}

/// How Adoptium and Azul name a system, and how its Javas come packed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct JavaSystem {
    adoptium: &'static str,
    azul: &'static str,
    archive: &'static str,
}

impl JavaSystem {
    const WINDOWS: JavaSystem = JavaSystem {
        adoptium: "windows",
        azul: "windows",
        archive: "zip",
    };
    /// A Mac's Java is a `.tar.gz` too, but holds an app bundle: see `java::program_in`.
    const MAC: JavaSystem = JavaSystem {
        adoptium: "mac",
        azul: "macos",
        archive: "tar.gz",
    };
    const LINUX: JavaSystem = JavaSystem {
        adoptium: "linux",
        azul: "linux-glibc",
        archive: "tar.gz",
    };

    /// This computer's.
    const HERE: JavaSystem = if cfg!(windows) {
        JavaSystem::WINDOWS
    } else if cfg!(target_os = "macos") {
        JavaSystem::MAC
    } else {
        JavaSystem::LINUX
    };
}

/// Azul lists its newest security release next to the one before: the higher version is the one
/// with the fixes.
fn newest_zulu(packages: Vec<ZuluPackage>, major: u32) -> Option<JavaDownload> {
    let package = packages
        .into_iter()
        .filter(|package| package.java_version.first() == Some(&major))
        .max_by(|a, b| a.java_version.cmp(&b.java_version))?;
    Some(JavaDownload {
        major,
        release: package
            .name
            .trim_end_matches(".zip")
            .trim_end_matches(".tar.gz")
            .to_string(),
        url: package.download_url,
        checksum: Checksum::Sha256(package.sha256_hash),
        size: package.size,
    })
}

/// Mojang writes IDs without dashes; the server's files have them (8-4-4-4-12).
fn dashed_uuid(id: &str) -> String {
    if id.len() != 32 || id.contains('-') {
        return id.to_string();
    }
    format!(
        "{}-{}-{}-{}-{}",
        &id[..8],
        &id[8..12],
        &id[12..16],
        &id[16..20],
        &id[20..]
    )
}

fn http_error(url: &str, source: ureq::Error) -> Error {
    Error::Http {
        url: url.to_string(),
        source: Box::new(source),
    }
}

fn is_bad_request(error: &Error) -> bool {
    matches!(error, Error::Http { source, .. } if matches!(**source, ureq::Error::StatusCode(400)))
}

/// A Maven name like "net.fabricmc:fabric-loader:0.20.1" as the file's place in the
/// repository and its address. `None` for anything that isn't plainly such a name, or a
/// repository that isn't https: the path becomes a file on this PC.
fn maven_file(name: &str, repository: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = name.split(':').collect();
    let [group, artifact, version] = parts[..] else {
        return None;
    };
    let plain = |part: &str| {
        !part.is_empty()
            && !part.starts_with('.')
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
    };
    if !(plain(group) && plain(artifact) && plain(version)) || !repository.starts_with("https://") {
        return None;
    }
    let path = format!(
        "{}/{artifact}/{version}/{artifact}-{version}.jar",
        group.replace('.', "/")
    );
    let url = format!("{}/{path}", repository.trim_end_matches('/'));
    Some((path, url))
}

fn is_not_found(error: &Error) -> bool {
    matches!(error, Error::Http { source, .. } if matches!(**source, ureq::Error::StatusCode(404)))
}

// The JSON shapes below hold only the fields Oreyard uses; serde ignores the rest.

#[derive(Deserialize)]
struct FabricProfile {
    #[serde(rename = "mainClass")]
    main_class: String,
    #[serde(default)]
    arguments: FabricArguments,
    libraries: Vec<FabricLibrary>,
}

#[derive(Default, Deserialize)]
struct FabricArguments {
    #[serde(default)]
    jvm: Vec<String>,
}

#[derive(Deserialize)]
struct FabricLibrary {
    name: String,
    url: String,
    sha256: Option<String>,
    size: Option<u64>,
}

#[derive(Deserialize)]
struct MojangManifest {
    latest: MojangLatest,
    versions: Vec<MojangManifestEntry>,
}

#[derive(Deserialize)]
struct MojangLatest {
    release: String,
}

#[derive(Deserialize)]
struct MojangManifestEntry {
    id: String,
    /// "release", "snapshot", "old_beta" or "old_alpha".
    #[serde(rename = "type")]
    kind: String,
    url: String,
}

#[derive(Deserialize)]
struct MojangVersion {
    #[serde(rename = "javaVersion")]
    java_version: Option<MojangJava>,
    downloads: MojangDownloads,
}

#[derive(Deserialize)]
struct MojangJava {
    #[serde(rename = "majorVersion")]
    major_version: u32,
}

#[derive(Deserialize)]
struct MojangDownloads {
    server: Option<MojangFile>,
}

#[derive(Deserialize)]
struct MojangFile {
    sha1: String,
    size: u64,
    url: String,
}

#[derive(Deserialize)]
struct PaperVersionList {
    versions: Vec<PaperVersionEntry>,
}

#[derive(Deserialize)]
struct PaperVersionEntry {
    version: PaperVersionInfo,
}

#[derive(Deserialize)]
struct PaperVersionInfo {
    id: String,
    java: PaperJava,
}

#[derive(Deserialize)]
struct PaperJava {
    version: PaperJavaVersion,
}

#[derive(Deserialize)]
struct PaperJavaVersion {
    minimum: u32,
}

#[derive(Deserialize)]
struct PaperBuild {
    /// "STABLE", "BETA" or "ALPHA".
    channel: String,
    downloads: HashMap<String, PaperFile>,
}

#[derive(Deserialize)]
struct PaperFile {
    checksums: PaperChecksums,
    size: u64,
    url: String,
}

#[derive(Deserialize)]
struct PaperChecksums {
    sha256: String,
}

#[derive(Deserialize)]
struct AdoptiumAsset {
    release_name: String,
    binary: AdoptiumBinary,
}

#[derive(Deserialize)]
struct AdoptiumBinary {
    package: AdoptiumPackage,
}

#[derive(Deserialize)]
struct AdoptiumPackage {
    link: String,
    /// SHA-256, as hex.
    checksum: String,
    size: u64,
}

#[derive(Deserialize)]
struct ZuluPackage {
    /// The file's name, e.g. "zulu25.38.201-ca-jre25.0.5.1-win_x64.zip".
    name: String,
    /// E.g. `[25, 0, 5, 1]`.
    java_version: Vec<u32>,
    download_url: String,
    sha256_hash: String,
    /// Rounded to 100 bytes.
    size: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA1_OF_HELLO: &str = "aaf4c61ddcc5e8a2dabede0f3b482cd9aea9434d";
    const SHA256_OF_HELLO: &str =
        "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";

    fn copy(expected: &Checksum) -> (Result<()>, Vec<u8>, u64) {
        let mut out = Vec::new();
        let mut seen = 0;
        let result = copy_verified(
            &mut "hello".as_bytes(),
            &mut out,
            expected,
            |n| seen = n,
            "test",
            Path::new("test"),
        );
        (result, out, seen)
    }

    #[test]
    fn skins_come_from_where_they_should() {
        let answer = |url: &str| serde_json::json!({ "SKIN": { "url": url } });
        assert_eq!(
            tlauncher_skin_url(&answer("http://auth.tlauncher.org/skin/skin_steve.png")).as_deref(),
            Some("https://auth.tlauncher.org/skin/skin_steve.png")
        );
        assert_eq!(tlauncher_skin_url(&serde_json::json!({})), None);
        for elsewhere in [
            "http://example.com/skin.png",
            "http://auth.tlauncher.org.example.com/skin.png",
            "file://auth.tlauncher.org/skin.png",
        ] {
            assert_eq!(tlauncher_skin_url(&answer(elsewhere)), None);
        }

        let json = r#"{"textures":{"SKIN":{"url":"http://textures.minecraft.net/texture/7fd9"}}}"#;
        let profile = SkinProfile {
            properties: vec![SkinProperty {
                name: "textures".into(),
                value: base64::prelude::BASE64_STANDARD.encode(json),
            }],
        };
        assert_eq!(
            profile.skin_url().as_deref(),
            Some("https://textures.minecraft.net/texture/7fd9")
        );
    }

    #[test]
    fn only_releases_are_listed() {
        let manifest: MojangManifest = serde_json::from_str(
            r#"{"latest": {"release": "26.4"}, "versions": [
                {"id": "26.5-snapshot-1", "type": "snapshot", "url": "x"},
                {"id": "26.4", "type": "release", "url": "x"},
                {"id": "26.4-rc-2", "type": "snapshot", "url": "x"},
                {"id": "26.3", "type": "release", "url": "x"},
                {"id": "b1.7.3", "type": "old_beta", "url": "x"}
            ]}"#,
        )
        .unwrap();
        assert_eq!(releases(manifest), ["26.4", "26.3"]);
    }

    #[test]
    fn copy_checks_sha1_and_sha256() {
        let (result, out, seen) = copy(&Checksum::Sha1(SHA1_OF_HELLO.into()));
        assert!(result.is_ok());
        assert_eq!(out, b"hello");
        assert_eq!(seen, 5);
        assert!(copy(&Checksum::Sha256(SHA256_OF_HELLO.into())).0.is_ok());
        assert!(
            copy(&Checksum::Sha256(SHA256_OF_HELLO.to_uppercase()))
                .0
                .is_ok()
        );
    }

    #[test]
    fn copy_rejects_wrong_checksum() {
        let (result, _, _) = copy(&Checksum::Sha1(SHA256_OF_HELLO.into()));
        assert!(matches!(result, Err(Error::ChecksumMismatch { .. })));
    }

    #[test]
    fn full_releases() {
        assert!(is_full_release("26.3"));
        assert!(is_full_release("1.21.4"));
        assert!(!is_full_release("26.4-rc-2"));
        assert!(!is_full_release("1.21.9-pre4"));
    }

    #[test]
    fn picks_newest_stable_build() {
        let json = r#"[
            {"id": 3, "channel": "ALPHA", "downloads": {}},
            {"id": 2, "channel": "STABLE", "downloads": {"server:default":
                {"checksums": {"sha256": "ab"}, "size": 1, "url": "https://example/2.jar"}}},
            {"id": 1, "channel": "STABLE", "downloads": {}}
        ]"#;
        let builds: Vec<PaperBuild> = serde_json::from_str(json).unwrap();
        let build = newest_stable(builds).unwrap();
        assert_eq!(
            build.downloads["server:default"].url,
            "https://example/2.jar"
        );

        let alpha_only: Vec<PaperBuild> =
            serde_json::from_str(r#"[{"channel": "ALPHA", "downloads": {}}]"#).unwrap();
        assert!(newest_stable(alpha_only).is_none());
    }

    #[test]
    fn picks_the_newest_zulu() {
        let packages = || -> Vec<ZuluPackage> {
            serde_json::from_str(
                r#"[
                {"name": "zulu25.34.17-ca-jre25.0.3-win_x64.zip", "java_version": [25, 0, 3],
                 "download_url": "https://example/3.zip", "sha256_hash": "aa", "size": 1},
                {"name": "zulu25.38.201-ca-jre25.0.5.1-win_x64.zip", "java_version": [25, 0, 5, 1],
                 "download_url": "https://example/5.zip", "sha256_hash": "bb", "size": 2}
            ]"#,
            )
            .unwrap()
        };
        let java = newest_zulu(packages(), 25).unwrap();
        assert_eq!(java.release, "zulu25.38.201-ca-jre25.0.5.1-win_x64");
        assert_eq!(java.url, "https://example/5.zip");
        assert_eq!(java.checksum, Checksum::Sha256("bb".into()));
        assert!(newest_zulu(packages(), 21).is_none());
    }

    #[test]
    fn each_system_asks_for_its_own_java() {
        let here = JavaSystem::HERE;
        if cfg!(windows) {
            assert_eq!(here, JavaSystem::WINDOWS);
        } else if cfg!(target_os = "macos") {
            assert_eq!((here.adoptium, here.azul), ("mac", "macos"));
        } else {
            assert_eq!((here.adoptium, here.azul), ("linux", "linux-glibc"));
        }
        // Only Windows gets a `.zip`.
        assert_eq!(here.archive == "zip", cfg!(windows));
        assert!(matches!(java_arch(), Ok("x64" | "aarch64")));
    }

    /// Installs a real Java from the fallback, whether or not Adoptium works.
    #[test]
    #[ignore]
    fn live_zulu_installs_and_runs() {
        let temp = tempfile::tempdir().unwrap();
        let catalog = Catalog::new();
        let download = catalog.zulu_java(25).unwrap();
        let java = crate::Oreyard::at(temp.path())
            .install_java(&download, &catalog, |_| {})
            .unwrap();
        assert!(java.major == 25 && java.safe, "{java:?}");
    }

    /// Talks to the real APIs, so it is skipped by default. Run it with:
    /// `cargo test -p oreyard-core -- --ignored`
    #[test]
    fn maven_names_become_paths_in_the_repository() {
        assert_eq!(
            maven_file("net.fabricmc:fabric-loader:0.20.1", "https://maven.fabricmc.net/"),
            Some((
                "net/fabricmc/fabric-loader/0.20.1/fabric-loader-0.20.1.jar".to_string(),
                "https://maven.fabricmc.net/net/fabricmc/fabric-loader/0.20.1/fabric-loader-0.20.1.jar"
                    .to_string()
            ))
        );
        let sponge = maven_file(
            "net.fabricmc:sponge-mixin:0.17.5+mixin.0.8.7",
            "https://m.org",
        );
        assert!(
            sponge
                .unwrap()
                .0
                .ends_with("sponge-mixin-0.17.5+mixin.0.8.7.jar")
        );
        // Never a path that leaves the folder, nor a repository without https.
        assert_eq!(maven_file("a:..:1", "https://m.org/"), None);
        assert_eq!(maven_file("a:b/../../x:1", "https://m.org/"), None);
        assert_eq!(maven_file("a:b", "https://m.org/"), None);
        assert_eq!(maven_file("a:b:1:extra", "https://m.org/"), None);
        assert_eq!(maven_file("a:b:1", "http://m.org/"), None);
    }

    #[test]
    #[ignore]
    fn live_apis_resolve_latest_versions() {
        let catalog = Catalog::new();
        for kind in [ServerKind::Vanilla, ServerKind::Paper, ServerKind::Fabric] {
            let version = catalog.latest_version(kind).unwrap();
            let jar = catalog.find_jar(kind, &version).unwrap();
            assert!(jar.url.starts_with("https://"), "{jar:?}");
            assert!(jar.java >= 8, "{jar:?}");
        }
        for kind in [ServerKind::Paper, ServerKind::Fabric] {
            let missing = catalog.find_jar(kind, "9.9.9").unwrap_err();
            assert!(matches!(missing, Error::UnknownVersion { .. }), "{missing}");
        }

        // Fabric: Mojang's jar, plus Fabric's own files, every one with a SHA-256.
        let fabric = catalog.find_jar(ServerKind::Fabric, "26.3").unwrap();
        let vanilla = catalog.find_jar(ServerKind::Vanilla, "26.3").unwrap();
        assert_eq!(fabric.url, vanilla.url);
        let launch = fabric.fabric.unwrap();
        assert!(launch.main_class.contains("Knot"), "{launch:?}");
        assert!(
            launch
                .libraries
                .iter()
                .any(|l| l.path.contains("fabric-loader"))
        );
        assert!(
            launch.libraries.iter().all(|l| l.sha256.len() == 64),
            "{launch:?}"
        );
        // 1.21 still needs Fabric's "intermediary" names, whose checksum comes from Maven.
        let older = catalog.find_jar(ServerKind::Fabric, "1.21.11").unwrap();
        assert!(
            older
                .fabric
                .unwrap()
                .libraries
                .iter()
                .any(|l| l.path.contains("intermediary"))
        );

        let java = catalog.find_java(21).unwrap();
        let archive = if cfg!(windows) { ".zip" } else { ".tar.gz" };
        assert!(java.url.ends_with(archive), "{java:?}");
    }
}
