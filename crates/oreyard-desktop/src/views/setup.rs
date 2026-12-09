//! The first run, and making another server later: Welcome (your Minecraft name) → Make your
//! world (one question) → Building it (a checklist) → Ready (the address and who can join).
//!
//! It covers the whole window while it's open. The slow work (downloads, creating the world)
//! runs on a background thread that reports each step; the screen draws what it reported.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use gpui::{
    AnyElement, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    Hsla, SharedString, Subscription, Window, div, prelude::*, px,
};
use oreyard_core::{
    Catalog, DEFAULT_PORT, FriendChange, GameVersion, Launcher, MIN_MEMORY_MB, NewServerOptions,
    Oreyard, ServerKind, ServerState, java_to_install, max_server_memory_mb, valid_player_name,
    with_port,
};
use oreyard_ui::{
    Button, Card, Checkbox, Icon, IconName, InputEvent, ProgressBar, Slider, TextInput, Theme,
    section_label,
};

use crate::servers::{Servers, Status, sentence};
use crate::views::people::avatar;
use crate::views::status;

const EULA_URL: &str = "https://aka.ms/MinecraftEULA";
const DEFAULT_MEMORY_MB: u32 = 2048;
const MEMORY_STEP_MB: u32 = 512;
/// The memory slider's top when the PC's memory can't be found out.
const DEFAULT_MAX_MEMORY_MB: u32 = 8192;

