//! Is there a newer Oreyard? Asks GitHub for a project's releases and picks out the one to
//! offer, with the file that installs it on this PC. Nothing about the person or their servers
//! is sent.

use std::path::Path;

use semver::Version;
use serde::Deserialize;

use crate::{Catalog, Checksum, Result};

/// A release on GitHub; only the fields Oreyard uses.
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

/// A file of a release.
#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    /// "sha256:<hex>", worked out by GitHub itself.
    #[serde(default)]
    digest: Option<String>,
}

/// What a PC needs from a release.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Installer {
    /// `Oreyard-<version>-Setup.exe`
    Windows,
    /// `Oreyard-<version>-x86_64.AppImage`
    AppImage,
    /// `Oreyard-<version>-macOS.dmg`, for Apple's chips and Intel's.
    Mac,
}

impl Installer {
    /// The one this build of Oreyard uses.
    pub const HERE: Installer = if cfg!(windows) {
        Installer::Windows
    } else if cfg!(target_os = "macos") {
        Installer::Mac
    } else {
        Installer::AppImage
    };

    fn fits(self, file_name: &str) -> bool {
        match self {
            Installer::Windows => file_name.ends_with("-Setup.exe"),
            Installer::AppImage => file_name.ends_with("-x86_64.AppImage"),
            Installer::Mac => file_name.ends_with("-macOS.dmg"),
        }
    }
}

/// The file that installs a new version, and how to tell it arrived whole and unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateFile {
    /// "Oreyard-0.2.0-x86_64.AppImage"
    pub name: String,
    pub url: String,
    pub size: u64,
    sha256: String,
}

/// A version to update to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewVersion {
    /// "0.2.0"
    pub version: String,
    /// The release's tag on GitHub: "v0.2.0". Safe in a web address: it's a plain version.
    pub tag: String,
    /// The file that installs it here, if the release has one GitHub vouches for.
    pub file: Option<UpdateFile>,
}

impl Catalog {
    /// The newest release that's newer than `current`, if there is one. `releases_url` is a
    /// project's list of releases on GitHub:
    /// `https://api.github.com/repos/<owner>/<project>/releases`.
    pub fn newer_version(&self, releases_url: &str, current: &str) -> Result<Option<NewVersion>> {
        Ok(newest(
            self.get_json(releases_url)?,
            current,
            Installer::HERE,
        ))
    }

    /// Downloads a new version's file to `dest`, through `<dest>.part`, and checks it against
    /// GitHub's SHA-256: `dest` only ever holds the whole file, exactly as released.
    pub fn download_update(
        &self,
        file: &UpdateFile,
        dest: &Path,
        on_progress: impl FnMut(u64),
    ) -> Result<()> {
        let checksum = Checksum::Sha256(file.sha256.clone());
        self.download_file(&file.url, &checksum, dest, on_progress)
    }
}

/// The file for `installer` among a release's, if GitHub gave its SHA-256. Only from a web
/// address that's safe to fetch, and with a name that can be a file name as it is.
fn file_for(assets: Vec<Asset>, installer: Installer) -> Option<UpdateFile> {
    assets.into_iter().find_map(|asset| {
        let sha256 = asset.digest?.strip_prefix("sha256:")?.to_ascii_lowercase();
        let plain = !asset.name.is_empty()
            && !asset.name.starts_with('.')
            && asset
                .name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
        let ok = installer.fits(&asset.name)
            && plain
            && asset.browser_download_url.starts_with("https://")
            && sha256.len() == 64
            && sha256.chars().all(|c| c.is_ascii_hexdigit());
        ok.then_some(UpdateFile {
            name: asset.name,
            url: asset.browser_download_url,
            size: asset.size,
            sha256,
        })
    })
}

