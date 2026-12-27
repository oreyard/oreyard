//! The servers the app knows about, and the ones it runs.
//!
//! This lives outside the window on purpose: closing the window doesn't touch a running
//! server, and a window opened again shows everything as it is.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use async_channel::Sender;
use gpui::{AppContext, Context, Entity};
use oreyard_core::{
    Activity, Addon, Backup, BackupRules, Catalog, Console as ServerConsole, FeedKind, Friend,
    FriendChange, Java, Link, Live, ModUpdate, Monitor, NewVersion, Oreyard, PcUsage, PlayerEvent,
    ProcessUsage, Reach, ResourcePack, Server, ServerEvent, ServerKind, ServerState, Shader, Shelf,
    Stats, TunnelEvent, Tunnels, TurnedAway, local_address, player_event, with_port,
};
use oreyard_ui::{Console, ThemeId, Tone};

use crate::console_lines;

mod cloud;
mod mods;
use crate::door::Door;
use crate::invite::Invite;
use crate::notify::{self, Notice};
use crate::views::Page;
use crate::views::time;
pub use cloud::{Cloud, Mark};
pub use mods::{ModAction, ModIcons, ModWork, addon_words};

/// Console lines kept per server.
const MAX_LINES: usize = 5_000;
/// How long a message after an action stays up.
const MESSAGE_SECS: u64 = 8;
/// How long a running server gets to write its world to disk before a backup gives up.
const SAVE_TIMEOUT_SECS: u64 = 120;
/// How long a server that said it couldn't keep up counts as lagging.
const LAGGING_FOR_SECS: i64 = 5 * 60;
/// How often a running server's friends list is looked at after a change, until it shows.
const CHANGE_CHECK_EVERY: Duration = Duration::from_millis(100);
/// How long a running server gets to make a change to the friends list. In online mode it
/// asks Mojang about the name first, which usually takes well under a second.
const CHANGE_TIMEOUT: Duration = Duration::from_secs(10);

/// How long an answer to "can friends reach it?" holds.
const REACH_AGAIN_AFTER: Duration = Duration::from_secs(15);

/// Where a server is at, as the app sees it.
pub enum Status {
    Stopped,
    /// Running, but started outside the app (e.g. `oreyard run` in a terminal).
    RunningElsewhere {
        pid: u32,
    },
    /// Getting ready to start: finding or downloading Java. Says what it's doing.
    Preparing(String),
    /// Started by the app; the core reports the state.
    Live(ServerState),
    /// Couldn't start; says why.
    Failed(String),
}

/// Slow work on a server's files, done on a background thread. While it runs, the server
/// can't start.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Task {
    BackingUp,
    Restoring,
    /// Changing the friends list (may ask Mojang about a name), or deleting.
    Saving,
}

/// A short message after an action, shown above the tab's content.
#[derive(Clone)]
pub struct Message {
    pub text: String,
    pub good: bool,
    id: u64,
}

/// One server and what the app knows about it.
pub struct ServerEntry {
    pub server: Server,
    pub status: Status,
    /// Types commands into the server, while the app runs it.
    console: Option<ServerConsole>,
    /// Everything the server printed, for the console screen.
    pub output: Entity<Console>,
    /// Who played, when, and the feed of joins and chat.
    pub activity: Activity,
    pub friends: Vec<Friend>,
    pub whitelist_on: bool,
    /// Newest first.
    pub backups: Vec<Backup>,
    pub task: Option<Task>,
    pub message: Option<Message>,
    /// What to do once the server has stopped.
    next: Option<Next>,
    /// The memory it was started with: a new amount only counts from the next start.
    started_with_mb: Option<u32>,
    /// "Back up now" on a running server: waiting for it to finish writing the world.
    waiting_for_save: bool,
    /// While it starts: what it's doing and how far it got (0 to 100), for "Building your
    /// world". `None` when it isn't starting.
    pub startup: Option<(&'static str, u8)>,
    /// The last time the server said it couldn't keep up (it was lagging), this run.
    pub last_lag: Option<i64>,
    /// It was up and running, this run; and if not, what its console said was wrong.
    ran: bool,
    trouble: Option<&'static str>,
    /// Its icon (`server-icon.png`), if it has one, ready to draw.
    pub icon: Option<Arc<gpui::Image>>,
    /// Its `server.properties`, kept at hand: the screens are drawn many times a second.
    pub properties: BTreeMap<String, String>,
    /// Friends being added right now: on the list at once, marked "Adding…".
    pub adding: Vec<String>,
    /// Until when its chat has been seen.
    pub chat_seen: i64,
    /// Who tried to join and couldn't.
    pub door: Door,
    /// Whether friends can reach it, the last time Oreyard tried. `None`: it hasn't yet.
    pub reach: Option<Reach>,
    /// Its internet address with the port, for a Minecraft that can't find that by itself.
    pub long_address: Option<String>,
    /// When it last tried; and it's trying right now.
    reach_tried: Option<Instant>,
    trying_reach: bool,
    /// The server said no to the change being made (e.g. "That player does not exist").
    change_refused: bool,
    /// Its readings, one per PC reading (`None` while it wasn't running), oldest first.
    pub usage: VecDeque<Option<ProcessUsage>>,
    /// "Save as .zip" is under way: how far it got (0 to 100).
    pub zipping: Option<u8>,
    /// Changing to this server type: Fabric's files are coming down, or going.
    pub changing_to: Option<ServerKind>,
    /// The mods Oreyard put in (Fabric worlds), in the order they went in.
    pub mods: Vec<Addon>,
    /// The data packs Oreyard put in its world.
    pub datapacks: Vec<Addon>,
    /// The resource pack it offers players.
    pub resource_pack: Option<ResourcePack>,
    /// A change to them that's under way.
    pub mod_work: Option<ModWork>,
    /// Newer versions of them, and when they were last looked for.
    pub mod_updates: Vec<ModUpdate>,
    mod_updates_looked: Option<Instant>,
    /// The friends' pack is being saved.
    pub packing: bool,
    /// The world's shader, for players' Minecraft (any type of world).
    pub shader: Option<Shader>,
    /// A shader being picked: its project id.
    pub picking_shader: Option<String>,
}

impl ServerEntry {
    /// One setting from `server.properties`, if the file has it.
    pub fn property(&self, key: &str) -> Option<&str> {
        self.properties.get(key).map(String::as_str)
    }

    /// The port it listens on.
    pub fn port(&self) -> u16 {
        self.property("server-port")
            .and_then(|port| port.trim().parse().ok())
            .unwrap_or(oreyard_core::DEFAULT_PORT)
    }

    /// The running server's process, for how much memory it uses.
    pub fn pid(&self) -> Option<u32> {
        match (&self.console, &self.status) {
            (Some(console), _) => Some(console.pid()),
            (None, Status::RunningElsewhere { pid }) => Some(*pid),
            _ => None,
        }
    }

    /// Is the app running (or about to run) this server?
    pub fn is_ours(&self) -> bool {
        self.console.is_some() || matches!(self.status, Status::Preparing(_))
    }

    pub fn is_running(&self) -> bool {
        self.is_ours() || matches!(self.status, Status::RunningElsewhere { .. })
    }

    /// Does it only let in players with a bought account? (Minecraft does unless told not to.)
    pub fn checks_accounts(&self) -> bool {
        self.property("online-mode").map(str::trim) != Some("false")
    }

    /// Someone joined, or couldn't. Gives back whether to say so.
    fn at_the_door(&mut self, event: &PlayerEvent, now: i64) -> bool {
        match event {
            PlayerEvent::Joined(player) => {
                self.door.solved(player);
                true
            }
            // Without accounts to check, they just changed their mind while joining.
            PlayerEvent::TurnedAway {
                why: TurnedAway::GaveUp,
                ..
            } if !self.checks_accounts() => false,
            PlayerEvent::TurnedAway { player, why } => self.door.turned_away(player, *why, now),
            _ => true,
        }
    }

    /// Is it on its way up?
    pub fn is_waking(&self) -> bool {
        matches!(
            self.status,
            Status::Preparing(_) | Status::Live(ServerState::Starting)
        )
    }

    /// Can friends join it right now?
    pub fn is_up(&self) -> bool {
        matches!(
            self.status,
            Status::RunningElsewhere { .. } | Status::Live(ServerState::Running)
        )
    }

    /// Is it up and taking commands (started by the app, and not stopping)?
    pub fn takes_commands(&self) -> bool {
        self.can_stop()
    }

    pub fn can_start(&self) -> bool {
        !self.is_running() && self.task.is_none()
    }

    pub fn can_stop(&self) -> bool {
        self.console.is_some() && !matches!(self.status, Status::Live(ServerState::Stopping))
    }

    /// Is it running with another amount of memory than it's set to now?
    pub fn needs_restart(&self) -> bool {
        self.can_stop()
            && self
                .started_with_mb
                .is_some_and(|mb| mb != self.server.config.memory_mb)
    }