/// What the setup tells the window when it closes: the server to show, if one was made.
pub enum SetupEvent {
    Done(Option<String>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Welcome,
    MakeWorld,
    Building,
    Ready,
}

/// The Minecraft version for the new server.
enum Version {
    Looking,
    Found {
        version: String,
        /// Where the version came from, to say so.
        from: VersionFrom,
        /// Paper has this version too (new versions reach Paper a little later).
        paper: bool,
    },
    Failed(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Copied {
    Address,
    Message,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum VersionFrom {
    /// The Minecraft launcher on this PC plays it.
    Launcher,
    /// The newest release (no launcher found).
    Newest,
    /// Picked from the list under "Change".
    Picked,
    /// The newest one Paper has, picked by choosing Paper.
    PaperNewest,
}

/// The steps the background thread goes through before the server first starts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Download,
    Java,
    Owner,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StepState {
    Waiting,
    /// Under way; with a percentage when there's one to show.
    Doing(Option<u8>),
    Done,
}

enum BuildUpdate {
    Step(Step, StepState),
    /// The server is made and set up; it can start.
    Created(String),
    Failed(String),
    Cancelled,
}

pub struct Setup {
    servers: Entity<Servers>,
    stage: Stage,
    /// Started at Welcome: Back on "Make your world" goes there instead of closing.
    first_run: bool,
    launcher: Launcher,
    player: Entity<TextInput>,
    world: Entity<TextInput>,
    friend: Entity<TextInput>,
    version: Version,
    /// The version being looked up after a click, shown as picked meanwhile.
    wanted_version: Option<String>,
    /// All the version families are shown, not just the newest few.
    all_versions: bool,
    /// Every Minecraft release, newest first, for the pills (empty until it's fetched).
    versions: Vec<String>,
    /// The newest version Paper has, offered when Paper doesn't have the one picked.
    paper_newest: Option<String>,
    /// Paper unless the person picked Vanilla: kept when the version changes.
    prefer_paper: bool,
    offline: bool,
    kind: ServerKind,
    memory_mb: u32,
    eula: bool,
    error: Option<String>,
    /// The world's title ("Surani's World") and its server's name (`suranis-world`).
    title: String,
    server: Option<String>,
    steps: [StepState; 3],
    /// Set by Cancel; the background thread checks it between steps.
    cancel: Arc<AtomicBool>,
    /// Which Copy button says "Copied" for a moment: the address or the message.
    copied: Option<Copied>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<SetupEvent> for Setup {}

impl Setup {
    /// `welcome`: start at Welcome (the first run); otherwise at "Make your world".
    pub fn new(
        servers: Entity<Servers>,
        welcome: bool,
        window: &mut Window,
        cx: &mut Context<Setup>,
    ) -> Setup {
        let launcher = Launcher::detect();
        let known = servers.read(cx).oreyard().and_then(Oreyard::player_name);
        let player = cx.new(|cx| {
            let mut input = TextInput::new("Your exact Minecraft name", cx);
            if let Some(name) = known.clone().or_else(|| launcher.player.clone()) {
                input.set_text(name, cx);
            }
            input
        });
        let world = cx.new(|cx| TextInput::new("My World", cx));
        let friend = cx.new(|cx| TextInput::new("Type a friend's Minecraft name", cx));

        let subscriptions = vec![
            cx.subscribe(&player, |setup, input, event: &InputEvent, cx| {
                let InputEvent::Submit(text) = event else {
                    return;
                };
                input.update(cx, |input, cx| input.set_text(text.clone(), cx));
                setup.welcome_done(cx);
            }),
            cx.subscribe(&world, |_setup, input, event: &InputEvent, cx| {
                // Enter keeps the name; the button below makes the world.
                let InputEvent::Submit(text) = event else {
                    return;
                };
                input.update(cx, |input, cx| input.set_text(text.clone(), cx));
            }),
            cx.subscribe(&friend, |setup, input, event: &InputEvent, cx| {
                let InputEvent::Submit(text) = event else {
                    return;
                };
                // Enter empties the box; the name only comes back if it was refused.
                if !setup.add_friend(text, cx) {
                    input.update(cx, |input, cx| input.set_text(text.clone(), cx));
                }
            }),
            // Follows the new server while it starts, to show progress and then Ready.
            cx.observe(&servers, |setup, _servers, cx| setup.follow_start(cx)),
        ];

        let max_memory = max_server_memory_mb().unwrap_or(DEFAULT_MEMORY_MB);
        let mut setup = Setup {
            servers,
            stage: if welcome {
                Stage::Welcome
            } else {
                Stage::MakeWorld
            },
            first_run: welcome,
            offline: launcher.bought == Some(false),
            launcher,
            player,
            world,
            friend,
            version: Version::Looking,
            wanted_version: None,
            all_versions: false,
            versions: Vec::new(),
            paper_newest: None,
            prefer_paper: true,
            kind: ServerKind::Paper,
            memory_mb: DEFAULT_MEMORY_MB.min(max_memory).max(MIN_MEMORY_MB),
            eula: false,
            error: None,
            title: String::new(),
            server: None,
            steps: [StepState::Waiting; 3],
            cancel: Arc::new(AtomicBool::new(false)),
            copied: None,
            _subscriptions: subscriptions,
        };
        setup.look_up_version(None, cx);
        setup.fetch_versions(cx);
        if welcome {
            let focus = setup.player.focus_handle(cx);
            window.focus(&focus, cx);
        } else {
            setup.enter_make_world(cx);
        }
        setup
    }

    fn close(&mut self, server: Option<String>, cx: &mut Context<Setup>) {
        cx.emit(SetupEvent::Done(server));
    }

    fn oreyard(&self, cx: &gpui::App) -> Option<Oreyard> {
        self.servers.read(cx).oreyard().cloned()
    }

    /// Welcome's Continue: keep the name, then make a world (or, with servers already
    /// there, go to them).
    fn welcome_done(&mut self, cx: &mut Context<Setup>) {
        let name = self.player.read(cx).text().trim().to_string();
        if !valid_player_name(&name) {
            self.error = Some(if name.is_empty() {
                "Type the name you play Minecraft with.".to_string()
            } else {
                "A Minecraft name has up to 16 letters, digits or _, and no spaces.".to_string()
            });
            cx.notify();
            return;
        }
        let Some(oreyard) = self.oreyard(cx) else {
            return;
        };
        if let Err(error) = oreyard.set_player_name(&name) {
            self.error = Some(sentence(&error.to_string()));
            cx.notify();
            return;
        }
        self.servers
            .update(cx, |servers, cx| servers.reload_owner(cx));
        self.error = None;
        if self.servers.read(cx).entries.is_empty() {
            self.stage = Stage::MakeWorld;
            self.enter_make_world(cx);
        } else {
            self.close(None, cx);
        }
        cx.notify();
    }

    fn enter_make_world(&mut self, cx: &mut Context<Setup>) {
        if self.world.read(cx).text().is_empty() {
            let owner = self
                .oreyard(cx)
                .and_then(|oreyard| oreyard.player_name())
                .or_else(|| self.launcher.player.clone());
            let title = match owner {
                Some(owner) => format!("{owner}'s World"),
                None => "My World".to_string(),
            };
            self.world.update(cx, |input, cx| input.set_text(title, cx));
        }
    }

    fn back(&mut self, cx: &mut Context<Setup>) {
        self.error = None;
        if self.first_run {
            self.stage = Stage::Welcome;
            cx.notify();
        } else {
            self.close(None, cx);
        }
    }

    /// Finds the version on a background thread: `wanted` (and where it came from), or the
    /// launcher's, or the newest.
    fn look_up_version(&mut self, wanted: Option<(String, VersionFrom)>, cx: &mut Context<Setup>) {
        self.version = Version::Looking;
        let from_launcher = self.launcher.version.clone();
        let (sender, receiver) = async_channel::bounded(1);
        thread::spawn(move || {
            let _ = sender.send_blocking(resolve_version(wanted, from_launcher));
        });
        cx.spawn(async move |setup, cx| {
            if let Ok(found) = receiver.recv().await {
                let _ = setup.update(cx, |setup, cx| {
                    if let Version::Found { paper, .. } = &found {
                        setup.kind = if *paper && setup.prefer_paper {
                            ServerKind::Paper
                        } else {
                            ServerKind::Vanilla
                        };
                    }
                    setup.version = found;
                    cx.notify();
                });
            }
        })
        .detach();
        cx.notify();
    }

    /// Fetches the list of versions for "Change", and the newest version Paper has, on a
    /// background thread. Without them the list is empty and Paper isn't offered instead.
    fn fetch_versions(&mut self, cx: &mut Context<Setup>) {
        let (sender, receiver) = async_channel::bounded(1);
        thread::spawn(move || {
            let catalog = Catalog::new();
            let versions = catalog.release_versions().unwrap_or_default();
            let paper = catalog.latest_version(ServerKind::Paper).ok();
            let _ = sender.send_blocking((versions, paper));
        });
        cx.spawn(async move |setup, cx| {
            if let Ok((versions, paper)) = receiver.recv().await {
                let _ = setup.update(cx, |setup, cx| {
                    setup.versions = versions;
                    setup.paper_newest = paper;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn pick_version(&mut self, version: String, cx: &mut Context<Setup>) {
        self.wanted_version = Some(version.clone());
        let from = if self.version_on_pc().as_deref() == Some(version.as_str()) {
            VersionFrom::Launcher
        } else {
            VersionFrom::Picked
        };
        self.look_up_version(Some((version, from)), cx);
    }

    /// The version the Minecraft launcher on this PC plays, once it's known.
    fn version_on_pc(&self) -> Option<String> {
        match &self.launcher.version {
            Some(GameVersion::Exact(version)) => Some(version.clone()),
            // "Latest release" in the launcher: the newest one.
            Some(GameVersion::Latest) => self.versions.first().cloned(),
            None => None,
        }
    }

    /// Paper or Vanilla. Paper without the version picked moves to the newest one Paper has.
    fn pick_kind(&mut self, kind: ServerKind, cx: &mut Context<Setup>) {
        self.prefer_paper = kind == ServerKind::Paper;
        match (&self.version, kind) {
            (Version::Found { paper: false, .. }, ServerKind::Paper) => {
                if let Some(newest) = self.paper_newest.clone() {
                    self.wanted_version = Some(newest.clone());
                    self.look_up_version(Some((newest, VersionFrom::PaperNewest)), cx);
                }
            }
            _ => self.kind = kind,
        }
        cx.notify();
    }

    /// "Create my world": makes the server on a background thread, step by step.
    fn create(&mut self, cx: &mut Context<Setup>) {
        let Version::Found { version, .. } = &self.version else {
            return;
        };
        let version = version.clone();
        let (Some(oreyard), Some(player)) = (
            self.oreyard(cx),
            self.oreyard(cx).and_then(|oreyard| oreyard.player_name()),
        ) else {
            self.error = Some("Oreyard doesn't know your Minecraft name yet.".into());
            cx.notify();
            return;
        };
        let typed = self.world.read(cx).text().trim().to_string();
        let title = if typed.is_empty() {
            format!("{player}'s World")
        } else {
            typed
        };
        let name = oreyard.free_server_name(&title);
        self.title = title.clone();
        self.server = Some(name.clone());
        self.steps = [StepState::Waiting; 3];
        self.error = None;
        self.stage = Stage::Building;
        self.cancel = Arc::new(AtomicBool::new(false));

        let job = Build {
            oreyard,
            name,
            title,
            player,
            kind: self.kind,
            version,
            options: NewServerOptions {
                memory_mb: self.memory_mb,
                offline: self.offline,
            },
            cancel: self.cancel.clone(),
        };
        let (sender, receiver) = async_channel::unbounded();
        thread::spawn(move || job.run(&sender));
        cx.spawn(async move |setup, cx| {
            while let Ok(update) = receiver.recv().await {
                if setup
                    .update(cx, |setup, cx| setup.apply(update, cx))
                    .is_err()
                {
                    return;
                }
            }
        })
        .detach();
        cx.notify();
    }

    fn apply(&mut self, update: BuildUpdate, cx: &mut Context<Setup>) {
        if self.cancel.load(Ordering::Relaxed) {
            // Cancelled: the thread cleans up; nothing it says matters any more.
            return;
        }
        match update {
            BuildUpdate::Step(step, state) => self.steps[step as usize] = state,
            BuildUpdate::Created(name) => {
                self.servers.update(cx, |servers, cx| {
                    servers.refresh(cx);
                    servers.start(&name, cx);
                });
            }
            BuildUpdate::Failed(error) => self.error = Some(error),
            BuildUpdate::Cancelled => {}
        }
        cx.notify();
    }

    fn cancel_build(&mut self, cx: &mut Context<Setup>) {
        self.cancel.store(true, Ordering::Relaxed);
        self.stage = Stage::MakeWorld;
        self.server = None;
        self.error = None;
        cx.notify();
    }

    /// While building: once the new server runs, the world is ready.
    fn follow_start(&mut self, cx: &mut Context<Setup>) {
        if self.stage != Stage::Building {
            return;
        }
        let Some(name) = &self.server else {
            return;
        };
        let servers = self.servers.read(cx);
        let Some(entry) = servers.entry(name) else {
            return;
        };
        match &entry.status {
            Status::Live(ServerState::Running) => {
                self.stage = Stage::Ready;
                cx.notify();
            }
            Status::Live(ServerState::Crashed { .. }) => {
                self.error =
                    Some("Minecraft stopped while making the world. Its console says why.".into());
                cx.notify();
            }
            Status::Failed(why) => {
                self.error = Some(sentence(why));
                cx.notify();
            }
            _ => {}
        }
    }

    /// Gives back whether the friend is being added (`false`: refused, with a message why).
    fn add_friend(&mut self, friend: &str, cx: &mut Context<Setup>) -> bool {
        let Some(name) = self.server.clone() else {
            return false;
        };
        let friend = friend.trim().to_string();
        if friend.is_empty() {
            return true;
        }
        self.servers.update(cx, |servers, cx| {
            servers.change_friends(&name, FriendChange::Add(friend), cx)
        })
    }

    fn copy(&mut self, text: String, what: Copied, cx: &mut Context<Setup>) {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        self.copied = Some(what);
        cx.notify();
        cx.spawn(async move |setup, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            let _ = setup.update(cx, |setup, cx| {
                if setup.copied == Some(what) {
                    setup.copied = None;
                }
                cx.notify();
            });
        })
        .detach();
    }
}

/// Finds which version to make: the one asked for, the launcher's, or the newest release;
/// checks that it exists, and whether Paper has it yet.
fn resolve_version(
    wanted: Option<(String, VersionFrom)>,
    launcher: Option<GameVersion>,
) -> Version {
    let catalog = Catalog::new();
    let (version, from) = match (wanted, launcher) {
        (Some(wanted), _) => wanted,
        (None, Some(GameVersion::Exact(version))) => (version, VersionFrom::Launcher),
        (None, latest) => match catalog.latest_version(ServerKind::Vanilla) {
            // "Latest release" in the launcher is the newest one too.
            Ok(version) if latest.is_some() => (version, VersionFrom::Launcher),
            Ok(version) => (version, VersionFrom::Newest),
            Err(error) => return Version::Failed(sentence(&error.to_string())),
        },
    };
    if let Err(error) = catalog.find_jar(ServerKind::Vanilla, &version) {
        return Version::Failed(sentence(&error.to_string()));
    }
    let paper = catalog.find_jar(ServerKind::Paper, &version).is_ok();
    Version::Found {
        version,
        from,
        paper,
    }
}

/// Everything the background thread needs to make the server.
struct Build {
    oreyard: Oreyard,
    name: String,
    title: String,
    player: String,
    kind: ServerKind,
    version: String,
    options: NewServerOptions,
    cancel: Arc<AtomicBool>,
}

impl Build {
    fn run(self, sender: &async_channel::Sender<BuildUpdate>) {
        let send = |update| {
            let _ = sender.send_blocking(update);
        };
        match self.make(&send) {
            Ok(true) => send(BuildUpdate::Created(self.name.clone())),
            Ok(false) => send(BuildUpdate::Cancelled),
            Err(error) => send(BuildUpdate::Failed(sentence(&error))),
        }
    }

    /// `Ok(false)`: cancelled (and cleaned up).
    fn make(&self, send: &impl Fn(BuildUpdate)) -> Result<bool, String> {
        let catalog = Catalog::new();
        let step = |step, state| send(BuildUpdate::Step(step, state));

        step(Step::Download, StepState::Doing(None));
        let jar = catalog
            .find_jar(self.kind, &self.version)
            .map_err(|e| e.to_string())?;
        let total = jar.size.max(1);
        let mut last = u8::MAX;
        self.oreyard
            .create_server(&self.name, &jar, &self.options, &catalog, |bytes| {
                let percent = (bytes * 100 / total).min(100) as u8;
                if percent != last {
                    last = percent;
                    step(Step::Download, StepState::Doing(Some(percent)));
                }
            })
            .map_err(|e| e.to_string())?;
        step(Step::Download, StepState::Done);

        // From here on the server exists: anything that goes wrong removes it again, so
        // trying again starts clean.
        let result = self.finish(&catalog, &step);
        match result {
            Ok(true) => Ok(true),
            other => {
                let _ = self.oreyard.delete_server(&self.name, true);
                other
            }
        }
    }

    fn finish(&self, catalog: &Catalog, step: &impl Fn(Step, StepState)) -> Result<bool, String> {
        if self.cancel.load(Ordering::Relaxed) {
            return Ok(false);
        }
        step(Step::Java, StepState::Doing(None));
        let needed = self
            .oreyard
            .server(&self.name)
            .map_err(|e| e.to_string())?
            .config
            .java;
        if self.oreyard.find_java(needed).is_none() {
            let download = catalog
                .find_java(java_to_install(needed))
                .map_err(|e| e.to_string())?;
            let total = download.size.max(1);
            let mut last = u8::MAX;
            self.oreyard
                .install_java(&download, catalog, |bytes| {
                    let percent = (bytes * 100 / total).min(100) as u8;
                    if percent != last {
                        last = percent;
                        step(Step::Java, StepState::Doing(Some(percent)));
                    }
                })
                .map_err(|e| e.to_string())?;
        }
        step(Step::Java, StepState::Done);

        if self.cancel.load(Ordering::Relaxed) {
            return Ok(false);
        }
        step(Step::Owner, StepState::Doing(None));
        self.oreyard
            .welcome_owner(&self.name, &self.player, &self.title)
            .map_err(|e| e.to_string())?;
        step(Step::Owner, StepState::Done);
        Ok(!self.cancel.load(Ordering::Relaxed))
    }
}

impl Render for Setup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Setup>) -> impl IntoElement {
        let theme = Theme::of(cx).clone();
        let page = match self.stage {
            Stage::Welcome => self.welcome(&theme, cx).into_any_element(),
            Stage::MakeWorld => self.make_world(&theme, cx).into_any_element(),
            Stage::Building => self.building(&theme, cx).into_any_element(),
            Stage::Ready => self.ready(&theme, cx).into_any_element(),
        };
        // Short windows scroll; tall ones keep the page in the middle. "Make your world"
        // stays at the top, as its length changes (More options) and nothing should jump.
        let tall = window.viewport_size().height > px(700.) && self.stage != Stage::MakeWorld;
        div()
            .id("setup")
            .size_full()
            .overflow_y_scroll()
            .bg(theme.background)
            .text_color(theme.text)
            .font_family(theme.font.clone())
            .child(
                div()
                    .min_h_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .when(tall, |page| page.justify_center())
                    .px_6()
                    .py_8()
                    .child(page),
            )
    }
}

impl Setup {
    fn welcome(&mut self, theme: &Theme, cx: &mut Context<Setup>) -> impl IntoElement + use<> {
        let typed = self.player.read(cx).text().trim().to_string();
        let found = self.launcher.player.is_some()
            && self.launcher.player.as_deref() == Some(typed.as_str());
        let hint = if found {
            "Found in your Minecraft launcher. You'll be the admin of your servers, and always allowed in."
        } else {
            "You'll be the admin of your servers, and always allowed in."
        };
        div()
            .w(px(460.))
            .flex()
            .flex_col()
            .items_center()
            .gap_5()
            .child(big_logo(theme))
            .child(
                div()
                    .text_center()
                    .text_size(px(32.))
                    .line_height(px(38.))
                    .font_weight(FontWeight::BOLD)
                    .child("Play Minecraft with your friends, on your own PC"),
            )
            .child(
                div()
                    .text_center()
                    .text_size(px(16.))
                    .text_color(theme.text_muted)
                    .child("Free. No queue, no time limit. Your world stays on your computer."),
            )
            .child(
                div()
                    .w_full()
                    .mt_3()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("What's your Minecraft name?"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(avatar(
                                if typed.is_empty() { "?" } else { &typed },
                                44.,
                                theme,
                            ))
                            .child(div().flex_1().child(self.player.clone())),
                    )
                    .child(self.error_or(hint, theme)),
            )
            .child(
                div().w_full().mt_2().child(
                    Button::new("continue", "Continue")
                        .primary()
                        .large()
                        .full_width()
                        .on_click(
                            cx.listener(|setup, _: &ClickEvent, _, cx| setup.welcome_done(cx)),
                        ),
                ),
            )
    }

    fn make_world(&mut self, theme: &Theme, cx: &mut Context<Setup>) -> impl IntoElement + use<> {
        let can_create = self.eula && matches!(self.version, Version::Found { .. });

        // Who are the friends? Two cards, one picked.
        let question = section(
            "Do all your friends have a bought Minecraft account?",
            None,
            div()
                .flex()
                .gap_3()
                .child(
                    choice_card(
                        "bought",
                        !self.offline,
                        "Yes, everyone",
                        "Safest: Minecraft checks every name.",
                        theme,
                    )
                    .on_click(cx.listener(|setup, _: &ClickEvent, _, cx| {
                        setup.offline = false;
                        cx.notify();
                    })),
                )
                .child(
                    choice_card(
                        "not-bought",
                        self.offline,
                        "Some use TLauncher or similar",
                        "Works for everyone. Only friends you add can join.",
                        theme,
                    )
                    .on_click(cx.listener(|setup, _: &ClickEvent, _, cx| {
                        setup.offline = true;
                        cx.notify();
                    })),
                ),
            theme,
        );

        // Paper or Vanilla, the same kind of cards.
        let paper_note = match (&self.version, &self.paper_newest) {
            (
                Version::Found {
                    version,
                    paper: false,
                    ..
                },
                Some(newest),
            ) => Some(format!(
                "Paper doesn't have {version} yet. Picking Paper uses {newest}, the newest it has."
            )),
            (
                Version::Found {
                    version,
                    paper: false,
                    ..
                },
                None,
            ) => Some(format!("Paper doesn't have {version} yet.")),
            _ => None,
        };
        let kind = section(
            "Server type",
            paper_note,
            div()
                .flex()
                .gap_3()
                .child(
                    choice_card(
                        "paper",
                        self.kind == ServerKind::Paper,
                        "Paper",
                        "Faster, and can use plugins.",
                        theme,
                    )
                    .on_click(cx.listener(|setup, _: &ClickEvent, _, cx| {
                        setup.pick_kind(ServerKind::Paper, cx)
                    })),
                )
                .child(
                    choice_card(
                        "vanilla",
                        self.kind == ServerKind::Vanilla,
                        "Vanilla",
                        "Minecraft exactly as it comes.",
                        theme,
                    )
                    .on_click(cx.listener(|setup, _: &ClickEvent, _, cx| {
                        setup.pick_kind(ServerKind::Vanilla, cx)
                    })),
                ),
            theme,
        );

        let memory = self.memory_section(theme, cx);
        let versions = self.version_section(theme, cx);

        let eula = Checkbox::new("eula", self.eula)
            .label(
                div().flex().gap_1().text_sm().child("I agree to").child(
                    div()
                        .id("eula-link")
                        .text_color(theme.accent_hover)
                        .cursor_pointer()
                        .hover(|style| style.underline())
                        .child("Mojang's rules for servers (EULA)")
                        .on_click(|_, _, cx| {
                            // Only opens the page; the tick box stays as it is.
                            cx.stop_propagation();
                            cx.open_url(EULA_URL);
                        }),
                ),
            )
            .on_toggle({
                let this = cx.entity().downgrade();
                move |on, _, _, cx| {
                    let _ = this.update(cx, |setup, cx| {
                        setup.eula = on;
                        cx.notify();
                    });
                }
            });

        div()
            .w(px(600.))
            .flex()
            .flex_col()
            .gap(px(26.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        back_link("back", "← Back", theme)
                            .on_click(cx.listener(|setup, _: &ClickEvent, _, cx| setup.back(cx))),
                    )
                    .child(
                        div()
                            .text_size(px(28.))
                            .font_weight(FontWeight::BOLD)
                            .child("Make your world"),
                    ),
            )
            .child(section("Name", None, self.world.clone(), theme))
            .child(question)
            .child(kind)
            .child(memory)
            .child(versions)
            .child(eula)
            .children(self.error.clone().map(|error| error_text(error, theme)))
            .child(
                Button::new("create", "Create my world")
                    .primary()
                    .large()
                    .full_width()
                    .disabled(!can_create)
                    .on_click(cx.listener(|setup, _: &ClickEvent, _, cx| setup.create(cx))),
            )
            .when(!self.eula, |page| {
                page.child(
                    div()
                        .text_center()
                        .text_size(px(13.))
                        .text_color(theme.text_muted)
                        .child("Tick the box above to go on: Minecraft servers need it."),
                )
            })
    }

    /// Memory: a slider in half-gigabyte steps, from the least that works to half the PC.
    fn memory_section(&self, theme: &Theme, cx: &mut Context<Setup>) -> AnyElement {
        let memory = self.memory_mb;
        let max = max_server_memory_mb()
            .unwrap_or(DEFAULT_MAX_MEMORY_MB)
            .max(memory);
        let steps = ((max - MIN_MEMORY_MB) / MEMORY_STEP_MB + 1) as usize;
        let at = (memory.saturating_sub(MIN_MEMORY_MB) / MEMORY_STEP_MB) as usize;
        let this = cx.entity().downgrade();
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Memory")
                    .child(status::memory(memory)),
            )
            .child(
                Slider::new("memory", at, steps).on_change(move |step, _, cx| {
                    let _ = this.update(cx, |setup, cx| {
                        setup.memory_mb = MIN_MEMORY_MB + step as u32 * MEMORY_STEP_MB;
                        cx.notify();
                    });
                }),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(theme.text_muted)
                    .child("More helps with many friends; the PC itself needs room too."),
            )
            .into_any_element()
    }

    /// The Minecraft version: every release as a pill, one row per family (26, 1.21, 1.20 …),
    /// newest first. The newest few families show; the rest are one click away.
    fn version_section(&self, theme: &Theme, cx: &mut Context<Setup>) -> AnyElement {
        let picked = match &self.version {
            Version::Found { version, .. } => Some(version.clone()),
            _ => self.wanted_version.clone(),
        };
        let on_pc = self.version_on_pc();
        let hint = match &self.version {
            Version::Looking => match &self.wanted_version {
                Some(version) => format!("Checking {version}…"),
                None => "Finding the version you play…".to_string(),
            },
            Version::Found { version, from, .. } => match from {
                VersionFrom::Launcher => {
                    format!("{version} is on this PC. Friends need the same version.")
                }
                VersionFrom::Newest => {
                    format!("{version} is the newest. Friends need the same version.")
                }
                VersionFrom::Picked => format!("Friends need {version} too."),
                VersionFrom::PaperNewest => {
                    format!("{version} is the newest Paper has. Friends need it too.")
                }
            },
            Version::Failed(why) => why.clone(),
        };
        let failed = matches!(self.version, Version::Failed(_));

        let families = version_families(&self.versions);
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
                    .gap_3()
                    .child(
                        div()
                            .w(px(40.))
                            .flex_none()
                            .pt(px(7.))
                            .text_size(px(13.))
                            .text_color(theme.text_muted)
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
                                version_pill(&version, on, here, theme).on_click(cx.listener(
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

        let body = if rows.is_empty() {
            div()
                .text_sm()
                .text_color(theme.text_muted)
                .child("Getting the list of versions…")
                .into_any_element()
        } else {
            let accent = theme.accent_hover;
            let bright = theme.busy;
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .children(rows)
                .when(hidden > 0 || self.all_versions, |list| {
                    list.child(
                        div()
                            .id("all-versions")
                            .pl(px(52.))
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(accent)
                            .cursor_pointer()
                            .hover(move |style| style.text_color(bright))
                            .child(if self.all_versions {
                                "Show fewer".to_string()
                            } else {
                                "Show older versions".to_string()
                            })
                            .on_click(cx.listener(|setup, _: &ClickEvent, _, cx| {
                                setup.all_versions = !setup.all_versions;
                                cx.notify();
                            })),
                    )
                })
                .into_any_element()
        };

        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Minecraft version"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_size(px(13.))
                            .text_color(if failed {
                                theme.danger
                            } else {
                                theme.text_muted
                            })
                            .child(hint)
                            .when(failed, |line| {
                                line.child(
                                    Button::new("retry-version", "Try again").small().on_click(
                                        cx.listener(|setup, _: &ClickEvent, _, cx| {
                                            setup.look_up_version(None, cx);
                                            if setup.versions.is_empty() {
                                                setup.fetch_versions(cx);
                                            }
                                        }),
                                    ),
                                )
                            }),
                    ),
            )
            .child(body)
            .into_any_element()
    }

    fn building(&mut self, theme: &Theme, cx: &mut Context<Setup>) -> impl IntoElement + use<> {
        let version = match &self.version {
            Version::Found { version, .. } => version.clone(),
            _ => String::new(),
        };
        let [download, java, owner] = self.steps;
        let servers = self.servers.read(cx);
        let entry = self.server.as_deref().and_then(|name| servers.entry(name));
        let started = entry.is_some_and(|entry| entry.is_ours());
        let world_state = match entry.and_then(|entry| entry.startup) {
            Some((what, percent)) => StepState::Doing(Some(percent)).with_text(what),
            None if started => StepState::Doing(None).with_text("Starting Minecraft"),
            None => StepState::Waiting.with_text(""),
        };
        let starting_java = matches!(entry.map(|e| &e.status), Some(Status::Preparing(_)));

        let list = Card::new()
            .gap(px(18.))
            .p_5()
            .child(step_row(
                download,
                &format!("Downloading Minecraft {version} for servers"),
                &format!("Downloaded Minecraft {version} for servers"),
                None,
                theme,
            ))
            .child(step_row(
                java,
                "Getting Java, which Minecraft needs to run",
                "Got Java, which Minecraft needs to run",
                None,
                theme,
            ))
            .child(step_row(
                owner,
                "Making you the admin and letting you in",
                "Made you the admin and let you in",
                None,
                theme,
            ))
            .child(step_row(
                if starting_java {
                    StepState::Doing(None)
                } else {
                    world_state.0
                },
                "Creating the world",
                "Created the world",
                (!world_state.1.is_empty()).then_some(world_state.1),
                theme,
            ));

        let meanwhile = div()
            .flex()
            .gap(px(14.))
            .p_4()
            .rounded(theme.radius)
            .bg(theme.surface)
            .border_1()
            .border_color(theme.border)
            .child(Icon::new(IconName::Info).size(px(20.)).color(theme.busy))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_sm()
                    .child("Meanwhile: start Minecraft and open Multiplayer → Add Server. You'll paste your address there in a moment."),
            );

        let failed = self.error.clone().map(|error| {
            let name = self.server.clone();
            div()
                .flex()
                .flex_col()
                .gap_3()
                .p_4()
                .rounded(theme.radius)
                .border_1()
                .border_color(theme.danger)
                .child(div().text_sm().child(error))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(Button::new("try-again", "Back").on_click(
                            cx.listener(|setup, _: &ClickEvent, _, cx| setup.cancel_build(cx)),
                        ))
                        .when_some(name.filter(|_| started), |row, name| {
                            row.child(Button::new("open-server", "Open the console").on_click(
                                cx.listener(move |setup, _: &ClickEvent, _, cx| {
                                    setup.close(Some(name.clone()), cx)
                                }),
                            ))
                        }),
                )
        });

        div()
            .w(px(560.))
            .flex()
            .flex_col()
            .gap_6()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(28.))
                            .font_weight(FontWeight::BOLD)
                            .child(format!("Building {}", self.title)),
                    )
                    .child(
                        div()
                            .text_size(px(15.))
                            .text_color(theme.text_muted)
                            .child("About a minute. Nothing to do but wait."),
                    ),
            )
            .child(list)
            .children(failed)
            .child(meanwhile)
            .when(!started && self.error.is_none(), |page| {
                page.child(div().child(
                    back_link("cancel", "Cancel", theme).on_click(
                        cx.listener(|setup, _: &ClickEvent, _, cx| setup.cancel_build(cx)),
                    ),
                ))
            })
    }

    fn ready(&mut self, theme: &Theme, cx: &mut Context<Setup>) -> impl IntoElement + use<> {
        let name = self.server.clone().unwrap_or_default();
        let servers = self.servers.read(cx);
        let entry = servers.entry(&name);
        let here = with_port(
            "localhost",
            entry.map_or(DEFAULT_PORT, |entry| entry.port()),
        );
        let address = entry
            .and_then(|entry| servers.lan_address(entry))
            .unwrap_or_else(|| here.clone());
        let owner = servers.owner().unwrap_or_default().to_string();
        let mut friends = entry.map(|entry| entry.friends.clone()).unwrap_or_default();
        let adding = entry.map(|entry| entry.adding.clone()).unwrap_or_default();
        // You first, then friends in the order of the list.
        friends.sort_by_key(|friend| !friend.name.eq_ignore_ascii_case(&owner));
        let message = servers
            .entry(&name)
            .and_then(|entry| entry.message.clone())
            .filter(|message| !message.good);

        let to_copy = address.clone();
        // A message to paste in a group chat, with everything a friend needs.
        let version = match &self.version {
            Version::Found { version, .. } => version.clone(),
            _ => String::new(),
        };
        let invitation = format!(
            "Come play in my Minecraft world, {}! Be on my Wi-Fi and use Minecraft {version}, then go to Multiplayer → Add Server and paste: {address}",
            self.title
        );
        let address_copied = self.copied == Some(Copied::Address);
        let message_copied = self.copied == Some(Copied::Message);
        let invite = Card::new()
            .highlighted()
            .gap_3()
            .child(section_label("1 · Send your friends the address", cx))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .font_family(theme.mono_font.clone())
                            .text_size(px(20.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(address),
                    )
                    .child(
                        Button::new("copy", if address_copied { "Copied" } else { "Copy address" })
                            .primary()
                            .icon(if address_copied {
                                IconName::Check
                            } else {
                                IconName::Copy
                            })
                            .on_click(cx.listener(move |setup, _: &ClickEvent, _, cx| {
                                setup.copy(to_copy.clone(), Copied::Address, cx)
                            })),
                    ),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(theme.text_muted)
                    .child(format!("For friends on your Wi-Fi: in Minecraft, Multiplayer → Add Server → paste. On this PC itself, use {here}.")),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .text_size(px(13.))
                    .text_color(theme.text_muted)
                    .child(
                        Button::new(
                            "copy-message",
                            if message_copied {
                                "Copied"
                            } else {
                                "Copy a message for WhatsApp or Discord"
                            },
                        )
                        .small()
                        .on_click(cx.listener(move |setup, _: &ClickEvent, _, cx| {
                            setup.copy(invitation.clone(), Copied::Message, cx)
                        })),
                    )
                    .child("Ready-made, with the version."),
            );

        let chips: Vec<AnyElement> = friends
            .iter()
            .map(|friend| {
                let you = friend.name.eq_ignore_ascii_case(&owner);
                let player = friend.name.clone();
                let servers = self.servers.clone();
                let server = name.clone();
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .py_1()
                    .pl_1()
                    .pr(px(if you { 10. } else { 4. }))
                    .rounded(theme.radius_small)
                    .bg(theme.surface_raised)
                    .text_sm()
                    .child(avatar(&friend.name, 28., theme))
                    .child(if you {
                        format!("{} (you)", friend.name)
                    } else {
                        friend.name.clone()
                    })
                    .when(!you, |chip| {
                        chip.child(
                            div()
                                .id(SharedString::from(format!("remove-{player}")))
                                .px_1()
                                .text_size(px(16.))
                                .text_color(theme.text_muted)
                                .cursor_pointer()
                                .hover(|style| style.text_color(theme.text))
                                .child("×")
                                .on_click(move |_, _, cx| {
                                    servers.update(cx, |servers, cx| {
                                        servers.change_friends(
                                            &server,
                                            FriendChange::Remove(player.clone()),
                                            cx,
                                        );
                                    })
                                }),
                        )
                    })
                    .into_any_element()
            })
            .chain(adding.iter().map(|player| {
                // On its way onto the list: there at once, faded, until the server confirms.
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .py_1()
                    .pl_1()
                    .pr(px(10.))
                    .rounded(theme.radius_small)
                    .bg(theme.surface_raised)
                    .opacity(0.6)
                    .text_sm()
                    .child(avatar(player, 28., theme))
                    .child(format!("{player} · adding…"))
                    .into_any_element()
            }))
            .collect();

        let who =
            Card::new()
                .gap_3()
                .child(section_label("2 · Who can join?", cx))
                .child(div().flex().flex_wrap().gap_2().children(chips))
                .child(
                    div()
                        .flex()
                        .gap(px(10.))
                        .child(div().flex_1().child(self.friend.clone()))
                        .child(Button::new("add", "Add").icon(IconName::Plus).on_click(
                            cx.listener(|setup, _: &ClickEvent, _, cx| {
                                let friend = setup.friend.update(cx, |input, cx| input.take(cx));
                                if !setup.add_friend(&friend, cx) {
                                    setup
                                        .friend
                                        .update(cx, |input, cx| input.set_text(friend, cx));
                                }
                            }),
                        )),
                )
                .child(match message {
                    Some(message) => error_text(message.text, theme).into_any_element(),
                    None => div()
                        .text_size(px(13.))
                        .text_color(theme.text_muted)
                        .child("Only people on this list can join. You can change it any time.")
                        .into_any_element(),
                });

        div()
            .w(px(600.))
            .flex()
            .flex_col()
            .gap_5()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .child(done_mark(52., theme))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(px(28.))
                                    .font_weight(FontWeight::BOLD)
                                    .child(format!("{} is ready", self.title)),
                            )
                            .child(
                                div().text_size(px(15.)).text_color(theme.text_muted).child(
                                    "It's running. You're the admin. Now bring your friends.",
                                ),
                            ),
                    ),
            )
            .child(invite)
            .child(who)
            .child(
                Button::new("open", "Open my server")
                    .primary()
                    .large()
                    .full_width()
                    .on_click(cx.listener(move |setup, _: &ClickEvent, _, cx| {
                        setup.close(Some(name.clone()), cx)
                    })),
            )
    }

