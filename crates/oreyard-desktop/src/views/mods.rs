//! The Mods page of a Fabric world: its mods on a shelf on the left, and on the right either
//! the shop (find a mod, by name or by kind) or one mod's own page. In a small window it's one or
//! the other.
//!
//! A Paper world's page is the same with plugins (called Plugins in the nav).
//!
//! Every world can also have data packs, a resource pack (offered to players when they join)
//! and a shader (it only runs in players' Minecraft): each with its place on the shelf under
//! the mods, and its own kind in the shop. A Vanilla world's page (called Data packs) has those
//! alone, and a way to change to Fabric.

use std::thread;
use std::time::Duration;

use gpui::{
    AnyElement, Context, Div, Entity, Focusable, FontWeight, IntoElement, SharedString, Stateful,
    Window, div, img, prelude::*, px,
};
use oreyard_core::{
    Addon, Flavor, Found, Modrinth, PAGE_SIZE, ResourcePack, ServerKind, Shader, Shelf, Side,
};
use oreyard_ui::{
    Button, Icon, IconName, IconTile, Pill, TextInput, Theme, focus_ring, status_dot, tip,
};

use crate::servers::{ModAction, ServerEntry, Servers, addon_words};
use crate::views::people;
use crate::views::shell::{Confirm, Shell};

/// From this page width on, the shelf and the shop are next to each other.
const SIDE_BY_SIDE: f32 = 740.;
/// How wide the shelf is.
const SHELF: f32 = 264.;
/// The space between boxes.
const GAP: f32 = 16.;
/// A card in the shop is at least this wide.
const CARD: f32 = 196.;
/// Typing waits this long for a pause before it searches.
const PAUSE: Duration = Duration::from_millis(300);

/// Not kinds of mods: the shop shows shaders, data packs or resource packs.
const SHADERS: &str = "shaders";
const DATAPACKS: &str = "datapacks";
const RESOURCE_PACKS: &str = "resourcepacks";

/// The kinds of mods to look through: the words, and Modrinth's own name for each.
const MOD_KINDS: [(&str, Option<&str>); 10] = [
    ("All", None),
    ("New places", Some("worldgen")),
    ("Adventure", Some("adventure")),
    ("Food", Some("food")),
    ("Storage", Some("storage")),
    ("Magic", Some("magic")),
    ("Tech", Some("technology")),
    ("Data packs", Some(DATAPACKS)),
    ("Resource packs", Some(RESOURCE_PACKS)),
    ("Shaders", Some(SHADERS)),
];

/// The kinds of plugins.
const PLUGIN_KINDS: [(&str, Option<&str>); 9] = [
    ("All", None),
    ("Gameplay", Some("game-mechanics")),
    ("Admin", Some("management")),
    ("Chat", Some("social")),
    ("Economy", Some("economy")),
    ("Minigames", Some("minigame")),
    ("Data packs", Some(DATAPACKS)),
    ("Resource packs", Some(RESOURCE_PACKS)),
    ("Shaders", Some(SHADERS)),
];

/// What a Vanilla world's shop looks through.
const VANILLA_KINDS: [(&str, Option<&str>); 3] = [
    ("Data packs", Some(DATAPACKS)),
    ("Resource packs", Some(RESOURCE_PACKS)),
    ("Shaders", Some(SHADERS)),
];

/// What's open on the right.
#[derive(Clone, PartialEq, Eq)]
pub enum Open {
    Shop,
    /// One mod's page, by its project id.
    Mod(String),
    /// One data pack's page, by its project id.
    DataPack(String),
    /// The shader's page.
    Shader,
    /// The resource pack's page.
    ResourcePack,
}

/// One search: what was looked for.
#[derive(Clone, PartialEq, Eq)]
struct Wanted {
    version: String,
    query: String,
    kind: Option<&'static str>,
    /// Paper plugins, not Fabric mods.
    plugins: bool,
}

/// The mods found, for one search.
struct Shown {
    wanted: Wanted,
    found: Vec<Found>,
    total: u32,
    /// Modrinth couldn't be reached.
    failed: bool,
}

/// The page's own state, kept by the window.
pub struct ModsPage {
    pub(crate) search: Entity<TextInput>,
    pub(crate) kind: Option<&'static str>,
    /// `None`: nothing picked yet (in a small window, that's the shelf alone).
    pub(crate) open: Option<Open>,
    shown: Option<Shown>,
    /// The search under way, and from where in its results (more of the same, or new).
    asking: Option<(Wanted, u32)>,
    /// Counts the keys typed, so a search starts only after a pause.
    typed: u64,
    paused: bool,
}

impl ModsPage {
    pub fn new(cx: &mut Context<Shell>) -> ModsPage {
        ModsPage {
            search: cx.new(|cx| TextInput::new("Find mods", cx).bare()),
            kind: None,
            open: None,
            shown: None,
            asking: None,
            typed: 0,
            paused: true,
        }
    }

