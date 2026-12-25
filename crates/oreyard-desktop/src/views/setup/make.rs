//! Make your world: a panel with everything there is to choose, and beside it the land, with
//! the name your world will have.

use gpui::{AnyElement, ClickEvent, Context, FontWeight, SharedString, div, img, prelude::*, px};
use oreyard_core::{MIN_MEMORY_MB, ServerKind, max_server_memory_mb};
use oreyard_ui::{
    Button, Checkbox, Field, IconName, Link, Pill, Segmented, Slider, Theme, focus_ring, status_dot,
};

use super::scene::Space;
use super::{Setup, Version, VersionFrom};
use crate::views::status;

const EULA_URL: &str = "https://aka.ms/MinecraftEULA";
const MEMORY_STEP_MB: u32 = 512;
/// The memory slider's top when the PC's memory can't be found out.
const DEFAULT_MAX_MEMORY_MB: u32 = 8192;
/// The newest families of versions shown before "Older versions".
const SHOWN_FAMILIES: usize = 3;
/// How wide the column with their names is.
const FAMILY: f32 = 48.;

impl Setup {
    pub(super) fn make_world(&self, space: &Space, cx: &mut Context<Setup>) -> AnyElement {
        div()
            .absolute()
            .inset_0()
            .child(self.over_the_land(space, cx))
            .child(self.panel(space, cx))
            .into_any_element()
    }

    /// The way back, and your world's name as you type it.
    fn over_the_land(&self, space: &Space, cx: &mut Context<Setup>) -> impl IntoElement + use<> {
        let theme = *Theme::of(cx);
        let sky = theme.sky;
        let small = space.small();
        let (size, line) = if small { (24., 32.) } else { (40., 48.) };
        let side = space.side();
        let name = self.world.read(cx).text().trim().to_string();
        let icon = self.world_to_bring().and_then(|world| world.icon.clone());
        // In a small window it would push the name down onto the mountains.
        let icon = icon.filter(|_| !small);
        div()
            .absolute()
            .top(px(side))
            .left(px(side))
            .w(px(space.beside_panel() - 2. * side))
            .flex()
            .flex_col()
            .gap(px(if small { 16. } else { 24. }))
            .child(
                div().flex().child(
                    Button::new("back", "Back")
                        .icon(IconName::Left)
                        .on_sky(sky)
                        .on_click(
                            cx.listener(|setup, _: &ClickEvent, window, cx| setup.back(window, cx)),
                        ),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_4()
                    .children(
                        icon.map(|icon| img(icon).size(px(64.)).flex_none().rounded(theme.radius)),
                    )
                    .child(
                        div()
                            .max_w_full()
                            .line_clamp(2)
                            .text_ellipsis()
                            .text_center()
                            .text_size(px(size))
                            .line_height(px(line))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(sky.foreground)
                            .child(if name.is_empty() {
                                "My World".into()
                            } else {
                                name
                            }),
                    ),
            )
    }

    fn panel(&self, space: &Space, cx: &mut Context<Setup>) -> impl IntoElement + use<> {
        let theme = *Theme::of(cx);
        let side = space.side();
        let (size, line) = if space.small() {
            (16., 24.)
        } else {
            (24., 32.)
        };
        let offline = self.offline;
        let this = cx.entity().downgrade();
        let accounts = Segmented::new(
            "accounts",
            ["Yes, everyone", "Some use TLauncher"],
            Some(usize::from(offline)),
        )
        .on_select(move |index, _, _, cx| {
            let _ = this.update(cx, |setup, cx| {
                setup.offline = index == 1;
                cx.notify();
            });
        });
        div()
            .absolute()
            .top(px(Space::PANEL_EDGE))
            .right(px(Space::PANEL_EDGE))
            .bottom(px(Space::PANEL_EDGE))
            .w(px(space.panel()))
            .flex()
            .flex_col()
            .rounded(theme.radius_panel)
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            // What's behind it can't be clicked through it.
            .occlude()
            .child(
                div()
                    .px(px(side))
                    .pt(px(side - 4.))
                    .pb_3()
                    .text_size(px(size))
                    .line_height(px(line))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Make your world"),
            )
            .child(
                div()
                    .id("choices")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .border_t_1()
                    .border_color(theme.border)
                    .px(px(side))
                    .py(px(20.))
                    .flex()
                    .flex_col()
                    .gap_6()
                    .child(self.bring_section(&theme, cx))
                    .child(Field::new("Name").child(self.world.clone()))
                    .child(Field::new("Does everyone own Minecraft?").child(accounts))
                    .child(self.kind_section(cx))
                    .child(self.memory_section(cx))
                    .child(self.version_section(&theme, cx)),
            )
            .child(self.create_section(side, &theme, cx))
    }

    /// The end of the panel, always in view: the rules, and the button.
    fn create_section(
        &self,
        side: f32,
        theme: &Theme,
        cx: &mut Context<Setup>,
    ) -> impl IntoElement + use<> {
        let version_fits = match &self.version {
            // Fabric only once Fabric has the version.
            Version::Found {
                version, fabric, ..
            } => self.fits(version) && (*fabric || self.kind != ServerKind::Fabric),
            _ => false,
        };
        let has_world = !self.bring.on || self.world_to_bring().is_some();
        let can_create = self.eula && version_fits && has_world;

        let ring = focus_ring(theme);
        let rules = div()
            .id("eula-link")
            .rounded(px(4.))
            .cursor_pointer()
            .tab_index(0)
            .focus_visible(move |style| style.shadow(ring))
            .text_color(theme.foreground)
            .font_weight(FontWeight::MEDIUM)
            .hover(|style| style.underline())
            .child("Minecraft's rules (EULA)")
            .on_click(|_, _, cx| {
                // Only opens the page; the tick box stays as it is.
                cx.stop_propagation();
                cx.open_url(EULA_URL);
            });
        let this = cx.entity().downgrade();
        let eula = Checkbox::new("eula", self.eula)
            .label(
                div()
                    .flex()
                    .gap_1()
                    .text_color(theme.muted_foreground)
                    .child("I agree to")
                    .child(rules),
            )
            .on_toggle(move |on, _, _, cx| {
                let _ = this.update(cx, |setup, cx| {
                    setup.eula = on;
                    cx.notify();
                });
            });

        let error_line = |error: String| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(status_dot(theme.danger))
                .child(div().flex_1().min_w_0().child(error))
        };
        let no_version = match &self.version {
            Version::Failed(why) => Some(
                error_line(why.clone()).child(
                    Button::new("retry-version", "Try again")
                        .small()
                        .on_click(cx.listener(|setup, _: &ClickEvent, _, cx| {
                            let wanted = setup.version_of_world();
                            setup.look_up_version(wanted, cx);
                            if setup.versions.is_empty() {
                                setup.fetch_versions(cx);
                            }
                        })),
                ),
            ),
            _ => None,
        };
        let label = match self.bring.on {
            true => "Bring my world",
            false => "Create my world",
        };
        div()
            .flex_none()
            .px(px(side))
            .py(px(side - 4.))
            .flex()
            .flex_col()
            .gap_3()
            .border_t_1()
            .border_color(theme.border)
            .children(no_version)
            .children(self.error.clone().map(error_line))
            .child(div().flex().child(eula))
            .child(
                Button::new("create", label)
                    .primary()
                    .large()
                    .full_width()
                    .disabled(!can_create)
                    .on_click(cx.listener(|setup, _: &ClickEvent, _, cx| setup.create(cx))),
            )
    }

