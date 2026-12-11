//! "Make your world" with a world someone already has: one from single player on this PC, or
//! from a folder or .zip they pick.

use std::path::PathBuf;
use std::thread;

use gpui::{
    AnyElement, ClickEvent, Context, FontWeight, PathPromptOptions, SharedString, div, prelude::*,
    px,
};
use oreyard_core::World;
use oreyard_ui::{Button, Icon, IconName, Link, Segmented, Theme, focus_ring, status_dot};

use super::{Setup, VersionFrom};
use crate::servers::sentence;
use crate::views::people::picture;
use crate::views::time;

/// The worlds shown before "Show all".
const SHOWN_WORLDS: usize = 3;

#[derive(Default)]
pub(super) struct Bring {
    /// "A world you have" is picked, and not a new one.
    pub(super) on: bool,
    worlds: Vec<World>,
    picked: Option<usize>,
    all_shown: bool,
    /// A folder or zip is being looked into.
    opening: bool,
    error: Option<String>,
}

impl Setup {
    /// Looks for single-player worlds, on a background thread.
    pub(super) fn find_worlds(&mut self, cx: &mut Context<Setup>) {
        let (sender, receiver) = async_channel::bounded(1);
        thread::spawn(move || {
            let _ = sender.send_blocking(World::on_this_pc());
        });
        cx.spawn(async move |setup, cx| {
            if let Ok(found) = receiver.recv().await {
                let _ = setup.update(cx, |setup, cx| {
                    let bring = &mut setup.bring;
                    for world in found {
                        if !bring.worlds.iter().any(|w| w.path() == world.path()) {
                            bring.worlds.push(world);
                        }
                    }
                    if bring.on && bring.picked.is_none() && !bring.worlds.is_empty() {
                        setup.pick_world(0, cx);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// The world that's picked, when it isn't a new one.
    pub(super) fn world_to_bring(&self) -> Option<&World> {
        self.bring
            .picked
            .filter(|_| self.bring.on)
            .and_then(|index| self.bring.worlds.get(index))
    }

    /// The version a world that's picked was last played in.
    pub(super) fn version_of_world(&self) -> Option<(String, VersionFrom)> {
        let version = self.world_to_bring()?.version.clone()?;
        Some((version, VersionFrom::World))
    }

    /// Can the world be opened in this version? Minecraft can bring a world up to a newer
    /// version, but never back to an older one.
    pub(super) fn fits(&self, version: &str) -> bool {
        match self.version_of_world() {
            Some((of_world, _)) => not_older(version, &of_world, &self.versions),
            None => true,
        }
    }

    fn pick_new_world(&mut self, cx: &mut Context<Setup>) {
        if !self.bring.on {
            return;
        }
        let title = self.world_to_bring().map(|world| world.title.clone());
        self.bring.on = false;
        // Back to how it was before.
        if title.is_some_and(|title| title == self.world.read(cx).text()) {
            self.name_world(None, cx);
        }
        self.offline = self.launcher.bought == Some(false);
        self.before_paper = None;
        self.wanted_version = None;
        self.look_up_version(None, cx);
    }

    fn pick_own_world(&mut self, cx: &mut Context<Setup>) {
        if self.bring.on {
            return;
        }
        self.bring.on = true;
        match self.bring.picked {
            Some(index) => self.pick_world(index, cx),
            // The one played last: the most likely one.
            None if !self.bring.worlds.is_empty() => self.pick_world(0, cx),
            None => cx.notify(),
        }
    }

    /// Picks a world: its name, version and players become the server's.
    fn pick_world(&mut self, index: usize, cx: &mut Context<Setup>) {
        self.bring.picked = Some(index);
        self.bring.error = None;
        let Some(world) = self.world_to_bring().cloned() else {
            return;
        };
        // Every server calls its world "world": that's not a name anyone gave it.
        let title = Some(world.title).filter(|title| !title.eq_ignore_ascii_case("world"));
        self.name_world(title, cx);
        if world.paper {
            self.prefer_paper = true;
        }
        self.offline = world.offline.unwrap_or(self.launcher.bought == Some(false));
        self.before_paper = None;
        let version = self.version_of_world();
        self.wanted_version = version.as_ref().map(|(version, _)| version.clone());
        self.look_up_version(version, cx);
    }

    /// Asks for a folder or a zip, and picks the world in it.
    fn choose_world(&mut self, folder: bool, cx: &mut Context<Setup>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: !folder,
            directories: folder,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        cx.spawn(async move |setup, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            if let Some(path) = paths.into_iter().next() {
                let _ = setup.update(cx, |setup, cx| setup.open_world(path, cx));
            }
        })
        .detach();
    }

    pub(super) fn open_world(&mut self, path: PathBuf, cx: &mut Context<Setup>) {
        self.bring.opening = true;
        self.bring.error = None;
        let (sender, receiver) = async_channel::bounded(1);
        thread::spawn(move || {
            let _ = sender.send_blocking(World::open(&path));
        });
        cx.spawn(async move |setup, cx| {
            let Ok(opened) = receiver.recv().await else {
                return;
            };
            let _ = setup.update(cx, |setup, cx| {
                setup.bring.opening = false;
                match opened {
                    Ok(world) => {
                        let worlds = &mut setup.bring.worlds;
                        let known = worlds.iter().position(|w| w.path() == world.path());
                        let index = known.unwrap_or_else(|| {
                            worlds.insert(0, world);
                            0
                        });
                        // One further down the list: show it.
                        setup.bring.all_shown |= index >= SHOWN_WORLDS;
                        setup.bring.on = true;
                        setup.pick_world(index, cx);
                    }
                    Err(error) => setup.bring.error = Some(sentence(&error.to_string())),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// A new world or one they have, and which one.
    pub(super) fn bring_section(
        &self,
        theme: &Theme,
        cx: &mut Context<Setup>,
    ) -> impl IntoElement + use<> {
        let this = cx.entity().downgrade();
        let which = Segmented::new(
            "which-world",
            ["A new world", "A world you have"],
            Some(usize::from(self.bring.on)),
        )
        .on_select(move |index, _, _, cx| {
            let _ = this.update(cx, |setup, cx| match index {
                0 => setup.pick_new_world(cx),
                _ => setup.pick_own_world(cx),
            });
        });
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(which)
            .when(self.bring.on, |section| {
                section.child(self.worlds(theme, cx))
            })
    }

    /// The worlds found on this PC, and buttons to find one that isn't among them.
    fn worlds(&self, theme: &Theme, cx: &mut Context<Setup>) -> impl IntoElement + use<> {
        let count = self.bring.worlds.len();
        let shown = if self.bring.all_shown {
            count
        } else {
            count.min(SHOWN_WORLDS)
        };
        let rows: Vec<AnyElement> = (0..shown)
            .map(|index| self.world_row(index, theme, cx))
            .collect();
        let more = (count > SHOWN_WORLDS).then(|| {
            let label = if self.bring.all_shown {
                "Show fewer".to_string()
            } else {
                format!("Show all {count}")
            };
            div()
                .px_2()
                .flex()
                .child(Link::new("all-worlds", label).quiet().on_click(cx.listener(
                    |setup, _: &ClickEvent, _, cx| {
                        setup.bring.all_shown = !setup.bring.all_shown;
                        cx.notify();
                    },
                )))
        });
        let find = |id: &'static str, label: &'static str, icon: IconName, folder: bool| {
            Button::new(id, label)
                .icon(icon)
                .disabled(self.bring.opening)
                .on_click(cx.listener(move |setup, _: &ClickEvent, _, cx| {
                    setup.choose_world(folder, cx);
                }))
        };
        let buttons = div()
            .flex()
            .items_center()
            .gap_2()
            .child(find(
                "world-folder",
                "Choose a folder",
                IconName::Folder,
                true,
            ))
            .child(find("world-zip", "Choose a zip", IconName::Archive, false))
            .when(self.bring.opening, |row| {
                row.child(div().text_color(theme.muted_foreground).child("Opening…"))
            });
        let mods = self.world_to_bring().and_then(|world| world.mods);
        let note = |color, words: String| {
            div()
                .flex()
                .items_start()
                .gap_2()
                .child(div().pt(px(6.)).child(status_dot(color)))
                .child(div().flex_1().min_w_0().child(words))
        };
        div()
            .flex()
            .flex_col()
            .gap_3()
            .when(!rows.is_empty(), |section| {
                section.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .children(rows)
                        .children(more),
                )
            })
            .children(mods.map(|mods| {
                note(
                    theme.busy,
                    format!("Played with {mods}: things from mods stay behind."),
                )
            }))
            .child(buttons)
            .children(
                self.bring
                    .error
                    .clone()
                    .map(|error| note(theme.danger, error)),
            )
    }

    fn world_row(&self, index: usize, theme: &Theme, cx: &mut Context<Setup>) -> AnyElement {
        let world = &self.bring.worlds[index];
        let picked = self.bring.picked == Some(index);
        let mut about = Vec::new();
        about.extend(world.version.clone());
        about.extend(
            world
                .last_played
                .map(|then| format!("played {}", time::ago(then, time::now()))),
        );
        let icon = picture(
            world.icon.clone().map(Into::into),
            &world.title,
            36.,
            theme.radius_inner,
            theme,
        );
        let (wash, ring) = (theme.hover, focus_ring(theme));
        div()
            .id(SharedString::from(format!("world-{index}")))
            .h(px(52.))
            .flex_none()
            .px_2()
            .flex()
            .items_center()
            .gap_3()
            .rounded(theme.radius_small)
            .cursor_pointer()
            .tab_index(0)
            .focus_visible(move |style| style.shadow(ring))
            .map(|row| match picked {
                true => row.bg(theme.selected),
                false => row.hover(move |style| style.bg(wash)),
            })
            .child(icon)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(world.title.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(theme.muted_foreground)
                            .child(about.join(" · ")),
                    ),
            )
            .when(picked, |row| {
                row.child(Icon::new(IconName::Check).color(theme.foreground))
            })
            .on_click(cx.listener(move |setup, _: &ClickEvent, _, cx| {
                if setup.bring.picked != Some(index) {
                    setup.pick_world(index, cx);
                }
            }))
            .into_any_element()
    }
}

/// Is `version` the same as `than`, or newer? `newest_first` is every version there is; one
/// that isn't in there can't be told, and counts as older.
fn not_older(version: &str, than: &str, newest_first: &[String]) -> bool {
    let place = |wanted: &str| newest_first.iter().position(|v| v == wanted);
    version == than
        || place(version)
            .zip(place(than))
            .is_some_and(|(version, than)| version < than)
}

#[cfg(test)]
mod tests {
    use super::not_older;

    #[test]
    fn a_world_never_goes_back_to_an_older_version() {
        let all = ["26.4", "26.3", "1.21.10", "1.21.9"].map(String::from);
        let opens = |version| not_older(version, "1.21.10", &all);
        assert!(opens("26.4"));
        assert!(opens("1.21.10"));
        assert!(!opens("1.21.9"));
        assert!(!opens("1.8"));
        // The list isn't here yet: only the world's own version is sure.
        assert!(not_older("1.21.10", "1.21.10", &[]));
        assert!(!not_older("26.4", "1.21.10", &[]));
    }
}