    /// Something was typed in the search box: search once typing pauses.
    pub fn typed(shell: &mut Shell, cx: &mut Context<Shell>) {
        shell.mods.typed += 1;
        shell.mods.paused = false;
        let typed = shell.mods.typed;
        cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(PAUSE).await;
            let _ = shell.update(cx, |shell, cx| {
                if shell.mods.typed == typed {
                    shell.mods.paused = true;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Enter in the search box: search now.
    pub fn search_now(shell: &mut Shell, cx: &mut Context<Shell>) {
        shell.mods.typed += 1;
        shell.mods.paused = true;
        shell.mods.open = Some(Open::Shop);
        cx.notify();
    }
}

/// Looks for mods on a thread of its own. `from`: how many of the results are already shown.
fn ask(shell: &mut Shell, wanted: Wanted, from: u32, cx: &mut Context<Shell>) {
    shell.mods.asking = Some((wanted.clone(), from));
    let (sender, receiver) = async_channel::bounded(1);
    let looking = wanted.clone();
    thread::spawn(move || {
        let modrinth = Modrinth::new();
        let page = match looking.kind {
            Some(SHADERS) => modrinth.search_shaders(&looking.query, &looking.version, from),
            Some(DATAPACKS) => modrinth.search_datapacks(&looking.query, &looking.version, from),
            Some(RESOURCE_PACKS) => {
                modrinth.search_resource_packs(&looking.query, &looking.version, from)
            }
            kind if looking.plugins => {
                modrinth.search_plugins(&looking.query, &looking.version, kind, from)
            }
            kind => modrinth.search(&looking.query, &looking.version, kind, from),
        };
        let _ = sender.send_blocking(page);
    });
    cx.spawn(async move |shell, cx| {
        let Ok(page) = receiver.recv().await else {
            return;
        };
        let _ = shell.update(cx, |shell, cx| {
            // Something else was asked for meanwhile: this one isn't wanted any more.
            if shell.mods.asking.as_ref() != Some(&(wanted.clone(), from)) {
                return;
            }
            shell.mods.asking = None;
            match page {
                Ok(page) => {
                    let icons = page
                        .found
                        .iter()
                        .filter_map(|f| f.icon_url.clone())
                        .collect();
                    shell
                        .servers
                        .update(cx, |servers, cx| servers.want_icons(icons, cx));
                    match shell.mods.shown.as_mut() {
                        Some(shown) if from > 0 && shown.wanted == wanted => {
                            shown.found.extend(page.found);
                            shown.total = page.total;
                        }
                        _ => {
                            shell.mods.shown = Some(Shown {
                                wanted,
                                found: page.found,
                                total: page.total,
                                failed: false,
                            })
                        }
                    }
                }
                Err(_) if from > 0 => {}
                Err(_) => {
                    shell.mods.shown = Some(Shown {
                        wanted,
                        found: Vec::new(),
                        total: 0,
                        failed: true,
                    })
                }
            }
            cx.notify();
        });
    })
    .detach();
}

/// Where the shop column starts on a page `width` wide, when the shelf is beside it: messages
/// go over the shop, so they never cover the shelf's Pack for friends.
pub fn shop_starts_at(width: f32) -> Option<f32> {
    (width >= SIDE_BY_SIDE).then_some(SHELF + GAP)
}

pub fn render(
    shell: &mut Shell,
    width: f32,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let Some(name) = shell.selected_name(cx) else {
        return div().into_any_element();
    };
    let (kind, version) = {
        let servers = shell.servers.read(cx);
        let Some(entry) = servers.entry(&name) else {
            return div().into_any_element();
        };
        let config = &entry.server.config;
        (config.kind, config.version.clone())
    };
    let looking = looking_for(shell, kind);
    let placeholder = match looking {
        Some(SHADERS) => "Find shaders",
        Some(DATAPACKS) => "Find data packs",
        Some(RESOURCE_PACKS) => "Find resource packs",
        _ if kind == ServerKind::Paper => "Find plugins",
        _ => "Find mods",
    };
    (shell.mods.search).update(cx, |input, cx| input.set_placeholder(placeholder, cx));
    // The mods' pictures, and now and then a look for newer versions (both skip what's done).
    shell
        .servers
        .update(cx, |servers, cx| servers.mods_shown(&name, cx));
    let side_by_side = width >= SIDE_BY_SIDE;
    let open = match &shell.mods.open {
        Some(open) => Some(open.clone()),
        None if side_by_side => Some(Open::Shop),
        None => None,
    };

    // The search for what the shop shows: asked for once typing pauses.
    if open == Some(Open::Shop) && shell.mods.paused {
        let wanted = Wanted {
            version,
            query: shell.mods.search.read(cx).text().trim().to_string(),
            kind: looking,
            plugins: kind == ServerKind::Paper,
        };
        let shown = shell.mods.shown.as_ref().map(|shown| &shown.wanted);
        let asked = shell.mods.asking.as_ref().map(|(wanted, _)| wanted);
        if shown != Some(&wanted) && asked != Some(&wanted) {
            ask(shell, wanted, 0, cx);
        }
    }

    let servers = shell.servers.read(cx);
    let Some(entry) = servers.entry(&name) else {
        return div().into_any_element();
    };
    let beside = match &open {
        Some(Open::Shop) => Some(shop(shell, entry, servers, width, side_by_side, window, cx)),
        Some(Open::Mod(project)) => match entry.mods.iter().find(|m| m.is(project)) {
            Some(addon) => Some(mod_page(
                shell,
                entry,
                servers,
                addon,
                Shelf::Mods,
                side_by_side,
                cx,
            )),
            None => Some(shop(shell, entry, servers, width, side_by_side, window, cx)),
        },
        Some(Open::DataPack(project)) => match entry.datapacks.iter().find(|m| m.is(project)) {
            Some(addon) => Some(mod_page(
                shell,
                entry,
                servers,
                addon,
                Shelf::DataPacks,
                side_by_side,
                cx,
            )),
            None => Some(shop(shell, entry, servers, width, side_by_side, window, cx)),
        },
        Some(Open::ResourcePack) => match &entry.resource_pack {
            Some(pack) => Some(resource_page(shell, entry, servers, pack, side_by_side, cx)),
            None => Some(shop(shell, entry, servers, width, side_by_side, window, cx)),
        },
        Some(Open::Shader) => match &entry.shader {
            Some(shader) => Some(shader_page(entry, servers, shader, side_by_side, cx)),
            None => Some(shop(shell, entry, servers, width, side_by_side, window, cx)),
        },
        None => None,
    };
    let shelf = (side_by_side || beside.is_none()).then(|| {
        let picked = open.as_ref();
        shelf(entry, servers, picked, cx)
            .w(px(if side_by_side { SHELF } else { width }))
            .flex_none()
            .h_full()
    });
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .gap(px(GAP))
        .children(shelf)
        .children(beside.map(|beside| div().flex_1().min_w_0().h_full().child(beside)))
        .into_any_element()
}

/// What the shop looks through: the kind picked, or data packs first in a world without mods.
fn looking_for(shell: &Shell, kind: ServerKind) -> Option<&'static str> {
    match Flavor::of(kind) {
        Some(_) => shell.mods.kind,
        None => shell.mods.kind.or(Some(DATAPACKS)),
    }
}

/// The kinds the shop offers, for what the world takes.
fn kinds(kind: ServerKind) -> &'static [(&'static str, Option<&'static str>)] {
    match Flavor::of(kind) {
        Some(Flavor::Mods) => &MOD_KINDS,
        Some(Flavor::Plugins) => &PLUGIN_KINDS,
        _ => &VANILLA_KINDS,
    }
}

/// Shows the shop, on one kind.
fn open_shop(shell: &mut Shell, kind: &'static str, cx: &mut Context<Shell>) {
    shell.mods.kind = Some(kind);
    shell.mods.open = Some(Open::Shop);
    shell.confirm = None;
    cx.notify();
}

/// The page's name in the nav, for the way back in a small window.
fn page_name(kind: ServerKind) -> &'static str {
    crate::views::shell::Page::Mods.label_for(kind)
}

fn card(theme: &Theme) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .bg(theme.card)
}

/// A mod's picture, or a quiet square while it comes.
fn picture(url: Option<&str>, size: f32, servers: &Servers, theme: &Theme) -> AnyElement {
    let corner = px((size * 0.22).round());
    match url.and_then(|url| servers.mod_icons.get(url)) {
        Some(image) => img(image)
            .size(px(size))
            .flex_none()
            .rounded(corner)
            .into_any_element(),
        None => div()
            .size(px(size))
            .flex_none()
            .rounded(corner)
            .bg(theme.secondary)
            .into_any_element(),
    }
}

/// "40.2M", "512k", "940".
fn downloads(count: u64) -> String {
    match count {
        n if n >= 1_000_000 => format!("{:.1}M downloads", n as f64 / 1e6),
        n if n >= 1_000 => format!("{}k downloads", n / 1_000),
        n => format!("{n} downloads"),
    }
}

/// Small grey words.
fn small(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(16.))
        .text_color(theme.muted_foreground)
        .truncate()
        .child(text.into())
}

/// Whether the world can take a change to its mods right now (on or off, nothing else going on).
fn can_change(entry: &ServerEntry) -> bool {
    entry.task.is_none()
        && entry.mod_work.is_none()
        && (entry.can_start() || entry.takes_commands())
}

/// Asks for a change: at once while the world is off, after a question while it's on (it
/// restarts for it). Taking a mod out always asks.
fn change(shell: &mut Shell, name: &str, action: ModAction, cx: &mut Context<Shell>) {
    let on = (shell.servers.read(cx).entry(name)).is_some_and(|entry| entry.takes_commands());
    let removes = matches!(
        action,
        ModAction::Remove { .. } | ModAction::NoResourcePack { .. }
    );
    if on || removes {
        shell.confirm = Some(Confirm::Mods(action));
        cx.notify();
        return;
    }
    let name = name.to_string();
    shell
        .servers
        .update(cx, |servers, cx| servers.change_mods(&name, action, cx));
}

// ----- The shelf -----

/// A line of the shelf that can be clicked.
fn row(id: impl Into<SharedString>, picked: bool, theme: &Theme) -> Stateful<Div> {
    let wash = theme.hover;
    let ring = focus_ring(theme);
    div()
        .id(id.into())
        .h(px(52.))
        .flex_none()
        .px_3()
        .flex()
        .items_center()
        .gap_3()
        .rounded(theme.radius_small)
        .cursor_pointer()
        .tab_index(0)
        .map(|row| match picked {
            true => row.bg(theme.selected),
            false => row.hover(move |style| style.bg(wash)),
        })
        .focus_visible(move |style| style.shadow(ring))
}

