//! A world as a .zip, to give to a friend: made from one of its backups, and laid out the way
//! single player keeps a world. So it opens in "Bring a world" on another PC, and in
//! Minecraft itself once it's unzipped into `saves`.

use std::fs::File;
use std::io::{self, BufWriter, Read};
use std::path::{Component, Path, PathBuf};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::Oreyard;
use crate::error::{Error, Result};
use crate::platform;

/// Where older Paper versions keep the Nether and the End: in which folder next to the world,
/// and where single player keeps them, inside it.
const NEXT_TO_IT: [(&str, &str); 2] = [("_nether", "DIM-1"), ("_the_end", "DIM1")];

impl Oreyard {
    /// Writes the world in one of a server's backups to `dest` as a .zip, with everything in
    /// one folder named `folder`. `on_progress` gets how much of the backup is read so far and
    /// how big it is. The zip only appears once it's whole.
    pub fn backup_as_zip(
        &self,
        name: &str,
        backup: &str,
        folder: &str,
        dest: &Path,
        mut on_progress: impl FnMut(u64, u64),
    ) -> Result<()> {
        let backup = self.find_backup(name, backup)?;
        let level = crate::properties::read_property(&self.server_dir(name), "level-name")
            .filter(|level| !level.is_empty())
            .unwrap_or_else(|| "world".to_string());
        let part = PathBuf::from(format!("{}.part", dest.display()));
        let write_error = |source| Error::Write {
            path: dest.to_path_buf(),
            source,
        };
        let read_error = |source| Error::Unpack {
            path: backup.path.clone(),
            source,
        };

        let result = (|| {
            let file = File::open(&backup.path).map_err(read_error)?;
            let size = backup.size;
            let counted = Counted {
                inner: file,
                read: 0,
                on_progress: &mut on_progress,
                size,
            };
            let decoder = zstd::stream::read::Decoder::new(counted).map_err(read_error)?;
            let mut tar = tar::Archive::new(decoder);
            let out = File::create(&part).map_err(write_error)?;
            let mut zip = ZipWriter::new(BufWriter::new(out));
            let options =
                SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            zip.add_directory(format!("{folder}/"), options)
                .map_err(|e| write_error(e.into()))?;
            for entry in tar.entries().map_err(read_error)? {
                let mut entry = entry.map_err(read_error)?;
                if !entry.header().entry_type().is_file() {
                    continue;
                }
                let path = entry.path().map_err(read_error)?.into_owned();
                let Some(inside) = place_in_zip(&path, &level) else {
                    continue;
                };
                let large = entry.header().size().unwrap_or(0) >= u32::MAX as u64;
                zip.start_file(format!("{folder}/{inside}"), options.large_file(large))
                    .map_err(|e| write_error(e.into()))?;
                io::copy(&mut entry, &mut zip).map_err(write_error)?;
            }
            zip.finish()
                .map_err(|e| write_error(e.into()))?
                .into_inner()
                .map_err(|e| write_error(e.into_error()))?
                .sync_all()
                .map_err(write_error)?;
            platform::rename(&part, dest).map_err(write_error)
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        result
    }
}

/// Where a file from a backup goes in the zip's folder, as single player lays a world out:
/// `world/level.dat` is `level.dat`, Paper's `world_nether/DIM-1/region/r.0.0.mca` is
/// `DIM-1/region/r.0.0.mca`. `None` for what isn't part of the world (the rest of Paper's
/// side folders), and for anything that isn't a plain path.
fn place_in_zip(path: &Path, level: &str) -> Option<String> {
    let parts: Vec<&str> = path
        .components()
        .map(|part| match part {
            Component::Normal(part) => part.to_str(),
            _ => None,
        })
        .collect::<Option<_>>()?;
    let (top, rest) = parts.split_first()?;
    if rest.is_empty() {
        return None;
    }
    if *top == level {
        return Some(rest.join("/"));
    }
    NEXT_TO_IT.iter().find_map(|(end, inside)| {
        (*top == format!("{level}{end}") && rest.len() > 1 && rest[0] == *inside)
            .then(|| rest.join("/"))
    })
}

/// A name for the zip and its folder, from the world's name: without the characters Windows
/// doesn't allow in file names. "Sky Islands" stays "Sky Islands".
pub fn zip_folder_name(title: &str) -> String {
    let name: String = title
        .chars()
        .filter(|c| {
            !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') && !c.is_control()
        })
        .collect();
    let name = name.trim().trim_end_matches('.').trim().to_string();
    if name.is_empty() {
        "World".to_string()
    } else {
        name
    }
}

/// Reads a file and says how much of it is read.
struct Counted<'a, R, F: FnMut(u64, u64)> {
    inner: R,
    read: u64,
    size: u64,
    on_progress: &'a mut F,
}

impl<R: Read, F: FnMut(u64, u64)> Read for Counted<'_, R, F> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.read += n as u64;
        (self.on_progress)(self.read, self.size);
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::Read;