    /// The error if there is one, otherwise the hint, under an input.
    fn error_or(&self, hint: &'static str, theme: &Theme) -> AnyElement {
        match &self.error {
            Some(error) => error_text(error.clone(), theme).into_any_element(),
            None => div()
                .text_size(px(13.))
                .text_color(theme.text_muted)
                .child(hint)
                .into_any_element(),
        }
    }
}

impl Focusable for Setup {
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        self.player.focus_handle(cx)
    }
}

impl StepState {
    fn with_text(self, text: &'static str) -> (StepState, &'static str) {
        (self, text)
    }
}

/// One line of the "Building" checklist: a mark, what it's doing (or did), and while it
/// works maybe a progress bar with what it's doing in detail.
/// The newest families of versions shown before "Show older versions".
const SHOWN_FAMILIES: usize = 3;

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

/// A section of the form: its title, maybe a note under it, and what's in it.
fn section(
    title: &'static str,
    note: Option<String>,
    body: impl IntoElement,
    theme: &Theme,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .children(note.map(|note| {
                    div()
                        .text_size(px(13.))
                        .text_color(theme.text_muted)
                        .child(note)
                })),
        )
        .child(body)
        .into_any_element()
}

/// A card to pick, with a round mark, a title and a line under it.
fn choice_card(
    id: &'static str,
    on: bool,
    title: &'static str,
    text: &'static str,
    theme: &Theme,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex_1()
        .min_w_0()
        .flex()
        .gap_3()
        .p(px(14.))
        .rounded(theme.radius)
        .border_2()
        .border_color(if on { theme.accent } else { theme.border })
        .bg(theme.surface)
        .cursor_pointer()
        .child(radio(on, theme))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_size(px(15.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(theme.text_muted)
                        .child(text),
                ),
        )
}