fn shelf(entry: &ServerEntry, servers: &Servers, open: Option<&Open>, cx: &Context<Shell>) -> Div {
    let theme = *Theme::of(cx);
    let kind = entry.server.config.kind;
    let flavor = Flavor::of(kind);
    let takes_mods = flavor.is_some();
    let (_, many) = addon_words(kind);
    let mods: &[Addon] = if takes_mods { &entry.mods } else { &[] };
    let picked = mods.iter().filter(|m| m.picked).count();
    let helpers: Vec<&Addon> = mods.iter().filter(|m| !m.picked).collect();
    let find_words = match flavor {
        Some(Flavor::Mods) => "Find mods",
        Some(Flavor::Plugins) => "Find plugins",
        _ => "Find data packs",
    };
    let find = row("find-mods", open == Some(&Open::Shop), &theme)
        .child(IconTile::new(IconName::Compass, theme.primary, 32.))
        .child(div().font_weight(FontWeight::MEDIUM).child(find_words))
        .on_click(cx.listener(|shell, _event, _window, cx| {
            shell.mods.open = Some(Open::Shop);
            shell.confirm = None;
            cx.notify();
        }));
    let label = |words: String| {
        div()
            .px_3()
            .pt_3()
            .pb_1()
            .text_size(px(12.))
            .line_height(px(16.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.muted_foreground)
            .child(words)
    };
    let counted = |words: &str, n: usize| match n {
        0 => words.to_string(),
        n => format!("{words} · {n}"),
    };
    let mods_part =
        takes_mods.then(|| {
            let rows = addon_rows(entry, servers, mods, Shelf::Mods, open, cx);
            let nothing = rows.is_empty().then(|| {
                div()
                    .px_3()
                    .py_1()
                    .text_color(theme.muted_foreground)
                    .child("Nothing yet")
            });
            let helpers_line =
                (!helpers.is_empty()).then(|| {
                    let names = helpers
                        .iter()
                        .map(|addon| addon.title.as_str())
                        .collect::<Vec<_>>()
                        .join(", ");
                    div()
                        .id("helpers")
                        .px_3()
                        .py_2()
                        .flex()
                        .items_center()
                        .gap_2()
                        .tooltip(tip(names))
                        .child(div().flex().flex_none().gap_1().children(
                            helpers.iter().take(4).map(|addon| {
                                picture(addon.icon_url.as_deref(), 16., servers, &theme)
                            }),
                        ))
                        .child(small(
                            match helpers.len() {
                                1 => "1 more comes with them".to_string(),
                                n => format!("{n} more come with them"),
                            },
                            &theme,
                        ))
                });
            div()
                .child(label(counted("In your world", picked)))
                .children(rows)
                .children(nothing)
                .children(helpers_line)
        });
    let datapacks = {
        let rows = addon_rows(entry, servers, &entry.datapacks, Shelf::DataPacks, open, cx);
        let count = entry.datapacks.iter().filter(|m| m.picked).count();
        let none = rows.is_empty().then(|| {
            none_yet("no-datapacks", &theme)
                .on_click(cx.listener(|shell, _event, _window, cx| open_shop(shell, DATAPACKS, cx)))
        });
        div()
            .child(label(counted("Data packs", count)))
            .children(rows)
            .children(none)
    };
    let updates = entry.mod_updates.len();
    let update_all = (updates > 0).then(|| {
        let projects: Vec<String> = (entry.mod_updates.iter())
            .map(|update| update.project_id.clone())
            .collect();
        let packs = (projects.iter())
            .filter(|p| entry.datapacks.iter().any(|d| d.is(p)))
            .count();
        let what = match packs {
            0 => many,
            n if n == updates => "data packs",
            _ => "",
        };
        let words = match (updates, what) {
            (1, _) => "Update 1".to_string(),
            (n, "") => format!("Update {n}"),
            (n, what) => format!("Update {n} {what}"),
        };
        let name = entry.server.name.clone();
        div().child(
            Button::new("update-all", words)
                .icon(IconName::Refresh)
                .full_width()
                .disabled(!can_change(entry))
                .on_click(cx.listener(move |shell, _event, _window, cx| {
                    let action = ModAction::Update {
                        projects: projects.clone(),
                    };
                    change(shell, &name, action, cx);
                })),
        )
    });
    // The mods friends need in their own Minecraft, and the shader, in one file to send them.
    let for_friends = kind == ServerKind::Fabric
        && mods.iter().any(|m| m.client != Side::Unsupported)
        || entry.shader.is_some();
    let pack = for_friends.then(|| {
        Button::new(
            "pack",
            if entry.packing {
                "Saving…"
            } else {
                "Pack for friends"
            },
        )
        .icon(IconName::Download)
        .full_width()
        .busy(entry.packing)
        .disabled(entry.packing)
        .on_click(cx.listener(|shell, _event, _window, cx| shell.save_pack(cx)))
    });
    let bottom = (update_all.is_some() || pack.is_some()).then(|| {
        div()
            .flex_none()
            .p_2()
            .flex()
            .flex_col()
            .gap_2()
            .children(update_all)
            .children(pack)
    });
    card(&theme)
        .child(div().flex_none().p_2().pb_0().child(find))
        .child(
            div()
                .id("mod-shelf")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .px_2()
                .pb_2()
                .children(mods_part)
                .child(datapacks)
                .child(label("Resource pack".to_string()))
                .child(resource_shelf(entry, servers, open, cx))
                .child(label("Shader".to_string()))
                .child(shader_shelf(entry, servers, open, cx))
                .children(to_fabric(entry, cx)),
        )
        .children(bottom)
}

/// "None yet" on the shelf: opens the shop on what's missing.
fn none_yet(id: &'static str, theme: &Theme) -> Stateful<Div> {
    row(id, false, theme)
        .h(px(36.))
        .child(div().text_color(theme.muted_foreground).child("None yet"))
}

/// The shelf's rows for one list: what was picked (what came with it is summed up apart), and
/// one on its way in, faded, until it's there.
fn addon_rows(
    entry: &ServerEntry,
    servers: &Servers,
    list: &[Addon],
    shelf: Shelf,
    open: Option<&Open>,
    cx: &Context<Shell>,
) -> Vec<AnyElement> {
    let theme = *Theme::of(cx);
    let opens = move |project: String| match shelf {
        Shelf::Mods => Open::Mod(project),
        Shelf::DataPacks => Open::DataPack(project),
    };
    let mut rows: Vec<AnyElement> = (list.iter().filter(|m| m.picked))
        .map(|addon| {
            let page = opens(addon.project_id.clone());
            let this = open == Some(&page);
            let update = entry
                .mod_updates
                .iter()
                .any(|update| update.project_id == addon.project_id);
            let working =
                (entry.mod_work.as_ref()).filter(|work| work.action.touches(&addon.project_id));
            let right = match working {
                Some(_) => Some(small("Working…", &theme).flex_none().into_any_element()),
                None if update => Some(
                    div()
                        .id(SharedString::from(format!(
                            "update-dot-{}",
                            addon.project_id
                        )))
                        .flex_none()
                        .tooltip(tip("Update ready"))
                        .child(status_dot(theme.busy))
                        .into_any_element(),
                ),
                None => None,
            };
            row(format!("mod-{}", addon.project_id), this, &theme)
                .child(picture(addon.icon_url.as_deref(), 32., servers, &theme))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .truncate()
                                .child(addon.title.clone()),
                        )
                        .child(small(addon.version_number.clone(), &theme)),
                )
                .children(right)
                .on_click(cx.listener(move |shell, _event, _window, cx| {
                    shell.mods.open = Some(page.clone());
                    shell.confirm = None;
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect();
    let coming = entry.mod_work.as_ref().and_then(|work| match &work.action {
        ModAction::Add {
            shelf: to,
            project,
            title,
            icon,
        } if *to == shelf && !list.iter().any(|m| m.is(project)) => Some(coming_row(
            "mod-coming",
            title,
            icon.as_deref(),
            "Adding…",
            work.progress,
            servers,
            &theme,
        )),
        _ => None,
    });
    rows.extend(coming);
    rows
}

/// A row for something on its way in: its picture faded, and how far it is.
fn coming_row(
    id: &'static str,
    title: &str,
    icon: Option<&str>,
    doing: &'static str,
    progress: Option<f32>,
    servers: &Servers,
    theme: &Theme,
) -> AnyElement {
    let progress = match progress {
        Some(part) => format!("{}%", (part * 100.).round()),
        None => "Restarting…".to_string(),
    };
    row(id, false, theme)
        .cursor_default()
        .child(div().opacity(0.5).child(picture(icon, 32., servers, theme)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.muted_foreground)
                        .truncate()
                        .child(title.to_string()),
                )
                .child(small(doing, theme)),
        )
        .child(small(progress, theme).flex_none())
        .into_any_element()
}

/// The shelf's resource pack line: the pack, one on its way, or none yet (which opens the
/// resource packs).
fn resource_shelf(
    entry: &ServerEntry,
    servers: &Servers,
    open: Option<&Open>,
    cx: &Context<Shell>,
) -> AnyElement {
    let theme = *Theme::of(cx);
    let coming = entry.mod_work.as_ref().and_then(|work| match &work.action {
        ModAction::ResourcePack { title, icon, .. } => Some((title, icon, work.progress)),
        _ => None,
    });
    match (&entry.resource_pack, coming) {
        (_, Some((title, icon, progress))) => coming_row(
            "resource-coming",
            title,
            icon.as_deref(),
            "Setting up…",
            progress,
            servers,
            &theme,
        ),
        (Some(pack), None) => {
            let pack = &pack.pack;
            row("resource-pack", open == Some(&Open::ResourcePack), &theme)
                .child(picture(pack.icon_url.as_deref(), 32., servers, &theme))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .truncate()
                                .child(pack.title.clone()),
                        )
                        .child(small(pack.version_number.clone(), &theme)),
                )
                .on_click(cx.listener(|shell, _event, _window, cx| {
                    shell.mods.open = Some(Open::ResourcePack);
                    shell.confirm = None;
                    cx.notify();
                }))
                .into_any_element()
        }
        (None, None) => none_yet("no-resource-pack", &theme)
            .on_click(
                cx.listener(|shell, _event, _window, cx| open_shop(shell, RESOURCE_PACKS, cx)),
            )
            .into_any_element(),
    }
}

/// The shelf's shader line: the shader, one on its way, or none yet (which opens the shaders).
fn shader_shelf(
    entry: &ServerEntry,
    servers: &Servers,
    open: Option<&Open>,
    cx: &Context<Shell>,
) -> AnyElement {
    let theme = *Theme::of(cx);
    let coming = (entry.picking_shader.as_ref()).filter(|project| {
        entry
            .shader
            .as_ref()
            .is_none_or(|s| s.pack.project_id != **project)
    });
    match (&entry.shader, coming) {
        (_, Some(_)) => row("shader-coming", false, &theme)
            .cursor_default()
            .child(div().size(px(32.)).rounded(px(7.)).bg(theme.secondary))
            .child(small("Picking a shader…", &theme))
            .into_any_element(),
        (Some(shader), None) => {
            let pack = &shader.pack;
            row("shader", open == Some(&Open::Shader), &theme)
                .child(picture(pack.icon_url.as_deref(), 32., servers, &theme))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .truncate()
                                .child(pack.title.clone()),
                        )
                        .child(small(pack.version_number.clone(), &theme)),
                )
                .on_click(cx.listener(|shell, _event, _window, cx| {
                    shell.mods.open = Some(Open::Shader);
                    shell.confirm = None;
                    cx.notify();
                }))
                .into_any_element()
        }
        (None, None) => none_yet("no-shader", &theme)
            .on_click(cx.listener(|shell, _event, _window, cx| open_shop(shell, SHADERS, cx)))
            .into_any_element(),
    }
}

