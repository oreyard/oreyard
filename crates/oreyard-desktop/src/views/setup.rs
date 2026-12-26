//! The first run, and making another world later: Welcome (your Minecraft name) → Make your
//! world → Building it → Ready (the address and who can join).
//!
//! It covers the whole window while it's open, and it all happens in one place: a field early in
//! the morning (`scene`), with you on it. The slow work (downloads, creating the world) runs on a
//! background thread that reports each step; the screen draws what it reported.

mod bring;
mod building;
mod make;
mod ready;
mod scene;
mod welcome;

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use gpui::{
    Context, Entity, EventEmitter, FocusHandle, Focusable, KeyDownEvent, Subscription, Task,
    Window, div, prelude::*, px,
};
use oreyard_core::{
    Catalog, FriendChange, GameVersion, Launcher, MIN_MEMORY_MB, NewServerOptions, Oreyard,
    ServerKind, ServerState, World, max_server_memory_mb, valid_player_name,
};
use oreyard_ui::{InputEvent, InputKey, TextInput, Theme};

use self::bring::Bring;
use self::scene::Space;
use crate::servers::{Servers, Status, sentence};
use crate::views::Page;
use crate::views::land::Scene;
use crate::views::shell::Copied;
use crate::views::shell::equal_digits;

const DEFAULT_MEMORY_MB: u32 = 2048;
/// How often the morning moves on while a world is being built.
const TICK: Duration = Duration::from_millis(250);

