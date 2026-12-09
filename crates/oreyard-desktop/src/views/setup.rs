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
    Button, Card, Checkbox, Icon, IconName, InputEvent, ProgressBar, Segmented, Stepper, TextInput,
    Theme, section_label,
};

use crate::servers::{Servers, Status, sentence};
use crate::views::people::avatar;
use crate::views::status;

const EULA_URL: &str = "https://aka.ms/MinecraftEULA";
const DEFAULT_MEMORY_MB: u32 = 2048;
const MEMORY_STEP_MB: u32 = 512;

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
    /// Typed in with "Change".
    Picked,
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
    version_box: Entity<TextInput>,
    friend: Entity<TextInput>,
    version: Version,
    changing_version: bool,
    offline: bool,
    kind: ServerKind,
    memory_mb: u32,
    more_options: bool,
    eula: bool,
    error: Option<String>,
    /// The world's title ("Surani's World") and its server's name (`suranis-world`).
    title: String,
    server: Option<String>,
    steps: [StepState; 3],
    /// Set by Cancel; the background thread checks it between steps.
    cancel: Arc<AtomicBool>,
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
        let version_box = cx.new(|cx| TextInput::new("Like 1.21.4", cx));
        let friend = cx.new(|cx| TextInput::new("Type a friend's Minecraft name", cx));

        let subscriptions = vec![
            cx.subscribe(&player, |setup, input, event: &InputEvent, cx| {
                let InputEvent::Submit(text) = event;
                input.update(cx, |input, cx| input.set_text(text.clone(), cx));
                setup.welcome_done(cx);
            }),
            cx.subscribe(&world, |_setup, input, event: &InputEvent, cx| {
                // Enter keeps the name; the button below makes the world.
                let InputEvent::Submit(text) = event;
                input.update(cx, |input, cx| input.set_text(text.clone(), cx));
            }),
            cx.subscribe(&version_box, |setup, _input, event: &InputEvent, cx| {
                let InputEvent::Submit(text) = event;
                setup.use_version(text.clone(), cx);
            }),
            cx.subscribe(&friend, |setup, input, event: &InputEvent, cx| {
                let InputEvent::Submit(text) = event;
                input.update(cx, |input, cx| input.set_text(text.clone(), cx));
                setup.add_friend(cx);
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
            version_box,
            friend,
            version: Version::Looking,
            changing_version: false,
            kind: ServerKind::Paper,
            memory_mb: DEFAULT_MEMORY_MB.min(max_memory).max(MIN_MEMORY_MB),
            more_options: false,
            eula: false,
            error: None,
            title: String::new(),
            server: None,
            steps: [StepState::Waiting; 3],
            cancel: Arc::new(AtomicBool::new(false)),
            copied: false,
            _subscriptions: subscriptions,
        };
        setup.look_up_version(None, cx);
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

    /// Finds the version on a background thread: `wanted`, or the launcher's, or the newest.
    fn look_up_version(&mut self, wanted: Option<String>, cx: &mut Context<Setup>) {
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
                        setup.kind = if *paper {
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

    fn use_version(&mut self, text: String, cx: &mut Context<Setup>) {
        let text = text.trim().to_string();
        if text.is_empty() {
            return;
        }
        self.changing_version = false;
        self.look_up_version(Some(text), cx);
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

    fn add_friend(&mut self, cx: &mut Context<Setup>) {
        let Some(name) = self.server.clone() else {
            return;
        };
        let friend = self.friend.read(cx).text().trim().to_string();
        if friend.is_empty() {
            return;
        }
        self.servers.update(cx, |servers, cx| {
            servers.change_friends(&name, FriendChange::Add(friend), cx)
        });
    }

    fn copy(&mut self, text: String, cx: &mut Context<Setup>) {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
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
fn resolve_version(wanted: Option<String>, launcher: Option<GameVersion>) -> Version {
    let catalog = Catalog::new();
    let (version, from) = match (wanted, launcher) {
        (Some(version), _) => (version, VersionFrom::Picked),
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
        let can_create =
            self.eula && !self.changing_version && matches!(self.version, Version::Found { .. });

        // The one question: who are the friends?
        let choice =
            |id: &'static str, on: bool, title: &'static str, text: &'static str, offline: bool| {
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
                    .on_click(cx.listener(move |setup, _: &ClickEvent, _, cx| {
                        setup.offline = offline;
                        cx.notify();
                    }))
            };
        let question = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Do all your friends have a bought Minecraft account?"),
            )
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(choice(
                        "bought",
                        !self.offline,
                        "Yes, everyone",
                        "Safest: Minecraft checks every name.",
                        false,
                    ))
                    .child(choice(
                        "not-bought",
                        self.offline,
                        "Some use TLauncher or similar",
                        "Works for everyone. Only friends you add can join.",
                        true,
                    )),
            );

        let version = self.version_row(theme, cx);
        let options = self.more_options_row(theme, cx);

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
            .gap(px(22.))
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
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Name"),
                    )
                    .child(self.world.clone()),
            )
            .child(question)
            .child(version)
            .child(options)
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

    fn version_row(&mut self, theme: &Theme, cx: &mut Context<Setup>) -> AnyElement {
        let row = div()
            .flex()
            .items_center()
            .gap(px(14.))
            .px_4()
            .py(px(14.))
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border);
        if self.changing_version {
            return row
                .child(div().flex_1().child(self.version_box.clone()))
                .child(Button::new("use-version", "Use").on_click(cx.listener(
                    |setup, _: &ClickEvent, _, cx| {
                        let text = setup.version_box.read(cx).text().to_string();
                        setup.use_version(text, cx);
                    },
                )))
                .child(
                    Button::new("cancel-version", "Cancel").on_click(cx.listener(
                        |setup, _: &ClickEvent, _, cx| {
                            setup.changing_version = false;
                            cx.notify();
                        },
                    )),
                )
                .into_any_element();
        }
        let change = Button::new("change-version", "Change")
            .small()
            .on_click(cx.listener(|setup, _: &ClickEvent, window, cx| {
                setup.changing_version = true;
                if let Version::Found { version, .. } = &setup.version {
                    let version = version.clone();
                    setup
                        .version_box
                        .update(cx, |input, cx| input.set_text(version, cx));
                }
                let focus = setup.version_box.focus_handle(cx);
                window.focus(&focus, cx);
                cx.notify();
            }));
        match &self.version {
            Version::Looking => row
                .child(dot_ring(theme.accent))
                .child(
                    div()
                        .flex_1()
                        .text_sm()
                        .text_color(theme.text_muted)
                        .child("Finding the Minecraft version your friends play…"),
                )
                .into_any_element(),
            Version::Found { version, from, .. } => row
                .child(
                    Icon::new(IconName::Check)
                        .size(px(20.))
                        .color(theme.success),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(px(15.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format!("Minecraft {version}")),
                        )
                        .child(div().text_size(px(13.)).text_color(theme.text_muted).child(
                            match from {
                                VersionFrom::Launcher => {
                                    "Found on this PC. Friends need the same version."
                                }
                                VersionFrom::Newest => {
                                    "The newest version. Friends need the same version."
                                }
                                VersionFrom::Picked => {
                                    "The one you picked. Friends need the same version."
                                }
                            },
                        )),
                )
                .child(change)
                .into_any_element(),
            Version::Failed(why) => row
                .border_color(theme.danger)
                .child(div().flex_1().text_sm().child(why.clone()))
                .child(Button::new("retry-version", "Try again").small().on_click(
                    cx.listener(|setup, _: &ClickEvent, _, cx| setup.look_up_version(None, cx)),
                ))
                .child(change)
                .into_any_element(),
        }
    }

    fn more_options_row(&mut self, theme: &Theme, cx: &mut Context<Setup>) -> AnyElement {
        let paper_ok = matches!(self.version, Version::Found { paper: true, .. })
            || matches!(self.version, Version::Looking);
        let kind = match self.kind {
            ServerKind::Paper => "Paper (faster, plugins)",
            ServerKind::Vanilla => "Vanilla",
        };
        let summary = div()
            .id("more-options")
            .text_sm()
            .text_color(theme.text_muted)
            .cursor_pointer()
            .hover(|style| style.text_color(theme.text))
            .child(format!(
                "{} More options: {kind} · {} of memory",
                if self.more_options { "▾" } else { "▸" },
                status::memory(self.memory_mb)
            ))
            .on_click(cx.listener(|setup, _: &ClickEvent, _, cx| {
                setup.more_options = !setup.more_options;
                cx.notify();
            }));
        if !self.more_options {
            return summary.into_any_element();
        }
        let this = cx.entity().downgrade();
        let kinds = Segmented::new(
            "kind",
            ["Paper", "Vanilla"],
            Some(match self.kind {
                ServerKind::Paper => 0,
                ServerKind::Vanilla => 1,
            }),
        )
        .on_select({
            let this = this.clone();
            move |index, _, _, cx| {
                let _ = this.update(cx, |setup, cx| {
                    if index == 0 && !paper_ok {
                        return;
                    }
                    setup.kind = if index == 0 {
                        ServerKind::Paper
                    } else {
                        ServerKind::Vanilla
                    };
                    cx.notify();
                });
            }
        });
        let memory = self.memory_mb;
        let max = max_server_memory_mb();
        let stepper = Stepper::new("memory", status::memory(memory))
            .limits(
                memory > MIN_MEMORY_MB,
                max.is_none_or(|max| memory + MEMORY_STEP_MB <= max),
            )
            .on_step(move |step, _, _, cx| {
                let _ = this.update(cx, |setup, cx| {
                    setup.memory_mb = if step > 0 {
                        memory + MEMORY_STEP_MB
                    } else {
                        memory.saturating_sub(MEMORY_STEP_MB).max(MIN_MEMORY_MB)
                    };
                    cx.notify();
                });
            });
        let row = |label: &'static str, note: Option<String>, control: AnyElement| {
            div()
                .flex()
                .items_center()
                .gap_4()
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .child(div().text_sm().child(label))
                        .children(note.map(|note| {
                            div()
                                .text_size(px(13.))
                                .text_color(theme.text_muted)
                                .child(note)
                        })),
                )
                .child(control)
        };
        let paper_note = match &self.version {
            Version::Found {
                version,
                paper: false,
                ..
            } => Some(format!(
                "Paper doesn't have {version} yet, so it's Vanilla."
            )),
            _ => Some(
                "Paper is faster and can use plugins; Vanilla is Minecraft as it comes.".into(),
            ),
        };
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(summary)
            .child(
                Card::new()
                    .gap_4()
                    .child(row(
                        "Server type",
                        paper_note,
                        // No choice to offer when Paper doesn't have the version.
                        if paper_ok {
                            kinds.into_any_element()
                        } else {
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Vanilla")
                                .into_any_element()
                        },
                    ))
                    .child(row(
                        "Memory",
                        Some("More helps with many friends; the PC itself needs room too.".into()),
                        stepper.into_any_element(),
                    )),
            )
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
        // The friend box empties itself once that friend is on the list. (Done before reading
        // the list for drawing: the box can't change while the list is being read.)
        let typed = self.friend.read(cx).text().trim().to_string();
        let added = !typed.is_empty()
            && self.servers.read(cx).entry(&name).is_some_and(|entry| {
                entry
                    .friends
                    .iter()
                    .any(|f| f.name.eq_ignore_ascii_case(&typed))
            });
        if added {
            self.friend
                .update(cx, |input, cx| input.set_text(String::new(), cx));
        }
        let servers = self.servers.read(cx);
        let oreyard = servers.oreyard();
        let here = with_port(
            "localhost",
            oreyard.map_or(DEFAULT_PORT, |oreyard| oreyard.server_port(&name)),
        );
        let address = oreyard
            .and_then(|oreyard| oreyard.lan_address(&name))
            .unwrap_or_else(|| here.clone());
        let owner = oreyard.and_then(Oreyard::player_name).unwrap_or_default();
        let mut friends = servers
            .entry(&name)
            .map(|entry| entry.friends.clone())
            .unwrap_or_default();
        // You first, then friends in the order of the list.
        friends.sort_by_key(|friend| !friend.name.eq_ignore_ascii_case(&owner));
        let message = servers
            .entry(&name)
            .and_then(|entry| entry.message.clone())
            .filter(|message| !message.good);

        let to_copy = address.clone();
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
                        Button::new("copy", if self.copied { "Copied" } else { "Copy address" })
                            .primary()
                            .icon(if self.copied {
                                IconName::Check
                            } else {
                                IconName::Copy
                            })
                            .on_click(cx.listener(move |setup, _: &ClickEvent, _, cx| {
                                setup.copy(to_copy.clone(), cx)
                            })),
                    ),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(theme.text_muted)
                    .child(format!("For friends on your Wi-Fi: in Minecraft, Multiplayer → Add Server → paste. On this PC itself, use {here}.")),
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
                                        )
                                    })
                                }),
                        )
                    })
                    .into_any_element()
            })
            .collect();

        let who = Card::new()
            .gap_3()
            .child(section_label("2 · Who can join?", cx))
            .child(div().flex().flex_wrap().gap_2().children(chips))
            .child(
                div()
                    .flex()
                    .gap(px(10.))
                    .child(div().flex_1().child(self.friend.clone()))
                    .child(Button::new("add", "Add").icon(IconName::Plus).on_click(
                        cx.listener(|setup, _: &ClickEvent, _, cx| setup.add_friend(cx)),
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