/// In a Vanilla world: mods need Fabric, and the button that changes it (while the world is off).
fn to_fabric(entry: &ServerEntry, cx: &Context<Shell>) -> Option<Div> {
    if entry.server.config.kind != ServerKind::Vanilla {
        return None;
    }
    let theme = *Theme::of(cx);
    let off = entry.can_start() && entry.task.is_none();
    let changing = entry.changing_to.is_some();
    let name = entry.server.name.clone();
    let button = Button::new(
        "to-fabric",
        if changing {
            "Changing…"
        } else {
            "Change to Fabric"
        },
    )
    .small()
    .busy(changing)
    .disabled(!off)
    .on_click(cx.listener(move |shell, _event, _window, cx| {
        let name = name.clone();
        shell.servers.update(cx, |servers, cx| {
            servers.change_kind(&name, ServerKind::Fabric, cx)
        });
    }));
    Some(
        div()
            .px_3()
            .pt_5()
            .flex()
            .flex_col()
            .items_start()
            .gap_2()
            .child(small("Mods need Fabric", &theme))
            .child(
                div()
                    .id("to-fabric-tip")
                    .when(!off && !changing, |tip_box| {
                        tip_box.tooltip(tip("Stop your world first"))
                    })
                    .child(button),
            ),
    )
}

// ----- The shop -----