    use super::*;
    use crate::World;

    fn server_with_world() -> (tempfile::TempDir, Oreyard) {
        let home = tempfile::tempdir().unwrap();
        let oreyard = Oreyard::at(home.path());
        let dir = oreyard.server_dir("paper");
        fs::create_dir_all(dir.join("world/region")).unwrap();
        fs::create_dir_all(dir.join("world_nether/DIM-1/region")).unwrap();
        fs::create_dir_all(dir.join("world_the_end/DIM1/region")).unwrap();
        crate::tests::paper_config()
            .save(&dir.join(crate::CONFIG_FILE))
            .unwrap();
        fs::write(
            dir.join("world/level.dat"),
            crate::bring::tests::level_dat(&[]),
        )
        .unwrap();
        fs::write(dir.join("world/region/r.0.0.mca"), b"overworld").unwrap();
        fs::write(dir.join("world_nether/level.dat"), b"paper's own").unwrap();
        fs::write(dir.join("world_nether/DIM-1/region/r.0.0.mca"), b"nether").unwrap();
        fs::write(dir.join("world_the_end/DIM1/region/r.0.0.mca"), b"end").unwrap();
        (home, oreyard)
    }

    #[test]
    fn a_backup_becomes_a_single_player_world_in_one_folder() {
        let (home, oreyard) = server_with_world();
        let backup = oreyard.backup("paper").unwrap();
        let dest = home.path().join("Sky Islands.zip");
        let mut last = (0, 0);
        oreyard
            .backup_as_zip(
                "paper",
                &backup.file_name,
                "Sky Islands",
                &dest,
                |read, all| last = (read, all),
            )
            .unwrap();
        assert!(last.0 > 0 && last.1 == backup.size);
        assert!(!home.path().join("Sky Islands.zip.part").exists());

        let mut zip = zip::ZipArchive::new(File::open(&dest).unwrap()).unwrap();
        let mut names: Vec<String> = zip
            .file_names()
            .map(|name| name.unwrap().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "Sky Islands/",
                "Sky Islands/DIM-1/region/r.0.0.mca",
                "Sky Islands/DIM1/region/r.0.0.mca",
                "Sky Islands/level.dat",
                "Sky Islands/region/r.0.0.mca",
            ]
        );
        let mut nether = String::new();
        zip.by_name("Sky Islands/DIM-1/region/r.0.0.mca")
            .unwrap()
            .read_to_string(&mut nether)
            .unwrap();
        assert_eq!(nether, "nether");

        // And "Bring a world" opens it.
        World::open(&dest).unwrap();
    }

    #[test]
    fn a_missing_backup_leaves_nothing_behind() {
        let (home, oreyard) = server_with_world();
        let dest = home.path().join("x.zip");
        assert!(
            oreyard
                .backup_as_zip("paper", "nope.tar.zst", "x", &dest, |_, _| {})
                .is_err()
        );
        assert!(!dest.exists());
        assert!(!home.path().join("x.zip.part").exists());
    }

    #[test]
    fn only_the_world_goes_in() {
        let place = |path: &str| place_in_zip(Path::new(path), "world");
        assert_eq!(place("world/level.dat").as_deref(), Some("level.dat"));
        assert_eq!(
            place("world/region/r.0.0.mca").as_deref(),
            Some("region/r.0.0.mca")
        );
        assert_eq!(
            place("world_nether/DIM-1/region/a").as_deref(),
            Some("DIM-1/region/a")
        );
        assert_eq!(
            place("world_the_end/DIM1/data/b").as_deref(),
            Some("DIM1/data/b")
        );
        assert_eq!(place("world_nether/level.dat"), None);
        assert_eq!(place("world"), None);
        assert_eq!(place("other/level.dat"), None);
        assert_eq!(place("world/../etc/passwd"), None);
    }

    #[test]
    fn folder_names_windows_allows() {
        assert_eq!(zip_folder_name("Sky Islands"), "Sky Islands");
        assert_eq!(zip_folder_name("Riya's World"), "Riya's World");
        assert_eq!(zip_folder_name("a/b:c?"), "abc");
        assert_eq!(zip_folder_name(" ... "), "World");
        assert_eq!(zip_folder_name("end."), "end");
    }
}