/// One version to click. `here`: the launcher on this PC plays it (a green dot says so).
fn version_pill(version: &str, on: bool, here: bool, theme: &Theme) -> gpui::Stateful<gpui::Div> {
    let hover = theme.surface_raised;
    div()
        .id(SharedString::from(format!("version-{version}")))
        .flex()
        .items_center()
        .gap(px(6.))
        .px_3()
        .py(px(6.))
        .rounded_full()
        .border_1()
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .when(on, |pill| {
            pill.bg(theme.accent)
                .border_color(theme.accent)
                .text_color(theme.accent_text)
        })
        .when(!on, |pill| {
            pill.bg(theme.surface)
                .border_color(theme.border)
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
        })
        .when(here, |pill| {
            pill.child(div().size(px(6.)).rounded_full().bg(if on {
                theme.accent_text
            } else {
                theme.success
            }))
        })
        .child(version.to_string())
}

fn step_row(
    state: StepState,
    doing: &str,
    done: &str,
    detail: Option<&'static str>,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let (mark, text, color, bold) = match state {
        StepState::Done => (
            done_mark(22., theme).into_any_element(),
            done,
            theme.text,
            false,
        ),
        StepState::Doing(_) => (
            dot_ring(theme.accent).into_any_element(),
            doing,
            theme.text,
            true,
        ),
        StepState::Waiting => (
            dot_ring(theme.border).into_any_element(),
            doing,
            theme.text_muted,
            false,
        ),
    };
    let progress = match state {
        StepState::Doing(Some(percent)) => Some(percent),
        _ => None,
    };
    div()
        .flex()
        .gap(px(14.))
        .items_start()
        .child(div().pt(px(1.)).child(mark))
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(
                    div()
                        .text_size(px(15.))
                        .text_color(color)
                        .when(bold, |text| text.font_weight(FontWeight::SEMIBOLD))
                        .child(text.to_string()),
                )
                .children(progress.map(|percent| {
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(ProgressBar::new(f32::from(percent) / 100.))
                        .child(div().text_size(px(13.)).text_color(theme.text_muted).child(
                            match detail {
                                Some(detail) => format!("{detail} · {percent}%"),
                                None => format!("{percent}%"),
                            },
                        ))
                })),
        )
}