fn shop(
    shell: &Shell,
    entry: &ServerEntry,
    servers: &Servers,
    width: f32,
    side_by_side: bool,
    window: &Window,
    cx: &Context<Shell>,
) -> AnyElement {
    let theme = *Theme::of(cx);
    let inner = if side_by_side {
        width - SHELF - GAP
    } else {
        width
    } - 2. * 20.;
    let columns = (((inner + 12.) / (CARD + 12.)).floor() as usize).clamp(1, 3);
    let question = question(shell, entry, servers, cx);
    let (_, many) = addon_words(entry.server.config.kind);
    let looking = looking_for(shell, entry.server.config.kind);
    let pills = {
        div()
            .flex()
            .flex_wrap()
            .gap_1()
            .children(kinds(entry.server.config.kind).iter().map(|(words, kind)| {
                let kind = *kind;
                Pill::new(SharedString::from(format!("kind-{words}")), *words)
                    .selected(looking == kind)
                    .on_click(cx.listener(move |shell, _event, _window, cx| {
                        shell.mods.kind = kind;
                        cx.notify();
                    }))
            }))
    };
    let wanted_query = shell.mods.search.read(cx).text().trim().to_string();
    let searching = shell
        .mods
        .asking
        .as_ref()
        .is_some_and(|(_, from)| *from == 0);
    let results: AnyElement = match &shell.mods.shown {
        Some(shown) if shown.failed && !searching => div()
            .pt_6()
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .child(
                div()
                    .text_color(theme.muted_foreground)
                    .child("Couldn't reach Modrinth."),
            )
            .child(
                Button::new("search-again", "Try again").on_click(cx.listener(
                    |shell, _event, _window, cx| {
                        shell.mods.shown = None;
                        cx.notify();
                    },
                )),
            )
            .into_any_element(),
        Some(shown) if shown.found.is_empty() && !searching => div()
            .pt_6()
            .flex()
            .justify_center()
            .text_color(theme.muted_foreground)
            .child(
                if wanted_query.is_empty() && shown.wanted.kind == Some(SHADERS) {
                    "No shaders for this Minecraft version yet".to_string()
                } else if wanted_query.is_empty() && shown.wanted.kind == Some(DATAPACKS) {
                    "No data packs for this Minecraft version yet".to_string()
                } else if wanted_query.is_empty() && shown.wanted.kind == Some(RESOURCE_PACKS) {
                    "No resource packs for this Minecraft version yet".to_string()
                } else if wanted_query.is_empty() {
                    format!("No {many} of this kind for this Minecraft version yet")
                } else {
                    format!("Nothing called \u{201c}{wanted_query}\u{201d}")
                },
            )
            .into_any_element(),
        Some(shown) => {
            let cards: Vec<AnyElement> = shown
                .found
                .iter()
                .map(|found| match shown.wanted.kind {
                    Some(SHADERS) => shader_card(entry, servers, found, cx),
                    Some(RESOURCE_PACKS) => resource_card(shell, entry, servers, found, cx),
                    Some(DATAPACKS) => {
                        shop_card(shell, entry, servers, found, Shelf::DataPacks, cx)
                    }
                    _ => shop_card(shell, entry, servers, found, Shelf::Mods, cx),
                })
                .collect();
            let mut rows = Vec::new();
            let mut cards = cards.into_iter().peekable();
            while cards.peek().is_some() {
                let mut line: Vec<AnyElement> = cards.by_ref().take(columns).collect();
                while line.len() < columns {
                    line.push(div().into_any_element());
                }
                rows.push(
                    div().flex().gap_3().children(
                        line.into_iter()
                            .map(|card| div().flex_1().min_w_0().child(card)),
                    ),
                );
            }
            let more_coming = shell
                .mods
                .asking
                .as_ref()
                .is_some_and(|(_, from)| *from > 0);
            let more = (shown.found.len() < shown.total as usize).then(|| {
                let from = shown.found.len() as u32;
                let wanted = shown.wanted.clone();
                div().pt_1().flex().justify_center().child(
                    Button::new("more-mods", if more_coming { "Loading…" } else { "More" })
                        .disabled(more_coming || from >= 10 * PAGE_SIZE)
                        .on_click(cx.listener(move |shell, _event, _window, cx| {
                            ask(shell, wanted.clone(), from, cx);
                            cx.notify();
                        })),
                )
            });
            div()
                .flex()
                .flex_col()
                .gap_3()
                .when(searching, |results| results.opacity(0.5))
                .children(rows)
                .children(more)
                .into_any_element()
        }
        None => div().into_any_element(),
    };
    card(&theme)
        .child(
            div()
                .flex_none()
                .p_5()
                .pb_3()
                .flex()
                .flex_col()
                .gap_3()
                .children((!side_by_side).then(|| back(entry, cx)))
                .children(question)
                .child(search_box(shell, window, cx))
                .child(pills),
        )
        .child(
            div()
                .id("shop")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .px_5()
                .pb_5()
                .pt_1()
                .child(results),
        )
        .into_any_element()
}

/// The search box: what you type, and a way to empty it.
fn search_box(shell: &Shell, window: &Window, cx: &Context<Shell>) -> impl IntoElement + use<> {
    let theme = *Theme::of(cx);
    let input = shell.mods.search.clone();
    let focused = input.read(cx).is_focused(window);
    let typed = !input.read(cx).text().is_empty();
    let ring = focus_ring(&theme);
    let to_focus = input.clone();
    let clear = typed.then(|| {
        let input = input.clone();
        Button::only_icon("clear-search", IconName::Cross, "Clear")
            .ghost()
            .small()
            .on_click(move |_event, _window, cx| {
                input.update(cx, |input, cx| input.set_text("", cx));
            })
    });
    div()
        .id("search-box")
        .h(px(40.))
        .pl_3()
        .pr_1()
        .flex()
        .items_center()
        .gap_2()
        .rounded(theme.radius_small)
        .border_1()
        .border_color(if focused { theme.ring } else { theme.input })
        .when(focused, |field| field.shadow(ring))
        .bg(theme.background)
        .cursor_text()
        .on_click(move |_event, window, cx| {
            let handle = to_focus.focus_handle(cx);
            window.focus(&handle, cx);
        })
        .child(Icon::new(IconName::Search).color(theme.muted_foreground))
        .child(div().flex_1().min_w_0().child(input))
        .children(clear)
}

fn shop_card(
    shell: &Shell,
    entry: &ServerEntry,
    servers: &Servers,
    found: &Found,
    shelf: Shelf,
    cx: &Context<Shell>,
) -> AnyElement {
    let theme = *Theme::of(cx);
    let id = &found.project_id;
    let list = match shelf {
        Shelf::Mods => &entry.mods,
        Shelf::DataPacks => &entry.datapacks,
    };
    let inside = list.iter().any(|m| m.is(id));
    let working = entry
        .mod_work
        .as_ref()
        .filter(|work| work.action.touches(id));
    let asked = matches!(&shell.confirm, Some(Confirm::Mods(action)) if action.touches(id));
    let name = entry.server.name.clone();
    let button: AnyElement = match (inside, working) {
        (true, None) => div()
            .h(px(32.))
            .flex()
            .items_center()
            .gap_1()
            .text_size(px(12.))
            .text_color(theme.muted_foreground)
            .child(Icon::new(IconName::Check).color(theme.live))
            .child("In your world")
            .into_any_element(),
        (_, Some(work)) => {
            let button = Button::new(SharedString::from(format!("add-{id}")), "Adding…")
                .small()
                .disabled(true);
            match work.progress {
                Some(part) => button.progress(part),
                None => button.busy(true),
            }
            .into_any_element()
        }
        (false, None) => {
            let action = ModAction::Add {
                shelf,
                project: found.project_id.clone(),
                title: found.title.clone(),
                icon: found.icon_url.clone(),
            };
            Button::new(SharedString::from(format!("add-{id}")), "Add")
                .small()
                .icon(IconName::Plus)
                .disabled(!can_change(entry) || asked)
                .on_click(cx.listener(move |shell, _event, _window, cx| {
                    change(shell, &name, action.clone(), cx);
                }))
                .into_any_element()
        }
    };
    let open = inside.then(|| match shelf {
        Shelf::Mods => Open::Mod(found.project_id.clone()),
        Shelf::DataPacks => Open::DataPack(found.project_id.clone()),
    });
    div()
        .id(SharedString::from(format!("card-{id}")))
        .h_full()
        .p_3()
        .flex()
        .flex_col()
        .gap_2()
        .rounded(theme.radius_small)
        .border_1()
        .border_color(if asked { theme.ring } else { theme.border })
        .when_some(open, |card, page| {
            let wash = theme.hover;
            card.cursor_pointer()
                .hover(move |style| style.bg(wash))
                .on_click(cx.listener(move |shell, _event, _window, cx| {
                    shell.mods.open = Some(page.clone());
                    cx.notify();
                }))
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(picture(found.icon_url.as_deref(), 44., servers, &theme))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .truncate()
                                .child(found.title.clone()),
                        )
                        .child(small(downloads(found.downloads), &theme)),
                ),
        )
        .child(
            div()
                .h(px(40.))
                .overflow_hidden()
                .text_color(theme.muted_foreground)
                .text_ellipsis()
                .line_clamp(2)
                .child(found.description.clone()),
        )
        .child(div().flex().justify_end().child(button))
        .into_any_element()
}

