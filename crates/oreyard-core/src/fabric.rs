//! Fabric: Mojang's own server with Fabric Loader on top, so it can load mods.
//!
//! A Fabric server folder holds Mojang's `server.jar` (as Vanilla does) and, in `.fabric/`,
//! Fabric's own jars plus `launch.json`, which says how to start the two together. Every file
//! is checked against its SHA-256 when it's downloaded. Starting reads only `launch.json`, so
//! it works without internet.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use crate::catalog::{Catalog, Checksum, FabricLaunch};
use crate::error::{Error, Result};
use crate::server::{CONFIG_FILE, ServerConfig, ServerKind};
use crate::{JAR_FILE, Oreyard, run};

/// Fabric's own folder inside a server folder.
pub const FABRIC_DIR: &str = ".fabric";
const LAUNCH_FILE: &str = "launch.json";
const LIBRARIES_DIR: &str = "libraries";

/// Downloads Fabric's jars into `<dir>/.fabric/`, then writes `launch.json`. `on_progress`
/// gets the bytes done so far, counting from `done_before` (what was downloaded already).
pub(crate) fn install(
    dir: &Path,
    launch: &FabricLaunch,
    catalog: &Catalog,
    done_before: u64,
    on_progress: &mut impl FnMut(u64),
) -> Result<()> {
    let fabric = dir.join(FABRIC_DIR);
    let mut done = done_before;
    for library in &launch.libraries {
        let dest = library_file(&fabric, &library.path);
        if let Some(folder) = dest.parent() {
            fs::create_dir_all(folder).map_err(|source| Error::Write {
                path: folder.to_path_buf(),
                source,
            })?;
        }
        let checksum = Checksum::Sha256(library.sha256.clone());
        catalog.download_file(&library.url, &checksum, &dest, |bytes| {
            on_progress(done + bytes)
        })?;
        done += library.size;
    }
    // Written last: a server only counts as Fabric-ready once it's there.
    let path = fabric.join(LAUNCH_FILE);
    let text = serde_json::to_string_pretty(launch).expect("a launch always turns into JSON");
    fs::write(&path, text).map_err(|source| Error::Write { path, source })
}

/// What comes after the memory options in the command that starts a Fabric server.
pub(crate) fn start_arguments(dir: &Path) -> Result<Vec<OsString>> {
    arguments(&read_launch(dir)?)
}

/// The version of Fabric Loader the server in `dir` runs, e.g. "0.20.1".
pub(crate) fn loader(dir: &Path) -> Result<String> {
    read_launch(dir).map(|launch| launch.loader)
}

/// What `install` wrote for the server in `dir`.
fn read_launch(dir: &Path) -> Result<FabricLaunch> {
    let path = dir.join(FABRIC_DIR).join(LAUNCH_FILE);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(Error::NoFabricLaunch { path });
        }
        Err(source) => return Err(Error::Read { path, source }),
    };
    serde_json::from_str(&text).map_err(|_| Error::NoFabricLaunch { path })
}

/// Where a library goes in `fabric` (the `.fabric` folder). Its path is a Maven one, with `/`
/// between folders: each folder is joined on its own, so Windows gets `\` all the way.
fn library_file(fabric: &Path, maven_path: &str) -> PathBuf {
    let mut file = fabric.join(LIBRARIES_DIR);
    file.extend(maven_path.split('/'));
    file
}

fn arguments(launch: &FabricLaunch) -> Result<Vec<OsString>> {
    // Relative paths: Java starts in the server folder.
    let jars = launch
        .libraries
        .iter()
        .map(|library| library_file(Path::new(FABRIC_DIR), &library.path));
    let classpath = std::env::join_paths(jars).map_err(|_| Error::BadFabricLibrary {
        name: "a path with the classpath separator in it".to_string(),
    })?;
    // Only Java's tuning options: nothing that could start something else.
    let mut arguments: Vec<OsString> = launch
        .jvm_args
        .iter()
        .filter(|option| option.starts_with("-XX:"))
        .map(OsString::from)
        .collect();
    // No windows: when something's wrong, Fabric opens one instead of saying it in the console.
    arguments.push("-Djava.awt.headless=true".into());
    arguments.push(format!("-Dfabric.gameJarPath={JAR_FILE}").into());
    arguments.push("-cp".into());
    arguments.push(classpath);
    arguments.push(launch.main_class.clone().into());
    arguments.push("nogui".into());
    Ok(arguments)
}

impl Oreyard {
    /// Changes a server between Vanilla and Fabric, keeping its world and everything else:
    /// Fabric runs Mojang's own server underneath. To Fabric, Fabric's files are downloaded
    /// (`on_progress` gets the bytes so far; their total is `ServerJar::download_size` less
    /// the jar). Back to Vanilla, they're removed; mods stay in `mods/`, which Vanilla ignores.
    /// Refused while the server runs, and for Paper, whose world folders are laid out
    /// differently.
    pub fn change_kind(
        &self,
        name: &str,
        kind: ServerKind,
        catalog: &Catalog,
        mut on_progress: impl FnMut(u64),
    ) -> Result<()> {
        let server = self.server(name)?;
        let dir = self.server_dir(name);
        let _lock = run::Lock::claim(&dir, name)?;
        let from = server.config.kind;
        if from == kind {
            return Ok(());
        }
        match (from, kind) {
            (ServerKind::Vanilla, ServerKind::Fabric) => {
                let jar = catalog.find_jar(ServerKind::Fabric, &server.config.version)?;
                let launch = jar
                    .fabric
                    .as_ref()
                    .expect("a Fabric jar has Fabric's files");
                // Anything half-done from an earlier try goes first.
                remove_fabric(&dir)?;
                // Fabric needs Mojang's own jar. A world made some other way may have another.
                let mut done = 0;
                let server_jar = dir.join(JAR_FILE);
                if !crate::catalog::file_matches(&server_jar, &jar.checksum) {
                    catalog.download(&jar, &server_jar, &mut on_progress)?;
                    done = jar.size;
                }
                install(&dir, launch, catalog, done, &mut on_progress)?;
            }
            (ServerKind::Fabric, ServerKind::Vanilla) => remove_fabric(&dir)?,
            _ => return Err(Error::CantChangeKind { from, to: kind }),
        }
        let config = ServerConfig {
            kind,
            ..server.config
        };
        config.save(&dir.join(CONFIG_FILE))
    }
}

