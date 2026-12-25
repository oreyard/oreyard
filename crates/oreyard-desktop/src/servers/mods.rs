//! Mods in Fabric worlds, plugins in Paper worlds and data packs in any world: putting them in,
//! taking them out and updating them, each on a thread of its own; and the resource pack a world
//! offers. A world that's on is stopped first and started again after: a mod only loads when
//! the server starts, Java holds the files open while it runs, and the server reads
//! `server.properties` (where the resource pack is named) only when it starts.
//!
//! Also the world's shader (any type of world), which only changes Oreyard's list: the server
//! never runs it, so picking one needs no restart. And the mods' pictures, fetched one after the
//! other in the back and kept for the window.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use gpui::{Context, Image, ImageFormat};
use oreyard_core::{Addon, Flavor, ModChange, Modrinth, Oreyard, ResourcePack, ServerKind, Shelf};

use super::{Next, Servers, Task, sentence};

/// What a world takes, in words: ("mod", "mods"), or ("plugin", "plugins") in a Paper world.
pub fn addon_words(kind: ServerKind) -> (&'static str, &'static str) {
    match Flavor::of(kind) {
        Some(Flavor::Plugins) => ("plugin", "plugins"),
        _ => ("mod", "mods"),
    }
}

/// Updates are looked for at most this often, while the Mods page is open.
const LOOK_FOR_UPDATES_EVERY: Duration = Duration::from_secs(30 * 60);
/// After a look that failed (no internet), the next one is this much later.
const LOOK_AGAIN_AFTER: Duration = Duration::from_secs(60);

/// A change to a world's mods (or plugins, or data packs), or to its resource pack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModAction {
    /// `icon`: its picture, to show while it comes in.
    Add {
        shelf: Shelf,
        project: String,
        title: String,
        icon: Option<String>,
    },
    Remove {
        shelf: Shelf,
        project: String,
        title: String,
    },
    /// These projects (mods and data packs alike), to their newest versions.
    Update { projects: Vec<String> },
    /// Offer this resource pack, in place of the one before.
    ResourcePack {
        project: String,
        title: String,
        icon: Option<String>,
    },
    /// Stop offering the resource pack `project`.
    NoResourcePack { project: String, title: String },
}

impl ModAction {
    /// Whether this change is about `project`.
    pub fn touches(&self, project: &str) -> bool {
        match self {
            ModAction::Add { project: p, .. }
            | ModAction::Remove { project: p, .. }
            | ModAction::ResourcePack { project: p, .. }
            | ModAction::NoResourcePack { project: p, .. } => p == project,
            ModAction::Update { projects } => projects.iter().any(|p| p == project),
        }
    }

    /// Whether it changes mods (or plugins): only worlds that take them can.
    fn needs_mods(&self) -> bool {
        matches!(
            self,
            ModAction::Add {
                shelf: Shelf::Mods,
                ..
            } | ModAction::Remove {
                shelf: Shelf::Mods,
                ..
            }
        )
    }
}

/// A change to the mods that's under way.
#[derive(Clone, Debug)]
pub struct ModWork {
    pub action: ModAction,
    /// How far the downloads are (0 to 1); `None` while the world is still stopping.
    pub progress: Option<f32>,
}

/// The mods' pictures, by their address.
#[derive(Default)]
pub struct ModIcons {
    ready: HashMap<String, Arc<Image>>,
    asked: HashSet<String>,
}

impl ModIcons {
    pub fn get(&self, url: &str) -> Option<Arc<Image>> {
        self.ready.get(url).cloned()
    }
}

impl Servers {
    /// Makes a change to a world's mods. A world that's on is stopped for it and started again
    /// after.
    pub fn change_mods(&mut self, name: &str, action: ModAction, cx: &mut Context<Servers>) {
        if let Some(reason) = self.busy_reason(name) {
            return self.say(name, reason, false, cx);
        }
        let Some(entry) = self.entry_mut(name) else {
            return;
        };
        if action.needs_mods() && Flavor::of(entry.server.config.kind).is_none() {
            return;
        }
        if entry.takes_commands() {
            entry.mod_work = Some(ModWork {
                action: action.clone(),
                progress: None,
            });
            entry.next = Some(Next::Mods(action));
            self.stop(name, cx);
            return;
        }
        self.mods_now(name, action, false, cx);
    }