/// A shader in the shop: Use it (at once: the server doesn't change), or it's the one in use.
fn shader_card(
    entry: &ServerEntry,
    servers: &Servers,
    found: &Found,
    cx: &Context<Shell>,
) -> AnyElement {
    let theme = *Theme::of(cx);
    let id = &found.project_id;
    let in_use = entry
        .shader
        .as_ref()
        .is_some_and(|s| s.pack.project_id == *id);
    let picking = entry.picking_shader.as_deref() == Some(id.as_str());
    let name = entry.server.name.clone();
    let button: AnyElement = match (in_use, picking) {
        (_, true) => Button::new(SharedString::from(format!("use-{id}")), "Picking…")
            .small()
            .busy(true)
            .disabled(true)
            .into_any_element(),
        (true, false) => div()
            .h(px(32.))
            .flex()
            .items_center()
            .gap_1()
            .text_size(px(12.))
            .text_color(theme.muted_foreground)
            .child(Icon::new(IconName::Check).color(theme.live))
            .child("In use")
            .into_any_element(),
        (false, false) => {
            let project = found.project_id.clone();
            Button::new(SharedString::from(format!("use-{id}")), "Use")
                .small()
                .icon(IconName::Sun)
                .disabled(entry.picking_shader.is_some())
                .on_click(cx.listener(move |shell, _event, _window, cx| {
                    let (name, project) = (name.clone(), project.clone());
                    shell.servers.update(cx, |servers, cx| {
                        servers.pick_shader(&name, &project, false, cx)
                    });
                }))
                .into_any_element()
        }
    };
    div()
        .id(SharedString::from(format!("card-{id}")))
        .h_full()
        .p_3()
        .flex()
        .flex_col()
        .gap_2()
        .rounded(theme.radius_small)
        .border_1()
        .border_color(theme.border)
        .when(in_use, |card| {
            let wash = theme.hover;
            card.cursor_pointer()
                .hover(move |style| style.bg(wash))
                .on_click(cx.listener(|shell, _event, _window, cx| {
                    shell.mods.open = Some(Open::Shader);
                    cx.notify();
                }))
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(picture(found.icon_url.as_deref(), 44., servers, &theme))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .truncate()
                                .child(found.title.clone()),
                        )
                        .child(small(downloads(found.downloads), &theme)),
                ),
        )
        .child(
            div()
                .h(px(40.))
                .overflow_hidden()
                .text_color(theme.muted_foreground)
                .text_ellipsis()
                .line_clamp(2)
                .child(found.description.clone()),
        )
        .child(div().flex().justify_end().child(button))
        .into_any_element()
}

/// The question before a change that restarts the world (or takes a mod out): the mod, who's
/// playing, and the answer.
fn question(
    shell: &Shell,
    entry: &ServerEntry,
    servers: &Servers,
    cx: &Context<Shell>,
) -> Option<Div> {
    let theme = *Theme::of(cx);
    let Some(Confirm::Mods(action)) = &shell.confirm else {
        return None;
    };
    let on = entry.takes_commands();
    let (icon, title, yes) = match action {
        ModAction::Add { title, icon, .. } => (
            icon.clone(),
            title.clone(),
            if on { "Restart and add" } else { "Add" },
        ),
        ModAction::Remove { project, title, .. } => (
            (entry.mods.iter().chain(&entry.datapacks))
                .find(|m| m.is(project))
                .and_then(|m| m.icon_url.clone()),
            title.clone(),
            if on { "Restart and remove" } else { "Remove" },
        ),
        ModAction::ResourcePack { title, icon, .. } => (
            icon.clone(),
            title.clone(),
            if on { "Restart and use" } else { "Use" },
        ),
        ModAction::NoResourcePack { title, .. } => (
            (entry.resource_pack.as_ref()).and_then(|r| r.pack.icon_url.clone()),
            title.clone(),
            if on { "Restart and remove" } else { "Remove" },
        ),
        ModAction::Update { projects } => (
            None,
            match projects.len() {
                1 => "1 update".to_string(),
                n => format!("{n} updates"),
            },
            if on { "Restart and update" } else { "Update" },
        ),
    };
    let playing: Vec<String> = entry
        .activity
        .online()
        .into_iter()
        .map(|(name, _)| name.to_string())
        .collect();
    let pack_only = matches!(
        action,
        ModAction::ResourcePack { .. } | ModAction::NoResourcePack { .. }
    );
    let about = match (on, playing.len()) {
        // Only server.properties changes: nothing to back up.
        (false, _) if pack_only => "Players are asked when they join".to_string(),
        (false, _) => "A backup is made first".to_string(),
        (true, 0) => "Your world restarts for a moment".to_string(),
        (true, 1) => "Your world restarts for a moment · 1 playing".to_string(),
        (true, n) => format!("Your world restarts for a moment · {n} playing"),
    };
    let remove = matches!(
        action,
        ModAction::Remove { .. } | ModAction::NoResourcePack { .. }
    );
    let (name, action) = (entry.server.name.clone(), action.clone());
    let yes = Button::new("mods-yes", yes)
        .map(|button| match (on, remove) {
            (false, true) => button.danger(),
            _ => button.primary(),
        })
        .on_click(cx.listener(move |shell, _event, _window, cx| {
            shell.confirm = None;
            let (name, action) = (name.clone(), action.clone());
            shell
                .servers
                .update(cx, |servers, cx| servers.change_mods(&name, action, cx));
        }));
    let no = Button::new("mods-no", "Cancel")
        .ghost()
        .on_click(cx.listener(|shell, _event, _window, cx| {
            shell.confirm = None;
            cx.notify();
        }));
    Some(
        div()
            .flex_none()
            .p_3()
            .flex()
            .items_center()
            .gap_3()
            .rounded(theme.radius_small)
            .border_1()
            .border_color(theme.ring)
            .bg(theme.popover)
            .children(icon.map(|icon| picture(Some(&icon), 40., servers, &theme)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .truncate()
                            .child(title),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .children(
                                on.then(|| people::faces(&playing, 20., 4, &theme))
                                    .flatten(),
                            )
                            .child(small(about, &theme)),
                    ),
            )
            .child(no)
            .child(yes),
    )
}

/// The way back to the shelf, in a small window.
fn back(entry: &ServerEntry, cx: &Context<Shell>) -> Div {
    div().flex().ml(px(-12.)).child(
        Button::new("all-mods", page_name(entry.server.config.kind))
            .icon(IconName::Left)
            .small()
            .ghost()
            .on_click(cx.listener(|shell, _event, _window, cx| {
                shell.mods.open = None;
                shell.confirm = None;
                cx.notify();
            })),
    )
}

// ----- One mod -----