/// A green circle with a tick.
fn done_mark(size: f32, theme: &Theme) -> impl IntoElement + use<> {
    div()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(theme.success)
        .child(
            Icon::new(IconName::Check)
                .size(px(size * 0.6))
                .color(theme.background),
        )
}

/// An empty circle: a step still to come (grey) or under way (orange).
fn dot_ring(color: Hsla) -> impl IntoElement + use<> {
    div()
        .size(px(22.))
        .flex_none()
        .rounded_full()
        .border(px(2.5))
        .border_color(color)
}

/// A round choice mark, filled when chosen.
fn radio(on: bool, theme: &Theme) -> impl IntoElement + use<> {
    div()
        .mt(px(2.))
        .size(px(18.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .border_2()
        .border_color(if on { theme.accent } else { theme.text_muted })
        .when(on, |mark| {
            mark.child(div().size(px(8.)).rounded_full().bg(theme.accent))
        })
}

/// The Oreyard diamond, big, for the welcome screen.
fn big_logo(theme: &Theme) -> impl IntoElement + use<> {
    div()
        .relative()
        .size(px(64.))
        .child(
            Icon::new(IconName::Diamond)
                .size(px(64.))
                .color(theme.accent),
        )
        .child(
            div()
                .absolute()
                .top(px(16.))
                .left(px(16.))
                .child(Icon::new(IconName::Diamond).size(px(32.)).color(theme.busy)),
        )
}

/// A quiet text link, like "← Back" or "Cancel".
fn back_link(id: &'static str, text: &'static str, theme: &Theme) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .text_sm()
        .text_color(theme.text_muted)
        .cursor_pointer()
        .hover(|style| style.text_color(theme.text))
        .child(text)
}

fn error_text(text: String, theme: &Theme) -> impl IntoElement + use<> {
    div()
        .text_size(px(13.))
        .text_color(theme.danger)
        .child(text)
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