    /// Paper, Vanilla or Fabric.
    fn kind_section(&self, cx: &mut Context<Setup>) -> impl IntoElement + use<> {
        let about = match (&self.version, &self.paper_newest) {
            (
                Version::Found {
                    version,
                    fabric: false,
                    ..
                },
                _,
            ) if self.kind == ServerKind::Fabric => format!("Fabric doesn't have {version} yet"),
            _ if self.kind == ServerKind::Fabric => "For mods".into(),
            (Version::Found { paper: false, .. }, Some(newest)) => {
                format!("Paper only goes up to {newest} so far")
            }
            (
                Version::Found {
                    version,
                    paper: false,
                    ..
                },
                None,
            ) => format!("Paper doesn't have {version} yet"),
            _ if self.kind == ServerKind::Paper => "Faster, with plugins".into(),
            _ => "Plain Minecraft".into(),
        };
        let this = cx.entity().downgrade();
        Field::new("Server type").value(about).child(
            Segmented::new(
                "kind",
                ["Paper", "Vanilla", "Fabric"],
                Some(match self.kind {
                    ServerKind::Paper => 0,
                    ServerKind::Vanilla => 1,
                    ServerKind::Fabric => 2,
                }),
            )
            .on_select(move |index, _, _, cx| {
                let kind = match index {
                    0 => ServerKind::Paper,
                    1 => ServerKind::Vanilla,
                    _ => ServerKind::Fabric,
                };
                let _ = this.update(cx, |setup, cx| setup.pick_kind(kind, cx));
            }),
        )
    }

    /// Memory: a slider in half-gigabyte steps, from the least that works to half the PC.
    fn memory_section(&self, cx: &mut Context<Setup>) -> impl IntoElement + use<> {
        let memory = self.memory_mb;
        let max = max_server_memory_mb()
            .unwrap_or(DEFAULT_MAX_MEMORY_MB)
            .max(memory);
        let steps = ((max - MIN_MEMORY_MB) / MEMORY_STEP_MB + 1) as usize;
        let at = (memory.saturating_sub(MIN_MEMORY_MB) / MEMORY_STEP_MB) as usize;
        let this = cx.entity().downgrade();
        Field::new("Memory").value(status::memory(memory)).child(
            Slider::new("memory", at, steps).on_change(move |step, _, cx| {
                let _ = this.update(cx, |setup, cx| {
                    setup.memory_mb = MIN_MEMORY_MB + step as u32 * MEMORY_STEP_MB;
                    cx.notify();
                });
            }),
        )
    }