fn mod_page(
    shell: &Shell,
    entry: &ServerEntry,
    servers: &Servers,
    addon: &Addon,
    shelf: Shelf,
    side_by_side: bool,
    cx: &Context<Shell>,
) -> AnyElement {
    let theme = *Theme::of(cx);
    let list = match shelf {
        Shelf::Mods => &entry.mods,
        Shelf::DataPacks => &entry.datapacks,
    };
    let opens = move |project: String| match shelf {
        Shelf::Mods => Open::Mod(project),
        Shelf::DataPacks => Open::DataPack(project),
    };
    let update = entry
        .mod_updates
        .iter()
        .find(|update| update.project_id == addon.project_id);
    let needed_by: Vec<&Addon> = list
        .iter()
        .filter(|other| other.needs.contains(&addon.project_id))
        .collect();
    let mut came_with: Vec<&Addon> = addon
        .needs
        .iter()
        .filter_map(|need| list.iter().find(|m| m.is(need)))
        .filter(|need| !need.picked)
        .collect();
    // Lists from before named a mod twice now and then.
    let mut seen = std::collections::HashSet::new();
    came_with.retain(|m| seen.insert(m.project_id.clone()));
    let paper = entry.server.config.kind == ServerKind::Paper;
    let url = match (shelf, paper) {
        (Shelf::DataPacks, _) => format!("https://modrinth.com/datapack/{}", addon.slug),
        (Shelf::Mods, true) => format!("https://modrinth.com/plugin/{}", addon.slug),
        (Shelf::Mods, false) => format!("https://modrinth.com/mod/{}", addon.slug),
    };
    let modrinth = Button::new("on-modrinth", "Modrinth")
        .icon(IconName::Out)
        .small()
        .on_click(move |_event, _window, cx| cx.open_url(&url));
    let head = div()
        .flex_none()
        .flex()
        .items_center()
        .gap_4()
        .child(picture(addon.icon_url.as_deref(), 64., servers, &theme))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(24.))
                        .line_height(px(32.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .child(addon.title.clone()),
                )
                .child(
                    div()
                        .text_color(theme.muted_foreground)
                        .truncate()
                        .child(format!("Version {}", addon.version_number)),
                ),
        )
        .child(modrinth);
    let label = |text: &'static str| {
        div()
            .mb_2()
            .text_size(px(12.))
            .line_height(px(16.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.muted_foreground)
            .child(text)
    };
    let chip = |other: &Addon| {
        let project = other.project_id.clone();
        let wash = theme.hover;
        let ring = focus_ring(&theme);
        div()
            .id(SharedString::from(format!("chip-{}", other.project_id)))
            .h(px(36.))
            .pl_1()
            .pr_3()
            .flex()
            .items_center()
            .gap_2()
            .rounded(theme.radius_small)
            .bg(theme.secondary)
            .cursor_pointer()
            .tab_index(0)
            .hover(move |style| style.bg(wash))
            .focus_visible(move |style| style.shadow(ring))
            .child(picture(other.icon_url.as_deref(), 28., servers, &theme))
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .child(other.title.clone()),
            )
            .on_click(cx.listener(move |shell, _event, _window, cx| {
                shell.mods.open = Some(opens(project.clone()));
                shell.confirm = None;
                cx.notify();
            }))
    };
    let came = (!came_with.is_empty()).then(|| {
        div().child(label("Came with it")).child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .children(came_with.iter().map(|m| chip(m))),
        )
    });
    let needed = (!addon.picked && !needed_by.is_empty()).then(|| {
        div().child(label("Needed by")).child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .children(needed_by.iter().map(|m| chip(m))),
        )
    });
    let friends: Vec<String> = entry.friends.iter().map(|f| f.name.clone()).collect();
    // Friends of a Paper world join with plain Minecraft, and data packs stay in the world.
    let players = (addon.client == Side::Required && !paper && shelf == Shelf::Mods).then(|| {
        div()
            .child(label("Your friends need it too"))
            .children(people::faces(&friends, 28., 6, &theme))
            .children(friends.is_empty().then(|| {
                div()
                    .text_color(theme.muted_foreground)
                    .child("In their own Minecraft")
            }))
    });
    let only_players = (!addon.on_server()).then(|| {
        div()
            .text_color(theme.muted_foreground)
            .child("Only in your friends' Minecraft")
    });

    // What can be done: update it, or take it out (asked first, in place).
    let name = entry.server.name.clone();
    let asked =
        matches!(&shell.confirm, Some(Confirm::Mods(action)) if action.touches(&addon.project_id));
    let working = entry
        .mod_work
        .as_ref()
        .is_some_and(|work| work.action.touches(&addon.project_id));
    let actions: AnyElement = if asked {
        question(shell, entry, servers, cx)
            .map(IntoElement::into_any_element)
            .unwrap_or_else(|| div().into_any_element())
    } else {
        let update_button = update.map(|update| {
            let (name, project) = (name.clone(), addon.project_id.clone());
            let button = Button::new("update-mod", format!("Update to {}", update.to))
                .icon(IconName::Refresh)
                .disabled(!can_change(entry));
            let button = match (working, entry.mod_work.as_ref().and_then(|w| w.progress)) {
                (true, Some(part)) => button.progress(part),
                (true, None) => button.busy(true),
                _ => button,
            };
            button.on_click(cx.listener(move |shell, _event, _window, cx| {
                let action = ModAction::Update {
                    projects: vec![project.clone()],
                };
                change(shell, &name, action, cx);
            }))
        });
        let remove = addon.picked.then(|| {
            let action = ModAction::Remove {
                shelf,
                project: addon.project_id.clone(),
                title: addon.title.clone(),
            };
            let name = name.clone();
            Button::new("remove-mod", "Remove")
                .ghost()
                .icon(IconName::Trash)
                .disabled(!can_change(entry))
                .on_click(cx.listener(move |shell, _event, _window, cx| {
                    change(shell, &name, action.clone(), cx);
                }))
        });
        div()
            .flex()
            .items_center()
            .justify_end()
            .gap_2()
            .children(update_button)
            .children(remove)
            .into_any_element()
    };

    card(&theme)
        .child(
            div()
                .id("mod-page")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p_6()
                .flex()
                .flex_col()
                .gap_5()
                .children((!side_by_side).then(|| back(entry, cx)))
                .child(head)
                .children((!addon.description.is_empty()).then(|| {
                    div()
                        .text_size(px(16.))
                        .line_height(px(24.))
                        .child(addon.description.clone())
                }))
                .children(only_players)
                .children(came)
                .children(needed)
                .children(players),
        )
        .child(div().flex_none().px_6().pb_5().pt_2().child(actions))
        .into_any_element()
}

// ----- The shader -----

/// The shader's own page: what it is, what comes with it for friends, and a way to change it or
/// take it away (both at once: the server doesn't change).
fn shader_page(
    entry: &ServerEntry,
    servers: &Servers,
    shader: &Shader,
    side_by_side: bool,
    cx: &Context<Shell>,
) -> AnyElement {
    let theme = *Theme::of(cx);
    let pack = &shader.pack;
    let url = format!("https://modrinth.com/shader/{}", pack.slug);
    let modrinth = Button::new("on-modrinth", "Modrinth")
        .icon(IconName::Out)
        .small()
        .on_click(move |_event, _window, cx| cx.open_url(&url));
    let head = div()
        .flex_none()
        .flex()
        .items_center()
        .gap_4()
        .child(picture(pack.icon_url.as_deref(), 64., servers, &theme))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(24.))
                        .line_height(px(32.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .child(pack.title.clone()),
                )
                .child(
                    div()
                        .text_color(theme.muted_foreground)
                        .truncate()
                        .child(format!("Version {}", pack.version_number)),
                ),
        )
        .child(modrinth);
    let label = |text: &'static str| {
        div()
            .mb_2()
            .text_size(px(12.))
            .line_height(px(16.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.muted_foreground)
            .child(text)
    };
    let chip = |other: &Addon| {
        div()
            .h(px(36.))
            .pl_1()
            .pr_3()
            .flex()
            .items_center()
            .gap_2()
            .rounded(theme.radius_small)
            .bg(theme.secondary)
            .child(picture(other.icon_url.as_deref(), 28., servers, &theme))
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .child(other.title.clone()),
            )
    };
    let friends: Vec<String> = entry.friends.iter().map(|f| f.name.clone()).collect();
    let name = entry.server.name.clone();
    let actions = div()
        .flex()
        .items_center()
        .justify_end()
        .gap_2()
        .child(
            Button::new("change-shader", "Change")
                .icon(IconName::Sun)
                .disabled(entry.picking_shader.is_some())
                .on_click(cx.listener(|shell, _event, _window, cx| {
                    shell.mods.kind = Some(SHADERS);
                    shell.mods.open = Some(Open::Shop);
                    cx.notify();
                })),
        )
        .child(
            Button::new("remove-shader", "Remove")
                .ghost()
                .icon(IconName::Trash)
                .disabled(entry.picking_shader.is_some())
                .on_click(cx.listener(move |shell, _event, _window, cx| {
                    let name = name.clone();
                    shell
                        .servers
                        .update(cx, |servers, cx| servers.remove_shader(&name, cx));
                })),
        );
    card(&theme)
        .child(
            div()
                .id("shader-page")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p_6()
                .flex()
                .flex_col()
                .gap_5()
                .children((!side_by_side).then(|| back(entry, cx)))
                .child(head)
                .children((!pack.description.is_empty()).then(|| {
                    div()
                        .text_size(px(16.))
                        .line_height(px(24.))
                        .child(pack.description.clone())
                }))
                .child(
                    div()
                        .text_color(theme.muted_foreground)
                        .child("Only in your friends' Minecraft, turned on by their pack"),
                )
                .child(
                    div().child(label("Comes with")).child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .children(shader.with.iter().map(chip)),
                    ),
                )
                .child(
                    div()
                        .child(label("Your friends see it"))
                        .children(people::faces(&friends, 28., 6, &theme))
                        .children(friends.is_empty().then(|| {
                            div()
                                .text_color(theme.muted_foreground)
                                .child("Once they open the pack")
                        })),
                ),
        )
        .child(div().flex_none().px_6().pb_5().pt_2().child(actions))
        .into_any_element()
}