    pub fn name(&self) -> &str {
        &self.server.name
    }
}

/// All servers. A GPUI entity: views watch it and redraw when it changes.
pub struct Servers {
    oreyard: Option<Oreyard>,
    pub entries: Vec<ServerEntry>,
    /// Why the list couldn't be read, if it couldn't.
    pub error: Option<String>,
    /// Quit was asked for; the app ends once every server has stopped.
    pub quitting: bool,
    next_message: u64,
    /// The owner's Minecraft name (from `profile.toml`), kept at hand.
    owner: Option<String>,
    /// This PC's address on the local network, kept at hand.
    lan_ip: Option<IpAddr>,
    /// Measures the PC and the servers. `None` if this system can't be measured.
    monitor: Option<Monitor>,
    /// The PC's readings, oldest first, one every [`SAMPLE_EVERY`].
    pub pc_usage: VecDeque<PcUsage>,
    /// Friends joining from anywhere, through playit.gg.
    pub internet: Internet,
    /// Backups in the player's own Google Drive. `None` in a copy built without Google's
    /// app ID.
    cloud: Option<Cloud>,
    /// A newer Oreyard to update to, if there is one.
    pub newer: Option<NewVersion>,
    /// Where updating to it is, once the update button was clicked.
    pub updating: Option<crate::updates::Updating>,
    /// "Restart to update": the new version's file, put in place as Oreyard quits.
    pub install_on_quit: Option<PathBuf>,
    /// Desktop notifications are wanted (from `profile.toml`; on unless turned off).
    pub notifications: bool,
    /// Anonymous numbers about how Oreyard is used are shared (from `profile.toml`).
    pub sharing: bool,
    /// The theme the owner picked (from `profile.toml`).
    pub theme: ThemeId,
    /// Fewer moving things (from `profile.toml`).
    pub less_motion: bool,
    /// Shares them, and what it was last told is going on.
    stats: Option<Stats>,
    shared: Option<Live>,
    /// When each player was last announced, by server and player, so a friend whose game
    /// keeps reconnecting doesn't fill the corner of the screen.
    announced: HashMap<(String, String, bool), Instant>,
    /// The mods' pictures.
    pub mod_icons: ModIcons,
}

/// A player is announced again only after this long.
const ANNOUNCE_AGAIN_AFTER: Duration = Duration::from_secs(10 * 60);

/// Friends joining from anywhere, through playit.gg: an address per server that works from
/// any network.
#[derive(Default)]
pub struct Internet {
    /// Connected to a playit.gg account.
    pub linked: bool,
    /// Waiting for the person to approve Oreyard in their browser: the page, and the switch
    /// that stops the wait.
    pub linking: Option<(String, Arc<AtomicBool>)>,
    /// The tunnel is connected to playit.gg.
    pub online: bool,
    /// Each server's address, by server name.
    pub addresses: BTreeMap<String, String>,
    /// Why a server has no address, in words.
    pub problems: BTreeMap<String, String>,
    /// The tunnel service, while linked.
    tunnels: Option<Tunnels>,
}

/// How often the PC and the servers are measured, for the System card.
pub const SAMPLE_EVERY: Duration = Duration::from_secs(2);
/// How many readings are kept: five minutes' worth.
pub const SAMPLES_KEPT: usize = 150;

/// Adds a reading, dropping the oldest past [`SAMPLES_KEPT`].
fn keep_sample<T>(samples: &mut VecDeque<T>, sample: T) {
    samples.push_back(sample);
    while samples.len() > SAMPLES_KEPT {
        samples.pop_front();
    }
}

/// What a server's background thread tells the app.
enum Update {
    Preparing(String),
    Started(ServerConsole),
    Event(ServerEvent),
    /// It couldn't start: what to say, and why in one of the words the numbers use.
    Failed(String, &'static str),
}

/// What to do with a server once it has stopped.
enum Next {
    /// Put this backup back, then start it again.
    Restore(String),
    /// Start it again.
    Restart,
    /// Delete it, and its backups too if true.
    Delete(bool),
    /// Change its mods, then start it again.
    Mods(ModAction),
}

/// Work to do once a batch of updates has been taken in.
enum Then {
    /// `played`: whether anyone did during the run that ended.
    BackUpAfterStop {
        played: bool,
        next: Option<Next>,
    },
    Restore(String),
    /// With its backups, so there's no point in making one more first.
    DeleteEverything,
    BackUpRunning,
}

impl Servers {
    pub fn new(cx: &mut Context<Servers>) -> Servers {
        let (oreyard, error) = match Oreyard::from_env() {
            Ok(oreyard) => (Some(oreyard), None),
            Err(error) => (None, Some(error.to_string())),
        };
        let mut servers = Servers {
            oreyard,
            entries: Vec::new(),
            error,
            quitting: false,
            next_message: 0,
            owner: None,
            lan_ip: None,
            monitor: Monitor::new(),
            pc_usage: VecDeque::new(),
            internet: Internet::default(),
            cloud: None,
            newer: None,
            updating: None,
            install_on_quit: None,
            notifications: true,
            sharing: false,
            theme: ThemeId::default(),
            less_motion: false,
            stats: None,
            shared: None,
            announced: HashMap::new(),
            mod_icons: ModIcons::default(),
        };
        servers.refresh(cx);
        if let Some(oreyard) = &servers.oreyard {
            servers.notifications = oreyard.notifications_on();
            servers.sharing = oreyard.stats_on();
            servers.less_motion = oreyard.less_motion().unwrap_or(false);
            servers.stats = crate::numbers::start(oreyard);
            let playit = oreyard.playit();
            servers.internet.linked = playit.is_linked();
            servers.internet.addresses = playit.addresses();
            servers.cloud = Cloud::new(oreyard);
        }
        cx.set_reduce_motion(servers.less_motion);
        // Before the first window opens, so it never shows in another theme first.
        servers.theme = servers.saved_theme();
        cx.set_global(servers.theme.theme());
        servers.start_tunnels(cx);
        servers.start_cloud(cx);
        crate::updates::watch(cx);
        crate::faces::show_kept(&servers, cx);
        crate::faces::watch(cx);
        crate::numbers::watch(cx);
        servers
    }

    /// The address to give friends: the one that works from anywhere once playit.gg is set
    /// up and has made it, otherwise the one for the same Wi-Fi.
    pub fn invite_address(&self, entry: &ServerEntry) -> Option<String> {
        self.internet_address(entry)
            .or_else(|| self.lan_address(entry))
    }

    /// What to tell friends: the address that works from anywhere once there is one; until
    /// then the one for the same Wi-Fi; without a network, `localhost` on this PC.
    pub fn address_for_friends(&self, entry: &ServerEntry) -> String {
        self.invite_address(entry)
            .unwrap_or_else(|| with_port("localhost", entry.port()))
    }

    /// The invite to send a friend: the address and a link with help for joining. `None` while
    /// there's no address friends can use (no network).
    pub fn invite_for(&self, entry: &ServerEntry) -> Option<String> {
        let address = self.invite_address(entry)?;
        let internet = self.internet_address(entry).is_some();
        let with_port = internet
            .then(|| self.oreyard.as_ref()?.playit().direct_address(entry.name()))
            .flatten()
            .map(|(host, port)| format!("{host}:{port}"));
        let kind = entry.server.config.kind.to_string();
        // What friends need in their own Minecraft: the world's mods, its shader.
        let mut friends = (self.oreyard.as_ref())
            .and_then(|oreyard| oreyard.for_friends(entry.name()).ok())
            .filter(|friends| !friends.is_empty());
        if let Some(friends) = friends.as_mut() {
            // The ones the owner picked first: the invite page names the first few.
            friends.mods.sort_by_key(|addon| !addon.picked);
        }
        let mods = friends.as_ref().map(|friends| {
            let ids = friends.mods.iter().map(|m| m.version_id.as_str()).collect();
            (friends.loader.as_str(), ids)
        });
        let shader = (friends.as_ref())
            .and_then(|friends| friends.shader.as_ref())
            .map(|shader| shader.version_id.as_str());
        let invite = Invite {
            world: entry.server.title(),
            version: &entry.server.config.version,
            kind: &kind,
            address: &address,
            with_port: with_port.as_deref(),
            from: self.owner(),
            bought_only: entry.checks_accounts(),
            mods,
            shader,
        };
        Some(invite.message())
    }

    /// The server's address on the internet, if it has one.
    pub fn internet_address(&self, entry: &ServerEntry) -> Option<String> {
        if !self.internet.linked {
            return None;
        }
        self.internet.addresses.get(entry.name()).cloned()
    }