    /// The Minecraft version: every release as a pill, one row per family (26, 1.21, 1.20 …),
    /// newest first. The newest few families show; the rest are one click away.
    fn version_section(&self, theme: &Theme, cx: &mut Context<Setup>) -> impl IntoElement + use<> {
        let picked = match &self.version {
            Version::Found { version, .. } => Some(version.clone()),
            _ => self.wanted_version.clone(),
        };
        let on_pc = self.version_on_pc();
        let about = match (&self.version, &self.wanted_version) {
            (Version::Looking, Some(version)) => format!("Checking {version}…"),
            (Version::Looking, None) => "Looking…".into(),
            (Version::Found { from, .. }, _) => match from {
                VersionFrom::Launcher => "Same as on this PC".into(),
                VersionFrom::Newest => "The newest".into(),
                VersionFrom::PaperNewest => "Paper's newest".into(),
                VersionFrom::World => "Same as your world".into(),
                VersionFrom::Picked => String::new(),
            },
            (Version::Failed(_), _) => String::new(),
        };

        let versions: Vec<String> = self
            .versions
            .iter()
            .filter(|version| self.fits(version))
            .cloned()
            .collect();
        let families = version_families(&versions);
        let shown = if self.all_versions {
            families.len()
        } else {
            // The newest three, and further if that's where the picked one is.
            let with_picked = families
                .iter()
                .position(|(_, versions)| {
                    versions
                        .iter()
                        .any(|v| Some(v.as_str()) == picked.as_deref())
                })
                .map_or(0, |index| index + 1);
            families.len().min(SHOWN_FAMILIES.max(with_picked))
        };
        let hidden = families.len() - shown;

        let rows: Vec<AnyElement> = families
            .into_iter()
            .take(shown)
            .map(|(family, versions)| {
                div()
                    .flex()
                    .child(
                        div()
                            .w(px(FAMILY))
                            .flex_none()
                            .line_height(px(32.))
                            .text_color(theme.muted_foreground)
                            .child(family),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .children(versions.into_iter().map(|version| {
                                let on = picked.as_deref() == Some(version.as_str());
                                let here = on_pc.as_deref() == Some(version.as_str());
                                Pill::new(
                                    SharedString::from(format!("version-{version}")),
                                    version.clone(),
                                )
                                .selected(on)
                                .dot(here)
                                .on_click(cx.listener(
                                    move |setup, _: &ClickEvent, _, cx| {
                                        if !on {
                                            setup.pick_version(version.clone(), cx);
                                        }
                                    },
                                ))
                            })),
                    )
                    .into_any_element()
            })
            .collect();

        let more =
            (hidden > 0 || self.all_versions).then(|| {
                let label = match self.all_versions {
                    true => "Show fewer",
                    false => "Older versions",
                };
                div().flex().pl(px(FAMILY)).child(
                    Link::new("all-versions", label)
                        .quiet()
                        .on_click(cx.listener(|setup, _: &ClickEvent, _, cx| {
                            setup.all_versions = !setup.all_versions;
                            cx.notify();
                        })),
                )
            });
        // The list isn't there yet, or there's no internet to get it from.
        let alone = rows.is_empty().then(|| match &self.version {
            Version::Found { version, .. } => version.clone(),
            Version::Looking => "Getting the list…".into(),
            Version::Failed(_) => "No list of versions".into(),
        });
        Field::new("Minecraft version").value(about).child(
            div()
                .flex()
                .flex_col()
                .gap_3()
                .children(rows)
                .children(more)
                .children(alone.map(|alone| div().text_color(theme.muted_foreground).child(alone))),
        )
    }
}

/// Groups versions (newest first) by family, keeping the order: "26.4" and "26.1.2" are in
/// "26", "1.21.10" and "1.21" in "1.21".
fn version_families(versions: &[String]) -> Vec<(String, Vec<String>)> {
    let mut families: Vec<(String, Vec<String>)> = Vec::new();
    for version in versions {
        let mut parts = version.split('.');
        let first = parts.next().unwrap_or_default();
        let family = match (first, parts.next()) {
            ("1", Some(second)) => format!("1.{second}"),
            _ => first.to_string(),
        };
        match families.last_mut() {
            Some((last, list)) if *last == family => list.push(version.clone()),
            _ => families.push((family, vec![version.clone()])),
        }
    }
    families
}

#[cfg(test)]
mod tests {
    use super::version_families;

    #[test]
    fn versions_are_grouped_by_family_in_order() {
        let versions: Vec<String> = ["26.4", "26.1.2", "26.1", "1.21.10", "1.21", "1.20.6", "1.8"]
            .into_iter()
            .map(String::from)
            .collect();
        let families = version_families(&versions);
        let names: Vec<&str> = families.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["26", "1.21", "1.20", "1.8"]);
        assert_eq!(families[0].1, ["26.4", "26.1.2", "26.1"]);
        assert_eq!(families[1].1, ["1.21.10", "1.21"]);
    }
}