// ----- The resource pack -----

/// A resource pack in the shop: Use it (the world restarts for it while it's on), or it's the
/// one in use.
fn resource_card(
    shell: &Shell,
    entry: &ServerEntry,
    servers: &Servers,
    found: &Found,
    cx: &Context<Shell>,
) -> AnyElement {
    let theme = *Theme::of(cx);
    let id = &found.project_id;
    let in_use = (entry.resource_pack.as_ref()).is_some_and(|r| r.pack.project_id == *id);
    let working = (entry.mod_work.as_ref()).filter(|work| work.action.touches(id));
    let asked = matches!(&shell.confirm, Some(Confirm::Mods(action)) if action.touches(id));
    let name = entry.server.name.clone();
    let button: AnyElement = match (in_use, working) {
        (_, Some(_)) => Button::new(SharedString::from(format!("use-{id}")), "Setting up…")
            .small()
            .busy(true)
            .disabled(true)
            .into_any_element(),
        (true, None) => div()
            .h(px(32.))
            .flex()
            .items_center()
            .gap_1()
            .text_size(px(12.))
            .text_color(theme.muted_foreground)
            .child(Icon::new(IconName::Check).color(theme.live))
            .child("In use")
            .into_any_element(),
        (false, None) => {
            let action = ModAction::ResourcePack {
                project: found.project_id.clone(),
                title: found.title.clone(),
                icon: found.icon_url.clone(),
            };
            Button::new(SharedString::from(format!("use-{id}")), "Use")
                .small()
                .icon(IconName::Plus)
                .disabled(!can_change(entry) || asked)
                .on_click(cx.listener(move |shell, _event, _window, cx| {
                    change(shell, &name, action.clone(), cx);
                }))
                .into_any_element()
        }
    };
    div()
        .id(SharedString::from(format!("card-{id}")))
        .h_full()
        .p_3()
        .flex()
        .flex_col()
        .gap_2()
        .rounded(theme.radius_small)
        .border_1()
        .border_color(if asked { theme.ring } else { theme.border })
        .when(in_use, |card| {
            let wash = theme.hover;
            card.cursor_pointer()
                .hover(move |style| style.bg(wash))
                .on_click(cx.listener(|shell, _event, _window, cx| {
                    shell.mods.open = Some(Open::ResourcePack);
                    cx.notify();
                }))
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(picture(found.icon_url.as_deref(), 44., servers, &theme))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .truncate()
                                .child(found.title.clone()),
                        )
                        .child(small(downloads(found.downloads), &theme)),
                ),
        )
        .child(
            div()
                .h(px(40.))
                .overflow_hidden()
                .text_color(theme.muted_foreground)
                .text_ellipsis()
                .line_clamp(2)
                .child(found.description.clone()),
        )
        .child(div().flex().justify_end().child(button))
        .into_any_element()
}

/// The resource pack's own page: what it is, who gets it, and a way to change it or stop
/// offering it.
fn resource_page(
    shell: &Shell,
    entry: &ServerEntry,
    servers: &Servers,
    resource: &ResourcePack,
    side_by_side: bool,
    cx: &Context<Shell>,
) -> AnyElement {
    let theme = *Theme::of(cx);
    let pack = &resource.pack;
    let url = format!("https://modrinth.com/resourcepack/{}", pack.slug);
    let modrinth = Button::new("on-modrinth", "Modrinth")
        .icon(IconName::Out)
        .small()
        .on_click(move |_event, _window, cx| cx.open_url(&url));
    let head = div()
        .flex_none()
        .flex()
        .items_center()
        .gap_4()
        .child(picture(pack.icon_url.as_deref(), 64., servers, &theme))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(24.))
                        .line_height(px(32.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .child(pack.title.clone()),
                )
                .child(
                    div()
                        .text_color(theme.muted_foreground)
                        .truncate()
                        .child(format!("Version {}", pack.version_number)),
                ),
        )
        .child(modrinth);
    let label = |text: &'static str| {
        div()
            .mb_2()
            .text_size(px(12.))
            .line_height(px(16.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.muted_foreground)
            .child(text)
    };
    let friends: Vec<String> = entry.friends.iter().map(|f| f.name.clone()).collect();
    let name = entry.server.name.clone();
    let asked =
        matches!(&shell.confirm, Some(Confirm::Mods(action)) if action.touches(&pack.project_id));
    let actions: AnyElement = if asked {
        question(shell, entry, servers, cx)
            .map(IntoElement::into_any_element)
            .unwrap_or_else(|| div().into_any_element())
    } else {
        let action = ModAction::NoResourcePack {
            project: pack.project_id.clone(),
            title: pack.title.clone(),
        };
        div()
            .flex()
            .items_center()
            .justify_end()
            .gap_2()
            .child(
                Button::new("change-resource-pack", "Change")
                    .icon(IconName::Refresh)
                    .disabled(!can_change(entry))
                    .on_click(cx.listener(|shell, _event, _window, cx| {
                        open_shop(shell, RESOURCE_PACKS, cx)
                    })),
            )
            .child(
                Button::new("remove-resource-pack", "Remove")
                    .ghost()
                    .icon(IconName::Trash)
                    .disabled(!can_change(entry))
                    .on_click(cx.listener(move |shell, _event, _window, cx| {
                        change(shell, &name, action.clone(), cx);
                    })),
            )
            .into_any_element()
    };
    card(&theme)
        .child(
            div()
                .id("resource-page")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p_6()
                .flex()
                .flex_col()
                .gap_5()
                .children((!side_by_side).then(|| back(entry, cx)))
                .child(head)
                .children((!pack.description.is_empty()).then(|| {
                    div()
                        .text_size(px(16.))
                        .line_height(px(24.))
                        .child(pack.description.clone())
                }))
                .child(
                    div()
                        .text_color(theme.muted_foreground)
                        .child("Offered to friends when they join"),
                )
                .child(
                    div()
                        .child(label("Your friends get it"))
                        .children(people::faces(&friends, 28., 6, &theme)),
                ),
        )
        .child(div().flex_none().px_6().pb_5().pt_2().child(actions))
        .into_any_element()
}
