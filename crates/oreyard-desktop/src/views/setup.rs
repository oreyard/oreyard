//! The first run, and making another server later: Welcome (your Minecraft name) → Make your
//! world (one question) → Building it (a checklist) → Ready (the address and who can join).
//!
//! It covers the whole window while it's open. The slow work (downloads, creating the world)
//! runs on a background thread that reports each step; the screen draws what it reported.

mod bring;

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
    Oreyard, ServerKind, ServerState, World, max_server_memory_mb, valid_player_name, with_port,
};
use oreyard_ui::{
    Avatar, Button, Card, Checkbox, ChoiceCard, Field, Icon, IconName, InputEvent, Link, Pill,
    ProgressBar, Slider, TextInput, Theme, section_label,
};

use self::bring::Bring;
use crate::servers::{Servers, Status, sentence};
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
enum VersionFrom {
    /// The Minecraft launcher on this PC plays it.
    Launcher,
    /// The newest release (no launcher found).
    Newest,
    /// Picked from the list under "Change".
    Picked,
    /// The newest one Paper has, picked by choosing Paper.
    PaperNewest,
    /// The one the world they already have was last played in.
    World,
}

/// The steps the background thread goes through before the server first starts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Download,
    /// Only with a world they already have.
    World,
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
    /// A world they already have, instead of a new one.
    bring: Bring,
    version: Version,
    /// Counts the look-ups, so that a slow one can't come in over a newer one.
    look_ups: usize,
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
    /// The version picked before Paper moved to the newest one it has, to go back to when
    /// Vanilla is picked again.
    before_paper: Option<(String, VersionFrom)>,
    offline: bool,
    kind: ServerKind,
    memory_mb: u32,
    eula: bool,
    error: Option<String>,
    /// The world's title ("Surani's World") and its server's name (`suranis-world`).
    title: String,
    server: Option<String>,
    steps: [StepState; 4],
    /// Set by Cancel; the background thread checks it between steps.
    cancel: Arc<AtomicBool>,
    /// The Copy button says "Copied" for a moment.
    copied: bool,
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
            bring: Bring::default(),
            version: Version::Looking,
            look_ups: 0,
            wanted_version: None,
            before_paper: None,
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
            steps: [StepState::Waiting; 4],
            cancel: Arc::new(AtomicBool::new(false)),
            copied: false,
            _subscriptions: subscriptions,
        };
        setup.look_up_version(None, cx);
        setup.fetch_versions(cx);
        setup.find_worlds(cx);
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
            self.name_world(None, cx);
        }
    }

    /// Fills in the world's name: `title`, or else the owner's.
    fn name_world(&mut self, title: Option<String>, cx: &mut Context<Setup>) {
        let title = title.unwrap_or_else(|| {
            let owner = self
                .oreyard(cx)
                .and_then(|oreyard| oreyard.player_name())
                .or_else(|| self.launcher.player.clone());
            match owner {
                Some(owner) => format!("{owner}'s World"),
                None => "My World".to_string(),
            }
        });
        self.world.update(cx, |input, cx| input.set_text(title, cx));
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
        self.look_ups += 1;
        let look_up = self.look_ups;
        let from_launcher = self.launcher.version.clone();
        let (sender, receiver) = async_channel::bounded(1);
        thread::spawn(move || {
            let _ = sender.send_blocking(resolve_version(wanted, from_launcher));
        });
        cx.spawn(async move |setup, cx| {
            if let Ok(found) = receiver.recv().await {
                let _ = setup.update(cx, |setup, cx| {
                    if setup.look_ups != look_up {
                        return;
                    }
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
        // Picked by hand: that's the version now, whichever server type.
        self.before_paper = None;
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
    ///
    /// Vanilla after that moves back to the version from before, so switching back and forth
    /// never leaves a version nobody picked.
    fn pick_kind(&mut self, kind: ServerKind, cx: &mut Context<Setup>) {
        self.prefer_paper = kind == ServerKind::Paper;
        match (&self.version, kind) {
            (
                Version::Found {
                    paper: false,
                    version,
                    from,
                },
                ServerKind::Paper,
            ) => {
                if let Some(newest) = self.paper_newest.clone().filter(|v| self.fits(v)) {
                    self.before_paper = Some((version.clone(), *from));
                    self.wanted_version = Some(newest.clone());
                    self.look_up_version(Some((newest, VersionFrom::PaperNewest)), cx);
                }
            }
            (
                Version::Found {
                    from: VersionFrom::PaperNewest,
                    ..
                },
                ServerKind::Vanilla,
            ) if self.before_paper.is_some() => {
                let before = self.before_paper.take().expect("checked just above");
                self.wanted_version = Some(before.0.clone());
                self.look_up_version(Some(before), cx);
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
        let world = self.world_to_bring().cloned();
        if world.is_none() && self.bring.on || !self.fits(&version) {
            return;
        }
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
        self.steps = [StepState::Waiting; 4];
        self.error = None;
        self.stage = Stage::Building;
        self.cancel = Arc::new(AtomicBool::new(false));

        let job = Build {
            oreyard,
            name,
            title,
            player,
            world,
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
                    servers.count("world_made");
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

    fn copy(&mut self, text: String, cx: &mut Context<Setup>) {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        self.servers.read(cx).used("copy_address");
        self.copied = true;
        cx.notify();
        cx.spawn(async move |setup, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            let _ = setup.update(cx, |setup, cx| {
                setup.copied = false;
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
    /// The world to bring; `None` makes a new one.
    world: Option<World>,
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
        if let Some(world) = &self.world {
            step(Step::World, StepState::Doing(None));
            let mut last = u8::MAX;
            let copied = self
                .oreyard
                .bring_world(&self.name, world, |bytes, total| {
                    let percent = (bytes * 100 / total.max(1)).min(100) as u8;
                    if percent != last {
                        last = percent;
                        step(Step::World, StepState::Doing(Some(percent)));
                    }
                    !self.cancel.load(Ordering::Relaxed)
                })
                .map_err(|e| e.to_string())?;
            if !copied {
                return Ok(false);
            }
            step(Step::World, StepState::Done);
        }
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
        self.oreyard.java_for(needed, |major| {
            let download = catalog.find_java(major).map_err(|e| e.to_string())?;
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
                .map_err(|e| e.to_string())
        })?;
        step(Step::Java, StepState::Done);

        if self.cancel.load(Ordering::Relaxed) {
            return Ok(false);
        }
        step(Step::Owner, StepState::Doing(None));
        self.oreyard
            .welcome_owner(&self.name, &self.player, &self.title)
            .map_err(|e| e.to_string())?;
        if self.world.is_some() {
            self.oreyard
                .keep_owner_items(&self.name, &self.player)
                .map_err(|e| e.to_string())?;
        }
        step(Step::Owner, StepState::Done);
        Ok(!self.cancel.load(Ordering::Relaxed))
    }
}

impl Render for Setup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Setup>) -> impl IntoElement {
        let theme = *Theme::of(cx);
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
            .text_color(theme.foreground)
            .font_family(theme.font)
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
                    .text_color(theme.muted_foreground)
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
                            .child(Avatar::new(
                                if typed.is_empty() { "?" } else { &typed },
                                44.,
                            ))
                            .child(div().flex_1().child(self.player.clone())),
                    )
                    .children(self.error.clone().map(|error| error_text(error, theme))),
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
        let version_fits = match &self.version {
            Version::Found { version, .. } => self.fits(version),
            _ => false,
        };
        let has_world = !self.bring.on || self.world_to_bring().is_some();
        let can_create = self.eula && version_fits && has_world;

        // Who are the friends? Two cards, one picked.
        let question = Field::new("Do all your friends have a bought Minecraft account?")
            .note(None)
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(
                        ChoiceCard::new("bought", "Yes, everyone")
                            .text("Safest: Minecraft checks every name.")
                            .selected(!self.offline)
                            .on_click(cx.listener(|setup, _: &ClickEvent, _, cx| {
                                setup.offline = false;
                                cx.notify();
                            })),
                    )
                    .child(
                        ChoiceCard::new("not-bought", "Some use TLauncher or similar")
                            .text("Works for everyone. Only friends you add can join.")
                            .selected(self.offline)
                            .on_click(cx.listener(|setup, _: &ClickEvent, _, cx| {
                                setup.offline = true;
                                cx.notify();
                            })),
                    ),
            );

        // Paper or Vanilla, the same kind of cards.
        let paper_note = match (&self.version, &self.paper_newest) {
            (Version::Found { paper: false, .. }, Some(newest)) => {
                Some(format!("Paper only goes up to {newest} so far."))
            }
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
        let kind = Field::new("Server type").note(paper_note).child(
            div()
                .flex()
                .gap_3()
                .child(
                    ChoiceCard::new("paper", "Paper")
                        .text("Faster, and can use plugins.")
                        .selected(self.kind == ServerKind::Paper)
                        .on_click(cx.listener(|setup, _: &ClickEvent, _, cx| {
                            setup.pick_kind(ServerKind::Paper, cx)
                        })),
                )
                .child(
                    ChoiceCard::new("vanilla", "Vanilla")
                        .text("Minecraft exactly as it comes.")
                        .selected(self.kind == ServerKind::Vanilla)
                        .on_click(cx.listener(|setup, _: &ClickEvent, _, cx| {
                            setup.pick_kind(ServerKind::Vanilla, cx)
                        })),
                ),
        );

        let memory = self.memory_section(cx);
        let versions = self.version_section(theme, cx);

        let eula = Checkbox::new("eula", self.eula)
            .label(
                div().flex().gap_1().text_sm().child("I agree to").child(
                    div()
                        .id("eula-link")
                        .text_color(theme.primary_hover)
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
                        Link::new("back", "← Back")
                            .quiet()
                            .on_click(cx.listener(|setup, _: &ClickEvent, _, cx| setup.back(cx))),
                    )
                    .child(
                        div()
                            .text_size(px(28.))
                            .font_weight(FontWeight::BOLD)
                            .child("Make your world"),
                    ),
            )
            .child(self.bring_section(theme, cx))
            .child(Field::new("Name").child(self.world.clone()))
            .child(question)
            .child(kind)
            .child(memory)
            .child(versions)
            .child(eula)
            .children(self.error.clone().map(|error| error_text(error, theme)))
            .child(
                Button::new(
                    "create",
                    if self.bring.on {
                        "Bring my world"
                    } else {
                        "Create my world"
                    },
                )
                .primary()
                .large()
                .full_width()
                .disabled(!can_create)
                .on_click(cx.listener(|setup, _: &ClickEvent, _, cx| setup.create(cx))),
            )
    }

    /// Memory: a slider in half-gigabyte steps, from the least that works to half the PC.
    fn memory_section(&self, cx: &mut Context<Setup>) -> AnyElement {
        let memory = self.memory_mb;
        let max = max_server_memory_mb()
            .unwrap_or(DEFAULT_MAX_MEMORY_MB)
            .max(memory);
        let steps = ((max - MIN_MEMORY_MB) / MEMORY_STEP_MB + 1) as usize;
        let at = (memory.saturating_sub(MIN_MEMORY_MB) / MEMORY_STEP_MB) as usize;
        let this = cx.entity().downgrade();
        Field::new("Memory")
            .value(status::memory(memory))
            .child(
                Slider::new("memory", at, steps).on_change(move |step, _, cx| {
                    let _ = this.update(cx, |setup, cx| {
                        setup.memory_mb = MIN_MEMORY_MB + step as u32 * MEMORY_STEP_MB;
                        cx.notify();
                    });
                }),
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
            // The pills say it all: the picked one is filled, the one on this PC has a dot.
            Version::Found { .. } => String::new(),
            Version::Failed(why) => why.clone(),
        };
        let failed = matches!(self.version, Version::Failed(_));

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
                    .gap_3()
                    .child(
                        div()
                            .w(px(40.))
                            .flex_none()
                            .pt(px(7.))
                            .text_size(px(13.))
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

        let body = if rows.is_empty() {
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child("Getting the list of versions…")
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .children(rows)
                .when(hidden > 0 || self.all_versions, |list| {
                    list.child(
                        Link::new(
                            "all-versions",
                            if self.all_versions {
                                "Show fewer"
                            } else {
                                "Show older versions"
                            },
                        )
                        .pl(px(52.))
                        .on_click(cx.listener(
                            |setup, _: &ClickEvent, _, cx| {
                                setup.all_versions = !setup.all_versions;
                                cx.notify();
                            },
                        )),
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
                    .when(!hint.is_empty(), |title| {
                        title.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .text_size(px(13.))
                                .text_color(if failed {
                                    theme.danger
                                } else {
                                    theme.muted_foreground
                                })
                                .child(hint)
                                .when(failed, |line| {
                                    line.child(
                                        Button::new("retry-version", "Try again").small().on_click(
                                            cx.listener(|setup, _: &ClickEvent, _, cx| {
                                                let wanted = setup.version_of_world();
                                                setup.look_up_version(wanted, cx);
                                                if setup.versions.is_empty() {
                                                    setup.fetch_versions(cx);
                                                }
                                            }),
                                        ),
                                    )
                                }),
                        )
                    }),
            )
            .child(body)
            .into_any_element()
    }

    fn building(&mut self, theme: &Theme, cx: &mut Context<Setup>) -> impl IntoElement + use<> {
        let version = match &self.version {
            Version::Found { version, .. } => version.clone(),
            _ => String::new(),
        };
        let [download, copy, java, owner] = self.steps;
        let brought = self.world_to_bring().is_some();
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
            .when(brought, |list| {
                list.child(step_row(
                    copy,
                    "Copying your world",
                    "Copied your world",
                    None,
                    theme,
                ))
            })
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
                if brought {
                    "Opening the world"
                } else {
                    "Creating the world"
                },
                if brought {
                    "Opened the world"
                } else {
                    "Created the world"
                },
                (!world_state.1.is_empty()).then_some(world_state.1),
                theme,
            ));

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
                div().flex().flex_col().gap_2().child(
                    div()
                        .text_size(px(28.))
                        .font_weight(FontWeight::BOLD)
                        .child(format!("Building {}", self.title)),
                ),
            )
            .child(list)
            .children(failed)
            .when(!started && self.error.is_none(), |page| {
                page.child(div().child(
                    Link::new("cancel", "Cancel").quiet().on_click(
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
            .and_then(|entry| servers.invite_address(entry))
            .unwrap_or_else(|| here.clone());
        // Not yet set up for friends on other networks: offered under the address.
        let anywhere = (!servers.internet.linked).then(|| {
            let keep = self.servers.clone();
            let server = name.clone();
            match servers.internet.linking.clone() {
                Some((url, _)) => Button::new("ready-approve-playit", "Approve on playit.gg")
                    .small()
                    .icon(IconName::Globe)
                    .on_click(move |_: &ClickEvent, _, cx| cx.open_url(&url)),
                None => Button::new("ready-from-anywhere", "From anywhere")
                    .small()
                    .icon(IconName::Globe)
                    .on_click(move |_: &ClickEvent, _, cx| {
                        let url = keep.update(cx, |servers, cx| servers.link_playit(&server, cx));
                        if let Some(url) = url {
                            cx.open_url(&url);
                        }
                    }),
            }
        });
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
        let copied = self.copied;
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
                            .font_family(theme.mono_font)
                            .text_size(px(20.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(address),
                    )
                    .child(
                        Button::new("copy", if copied { "Copied" } else { "Copy address" })
                            .primary()
                            .icon(if copied {
                                IconName::Check
                            } else {
                                IconName::Copy
                            })
                            .on_click(cx.listener(move |setup, _: &ClickEvent, _, cx| {
                                setup.copy(to_copy.clone(), cx)
                            })),
                    ),
            )
            .children(anywhere.map(|button| div().flex().child(button)));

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
                    .bg(theme.secondary)
                    .text_sm()
                    .child(Avatar::new(&friend.name, 28.))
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
                                .text_color(theme.muted_foreground)
                                .cursor_pointer()
                                .hover(|style| style.text_color(theme.foreground))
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
                    .bg(theme.secondary)
                    .opacity(0.6)
                    .text_sm()
                    .child(Avatar::new(player, 28.))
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
                .children(message.map(|message| error_text(message.text, theme)));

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
                        div().flex().flex_col().gap_1().child(
                            div()
                                .text_size(px(28.))
                                .font_weight(FontWeight::BOLD)
                                .child(format!("{} is ready", self.title)),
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
            theme.foreground,
            false,
        ),
        StepState::Doing(_) => (
            dot_ring(theme.primary).into_any_element(),
            doing,
            theme.foreground,
            true,
        ),
        StepState::Waiting => (
            dot_ring(theme.border).into_any_element(),
            doing,
            theme.muted_foreground,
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
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(theme.muted_foreground)
                                .child(match detail {
                                    Some(detail) => format!("{detail} · {percent}%"),
                                    None => format!("{percent}%"),
                                }),
                        )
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
        .bg(theme.live)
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

/// The Oreyard logo, big, for the welcome screen.
fn big_logo(_theme: &Theme) -> impl IntoElement + use<> {
    crate::logo::mark(84.)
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