/// What the setup tells the window when it closes: the world to show, if one was made, and on
/// which page.
pub enum SetupEvent {
    Done(Option<(String, Page)>),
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
        /// Fabric has it too.
        fabric: bool,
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
    /// The type the person picked (Paper at first): kept when the version changes, and used
    /// whenever that version has it.
    preferred: ServerKind,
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
    /// The button just used says "Copied" for a moment.
    copied: Option<Copied>,
    /// The field, and the same at night, for while the world is being built.
    land: Scene,
    night: Scene,
    /// Which step the building is at, and since when: see `progress`.
    step_since: RefCell<Option<(usize, Instant)>>,
    /// Redraws now and then while the world is being built, for the morning to move on.
    _ticking: Option<Task<()>>,
    /// Where the keyboard is when it's on nothing.
    focus: FocusHandle,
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
            let mut input = TextInput::new("Minecraft name", cx).bare();
            if let Some(name) = known.clone().or_else(|| launcher.player.clone()) {
                input.set_text(name, cx);
            }
            input
        });
        let world = cx.new(|cx| TextInput::new("My World", cx));
        let friend = cx.new(|cx| TextInput::new("Friend's Minecraft name", cx).bare());

        let subscriptions = vec![
            cx.subscribe_in(
                &player,
                window,
                |setup, input, event: &InputEvent, window, cx| {
                    let InputEvent::Submit(text) = event else {
                        return;
                    };
                    input.update(cx, |input, cx| input.set_text(text.clone(), cx));
                    setup.welcome_done(window, cx);
                },
            ),
            cx.subscribe_in(
                &world,
                window,
                |setup, input, event: &InputEvent, window, cx| match event {
                    // Enter keeps the name; the button below makes the world.
                    InputEvent::Submit(text) => {
                        input.update(cx, |input, cx| input.set_text(text.clone(), cx));
                    }
                    InputEvent::Key(InputKey::Escape) => setup.back(window, cx),
                    InputEvent::Key(_) => {}
                },
            ),
            // What's typed shows over the land too.
            cx.observe(&player, |_setup, _input, cx| cx.notify()),
            cx.observe(&world, |_setup, _input, cx| cx.notify()),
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
            // What had the keyboard is gone (a choice that's picked now): Escape still works.
            cx.on_focus_lost(window, |setup, window, cx| window.focus(&setup.focus, cx)),
            cx.on_release(|setup, cx| {
                setup.land.let_go(cx);
                setup.night.let_go(cx);
            }),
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
            preferred: ServerKind::Paper,
            kind: ServerKind::Paper,
            memory_mb: DEFAULT_MEMORY_MB.min(max_memory).max(MIN_MEMORY_MB),
            eula: false,
            error: None,
            title: String::new(),
            server: None,
            steps: [StepState::Waiting; 4],
            cancel: Arc::new(AtomicBool::new(false)),
            copied: None,
            land: Scene::default(),
            night: Scene::default(),
            step_since: RefCell::new(None),
            _ticking: None,
            focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        };
        setup.look_up_version(None, cx);
        setup.fetch_versions(cx);
        setup.find_worlds(cx);
        if welcome {
            window.focus(&setup.player.focus_handle(cx), cx);
        } else {
            setup.enter_make_world(window, cx);
        }
        setup
    }

    fn close(&mut self, server: Option<(String, Page)>, cx: &mut Context<Setup>) {
        cx.emit(SetupEvent::Done(server));
    }

    fn oreyard(&self, cx: &gpui::App) -> Option<Oreyard> {
        self.servers.read(cx).oreyard().cloned()
    }

    /// Welcome's Continue: keep the name, then make a world (or, with servers already
    /// there, go to them).
    fn welcome_done(&mut self, window: &mut Window, cx: &mut Context<Setup>) {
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
            self.enter_make_world(window, cx);
        } else {
            self.close(None, cx);
        }
        cx.notify();
    }

    fn enter_make_world(&mut self, window: &mut Window, cx: &mut Context<Setup>) {
        window.focus(&self.focus, cx);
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
            let base = match owner {
                Some(owner) => format!("{owner}'s World"),
                None => "My World".to_string(),
            };
            self.free_title(&base, cx)
        });
        self.world.update(cx, |input, cx| input.set_text(title, cx));
    }

    /// `base`, or "base 2", "base 3"… when a world already has that title.
    fn free_title(&self, base: &str, cx: &gpui::App) -> String {
        let taken: Vec<String> = self
            .oreyard(cx)
            .and_then(|oreyard| oreyard.list_servers().ok())
            .unwrap_or_default()
            .iter()
            .map(|server| server.title().to_string())
            .collect();
        untaken(base, &taken)
    }

    fn back(&mut self, window: &mut Window, cx: &mut Context<Setup>) {
        self.error = None;
        if self.first_run {
            self.stage = Stage::Welcome;
            window.focus(&self.player.focus_handle(cx), cx);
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
                        setup.kind = match setup.preferred {
                            ServerKind::Paper if *paper => ServerKind::Paper,
                            // Fabric stays picked even without the version: it says so.
                            ServerKind::Fabric => ServerKind::Fabric,
                            _ => ServerKind::Vanilla,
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

    /// Paper, Vanilla or Fabric. Paper without the version picked moves to the newest one Paper has.
    ///
    /// Vanilla after that moves back to the version from before, so switching back and forth
    /// never leaves a version nobody picked.
    fn pick_kind(&mut self, kind: ServerKind, cx: &mut Context<Setup>) {
        self.preferred = kind;
        match (&self.version, kind) {
            (
                Version::Found {
                    paper: false,
                    version,
                    from,
                    ..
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
                ServerKind::Vanilla | ServerKind::Fabric,
            ) if self.before_paper.is_some() => {
                self.kind = kind;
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
            self.free_title(&format!("{player}'s World"), cx)
        } else {
            typed
        };
        let name = oreyard.free_server_name(&title);
        self.title = title.clone();
        self.server = Some(name.clone());
        self.steps = [StepState::Waiting; 4];
        self.error = None;
        self.stage = Stage::Building;
        *self.step_since.borrow_mut() = None;
        self._ticking = Some(cx.spawn(async move |setup, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let building = setup.update(cx, |setup, cx| {
                    cx.notify();
                    setup.stage == Stage::Building
                });
                if !building.unwrap_or(false) {
                    return;
                }
            }
        }));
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
        let cancelled = self.cancel.clone();
        let (sender, receiver) = async_channel::unbounded();
        thread::spawn(move || job.run(&sender));
        cx.spawn(async move |setup, cx| {
            while let Ok(update) = receiver.recv().await {
                // Cancelled: the thread cleans up; nothing it says matters any more.
                if cancelled.load(Ordering::Relaxed) {
                    return;
                }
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

    fn copy(&mut self, text: String, what: Copied, cx: &mut Context<Setup>) {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        if what == Copied::Address {
            self.servers.read(cx).used("copy_address");
        }
        self.copied = Some(what);
        cx.notify();
        cx.spawn(async move |setup, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            let _ = setup.update(cx, |setup, cx| {
                if setup.copied == Some(what) {
                    setup.copied = None;
                    cx.notify();
                }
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
    let fabric = catalog.find_jar(ServerKind::Fabric, &version).is_ok();
    Version::Found {
        version,
        from,
        paper,
        fabric,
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
        let total = jar.download_size().max(1);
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
            // A world from Google Drive was unpacked just to be copied from.
            self.oreyard.clear_from_drive();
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
        let space = Space::of(window);
        let behind = self.behind(&space, window, cx);
        let page = match self.stage {
            Stage::Welcome => self.welcome(&space, cx),
            Stage::MakeWorld => self.make_world(&space, cx),
            Stage::Building => self.building(&space, cx),
            Stage::Ready => self.ready(&space, window, cx),
        };
        div()
            .id("setup")
            .relative()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .font_family(theme.font)
            .font_features(equal_digits())
            .text_size(px(14.))
            .line_height(px(20.))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|setup, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && setup.stage == Stage::MakeWorld {
                    setup.back(window, cx);
                }
            }))
            .child(behind)
            .child(page)
    }
}

impl Focusable for Setup {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

/// `base` if no title in `taken` is the same (ignoring case), else the first free "base n".
fn untaken(base: &str, taken: &[String]) -> String {
    let free = |title: &str| !taken.iter().any(|t| t.eq_ignore_ascii_case(title));
    if free(base) {
        return base.to_string();
    }
    (2..)
        .map(|n| format!("{base} {n}"))
        .find(|title| free(title))
        .expect("some number is free")
}

#[cfg(test)]
mod untaken_tests {
    use super::untaken;

    #[test]
    fn a_second_world_gets_a_number() {
        let taken = |titles: &[&str]| titles.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        assert_eq!(untaken("Riya's World", &taken(&[])), "Riya's World");
        assert_eq!(
            untaken("Riya's World", &taken(&["riya's world"])),
            "Riya's World 2"
        );
        assert_eq!(
            untaken(
                "Riya's World",
                &taken(&["Riya's World", "Riya's World 2", "Mod World"])
            ),
            "Riya's World 3"
        );
    }
}