    /// Makes the change now: the world is off.
    pub(super) fn mods_now(
        &mut self,
        name: &str,
        action: ModAction,
        start_after: bool,
        cx: &mut Context<Servers>,
    ) {
        let Some(oreyard) = self.oreyard.clone() else {
            return;
        };
        let Some(entry) = self.entry_mut(name) else {
            return;
        };
        entry.task = Some(Task::Saving);
        entry.mod_work = Some(ModWork {
            action: action.clone(),
            progress: Some(0.),
        });
        let (progress_sender, progress) = async_channel::bounded::<f32>(1);
        let (sender, receiver) = async_channel::bounded(1);
        let owned_name = name.to_string();
        let work = action.clone();
        thread::spawn(move || {
            let modrinth = Modrinth::new();
            let mut last = 0.;
            let on_progress = |done: u64, total: u64| {
                let part = if total == 0 {
                    0.
                } else {
                    done as f32 / total as f32
                };
                // Only every whole percent: the window doesn't need more.
                if part - last >= 0.01 || part >= 1. {
                    last = part;
                    let _ = progress_sender.try_send(part);
                }
            };
            let result = match &work {
                ModAction::Add { shelf, project, .. } => {
                    oreyard.add_to(&owned_name, *shelf, project, &modrinth, on_progress)
                }
                ModAction::Remove { shelf, project, .. } => {
                    oreyard.remove_from(&owned_name, *shelf, project)
                }
                ModAction::Update { projects } => {
                    update_both(&oreyard, &owned_name, projects, &modrinth, on_progress)
                }
                ModAction::ResourcePack { project, .. } => oreyard
                    .set_resource_pack(&owned_name, project, &modrinth)
                    .map(|_| ModChange::default()),
                ModAction::NoResourcePack { .. } => oreyard
                    .remove_resource_pack(&owned_name)
                    .map(|_| ModChange::default()),
            };
            drop(progress_sender);
            let lists = Lists {
                mods: oreyard.mods(&owned_name).unwrap_or_default(),
                datapacks: (oreyard.list_of(&owned_name, Shelf::DataPacks)).unwrap_or_default(),
                resource_pack: oreyard.resource_pack(&owned_name).ok().flatten(),
            };
            let _ = sender.send_blocking((result.map_err(|e| e.to_string()), lists));
        });
        let name = name.to_string();
        let watched = name.clone();
        cx.spawn(async move |servers, cx| {
            while let Ok(part) = progress.recv().await {
                let _ = servers.update(cx, |servers, cx| {
                    if let Some(work) = servers
                        .entry_mut(&watched)
                        .and_then(|entry| entry.mod_work.as_mut())
                    {
                        work.progress = Some(part);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
        cx.spawn(async move |servers, cx| {
            let Ok((result, lists)) = receiver.recv().await else {
                return;
            };
            let _ = servers.update(cx, |servers, cx| {
                servers.reread(&name);
                if let Some(entry) = servers.entry_mut(&name) {
                    entry.task = None;
                    entry.mod_work = None;
                    entry.mods = lists.mods;
                    entry.datapacks = lists.datapacks;
                    entry.resource_pack = lists.resource_pack;
                    if let Ok(change) = &result {
                        let changed: Vec<&str> = (change.updated.iter())
                            .chain(&change.added)
                            .chain(&change.removed)
                            .map(|addon| addon.project_id.as_str())
                            .collect();
                        (entry.mod_updates)
                            .retain(|update| !changed.contains(&update.project_id.as_str()));
                    }
                }
                let icons: Vec<String> = servers
                    .entry(&name)
                    .map(|entry| {
                        (entry.mods.iter())
                            .chain(&entry.datapacks)
                            .chain(entry.resource_pack.iter().map(|r| &r.pack))
                            .filter_map(|m| m.icon_url.clone())
                            .collect()
                    })
                    .unwrap_or_default();
                servers.want_icons(icons, cx);
                match result {
                    Ok(change) => {
                        let (one, many) = match &action {
                            ModAction::Add {
                                shelf: Shelf::DataPacks,
                                ..
                            } => ("data pack", "data packs"),
                            _ => (servers.entry(&name))
                                .map_or(("mod", "mods"), |e| addon_words(e.server.config.kind)),
                        };
                        let words = match &action {
                            ModAction::Add { title, .. } => match change.added.len() {
                                0 | 1 => format!("{title} is in your world."),
                                2 => format!("{title} is in your world, with 1 {one} it needs."),
                                n => format!(
                                    "{title} is in your world, with {} {many} it needs.",
                                    n - 1
                                ),
                            },
                            ModAction::Remove { title, .. } => {
                                format!("{title} is out of your world.")
                            }
                            ModAction::Update { .. } => match change.updated.as_slice() {
                                [] => "Everything is up to date.".to_string(),
                                [just] => format!("{} is up to date.", just.title),
                                all => format!("{} are up to date.", all.len()),
                            },
                            ModAction::ResourcePack { title, .. } => {
                                format!("Friends get {title} when they join.")
                            }
                            ModAction::NoResourcePack { title, .. } => {
                                format!("{title} is no longer offered.")
                            }
                        };
                        servers.say(&name, words, true, cx);
                    }
                    Err(error) => servers.say(&name, sentence(&error), false, cx),
                }
                // Whatever happened, the world goes back on if it was on.
                if start_after {
                    servers.start(&name, cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// "Pack for friends": saves the friends' pack at `dest`.
    pub fn save_pack(&mut self, name: &str, dest: PathBuf, cx: &mut Context<Servers>) {
        let Some(oreyard) = self.oreyard.clone() else {
            return;
        };
        let Some(entry) = self.entry_mut(name) else {
            return;
        };
        if entry.packing {
            return;
        }
        entry.packing = true;
        let saved_as = dest
            .file_name()
            .map(|file| file.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (sender, receiver) = async_channel::bounded(1);
        let owned_name = name.to_string();
        thread::spawn(move || {
            let result = oreyard.save_friends_pack(&owned_name, &Modrinth::new(), &dest);
            let _ = sender.send_blocking(result.map_err(|error| error.to_string()));
        });
        let name = name.to_string();
        cx.spawn(async move |servers, cx| {
            let Ok(result) = receiver.recv().await else {
                return;
            };
            let _ = servers.update(cx, |servers, cx| {
                if let Some(entry) = servers.entry_mut(&name) {
                    entry.packing = false;
                }
                match result {
                    Ok(_) => servers.say(
                        &name,
                        format!("Saved {saved_as}. Send it to your friends."),
                        true,
                        cx,
                    ),
                    Err(error) => servers.say(&name, sentence(&error), false, cx),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Picks the world's shader (`project`: its id), on a thread: Modrinth is asked which
    /// version, and for Iris. `quiet`: no message (the shader picked again for a new Minecraft
    /// version).
    pub fn pick_shader(
        &mut self,
        name: &str,
        project: &str,
        quiet: bool,
        cx: &mut Context<Servers>,
    ) {
        let Some(oreyard) = self.oreyard.clone() else {
            return;
        };
        let Some(entry) = self.entry_mut(name) else {
            return;
        };
        if entry.picking_shader.is_some() {
            return;
        }
        entry.picking_shader = Some(project.to_string());
        let (sender, receiver) = async_channel::bounded(1);
        let (owned_name, owned_project) = (name.to_string(), project.to_string());
        thread::spawn(move || {
            let result = oreyard.set_shader(&owned_name, &owned_project, &Modrinth::new());
            let _ = sender.send_blocking(result.map_err(|error| error.to_string()));
        });
        let name = name.to_string();
        cx.spawn(async move |servers, cx| {
            let Ok(result) = receiver.recv().await else {
                return;
            };
            let _ = servers.update(cx, |servers, cx| {
                let Some(entry) = servers.entry_mut(&name) else {
                    return;
                };
                entry.picking_shader = None;
                match result {
                    Ok(shader) => {
                        let title = shader.pack.title.clone();
                        let icon = shader.pack.icon_url.clone();
                        entry.shader = Some(shader);
                        servers.want_icons(icon.into_iter().collect(), cx);
                        if !quiet {
                            let words =
                                format!("{title} is your world's shader, in the friends' pack.");
                            servers.say(&name, words, true, cx);
                        }
                    }
                    Err(_) if quiet => {}
                    Err(error) => servers.say(&name, sentence(&error), false, cx),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Takes the world's shader away.
    pub fn remove_shader(&mut self, name: &str, cx: &mut Context<Servers>) {
        let Some(oreyard) = self.oreyard.clone() else {
            return;
        };
        match oreyard.remove_shader(name) {
            Ok(gone) => {
                if let Some(entry) = self.entry_mut(name) {
                    entry.shader = None;
                }
                if let Some(gone) = gone {
                    let words = format!("{} is out of your world.", gone.pack.title);
                    self.say(name, words, true, cx);
                }
            }
            Err(error) => self.say(name, sentence(&error.to_string()), false, cx),
        }
        cx.notify();
    }

    /// The Mods page shows this world: its mods' pictures, and now and then a look for newer
    /// versions of them. Called every time the page is drawn; does nothing that's done.
    pub fn mods_shown(&mut self, name: &str, cx: &mut Context<Servers>) {
        let Some(oreyard) = self.oreyard.clone() else {
            return;
        };
        let Some(entry) = self.entry_mut(name) else {
            return;
        };
        let icons: Vec<String> = (entry.mods.iter())
            .chain(&entry.datapacks)
            .chain(entry.resource_pack.iter().map(|r| &r.pack))
            .chain(
                entry
                    .shader
                    .iter()
                    .flat_map(|s| std::iter::once(&s.pack).chain(&s.with)),
            )
            .filter_map(|m| m.icon_url.clone())
            .collect();
        let due = entry
            .mod_updates_looked
            .is_none_or(|at| at.elapsed() >= LOOK_FOR_UPDATES_EVERY);
        // A shader picked for the Minecraft version from before: picked again for this one.
        let stale_shader = (entry.shader.as_ref())
            .filter(|shader| shader.game != entry.server.config.version)
            .map(|shader| shader.pack.project_id.clone())
            .filter(|_| due && entry.picking_shader.is_none());
        let takes = Flavor::of(entry.server.config.kind).is_some();
        let mods = takes && !entry.mods.is_empty();
        let datapacks = !entry.datapacks.is_empty();
        if due && (stale_shader.is_some() || mods || datapacks) {
            entry.mod_updates_looked = Some(Instant::now());
        }
        if let Some(project) = stale_shader {
            self.pick_shader(name, &project, true, cx);
        }
        if self.entry(name).is_none() {
            return;
        }
        if due && (mods || datapacks) {
            let (sender, receiver) = async_channel::bounded(1);
            let owned_name = name.to_string();
            thread::spawn(move || {
                let modrinth = Modrinth::new();
                let look = |shelf, there: bool| match there {
                    true => oreyard.updates_in(&owned_name, shelf, &modrinth),
                    false => Ok(Vec::new()),
                };
                let found = look(Shelf::Mods, mods).and_then(|mut updates| {
                    updates.extend(look(Shelf::DataPacks, datapacks)?);
                    Ok(updates)
                });
                let _ = sender.send_blocking(found);
            });
            let name = name.to_string();
            cx.spawn(async move |servers, cx| {
                let Ok(result) = receiver.recv().await else {
                    return;
                };
                let _ = servers.update(cx, |servers, cx| {
                    let Some(entry) = servers.entry_mut(&name) else {
                        return;
                    };
                    match result {
                        Ok(updates) => entry.mod_updates = updates,
                        // Without internet: again in a minute (the page is drawn far more
                        // often, and a failure draws it again).
                        Err(_) => {
                            entry.mod_updates_looked = Instant::now()
                                .checked_sub(LOOK_FOR_UPDATES_EVERY - LOOK_AGAIN_AFTER)
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
        }
        self.want_icons(icons, cx);
    }

    /// Fetches these pictures, if they weren't asked for yet: one after the other, on a
    /// thread for this group of them.
    pub fn want_icons(&mut self, urls: Vec<String>, cx: &mut Context<Servers>) {
        let Some(oreyard) = self.oreyard.clone() else {
            return;
        };
        let wanted: Vec<String> = urls
            .into_iter()
            .filter(|url| self.mod_icons.asked.insert(url.clone()))
            .collect();
        if wanted.is_empty() {
            return;
        }
        let (sender, receiver) = async_channel::unbounded();
        thread::spawn(move || {
            for url in wanted {
                let bytes = oreyard
                    .mod_icon(&url)
                    .ok()
                    .flatten()
                    .and_then(|file| std::fs::read(file).ok());
                if sender.send_blocking((url, bytes)).is_err() {
                    return;
                }
            }
        });
        cx.spawn(async move |servers, cx| {
            while let Ok((url, bytes)) = receiver.recv().await {
                let _ = servers.update(cx, |servers, cx| {
                    let icons = &mut servers.mod_icons;
                    match bytes.and_then(|b| image_format(&b).map(|format| (b, format))) {
                        Some((bytes, format)) => {
                            let image = Arc::new(Image::from_bytes(format, bytes));
                            icons.ready.insert(url, image);
                            cx.notify();
                        }
                        // Tried again the next time it's wanted.
                        None => {
                            icons.asked.remove(&url);
                        }
                    }
                });
            }
        })
        .detach();
    }
}

/// What kind of picture these bytes are, by how they start.
fn image_format(bytes: &[u8]) -> Option<ImageFormat> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some(ImageFormat::Png),
        [b'G', b'I', b'F', b'8', ..] => Some(ImageFormat::Gif),
        [0xFF, 0xD8, 0xFF, ..] => Some(ImageFormat::Jpeg),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some(ImageFormat::Webp),
        _ => None,
    }
}

/// What Oreyard put in a world, read again after a change.
struct Lists {
    mods: Vec<Addon>,
    datapacks: Vec<Addon>,
    resource_pack: Option<ResourcePack>,
}

/// Updates `projects`, each on the list it's on (mods or data packs), as one change.
fn update_both(
    oreyard: &Oreyard,
    name: &str,
    projects: &[String],
    modrinth: &Modrinth,
    mut on_progress: impl FnMut(u64, u64),
) -> oreyard_core::Result<ModChange> {
    let datapacks = oreyard.list_of(name, Shelf::DataPacks)?;
    let (packs, mods): (Vec<String>, Vec<String>) =
        (projects.iter().cloned()).partition(|p| datapacks.iter().any(|d| d.project_id == *p));
    let mut change = ModChange::default();
    for (shelf, projects) in [(Shelf::Mods, mods), (Shelf::DataPacks, packs)] {
        if projects.is_empty() {
            continue;
        }
        let done = oreyard.update_in(name, shelf, &projects, modrinth, &mut on_progress)?;
        change.added.extend(done.added);
        change.updated.extend(done.updated);
        change.removed.extend(done.removed);
        change.backup = change.backup.or(done.backup);
    }
    Ok(change)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_known_by_how_they_start() {
        assert_eq!(image_format(b"\x89PNG\r\n"), Some(ImageFormat::Png));
        assert_eq!(image_format(b"GIF89a"), Some(ImageFormat::Gif));
        assert_eq!(
            image_format(b"RIFF\0\0\0\0WEBPVP8 "),
            Some(ImageFormat::Webp)
        );
        assert_eq!(image_format(b"\xFF\xD8\xFF\xE0"), Some(ImageFormat::Jpeg));
        assert_eq!(image_format(b"<html>"), None);
    }

    #[test]
    fn a_change_knows_which_mods_it_touches() {
        let add = ModAction::Add {
            shelf: Shelf::Mods,
            project: "BOP".into(),
            title: "Biomes O' Plenty".into(),
            icon: None,
        };
        assert!(add.touches("BOP"));
        assert!(!add.touches("LIB"));
        let update = ModAction::Update {
            projects: vec!["A".into(), "B".into()],
        };
        assert!(update.touches("B"));
    }
}