fn remove_fabric(dir: &Path) -> Result<()> {
    let fabric: PathBuf = dir.join(FABRIC_DIR);
    match fs::remove_dir_all(&fabric) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Error::Write {
            path: fabric,
            source: e,
        }),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Library;

    fn launch() -> FabricLaunch {
        FabricLaunch {
            loader: "0.20.1".to_string(),
            main_class: "net.fabricmc.loader.impl.launch.knot.KnotServer".to_string(),
            jvm_args: vec![
                "-XX:+UnlockDiagnosticVMOptions".to_string(),
                "-javaagent:evil.jar".to_string(),
            ],
            libraries: ["a/b/1/b-1.jar", "c/d/2/d-2.jar"]
                .map(|path| Library {
                    path: path.to_string(),
                    url: format!("https://example.com/{path}"),
                    sha256: "0".repeat(64),
                    size: 10,
                })
                .to_vec(),
        }
    }

    #[test]
    fn starts_knot_with_fabrics_jars_and_mojangs_jar() {
        let arguments: Vec<String> = arguments(&launch())
            .unwrap()
            .into_iter()
            .map(|a| a.into_string().unwrap())
            .collect();
        let separator = if cfg!(windows) { ";" } else { ":" };
        let classpath = [
            ".fabric/libraries/a/b/1/b-1.jar",
            ".fabric/libraries/c/d/2/d-2.jar",
        ]
        .map(|p| p.replace('/', std::path::MAIN_SEPARATOR_STR))
        .join(separator);
        assert_eq!(
            arguments,
            [
                "-XX:+UnlockDiagnosticVMOptions",
                "-Djava.awt.headless=true",
                "-Dfabric.gameJarPath=server.jar",
                "-cp",
                &classpath,
                "net.fabricmc.loader.impl.launch.knot.KnotServer",
                "nogui",
            ]
        );
    }

    #[test]
    fn back_to_vanilla_keeps_the_world_and_mods_but_not_fabric() {
        let home = tempfile::tempdir().unwrap();
        let oreyard = Oreyard::at(home.path());
        let dir = oreyard.create_test_server("modded").unwrap();
        let mut config = ServerConfig::load(&dir.join(CONFIG_FILE)).unwrap();
        config.kind = ServerKind::Fabric;
        config.save(&dir.join(CONFIG_FILE)).unwrap();
        fs::create_dir_all(dir.join(FABRIC_DIR).join(LIBRARIES_DIR)).unwrap();
        fs::create_dir_all(dir.join("world")).unwrap();
        fs::create_dir_all(dir.join("mods")).unwrap();

        let catalog = Catalog::new();
        oreyard
            .change_kind("modded", ServerKind::Vanilla, &catalog, |_| {})
            .unwrap();
        assert_eq!(
            oreyard.server("modded").unwrap().config.kind,
            ServerKind::Vanilla
        );
        assert!(!dir.join(FABRIC_DIR).exists());
        assert!(dir.join("world").is_dir() && dir.join("mods").is_dir());

        // Paper keeps its worlds in other folders: not this way.
        let error = oreyard
            .change_kind("modded", ServerKind::Paper, &catalog, |_| {})
            .unwrap_err();
        assert!(matches!(error, Error::CantChangeKind { .. }), "{error}");
    }

    #[test]
    #[ignore = "downloads Fabric"]
    fn vanilla_becomes_fabric_with_its_files_checked() {
        let home = tempfile::tempdir().unwrap();
        let oreyard = Oreyard::at(home.path());
        let dir = oreyard.create_test_server("plain").unwrap();
        let mut config = ServerConfig::load(&dir.join(CONFIG_FILE)).unwrap();
        config.version = "26.3".to_string();
        config.save(&dir.join(CONFIG_FILE)).unwrap();

        let mut last = 0;
        oreyard
            .change_kind("plain", ServerKind::Fabric, &Catalog::new(), |bytes| {
                last = bytes
            })
            .unwrap();
        assert_eq!(
            oreyard.server("plain").unwrap().config.kind,
            ServerKind::Fabric
        );
        assert!(last > 0);
        // The test server had no jar of Mojang's: switching put one there.
        assert!(dir.join(JAR_FILE).metadata().unwrap().len() > 1_000_000);
        let arguments = start_arguments(&dir).unwrap();
        assert_eq!(arguments.last().unwrap(), "nogui");
        let jars = fs::read_dir(dir.join(FABRIC_DIR).join(LIBRARIES_DIR))
            .unwrap()
            .count();
        assert!(jars > 0);
    }

    #[test]
    fn a_server_without_its_launch_file_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let error = start_arguments(dir.path()).unwrap_err();
        assert!(matches!(error, Error::NoFabricLaunch { .. }), "{error}");
        fs::create_dir_all(dir.path().join(FABRIC_DIR)).unwrap();
        fs::write(dir.path().join(FABRIC_DIR).join(LAUNCH_FILE), "{not json").unwrap();
        let error = start_arguments(dir.path()).unwrap_err();
        assert!(matches!(error, Error::NoFabricLaunch { .. }), "{error}");
    }
}