    /// Starts the tunnel service if Oreyard is connected to playit.gg, and asks for an
    /// address for every server that's on.
    fn start_tunnels(&mut self, cx: &mut Context<Servers>) {
        let Some(oreyard) = &self.oreyard else {
            return;
        };
        if !self.internet.linked || self.internet.tunnels.is_some() {
            return;
        }
        let (events, receiver) = async_channel::unbounded();
        let tunnels = Tunnels::start(oreyard.playit(), move |event| {
            let _ = events.send_blocking(event);
        });
        for entry in self.entries.iter().filter(|entry| entry.is_ours()) {
            tunnels.want(entry.name(), entry.port());
        }
        self.internet.tunnels = Some(tunnels);
        cx.spawn(async move |servers, cx| {
            while let Ok(event) = receiver.recv().await {
                let applied = servers.update(cx, |servers, cx| servers.tunnel_event(event, cx));
                if applied.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    fn tunnel_event(&mut self, event: TunnelEvent, cx: &mut Context<Servers>) {
        let internet = &mut self.internet;
        match event {
            TunnelEvent::Online => internet.online = true,
            TunnelEvent::Offline => internet.online = false,
            TunnelEvent::Address { server, address } => {
                internet.problems.remove(&server);
                if internet.addresses.get(&server) == Some(&address) {
                    return;
                }
                internet.addresses.insert(server, address);
            }
            TunnelEvent::Problem { server, message } => {
                internet.problems.insert(server.clone(), message.clone());
                self.say(&server, message, false, cx);
                self.count("anywhere_failed");
            }
            TunnelEvent::Unlinked => {
                *internet = Internet::default();
            }
        }
        cx.notify();
    }

    /// Starts connecting Oreyard to playit.gg; returns the page to open in the browser, where
    /// the person approves it. `name`: the server whose button was pressed, which shows the
    /// outcome.
    pub fn link_playit(&mut self, name: &str, cx: &mut Context<Servers>) -> Option<String> {
        let oreyard = self.oreyard.clone()?;
        if let Some((url, _)) = &self.internet.linking {
            return Some(url.clone());
        }
        let link = Link::new();
        let url = link.url();
        let cancelled = Arc::new(AtomicBool::new(false));
        self.internet.linking = Some((url.clone(), cancelled.clone()));

        let (done, result) = async_channel::bounded(1);
        thread::spawn(move || {
            let _ = done.send_blocking(link.wait(&oreyard.playit(), &cancelled));
        });
        let name = name.to_string();
        cx.spawn(async move |servers, cx| {
            let Ok(result) = result.recv().await else {
                return;
            };
            let _ = servers.update(cx, |servers, cx| {
                servers.internet.linking = None;
                match result {
                    Ok(()) => {
                        servers.internet.linked = true;
                        servers.start_tunnels(cx);
                        servers.say(
                            &name,
                            "Connected to playit.gg. Making your address…",
                            true,
                            cx,
                        );
                    }
                    Err(oreyard_core::Error::LinkCancelled) => {}
                    Err(error) => servers.say(&name, error.to_string(), false, cx),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
        Some(url)
    }

    /// Stops waiting for the approval on playit.gg.
    pub fn cancel_link(&mut self, cx: &mut Context<Servers>) {
        if let Some((_, cancelled)) = self.internet.linking.take() {
            cancelled.store(true, Ordering::Relaxed);
        }
        cx.notify();
    }

    /// Disconnects Oreyard from playit.gg. Friends can no longer join from outside until it's
    /// connected again (which makes new addresses).
    pub fn unlink_playit(&mut self, name: &str, cx: &mut Context<Servers>) {
        let Some(oreyard) = &self.oreyard else {
            return;
        };
        // Dropping the service stops the tunnel.
        self.internet = Internet::default();
        if let Err(error) = oreyard.playit().unlink() {
            self.say(name, error.to_string(), false, cx);
        }
        cx.notify();
    }

    pub fn oreyard(&self) -> Option<&Oreyard> {
        self.oreyard.as_ref()
    }

    /// The owner's Minecraft name.
    pub fn owner(&self) -> Option<&str> {
        self.owner.as_deref()
    }

    /// Turns desktop notifications on or off, and remembers it.
    pub fn set_notifications(&mut self, on: bool, cx: &mut Context<Servers>) {
        self.notifications = on;
        if let Some(oreyard) = &self.oreyard
            && let Err(error) = oreyard.set_notifications(on)
        {
            eprintln!("Couldn't save the notification setting: {error}");
        }
        cx.notify();
    }

    /// The theme the owner picked; the first one until they do.
    fn saved_theme(&self) -> ThemeId {
        let saved = self.oreyard.as_ref().and_then(Oreyard::theme);
        #[cfg(debug_assertions)]
        let saved = std::env::var("OREYARD_DEV_THEME").ok().or(saved);
        saved
            .and_then(|id| ThemeId::from_id(&id))
            .unwrap_or_default()
    }

    /// Puts a theme on the app, and remembers it.
    pub fn set_theme(&mut self, theme: ThemeId, cx: &mut Context<Servers>) {
        self.theme = theme;
        oreyard_ui::wear(theme, cx);
        if let Some(oreyard) = &self.oreyard
            && let Err(error) = oreyard.set_theme(theme.id())
        {
            eprintln!("Couldn't save the theme: {error}");
        }
        cx.notify();
    }

    /// Moves fewer things, or everything again, and remembers it.
    pub fn set_less_motion(&mut self, less: bool, cx: &mut Context<Servers>) {
        self.less_motion = less;
        cx.set_reduce_motion(less);
        if let Some(oreyard) = &self.oreyard
            && let Err(error) = oreyard.set_less_motion(less)
        {
            eprintln!("Couldn't save the motion setting: {error}");
        }
        cx.notify();
    }

    /// Turns sharing anonymous numbers on or off, and remembers it.
    pub fn set_sharing(&mut self, on: bool, cx: &mut Context<Servers>) {
        self.sharing = on;
        if let Some(stats) = &self.stats {
            stats.set_on(on);
        }
        if let Some(oreyard) = &self.oreyard
            && let Err(error) = oreyard.set_stats(on)
        {
            eprintln!("Couldn't save the sharing setting: {error}");
        }
        cx.notify();
    }

    /// Something happened, for the anonymous numbers.
    pub fn count(&self, event: &'static str) {
        if let Some(stats) = &self.stats {
            stats.count(event);
        }
    }

    /// Its chat is on the screen right now. Called while drawing, so nothing is redrawn.
    pub fn chat_seen(&mut self, name: &str, now: i64) {
        if let Some(entry) = self.entry_mut(name) {
            entry.chat_seen = now;
        }
    }

    /// A part of Oreyard was used, for the anonymous numbers.
    pub fn used(&self, part: &'static str) {
        if let Some(stats) = &self.stats {
            stats.used(part);
        }
    }

    /// Tells the anonymous numbers what's going on, if that changed.
    pub fn share_now(&mut self) {
        let Some(stats) = &self.stats else {
            return;
        };
        let now = time::now();
        let on = self.entries.iter().filter(|entry| {
            matches!(
                entry.status,
                Status::Live(ServerState::Running) | Status::RunningElsewhere { .. }
            )
        });
        let mut live = Live::default();
        for entry in on {
            let players = entry.activity.online().len();
            live.servers += 1;
            live.players += u32::try_from(players).unwrap_or(u32::MAX);
            live.lagging += u32::from(entry.last_lag.is_some_and(|at| now - at < LAGGING_FOR_SECS));
        }
        if self.shared != Some(live) {
            self.shared = Some(live);
            stats.now(live);
        }
    }

    /// Oreyard is closing.
    pub fn stop_sharing(&self) {
        if let Some(stats) = &self.stats {
            stats.close();
        }
    }

    /// Shows the notifications worth showing: none while Oreyard's window is in front (it's
    /// all on screen already), and nobody announced twice within a few minutes.
    fn send_notices(&mut self, notices: Vec<Notice>, cx: &mut Context<Servers>) {
        if !self.notifications || notices.is_empty() || cx.active_window().is_some() {
            return;
        }
        let now = Instant::now();
        self.announced
            .retain(|_, at| now.duration_since(*at) < ANNOUNCE_AGAIN_AFTER);
        for notice in notices {
            if let Some(player) = &notice.player {
                let key = (notice.server.clone(), player.clone(), notice.let_in);
                if self.announced.contains_key(&key) {
                    continue;
                }
                self.announced.insert(key, now);
            }
            notify::show(notice, cx);
        }
    }

    /// Reads the owner's name again, after it changed.
    pub fn reload_owner(&mut self, cx: &mut Context<Servers>) {
        self.owner = self.oreyard.as_ref().and_then(Oreyard::player_name);
        cx.notify();
    }

    /// The address friends on the same network type into Minecraft (`192.168.1.7`, with
    /// `:port` unless it's the usual one). `None` without a network.
    pub fn lan_address(&self, entry: &ServerEntry) -> Option<String> {
        self.lan_ip
            .map(|ip| with_port(&ip.to_string(), entry.port()))
    }

    /// Reads the list of servers again: some may have been made, deleted, started or stopped
    /// from a terminal meanwhile. Servers the app runs keep their state.
    pub fn refresh(&mut self, cx: &mut Context<Servers>) {
        let Some(oreyard) = self.oreyard.clone() else {
            return;
        };
        let list = match oreyard.list_servers() {
            Ok(list) => list,
            Err(error) => {
                self.error = Some(error.to_string());
                cx.notify();
                return;
            }
        };
        self.error = None;
        // Cheap, and either may have changed while the window was in the back.
        self.owner = oreyard.player_name();
        self.lan_ip = local_address();

        let mut old = std::mem::take(&mut self.entries);
        for server in list {
            let mut entry = match old.iter().position(|e| e.server.name == server.name) {
                Some(index) => {
                    let mut entry = old.swap_remove(index);
                    entry.server = server;
                    entry
                }
                None => ServerEntry {
                    activity: oreyard.activity(&server.name),
                    server,
                    status: Status::Stopped,
                    console: None,
                    output: cx.new(|_cx| Console::new(MAX_LINES)),
                    friends: Vec::new(),
                    whitelist_on: false,
                    backups: Vec::new(),
                    task: None,
                    message: None,
                    next: None,
                    started_with_mb: None,
                    waiting_for_save: false,
                    startup: None,
                    last_lag: None,
                    ran: false,
                    trouble: None,
                    icon: None,
                    properties: BTreeMap::new(),
                    adding: Vec::new(),
                    chat_seen: chrono::Utc::now().timestamp(),
                    door: Door::default(),
                    reach: None,
                    long_address: None,
                    reach_tried: None,
                    trying_reach: false,
                    change_refused: false,
                    usage: VecDeque::new(),
                    zipping: None,
                    changing_to: None,
                    mods: Vec::new(),
                    datapacks: Vec::new(),
                    resource_pack: None,
                    mod_work: None,
                    mod_updates: Vec::new(),
                    mod_updates_looked: None,
                    packing: false,
                    shader: None,
                    picking_shader: None,
                },
            };
            if !entry.is_ours() {
                if let Some(pid) = oreyard.running_pid(entry.name()) {
                    entry.status = Status::RunningElsewhere { pid };
                } else if matches!(entry.status, Status::RunningElsewhere { .. }) {
                    entry.status = Status::Stopped;
                }
            }
            read_files(&oreyard, &mut entry);
            self.entries.push(entry);
        }
        cx.notify();
    }

    pub fn entry(&self, name: &str) -> Option<&ServerEntry> {
        self.entries.iter().find(|entry| entry.server.name == name)
    }

    fn entry_mut(&mut self, name: &str) -> Option<&mut ServerEntry> {
        self.entries
            .iter_mut()
            .find(|entry| entry.server.name == name)
    }

    /// Starts a server. Java is found (or downloaded) and the server started on a background
    /// thread, so the window never freezes; progress arrives as updates.
    pub fn start(&mut self, name: &str, cx: &mut Context<Servers>) {
        let Some(oreyard) = self.oreyard.clone() else {
            return;
        };
        if self.quitting {
            return;
        }
        let Some(entry) = self.entry_mut(name) else {
            return;
        };
        if !entry.can_start() {
            return;
        }
        entry.status = Status::Preparing("Looking for Java…".into());
        entry.started_with_mb = Some(entry.server.config.memory_mb);
        entry.ran = false;
        entry.trouble = None;
        let server = entry.server.clone();

        let (updates, receiver) = async_channel::unbounded();
        thread::spawn(move || run_server(oreyard, server, updates));

        // Picks up the thread's updates in batches, so a burst of output redraws once.
        let name = name.to_string();
        cx.spawn(async move |servers, cx| {
            while let Ok(first) = receiver.recv().await {
                let mut batch = vec![first];
                while let Ok(update) = receiver.try_recv() {
                    batch.push(update);
                }
                let applied = servers.update(cx, |servers, cx| servers.apply(&name, batch, cx));
                if applied.is_err() {
                    return;
                }
            }
        })
        .detach();
        cx.notify();
    }

    /// Stops a server safely (the core types `stop`). Its state changes arrive as updates.
    pub fn stop(&mut self, name: &str, _cx: &mut Context<Servers>) {
        if let Some(console) = self.entry(name).and_then(|entry| entry.console.as_ref()) {
            // An error means it's already ending, which is what we want anyway.
            let _ = console.stop();
        }
    }

    /// Stops a running server and starts it again, so its new settings count.
    pub fn restart(&mut self, name: &str, cx: &mut Context<Servers>) {
        if let Some(reason) = self.busy_reason(name) {
            return self.say(name, reason, false, cx);
        }
        if let Some(entry) = self.entry_mut(name)
            && entry.takes_commands()
        {
            entry.next = Some(Next::Restart);
            self.stop(name, cx);
        }
    }

    /// Types a command into a running server and shows it in its console. A typed `stop`
    /// goes through the safe stop.
    /// Sends a chat message from the owner to everyone in the game, and keeps it with the
    /// rest of the chat. Returns whether it went: it needs someone on to hear it.
    pub fn send_chat(&mut self, name: &str, text: &str, cx: &mut Context<Servers>) -> bool {
        let text = chat_text(text);
        let owner = self.owner.clone().unwrap_or_else(|| "Server".to_string());
        let Some(entry) = self.entry_mut(name) else {
            return false;
        };
        let Some(console) = &entry.console else {
            return false;
        };
        if text.is_empty()
            || entry.activity.online().is_empty()
            || console.send(&tellraw(&owner, &text)).is_err()
        {
            return false;
        }
        // The server says nothing back for it, so it's written down here.
        let event = PlayerEvent::Chat {
            player: owner,
            text,
        };
        entry.activity.record(&event, time::now());
        if let Err(error) = entry.activity.save() {
            let line = notice(&format!("Couldn't save who played: {error}"));
            entry
                .output
                .update(cx, |output, cx| output.push_lines([line], cx));
        }
        cx.notify();
        true
    }

    pub fn send(&mut self, name: &str, command: &str, cx: &mut Context<Servers>) {
        let command = command.trim();
        let Some(entry) = self.entry(name) else {
            return;
        };
        if command.is_empty() {
            return;
        }
        let line = match &entry.console {
            Some(console) => {
                let sent = if command == "stop" {
                    console.stop()
                } else {
                    console.send(command)
                };
                match sent {
                    Ok(()) => console_lines::command(command),
                    Err(_) => notice("Your world is shutting down; it can't take commands now."),
                }
            }
            None => notice("Start your world first, then type commands here."),
        };
        entry
            .output
            .update(cx, |output, cx| output.push_lines([line], cx));
    }

    /// Sends several commands (each still shows in the console), for Oreyard's own actions.
    fn send_all(&mut self, name: &str, commands: &[String], cx: &mut Context<Servers>) {
        for command in commands {
            self.send(name, command, cx);
        }
    }

    /// Shows a message above the tabs for a few seconds.
    pub fn say(
        &mut self,
        name: &str,
        text: impl Into<String>,
        good: bool,
        cx: &mut Context<Servers>,
    ) {
        self.next_message += 1;
        let id = self.next_message;
        let Some(entry) = self.entry_mut(name) else {
            return;
        };
        entry.message = Some(Message {
            text: text.into(),
            good,
            id,
        });
        // Clears it later, unless a newer message has taken its place.
        let name = name.to_string();
        cx.spawn(async move |servers, cx| {
            cx.background_executor()
                .timer(Duration::from_secs(MESSAGE_SECS))
                .await;
            let _ = servers.update(cx, |servers, cx| {
                if let Some(entry) = servers.entry_mut(&name)
                    && entry.message.as_ref().is_some_and(|m| m.id == id)
                {
                    entry.message = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Runs slow work on a background thread, with the server marked busy meanwhile, then
    /// hands the result to `done` and reads the server's files again.
    fn run_task<T: Send + 'static>(
        &mut self,
        name: &str,
        task: Task,
        work: impl FnOnce(&Oreyard) -> T + Send + 'static,
        done: impl FnOnce(&mut Servers, &str, T, &mut Context<Servers>) + 'static,
        cx: &mut Context<Servers>,
    ) {
        let Some(oreyard) = self.oreyard.clone() else {
            return;
        };
        let Some(entry) = self.entry_mut(name) else {
            return;
        };
        entry.task = Some(task);
        let (sender, receiver) = async_channel::bounded(1);
        thread::spawn(move || {
            let _ = sender.send_blocking(work(&oreyard));
        });
        let name = name.to_string();
        cx.spawn(async move |servers, cx| {
            let Ok(result) = receiver.recv().await else {
                return;
            };
            let _ = servers.update(cx, |servers, cx| {
                if let Some(entry) = servers.entry_mut(&name) {
                    entry.task = None;
                }
                servers.reread(&name);
                done(servers, &name, result, cx);
                // A new backup: the newest of its day goes to Google Drive.
                if task == Task::BackingUp {
                    servers.plan_uploads(&name, cx);
                }
                servers.quit_if_done(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Everyone on a friends list or playing right now, with the server's name.
    pub fn players(&self) -> Vec<(String, String)> {
        let mut players = Vec::new();
        for entry in &self.entries {
            let friends = entry.friends.iter().map(|friend| friend.name.clone());
            let playing = entry.activity.online().into_iter().map(|(name, _)| name);
            for player in friends.chain(playing) {
                players.push((entry.name().to_string(), player));
            }
        }
        players
    }

    /// Reads one server's friends, whitelist setting and backups again.
    fn reread(&mut self, name: &str) {
        let Some(oreyard) = self.oreyard.clone() else {
            return;
        };
        if let Some(entry) = self.entry_mut(name) {
            read_files(&oreyard, entry);
        }
    }

    /// Says why an action can't happen now, if it can't. `None` means go ahead.
    fn busy_reason(&self, name: &str) -> Option<&'static str> {
        let entry = self.entry(name)?;
        if entry.task.is_some() {
            Some("Wait a moment: Oreyard is still busy with the last thing you asked.")
        } else if matches!(entry.status, Status::RunningElsewhere { .. }) {
            Some("It was started from a terminal. Stop it there first.")
        } else if entry.is_ours() && !entry.takes_commands() {
            Some("Wait until your world is on or off, then try again.")
        } else {
            None
        }
    }

    // ----- Friends -----

    /// Adds, removes or changes a friend. On a server the app runs, the core starts the change
    /// and console commands finish it; on a stopped server, by editing the files.
    /// Makes a change to the friends list. Gives back whether it was taken on: `false` when
    /// the name can't be right or the server is busy (a message says why).
    ///
    /// A friend being added shows on the list at once, as "Adding…": nobody waits to see
    /// that Enter worked.
    pub fn change_friends(
        &mut self,
        name: &str,
        change: FriendChange,
        cx: &mut Context<Servers>,
    ) -> bool {
        if let Err(error) = change.check() {
            self.say(name, sentence(&error.to_string()), false, cx);
            return false;
        }
        if let Some(reason) = self.busy_reason(name) {
            self.say(name, reason, false, cx);
            return false;
        }
        let oreyard = self.oreyard.clone();
        let Some(entry) = self.entry_mut(name) else {
            return false;
        };
        if let FriendChange::Add(player) = &change {
            let known = |list: &[String]| list.iter().any(|p| p.eq_ignore_ascii_case(player));
            if !known(&entry.adding)
                && !entry
                    .friends
                    .iter()
                    .any(|f| f.name.eq_ignore_ascii_case(player))
            {
                entry.adding.push(player.clone());
            }
            entry.door.solved(player);
        }
        entry.change_refused = false;
        cx.notify();
        if let Some(oreyard) = oreyard.filter(|_| entry.takes_commands()) {
            let playing = change.player().is_some_and(|player| {
                let online = entry.activity.online();
                online.iter().any(|(p, _)| p.eq_ignore_ascii_case(player))
            });
            match oreyard.change_running_friends(name, &change, playing) {
                Ok(commands) => self.send_all(name, &commands, cx),
                Err(error) => {
                    done_adding(entry, &change);
                    self.say(name, sentence(&error.to_string()), false, cx);
                    return false;
                }
            }
            // The core may have made the change itself already.
            self.reread(name);
            self.watch_change(name.to_string(), change, cx);
            return true;
        }
        let owned_name = name.to_string();
        let work_change = change.clone();
        self.run_task(
            name,
            Task::Saving,
            move |oreyard| oreyard.change_friends(&owned_name, &work_change),
            move |servers, name, result, cx| {
                if let Some(entry) = servers.entry_mut(name) {
                    done_adding(entry, &change);
                }
                match result {
                    Ok(()) => servers.report_change(name, &change, cx),
                    Err(error) => servers.say(name, sentence(&error.to_string()), false, cx),
                }
            },
            cx,
        );
        true
    }

    /// A running server makes the change itself and writes its files: at once, or in online
    /// mode after asking Mojang about the name. This looks every tenth of a second, so the
    /// list shows the change as soon as it's there.
    fn watch_change(&mut self, name: String, change: FriendChange, cx: &mut Context<Servers>) {
        let started = Instant::now();
        cx.spawn(async move |servers, cx| {
            loop {
                cx.background_executor().timer(CHANGE_CHECK_EVERY).await;
                let out_of_time = started.elapsed() >= CHANGE_TIMEOUT;
                let finished = servers.update(cx, |servers, cx| {
                    servers.check_change(&name, &change, out_of_time, cx)
                });
                if finished.unwrap_or(true) {
                    return;
                }
            }
        })
        .detach();
    }

    /// Once the change shows (the server confirms it in its console, see
    /// `apply_list_change`), or the server said no, or time ran out: reads the list's files
    /// for certain unless it showed, and says how it went. Gives back whether it's over.
    fn check_change(
        &mut self,
        name: &str,
        change: &FriendChange,
        out_of_time: bool,
        cx: &mut Context<Servers>,
    ) -> bool {
        let Some(oreyard) = self.oreyard.clone() else {
            return true;
        };
        let Some(entry) = self.entry_mut(name) else {
            return true;
        };
        if !is_done(entry, change) {
            if !(entry.change_refused || out_of_time) {
                return false;
            }
            entry.friends = oreyard.friends(name).unwrap_or_default();
            entry.whitelist_on = oreyard.whitelist_on(name);
        }
        entry.change_refused = false;
        done_adding(entry, change);
        self.report_change(name, change, cx);
        cx.notify();
        true
    }

    /// After a change to the friends list: say whether it worked, in words.
    fn report_change(&mut self, name: &str, change: &FriendChange, cx: &mut Context<Servers>) {
        let Some(entry) = self.entry(name) else {
            return;
        };
        let find = |player: &str| {
            entry
                .friends
                .iter()
                .find(|f| f.name.eq_ignore_ascii_case(player))
        };
        let (text, good) = match change {
            FriendChange::Add(player) => match find(player) {
                Some(friend) => (format!("{} can join now.", friend.name), true),
                None => (
                    format!("Couldn't add {player}. It has to be their exact Minecraft name."),
                    false,
                ),
            },
            FriendChange::Remove(player) => match find(player) {
                None => (format!("{player} is off the list."), true),
                Some(_) => (format!("Couldn't take {player} off the list."), false),
            },
            FriendChange::SetAdmin(player, admin) => match find(player) {
                Some(friend) if friend.admin == *admin && *admin => {
                    (format!("{} is an admin now.", friend.name), true)
                }
                Some(friend) if friend.admin == *admin => {
                    (format!("{} isn't an admin anymore.", friend.name), true)
                }
                _ => (format!("Couldn't change {player}."), false),
            },
            FriendChange::WhitelistOn if entry.whitelist_on => {
                ("Only friends on the list can join now.".to_string(), true)
            }
            FriendChange::WhitelistOn => ("Couldn't turn the list on.".to_string(), false),
        };
        self.say(name, text, good, cx);
    }

    /// "Ignore": don't show this player anymore, however often they try.
    pub fn ignore(&mut self, name: &str, player: &str, cx: &mut Context<Servers>) {
        if let Some(entry) = self.entry_mut(name) {
            entry.door.ignore(player);
            cx.notify();
        }
    }

    /// "Unban": they can try again.
    pub fn unban(&mut self, name: &str, player: &str, cx: &mut Context<Servers>) {
        self.send_all(name, &[format!("pardon {player}")], cx);
        if let Some(entry) = self.entry_mut(name) {
            entry.door.solved(player);
        }
    }

    /// Tries whether friends can reach a server, unless that was just tried. For while the
    /// answer is on the screen: it's asked for again every time the page is drawn.
    pub fn try_reach(&mut self, name: &str, cx: &mut Context<Servers>) {
        let Some(oreyard) = self.oreyard.clone() else {
            return;
        };
        let Some(entry) = self.entry_mut(name) else {
            return;
        };
        let just_tried = entry
            .reach_tried
            .is_some_and(|tried| tried.elapsed() < REACH_AGAIN_AFTER);
        if !entry.is_running() || entry.trying_reach || (just_tried && entry.reach.is_some()) {
            return;
        }
        entry.trying_reach = true;
        let (sender, receiver) = async_channel::bounded(1);
        let owned_name = name.to_string();
        thread::spawn(move || {
            let reach = oreyard.check_reach(&owned_name);
            let long = oreyard.playit().direct_address(&owned_name);
            let _ = sender.send_blocking((reach, long));
        });
        let name = name.to_string();
        cx.spawn(async move |servers, cx| {
            let Ok((reach, long)) = receiver.recv().await else {
                return;
            };
            let _ = servers.update(cx, |servers, cx| {
                if let Some(entry) = servers.entry_mut(&name) {
                    entry.trying_reach = false;
                    entry.reach_tried = Some(Instant::now());
                    entry.reach = Some(reach);
                    entry.long_address = long.map(|(host, port)| format!("{host}:{port}"));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    // ----- Backups -----

    /// "Back up now". A stopped server is packed straight away; a running one is first told
    /// to write its world to disk and pause saving, so the copy can't catch it halfway.
    pub fn backup_now(&mut self, name: &str, cx: &mut Context<Servers>) {
        if let Some(reason) = self.busy_reason(name) {
            return self.say(name, reason, false, cx);
        }
        let Some(entry) = self.entry_mut(name) else {
            return;
        };
        if entry.takes_commands() {
            entry.task = Some(Task::BackingUp);
            entry.waiting_for_save = true;
            self.send_all(name, &["save-off".into(), "save-all flush".into()], cx);
            // If the server never says it saved, don't leave saving switched off.
            let name = name.to_string();
            cx.spawn(async move |servers, cx| {
                cx.background_executor()
                    .timer(Duration::from_secs(SAVE_TIMEOUT_SECS))
                    .await;
                let _ = servers.update(cx, |servers, cx| {
                    let Some(entry) = servers.entry_mut(&name) else {
                        return;
                    };
                    if entry.waiting_for_save {
                        entry.waiting_for_save = false;
                        entry.task = None;
                        servers.send_all(&name, &["save-on".into()], cx);
                        servers.say(
                            &name,
                            "Your world didn't finish saving, so no backup was made.",
                            false,
                            cx,
                        );
                    }
                });
            })
            .detach();
            cx.notify();
            return;
        }
        let owned_name = name.to_string();
        self.run_task(
            name,
            Task::BackingUp,
            move |oreyard| oreyard.backup(&owned_name),
            |servers, name, result, cx| match result {
                Ok(_) => {
                    servers.count("backup_made");
                    servers.say(name, "Backed up. Your world is safe.", true, cx)
                }
                Err(error) => {
                    servers.count("backup_failed");
                    servers.say(name, sentence(&error.to_string()), false, cx)
                }
            },
            cx,
        );
    }

    /// "Save as .zip": the world in a backup, as a .zip at `dest` for a friend. It only reads
    /// the backup, so the world can start, stop and be backed up meanwhile.
    pub fn save_zip(
        &mut self,
        name: &str,
        file_name: String,
        dest: PathBuf,
        cx: &mut Context<Servers>,
    ) {
        let Some(oreyard) = self.oreyard.clone() else {
            return;
        };
        let Some(entry) = self.entry_mut(name) else {
            return;
        };
        if entry.zipping.is_some() {
            return;
        }
        entry.zipping = Some(0);
        let folder = oreyard_core::zip_folder_name(entry.server.title());
        let saved_as = dest
            .file_name()
            .map(|file| file.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (sender, receiver) = async_channel::unbounded();
        let owned_name = name.to_string();
        thread::spawn(move || {
            let mut shown = 0;
            let result =
                oreyard.backup_as_zip(&owned_name, &file_name, &folder, &dest, |read, all| {
                    // Whole percents, and never 100 before it's really done.
                    let percent = (read.saturating_mul(100) / all.max(1)).min(99) as u8;
                    if percent != shown {
                        shown = percent;
                        let _ = sender.send_blocking(Err(percent));
                    }
                });
            let _ = sender.send_blocking(Ok(result.map_err(|error| error.to_string())));
        });
        let name = name.to_string();
        cx.spawn(async move |servers, cx| {
            while let Ok(news) = receiver.recv().await {
                let over = news.is_ok();
                let _ = servers.update(cx, |servers, cx| {
                    let Some(entry) = servers.entry_mut(&name) else {
                        return;
                    };
                    match news {
                        Err(percent) => entry.zipping = Some(percent),
                        Ok(result) => {
                            entry.zipping = None;
                            match result {
                                Ok(()) => servers.say(&name, format!("Saved {saved_as}"), true, cx),
                                Err(error) => servers.say(&name, sentence(&error), false, cx),
                            }
                        }
                    }
                    cx.notify();
                });
                if over {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    /// Changes a world between Vanilla and Fabric, on a background thread: only while it's off.
    pub fn change_kind(&mut self, name: &str, kind: ServerKind, cx: &mut Context<Servers>) {
        if let Some(reason) = self.busy_reason(name) {
            return self.say(name, reason, false, cx);
        }
        let Some(oreyard) = self.oreyard.clone() else {
            return;
        };
        let Some(entry) = self.entry_mut(name) else {
            return;
        };
        if entry.is_running() || entry.server.config.kind == kind {
            return;
        }
        entry.task = Some(Task::Saving);
        entry.changing_to = Some(kind);
        let (sender, receiver) = async_channel::bounded(1);
        let owned_name = name.to_string();
        thread::spawn(move || {
            let result = oreyard
                .change_kind(&owned_name, kind, &Catalog::new(), |_| {})
                .and_then(|()| oreyard.server(&owned_name));
            let _ = sender.send_blocking(result.map_err(|error| error.to_string()));
        });
        let name = name.to_string();
        cx.spawn(async move |servers, cx| {
            let Ok(result) = receiver.recv().await else {
                return;
            };
            let _ = servers.update(cx, |servers, cx| {
                if let Some(entry) = servers.entry_mut(&name) {
                    entry.task = None;
                    entry.changing_to = None;
                    if let Ok(server) = &result {
                        entry.server = server.clone();
                    }
                }
                match result {
                    Ok(server) => {
                        let words = format!("{} runs {} now", server.title(), server.config.kind);
                        servers.say(&name, words, true, cx);
                    }
                    Err(error) => servers.say(&name, sentence(&error), false, cx),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Puts a backup back. A running server is stopped first and started again after.
    pub fn restore(&mut self, name: &str, file_name: String, cx: &mut Context<Servers>) {
        if let Some(reason) = self.busy_reason(name) {
            return self.say(name, reason, false, cx);
        }
        let Some(entry) = self.entry_mut(name) else {
            return;
        };
        if entry.takes_commands() {
            entry.next = Some(Next::Restore(file_name));
            self.stop(name, cx);
            return self.say(name, "Stopping your world to put it back…", true, cx);
        }
        self.restore_now(name, file_name, false, cx);
    }

    fn restore_now(
        &mut self,
        name: &str,
        file_name: String,
        start_after: bool,
        cx: &mut Context<Servers>,
    ) {
        let owned_name = name.to_string();
        self.run_task(
            name,
            Task::Restoring,
            move |oreyard| oreyard.restore(&owned_name, &file_name),
            move |servers, name, result, cx| {
                match result {
                    Ok(restored) => {
                        servers.count("backup_restored");
                        servers.say(
                            name,
                            format!(
                                "Your world is back to {}.",
                                time::backup_time_in_sentence(restored.backup.created)
                            ),
                            true,
                            cx,
                        )
                    }
                    Err(error) => servers.say(name, sentence(&error.to_string()), false, cx),
                }
                if start_after {
                    servers.start(name, cx);
                }
            },
            cx,
        );
    }

    // ----- Settings -----

    /// Changes one setting in `server.properties`. Difficulty and game mode also change at
    /// once on a running server; everything else applies from its next start.
    pub fn set_property(&mut self, name: &str, key: &str, value: &str, cx: &mut Context<Servers>) {
        let Some(oreyard) = self.oreyard.clone() else {
            return;
        };
        if let Err(error) = oreyard.set_server_property(name, key, value) {
            return self.say(name, sentence(&error.to_string()), false, cx);
        }
        let Some(entry) = self.entry_mut(name) else {
            return;
        };
        entry.properties.insert(key.to_string(), value.to_string());
        if entry.takes_commands() {
            match key {
                "difficulty" => self.send(name, &format!("difficulty {value}"), cx),
                "gamemode" => self.send(name, &format!("defaultgamemode {value}"), cx),
                _ => self.say(
                    name,
                    "Saved. It applies the next time your world starts.",
                    true,
                    cx,
                ),
            }
        } else if entry.is_running() {
            self.say(
                name,
                "Saved. It applies the next time your world starts.",
                true,
                cx,
            );
        }
        cx.notify();
    }

    /// Gives the world another name. Only the name people see changes: its folder, address
    /// and backups stay as they are. A message in Minecraft's list that was still the old
    /// name (as new worlds start) becomes the new one.
    pub fn set_title(&mut self, name: &str, title: &str, cx: &mut Context<Servers>) {
        let title = title.trim();
        let Some(oreyard) = self.oreyard.clone() else {
            return;
        };
        let Some(entry) = self.entry(name) else {
            return;
        };
        let old = entry.server.title().to_string();
        // A world always has a name: an empty box keeps the one it has.
        if title.is_empty() || title == old {
            return;
        }
        let message_was_name = entry.property("motd") == Some(old.as_str());
        if let Err(error) = oreyard.set_title(name, title) {
            return self.say(name, sentence(&error.to_string()), false, cx);
        }
        if let Some(entry) = self.entry_mut(name) {
            entry.server.config.title = Some(title.to_string());
        }
        if message_was_name {
            self.set_property(name, "motd", title, cx);
        }
        cx.notify();
    }

    /// Makes a picture the server's icon, on a background thread (big photos take a moment
    /// to shrink).
    pub fn set_icon(&mut self, name: &str, picture: PathBuf, cx: &mut Context<Servers>) {
        let Some(oreyard) = self.oreyard.clone() else {
            return;
        };
        let name = name.to_string();
        cx.spawn(async move |servers, cx| {
            let task_oreyard = oreyard.clone();
            let task_name = name.clone();
            let result = cx
                .background_executor()
                .spawn(async move { task_oreyard.set_server_icon(&task_name, &picture) })
                .await;
            let _ = servers.update(cx, |servers, cx| {
                match result {
                    Err(error) => servers.say(&name, sentence(&error.to_string()), false, cx),
                    Ok(()) => {
                        let running = servers.entry(&name).is_some_and(|e| e.is_running());
                        if let Some(entry) = servers.entry_mut(&name) {
                            read_files(&oreyard, entry);
                        }
                        let text = if running {
                            "New icon saved. Minecraft shows it from the next start."
                        } else {
                            "New icon saved."
                        };
                        servers.say(&name, text, true, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Changes how much memory a server may use, from its next start.
    pub fn set_memory(&mut self, name: &str, memory_mb: u32, cx: &mut Context<Servers>) {
        let Some(oreyard) = self.oreyard.clone() else {
            return;
        };
        if let Err(error) = oreyard.set_memory(name, memory_mb) {
            return self.say(name, sentence(&error.to_string()), false, cx);
        }
        if let (Some(entry), Ok(server)) = (self.entry_mut(name), oreyard.server(name)) {
            entry.server.config = server.config;
        }
        cx.notify();
    }

    /// Deletes a server; its backups too if `with_backups`. A running one is stopped first.
    pub fn delete(&mut self, name: &str, with_backups: bool, cx: &mut Context<Servers>) {
        if let Some(reason) = self.busy_reason(name) {
            return self.say(name, reason, false, cx);
        }
        if let Some(entry) = self.entry_mut(name)
            && entry.takes_commands()
        {
            entry.next = Some(Next::Delete(with_backups));
            self.stop(name, cx);
            return self.say(name, "Stopping your world to delete it…", true, cx);
        }
        let owned_name = name.to_string();
        self.run_task(
            name,
            Task::Saving,
            move |oreyard| oreyard.delete_server(&owned_name, with_backups),
            |servers, name, result, cx| match result {
                Ok(_) => {
                    servers.count("world_deleted");
                    servers.refresh(cx)
                }
                Err(error) => servers.say(name, sentence(&error.to_string()), false, cx),
            },
            cx,
        );
    }

    // ----- Quitting -----

    /// How many servers the app is running, starting, or busy with.
    pub fn running(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| entry.is_ours() || entry.task.is_some())
            .count()
    }

    /// Quits the app, but only after every server it runs has stopped, saved its world and
    /// been backed up.
    pub fn quit(&mut self, cx: &mut Context<Servers>) {
        self.quitting = true;
        for entry in &mut self.entries {
            // Whatever was waiting for the stop isn't wanted anymore.
            entry.next = None;
            entry.mod_work = None;
            if let Some(console) = &entry.console {
                let _ = console.stop();
            }
        }
        self.quit_if_done(cx);
        cx.notify();
    }

    fn quit_if_done(&self, cx: &mut Context<Servers>) {
        if self.quitting && self.running() == 0 {
            if let Some(file) = &self.install_on_quit {
                crate::updates::install(file);
            }
            #[cfg(target_os = "macos")]
            crate::mac::quit(cx);
            #[cfg(not(target_os = "macos"))]
            cx.quit();
        }
    }

    // ----- Updates from a running server -----

    fn apply(&mut self, name: &str, updates: Vec<Update>, cx: &mut Context<Servers>) {
        let quitting = self.quitting;
        let oreyard = self.oreyard.clone();
        let owner = self.owner.clone();
        let now = time::now();
        let Some(entry) = self.entry_mut(name) else {
            return;
        };
        let title = entry.server.title().to_string();
        // What's worth a notification, sent once the updates are in.
        let mut notices = Vec::new();
        // What happened, for the anonymous numbers.
        let mut happened: Vec<&'static str> = Vec::new();
        let mut ready = false;
        let mut lines = Vec::new();
        let mut then = None;
        let mut save_activity = false;
        // It started, on this port.
        let mut started_on = None;
        for update in updates {
            match update {
                Update::Preparing(message) => entry.status = Status::Preparing(message),
                Update::Started(console) => {
                    // Quit was asked for while it was getting ready: stop it right away.
                    if quitting {
                        let _ = console.stop();
                    }
                    entry.console = Some(console);
                    entry.activity.server_started(now);
                    entry.door.open();
                    entry.reach = None;
                    started_on = Some(entry.port());
                    entry.startup = Some(("Starting Minecraft", 10));
                    entry.last_lag = None;
                    happened.push("server_started");
                }
                Update::Event(ServerEvent::Line(line)) => {
                    if let Some(event) = player_event(&line) {
                        save_activity |= entry.activity.record(&event, now);
                        happened.extend(player_number(&event, owner.as_deref()));
                        if entry.at_the_door(&event, now) {
                            notices.extend(player_notice(
                                name,
                                &title,
                                &entry.activity,
                                &event,
                                owner.as_deref(),
                                now,
                            ));
                        }
                    }
                    if console_lines::is_lag_line(&line) {
                        if entry.last_lag.is_none() {
                            happened.push("lagged");
                        }
                        entry.last_lag = Some(now);
                    }
                    if !entry.ran && entry.trouble.is_none() {
                        entry.trouble = console_lines::start_trouble(&line);
                    }
                    if console_lines::is_refused_line(&line) {
                        entry.change_refused = true;
                    }
                    if let Some(change) = console_lines::list_change(&line) {
                        apply_list_change(entry, change);
                    }
                    if let (Some(current), Some(step)) = (entry.startup, console_lines::startup_step(&line))
                        // Never backwards: the nether and the end have "Preparing level" too.
                        && step.1 > current.1
                    {
                        entry.startup = Some(step);
                    }
                    if entry.waiting_for_save && is_saved_line(&line) {
                        entry.waiting_for_save = false;
                        then = Some(Then::BackUpRunning);
                    }
                    lines.push(console_lines::classify(&line));
                }
                Update::Event(ServerEvent::State(state)) => {
                    entry.status = Status::Live(state);
                    if state != ServerState::Starting {
                        entry.startup = None;
                    }
                    if state == ServerState::Running {
                        ready = !quitting;
                        entry.ran = true;
                        dev_lines(entry, &mut lines, now);
                        // A first start writes `server.properties`; a start may change it.
                        if let Some(oreyard) = &oreyard {
                            entry.properties = oreyard.server_properties(&entry.server.name);
                        }
                    }
                    if !state.is_over() {
                        continue;
                    }
                    entry.console = None;
                    entry.activity.server_ended(now);
                    save_activity = true;
                    if entry.waiting_for_save {
                        // Stopping saves the world anyway, and makes a backup below.
                        entry.waiting_for_save = false;
                        entry.task = None;
                    }
                    // Say how it ended in plain words, at the bottom where the eye already is.
                    match state {
                        ServerState::Stopped => {
                            happened.push("server_stopped");
                            lines.push(oreyard_line("Stopped. Your world is saved.", Tone::Good));
                            then = Some(match entry.next.take() {
                                Some(Next::Restore(file_name)) => Then::Restore(file_name),
                                Some(Next::Delete(true)) => Then::DeleteEverything,
                                next => {
                                    let played = entry.activity.last_run().is_some_and(|run| {
                                        entry.activity.feed_since(run.start).any(|item| {
                                            matches!(
                                                item.kind,
                                                FeedKind::Joined | FeedKind::FirstJoin
                                            )
                                        })
                                    });
                                    Then::BackUpAfterStop { played, next }
                                }
                            });
                        }
                        ServerState::Crashed { .. } => {
                            happened.push(match entry.trouble {
                                _ if entry.ran => "server_crashed",
                                Some("memory") => "failed:memory",
                                Some("port") => "failed:port",
                                Some("java") => "failed:java",
                                Some("world") => "failed:world",
                                _ => "failed:other",
                            });
                            entry.next = None;
                            entry.mod_work = None;
                            notices.push(Notice {
                                summary: format!("{title} stopped on its own"),
                                body: "The Console shows why.".into(),
                                server: name.to_string(),
                                page: Page::Console,
                                player: None,
                                let_in: false,
                            });
                            lines.push(oreyard_line(
                                "Your world stopped on its own. The lines above usually say why.",
                                Tone::Bad,
                            ));
                        }
                        _ => {}
                    }
                }
                Update::Failed(message, why) => {
                    happened.push(why);
                    lines.push(oreyard_line(
                        &format!("Couldn't start: {message}"),
                        Tone::Bad,
                    ));
                    entry.status = Status::Failed(message);
                }
            }
        }
        if save_activity && let Err(error) = entry.activity.save() {
            lines.push(notice(&format!("Couldn't save who played: {error}")));
        }
        if !lines.is_empty() {
            entry
                .output
                .update(cx, |output, cx| output.push_lines(lines, cx));
        }
        for event in happened {
            self.count(event);
        }
        self.share_now();
        // Friends from anywhere: make sure it has its address, leading to its port.
        if let (Some(port), Some(tunnels)) = (started_on, &self.internet.tunnels) {
            tunnels.want(name, port);
        }
        if ready && let Some(entry) = self.entry(name) {
            notices.push(Notice {
                summary: format!("{title} is ready"),
                body: match self.invite_address(entry) {
                    Some(address) => format!("Friends can join at {address}"),
                    None => String::new(),
                },
                server: name.to_string(),
                page: Page::Home,
                player: None,
                let_in: false,
            });
        }
        self.send_notices(notices, cx);
        match then {
            Some(Then::BackUpAfterStop { played, next }) => {
                self.backup_after_stop(name, played, next, cx)
            }
            Some(Then::Restore(file_name)) => self.restore_now(name, file_name, true, cx),
            Some(Then::DeleteEverything) => self.delete(name, true, cx),
            Some(Then::BackUpRunning) => self.backup_running(name, cx),
            None => {}
        }
        self.quit_if_done(cx);
        cx.notify();
    }

    /// The automatic backup when the server stops, if its rules want one; then what's next.
    fn backup_after_stop(
        &mut self,
        name: &str,
        played: bool,
        next: Option<Next>,
        cx: &mut Context<Servers>,
    ) {
        let owned_name = name.to_string();
        self.run_task(
            name,
            Task::BackingUp,
            move |oreyard| oreyard.backup_after_stop(&owned_name, played),
            move |servers, name, result, cx| {
                let failed = result.is_err();
                match &result {
                    Ok(Some(_)) => servers.count("backup_made"),
                    Ok(None) => {}
                    Err(_) => servers.count("backup_failed"),
                }
                let line = match result {
                    Ok(Some(_)) => Some(oreyard_line("Backed up.", Tone::Good)),
                    Ok(None) if !played => {
                        Some(oreyard_line("Not backed up: nobody played.", Tone::Muted))
                    }
                    Ok(None) => None,
                    Err(error) => {
                        Some(notice(&format!("Couldn't back up after stopping: {error}")))
                    }
                };
                if let Some(entry) = servers.entry(name) {
                    entry
                        .output
                        .update(cx, |output, cx| output.push_lines(line, cx));
                }
                match next {
                    Some(Next::Restart) => servers.start(name, cx),
                    Some(Next::Delete(_)) if failed => {
                        servers.say(name, "Not deleted: the last backup failed.", false, cx)
                    }
                    Some(Next::Delete(with_backups)) => servers.delete(name, with_backups, cx),
                    Some(Next::Mods(action)) => servers.mods_now(name, action, true, cx),
                    _ => {}
                }
            },
            cx,
        );
    }

    /// Takes a reading of the PC and of every running server, for the System card.
    pub fn sample(&mut self, cx: &mut Context<Servers>) {
        let Some(monitor) = self.monitor.as_mut() else {
            return;
        };
        let pids: Vec<u32> = self.entries.iter().filter_map(ServerEntry::pid).collect();
        let (pc, programs) = monitor.read(&pids);
        keep_sample(&mut self.pc_usage, pc);
        // `programs` is in the same order as the running servers.
        let mut programs = programs.into_iter();
        for entry in &mut self.entries {
            let usage = entry.pid().and_then(|_| programs.next().flatten());
            keep_sample(&mut entry.usage, usage);
        }
        cx.notify();
    }

    /// Changes when a server is backed up by itself, and for how long.
    pub fn set_backup_rules(&mut self, name: &str, rules: BackupRules, cx: &mut Context<Servers>) {
        let Some(oreyard) = self.oreyard.clone() else {
            return;
        };
        if let Err(error) = oreyard.set_backup_rules(name, rules) {
            return self.say(name, sentence(&error.to_string()), false, cx);
        }
        if let Some(entry) = self.entry_mut(name) {
            entry.server.config.backups = rules;
        }
        cx.notify();
    }

    /// "Back up now" on a running server, once it has written its world and paused saving.
    fn backup_running(&mut self, name: &str, cx: &mut Context<Servers>) {
        let owned_name = name.to_string();
        self.run_task(
            name,
            Task::BackingUp,
            move |oreyard| oreyard.backup_running(&owned_name),
            |servers, name, result, cx| {
                // Saving back on whatever happened, or the world would stop being saved.
                servers.send_all(name, &["save-on".into()], cx);
                match result {
                    Ok(_) => {
                        servers.count("backup_made");
                        servers.say(name, "Backed up. Your world is safe.", true, cx)
                    }
                    Err(error) => {
                        servers.count("backup_failed");
                        servers.say(name, sentence(&error.to_string()), false, cx)
                    }
                }
            },
            cx,
        );
    }
}

/// For developing only (debug builds): `OREYARD_DEV_LINES=<file>` feeds the file's lines in as
/// if the server had printed them once it's running, to check the player screens without a
/// Minecraft client. Release builds leave this out entirely.
#[cfg(debug_assertions)]
fn dev_lines(entry: &mut ServerEntry, lines: &mut Vec<oreyard_ui::ConsoleLine>, now: i64) {
    let Ok(path) = std::env::var("OREYARD_DEV_LINES") else {
        return;
    };
    let text = std::fs::read_to_string(path).unwrap_or_default();
    for line in text.lines() {
        // `-600 ` at the start means "this happened 600 seconds ago".
        let (ago, line) = match line.split_once(' ') {
            Some((ago, rest)) if ago.starts_with('-') => (ago[1..].parse().unwrap_or(0), rest),
            _ => (0, line),
        };
        if let Some(event) = player_event(line) {
            entry.activity.record(&event, now - ago);
            entry.at_the_door(&event, now - ago);
        }
        lines.push(console_lines::classify(line));
    }
}

#[cfg(not(debug_assertions))]
fn dev_lines(_: &mut ServerEntry, _: &mut Vec<oreyard_ui::ConsoleLine>, _: i64) {}

/// The server's answer once `save-all flush` is done. Only the server's own message counts:
/// chat has a `<name>` before it, so nobody can fake this line by typing it.
fn is_saved_line(line: &str) -> bool {
    line.split_once("]: ").is_some_and(|(_, message)| {
        // Paper 26 puts "System chat: " before its answers to commands.
        let message = message.trim();
        let message = message.strip_prefix("System chat: ").unwrap_or(message);
        message == "Saved the game"
    })
}

/// Reads a server's friends list, whitelist setting and backups from its files.
/// Does the friends list show the change yet?
fn is_done(entry: &ServerEntry, change: &FriendChange) -> bool {
    let find = |player: &str| {
        entry
            .friends
            .iter()
            .find(|f| f.name.eq_ignore_ascii_case(player))
    };
    match change {
        FriendChange::Add(player) => find(player).is_some(),
        FriendChange::Remove(player) => find(player).is_none(),
        FriendChange::SetAdmin(player, admin) => find(player).is_some_and(|f| f.admin == *admin),
        FriendChange::WhitelistOn => entry.whitelist_on,
    }
}

/// The server confirmed a change in its console: the list shows it at once, without waiting
/// for the server to write its files.
fn apply_list_change(entry: &mut ServerEntry, change: console_lines::ListChange) {
    use console_lines::ListChange;
    let find = |friends: &[Friend], player: &str| {
        friends
            .iter()
            .position(|f| f.name.eq_ignore_ascii_case(player))
    };
    match change {
        ListChange::Added(player) => {
            entry.door.solved(&player);
            if find(&entry.friends, &player).is_none() {
                entry.friends.push(Friend {
                    name: player,
                    admin: false,
                });
            }
        }
        ListChange::Removed(player) => {
            entry
                .friends
                .retain(|f| !f.name.eq_ignore_ascii_case(&player));
        }
        ListChange::Admin(player, admin) => {
            if let Some(index) = find(&entry.friends, &player) {
                entry.friends[index].admin = admin;
            }
        }
        ListChange::WhitelistOn => entry.whitelist_on = true,
    }
}

/// The friend isn't being added anymore (it worked, or it didn't).
fn done_adding(entry: &mut ServerEntry, change: &FriendChange) {
    if let FriendChange::Add(player) = change {
        entry.adding.retain(|p| !p.eq_ignore_ascii_case(player));
    }
}

fn read_files(oreyard: &Oreyard, entry: &mut ServerEntry) {
    let name = entry.server.name.clone();
    entry.properties = oreyard.server_properties(&name);
    entry.friends = oreyard.friends(&name).unwrap_or_default();
    entry.whitelist_on = oreyard.whitelist_on(&name);
    entry.backups = oreyard.backups(&name).unwrap_or_default();
    entry.mods = oreyard.mods(&name).unwrap_or_default();
    entry.datapacks = (oreyard.list_of(&name, Shelf::DataPacks)).unwrap_or_default();
    entry.resource_pack = oreyard.resource_pack(&name).ok().flatten();
    entry.shader = oreyard.shader(&name).ok().flatten();
    entry.icon = oreyard
        .server_icon(&name)
        .and_then(|path| std::fs::read(path).ok())
        .map(|bytes| Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Png, bytes)));
}

/// An error message from the core as a sentence: capital letter, full stop.
pub(crate) fn sentence(text: &str) -> String {
    let mut chars = text.chars();
    let mut out: String = chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default();
    if !out.ends_with(['.', '!', '?']) {
        out.push('.');
    }
    out
}

/// Runs on its own thread: gets Java, starts the server, and passes on everything it does.
fn run_server(oreyard: Oreyard, server: Server, updates: Sender<Update>) {
    // If the app is gone, nobody's listening; that's fine.
    let send = |update| {
        let _ = updates.send_blocking(update);
    };
    let java = match find_or_install_java(&oreyard, server.config.java, &send) {
        Ok(java) => java,
        Err(error) => return send(Update::Failed(error, "failed:java")),
    };
    match oreyard.start_server(&server, &java) {
        Ok(process) => {
            send(Update::Started(process.console()));
            for event in process.events() {
                send(Update::Event(event));
            }
        }
        Err(error) => send(Update::Failed(error.to_string(), "failed:other")),
    }
}

/// Uses a Java that's already there, or downloads the right one, reporting progress.
fn find_or_install_java(
    oreyard: &Oreyard,
    needed: u32,
    send: &impl Fn(Update),
) -> Result<Java, String> {
    oreyard.java_for(needed, |major| {
        send(Update::Preparing(format!("Finding Java {major}…")));
        let catalog = Catalog::new();
        let download = catalog.find_java(major).map_err(|e| e.to_string())?;
        let total = download.size.max(1);
        let mut last_percent = u64::MAX;
        oreyard
            .install_java(&download, &catalog, |bytes| {
                let percent = bytes * 100 / total;
                if percent != last_percent {
                    last_percent = percent;
                    send(Update::Preparing(if bytes >= total {
                        format!("Unpacking Java {major}…")
                    } else {
                        format!("Downloading Java {major}… {percent}%")
                    }));
                }
            })
            .map_err(|e| e.to_string())
    })
}

/// A message from Oreyard itself in the console, in the warning colour.
/// Minecraft's longest chat message.
const CHAT_MAX_CHARS: usize = 256;

/// A message as it can go into the game: one line, no control characters, not too long.
fn chat_text(text: &str) -> String {
    let text: String = text.chars().filter(|c| !c.is_control()).collect();
    text.trim().chars().take(CHAT_MAX_CHARS).collect()
}

/// The notification for a player event, if it deserves one: a friend joined (not the owner:
/// they know), or someone tried to join and isn't on the list.
fn player_notice(
    name: &str,
    title: &str,
    activity: &Activity,
    event: &PlayerEvent,
    owner: Option<&str>,
    now: i64,
) -> Option<Notice> {
    let (summary, body, page, player, let_in) = match event {
        PlayerEvent::Joined(player) => {
            if owner.is_some_and(|owner| owner.eq_ignore_ascii_case(player)) {
                return None;
            }
            // `record` has just put the join in the feed: is it their very first?
            let first = activity
                .feed_since(now)
                .any(|item| item.kind == FeedKind::FirstJoin && item.player == *player);
            let playing = activity.online().len();
            (
                if first {
                    format!("{player} joined for the first time")
                } else {
                    format!("{player} joined")
                },
                format!("{title} · {playing} playing"),
                Page::Home,
                player,
                false,
            )
        }
        PlayerEvent::TurnedAway { player, why } => (
            format!("{player} can't join {title}"),
            match why {
                TurnedAway::NotOnList => "They aren't on your friends list.",
                TurnedAway::NotVerified | TurnedAway::GaveUp => {
                    "Minecraft couldn't check their account."
                }
                TurnedAway::Full => "Your world is full.",
                // You know: you did that.
                TurnedAway::Banned => return None,
            }
            .to_string(),
            Page::Friends,
            player,
            *why == TurnedAway::NotOnList,
        ),
        _ => return None,
    };
    Some(Notice {
        summary,
        body,
        server: name.to_string(),
        page,
        player: Some(player.clone()),
        let_in,
    })
}

/// What a player event is for the anonymous numbers, if anything: never who.
fn player_number(event: &PlayerEvent, owner: Option<&str>) -> Option<&'static str> {
    match event {
        PlayerEvent::Joined(player) => {
            let is_owner = owner.is_some_and(|owner| owner.eq_ignore_ascii_case(player));
            (!is_owner).then_some("friend_joined")
        }
        PlayerEvent::TurnedAway {
            why: TurnedAway::NotOnList,
            ..
        } => Some("not_on_list"),
        _ => None,
    }
}

/// The command that shows `<owner> text` to everyone, like a message typed in the game.
/// `tellraw` takes JSON: quotes and backslashes in the text are escaped, so nothing typed can
/// end the text early and slip in anything else.
fn tellraw(owner: &str, text: &str) -> String {
    let escape = |text: &str| text.replace('\\', "\\\\").replace('"', "\\\"");
    format!(
        r#"tellraw @a {{"text":"<{}> {}"}}"#,
        escape(owner),
        escape(text)
    )
}

fn notice(text: &str) -> oreyard_ui::ConsoleLine {
    oreyard_line(text, Tone::Warn)
}

/// A line written by Oreyard, not the server. The diamond marks it as ours.
fn oreyard_line(text: &str, tone: Tone) -> oreyard_ui::ConsoleLine {
    oreyard_ui::ConsoleLine {
        time: None,
        text: format!("◆ {text}").into(),
        tone,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turned_away(player: &str) -> PlayerEvent {
        PlayerEvent::TurnedAway {
            player: player.into(),
            why: TurnedAway::NotOnList,
        }
    }

    #[test]
    fn the_owner_is_not_their_own_friend() {
        let joined = |player: &str| PlayerEvent::Joined(player.into());
        let number = |event| player_number(&event, Some("Owner"));
        assert_eq!(number(joined("Riya")), Some("friend_joined"));
        assert_eq!(number(joined("owner")), None);
        assert_eq!(number(PlayerEvent::Left("Riya".into())), None);
        assert_eq!(number(turned_away("Max")), Some("not_on_list"));
    }

    #[test]
    fn announces_friends_but_not_the_owner() {
        let temp = tempfile::tempdir().unwrap();
        let oreyard = Oreyard::at(temp.path());
        let mut activity = oreyard.activity("sunny");
        let notice = |activity: &mut Activity, event: PlayerEvent, now| {
            activity.record(&event, now);
            player_notice("sunny", "Sunny Hills", activity, &event, Some("Alex"), now)
        };

        let first = notice(&mut activity, PlayerEvent::Joined("Riya".into()), 100).unwrap();
        assert_eq!(first.summary, "Riya joined for the first time");
        assert_eq!(first.body, "Sunny Hills · 1 playing");
        assert!(!first.let_in);

        let left = PlayerEvent::Left("Riya".into());
        assert!(notice(&mut activity, left, 200).is_none());
        let again = notice(&mut activity, PlayerEvent::Joined("Riya".into()), 300).unwrap();
        assert_eq!(again.summary, "Riya joined");

        // The owner knows they joined: no notification, whatever the capitals.
        assert!(notice(&mut activity, PlayerEvent::Joined("alex".into()), 400).is_none());

        let blocked = notice(&mut activity, turned_away("Max"), 500).unwrap();
        assert_eq!(blocked.summary, "Max can't join Sunny Hills");
        assert!(blocked.let_in);
        assert!(matches!(blocked.page, Page::Friends));
        assert_eq!(blocked.player.as_deref(), Some("Max"));
    }

    #[test]
    fn chat_goes_out_as_one_safe_command() {
        assert_eq!(
            tellraw("Alex", r#"hi "there" \ back"#),
            r#"tellraw @a {"text":"<Alex> hi \"there\" \\ back"}"#
        );
        assert_eq!(chat_text("  two\nlines\u{1b}[0m "), "twolines[0m");
        assert_eq!(chat_text(&"a".repeat(300)).len(), CHAT_MAX_CHARS);
    }

    #[test]
    fn only_the_server_can_say_it_saved() {
        assert!(is_saved_line("[00:28:44 INFO]: Saved the game"));
        assert!(is_saved_line(
            "[00:13:34] [Server thread/INFO]: Saved the game"
        ));
        assert!(is_saved_line(
            "[00:58:23] [Server thread/INFO]: System chat: Saved the game"
        ));
        assert!(!is_saved_line("[00:28:44 INFO]: <Riya> Saved the game"));
        assert!(!is_saved_line(
            "[00:28:44 INFO]: Saving the game (this may take a moment!)"
        ));
    }

    #[test]
    fn errors_read_as_sentences() {
        assert_eq!(
            sentence("no Minecraft account is called \"x\"; check the spelling"),
            "No Minecraft account is called \"x\"; check the spelling."
        );
        assert_eq!(sentence("Done!"), "Done!");
    }
}