/// The newest release worth offering to someone on `current`. Test versions are only offered
/// to people already testing: on a test version, or on 0.x, which is all testing.
fn newest(releases: Vec<Release>, current: &str, installer: Installer) -> Option<NewVersion> {
    let current = Version::parse(current).ok()?;
    let testing = current.major == 0 || !current.pre.is_empty();
    releases
        .into_iter()
        .filter(|release| !release.draft)
        .filter_map(|release| {
            // Tags that aren't a version ("nightly") are skipped.
            let version = Version::parse(release.tag_name.trim_start_matches('v')).ok()?;
            let test = release.prerelease || !version.pre.is_empty();
            (version > current && (testing || !test)).then_some((
                version,
                release.tag_name,
                release.assets,
            ))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(version, tag, assets)| NewVersion {
            version: version.to_string(),
            tag,
            file: file_for(assets, installer),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offered(current: &str, releases: &str) -> Option<String> {
        let releases = serde_json::from_str(releases).unwrap();
        newest(releases, current, Installer::AppImage).map(|new| new.tag)
    }

    const SHA: &str = "3f0064ac8516fcd8dbfbd805110846e29e1a2913297735e6799c9e384d01fc07";

    fn release_with(assets: &str) -> Vec<Release> {
        serde_json::from_str(&format!(
            r#"[{{"tag_name": "v0.2.0", "assets": [{assets}]}}]"#
        ))
        .unwrap()
    }

    fn asset(name: &str, digest: &str) -> String {
        format!(
            r#"{{"name": "{name}", "size": 20, "digest": "{digest}",
                "browser_download_url": "https://github.com/oreyard/oreyard/releases/download/v0.2.0/{name}"}}"#
        )
    }

    #[test]
    fn each_pc_gets_its_own_file() {
        let both = format!(
            "{},{},{},{}",
            asset("Oreyard-0.2.0-macOS.dmg", &format!("sha256:{SHA}")),
            asset("Oreyard-0.2.0-Setup.exe", &format!("sha256:{SHA}")),
            asset("Oreyard-0.2.0-x86_64.AppImage", &format!("sha256:{SHA}")),
            asset("SHA256SUMS", &format!("sha256:{SHA}")),
        );
        let file = |installer| {
            newest(release_with(&both), "0.1.0", installer)
                .unwrap()
                .file
                .unwrap()
        };
        assert_eq!(file(Installer::Windows).name, "Oreyard-0.2.0-Setup.exe");
        assert_eq!(file(Installer::Mac).name, "Oreyard-0.2.0-macOS.dmg");
        let image = file(Installer::AppImage);
        assert_eq!(image.name, "Oreyard-0.2.0-x86_64.AppImage");
        assert_eq!(image.size, 20);
        assert_eq!(image.sha256, SHA);
        assert!(image.url.ends_with("/v0.2.0/Oreyard-0.2.0-x86_64.AppImage"));
    }

    #[test]
    fn the_commands_files_are_never_picked() {
        // Other files in a release, listed before the app's, are never picked: like the
        // `oreyard` command's own downloads, which releases had up to 0.1.9.
        let sum = format!("sha256:{SHA}");
        let all = format!(
            "{},{},{},{},{},{}",
            asset("oreyard-v0.2.0-linux-x86_64.tar.gz", &sum),
            asset("oreyard-v0.2.0-windows-x86_64.zip", &sum),
            asset("Oreyard-0.2.0-Setup.exe", &sum),
            asset("Oreyard-0.2.0-x86_64.AppImage", &sum),
            asset("Oreyard-0.2.0-macOS.dmg", &sum),
            asset("SHA256SUMS", &sum),
        );
        let file = |installer| {
            newest(release_with(&all), "0.1.0", installer)
                .unwrap()
                .file
                .unwrap()
                .name
        };
        assert_eq!(file(Installer::Windows), "Oreyard-0.2.0-Setup.exe");
        assert_eq!(file(Installer::AppImage), "Oreyard-0.2.0-x86_64.AppImage");
        assert_eq!(file(Installer::Mac), "Oreyard-0.2.0-macOS.dmg");
    }

    #[test]
    fn a_release_without_a_mac_file_installs_nothing_on_a_mac() {
        // Like every release up to 0.1.10: the version is offered, its page opens.
        let sum = format!("sha256:{SHA}");
        let linux_and_windows = format!(
            "{},{}",
            asset("Oreyard-0.2.0-Setup.exe", &sum),
            asset("Oreyard-0.2.0-x86_64.AppImage", &sum),
        );
        let new = newest(release_with(&linux_and_windows), "0.1.0", Installer::Mac).unwrap();
        assert_eq!(new.tag, "v0.2.0");
        assert_eq!(new.file, None);
    }

    #[test]
    fn no_file_without_githubs_checksum() {
        let file = |assets: &str| {
            newest(release_with(assets), "0.1.0", Installer::AppImage)
                .unwrap()
                .file
        };
        let name = "Oreyard-0.2.0-x86_64.AppImage";
        // The version is still offered (as a page), just not installed in one click.
        assert_eq!(file(""), None);
        assert_eq!(file(&asset(name, "")), None);
        assert_eq!(file(&asset(name, &format!("md5:{SHA}"))), None);
        assert_eq!(file(&asset(name, "sha256:abc")), None);
        assert_eq!(
            file(&asset("../x-x86_64.AppImage", &format!("sha256:{SHA}"))),
            None
        );
        let plain_http = asset(name, &format!("sha256:{SHA}")).replace("https://", "http://");
        assert_eq!(file(&plain_http), None);
    }

    #[test]
    fn offers_the_newest_version_whatever_the_order() {
        let list = r#"[{"tag_name": "v0.9.0"}, {"tag_name": "v0.10.0"}, {"tag_name": "v0.2.0"}]"#;
        // By number, not by letter: 0.10 is newer than 0.9.
        assert_eq!(offered("0.1.0", list).as_deref(), Some("v0.10.0"));
        assert_eq!(offered("0.9.0", list).as_deref(), Some("v0.10.0"));
    }

    #[test]
    fn nothing_to_offer() {
        assert_eq!(offered("0.1.0", "[]"), None);
        assert_eq!(offered("0.2.0", r#"[{"tag_name": "v0.2.0"}]"#), None);
        assert_eq!(offered("0.3.0", r#"[{"tag_name": "v0.2.0"}]"#), None);
        assert_eq!(offered("0.1.0", r#"[{"tag_name": "nightly"}]"#), None);
        assert_eq!(
            offered("0.1.0", r#"[{"tag_name": "v0.2.0", "draft": true}]"#),
            None
        );
    }

    #[test]
    fn test_versions_are_for_testers() {
        let list = r#"[{"tag_name": "v2.0.0-beta.1"}, {"tag_name": "v1.9.0", "prerelease": true},
                       {"tag_name": "v1.1.0"}]"#;
        assert_eq!(offered("1.0.0", list).as_deref(), Some("v1.1.0"));
        assert_eq!(offered("0.1.0", list).as_deref(), Some("v2.0.0-beta.1"));
        assert_eq!(
            offered("1.0.0-beta.1", list).as_deref(),
            Some("v2.0.0-beta.1")
        );
        // A finished version is newer than its own tests.
        let done = r#"[{"tag_name": "v0.2.0"}]"#;
        assert_eq!(offered("0.2.0-beta.3", done).as_deref(), Some("v0.2.0"));
    }

    /// `cargo test -p oreyard-core -- --ignored`
    #[test]
    #[ignore]
    fn github_answers() {
        let url = "https://api.github.com/repos/oreyard/oreyard/releases";
        // Nothing is newer than this, but the list has to arrive and make sense.
        let newer = Catalog::new().newer_version(url, "9999.0.0").unwrap();
        assert_eq!(newer, None);
        // And the newest release has a file this PC can install, with GitHub's checksum.
        let newest = Catalog::new().newer_version(url, "0.0.1").unwrap().unwrap();
        assert!(newest.file.is_some());
    }
}
