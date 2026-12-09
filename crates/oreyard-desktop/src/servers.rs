//! The servers the app knows about, and the ones it runs.
//!
//! This lives outside the window on purpose: closing the window doesn't touch a running
//! server, and a window opened again shows everything as it is.

use std::thread;
use std::time::Duration;

use async_channel::Sender;
use gpui::{AppContext, Context, Entity};
use oreyard_core::{
    Activity, Backup, Catalog, Console as ServerConsole, Friend, FriendChange, Java, Oreyard,
    PlayerEvent, Server, ServerEvent, ServerState, java_to_install, player_event,
};
use oreyard_ui::{Console, Tone};

use crate::console_lines;
use crate::views::time;

/// Console lines kept per server.
const MAX_LINES: usize = 5_000;
/// How long a message after an action stays up.
const MESSAGE_SECS: u64 = 8;
/// How long a running server gets to write its world to disk before a backup gives up.
const SAVE_TIMEOUT_SECS: u64 = 120;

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
    /// A backup to put back once the server has stopped; then it starts again.
    restore_after_stop: Option<String>,
    /// "Back up now" on a running server: waiting for it to finish writing the world.
    waiting_for_save: bool,
    /// While it starts: what it's doing and how far it got (0 to 100), for "Building your
    /// world". `None` when it isn't starting.
    pub startup: Option<(&'static str, u8)>,
}

impl ServerEntry {
    /// Is the app running (or about to run) this server?
    pub fn is_ours(&self) -> bool {
        self.console.is_some() || matches!(self.status, Status::Preparing(_))
    }

    pub fn is_running(&self) -> bool {
        self.is_ours() || matches!(self.status, Status::RunningElsewhere { .. })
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
}

/// What a server's background thread tells the app.
enum Update {
    Preparing(String),
    Started(ServerConsole),
    Event(ServerEvent),
    Failed(String),
}

/// Work to do once a batch of updates has been taken in.
enum Then {
    BackUpAfterStop,
    Restore(String),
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
        };
        servers.refresh(cx);
        servers
    }

    pub fn oreyard(&self) -> Option<&Oreyard> {
        self.oreyard.as_ref()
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
                    output: cx.new(|_cx| {
                        Console::new(MAX_LINES)
                            .placeholder("Start the server and everything it says shows up here.")
                    }),
                    friends: Vec::new(),
                    whitelist_on: false,
                    backups: Vec::new(),
                    task: None,
                    message: None,
                    restore_after_stop: None,
                    waiting_for_save: false,
                    startup: None,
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

    /// Types a command into a running server and shows it in its console. A typed `stop`
    /// goes through the safe stop.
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
                    Err(_) => notice("The server is shutting down; it can't take commands now."),
                }
            }
            None => notice("Start the server first, then type commands here."),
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
                servers.quit_if_done(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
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
            Some("Wait until the server is running or stopped, then try again.")
        } else {
            None
        }
    }

    // ----- Friends -----

    /// Adds, removes or changes a friend. On a server the app runs, through console commands
    /// (the server updates its own files); on a stopped server, by editing the files.
    pub fn change_friends(&mut self, name: &str, change: FriendChange, cx: &mut Context<Servers>) {
        if let Err(error) = change.check() {
            return self.say(name, sentence(&error.to_string()), false, cx);
        }
        if let Some(reason) = self.busy_reason(name) {
            return self.say(name, reason, false, cx);
        }
        let Some(entry) = self.entry(name) else {
            return;
        };
        if entry.takes_commands() {
            let Ok(commands) = change.commands() else {
                return;
            };
            self.send_all(name, &commands, cx);
            // The server writes its files within a moment (in online mode after asking Mojang);
            // then read them back and say how it went.
            let name = name.to_string();
            cx.spawn(async move |servers, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(1500))
                    .await;
                let _ = servers.update(cx, |servers, cx| {
                    servers.reread(&name);
                    servers.report_change(&name, &change, cx);
                    cx.notify();
                });
            })
            .detach();
            return;
        }
        let owned_name = name.to_string();
        let work_change = change.clone();
        self.run_task(
            name,
            Task::Saving,
            move |oreyard| oreyard.change_friends(&owned_name, &work_change),
            move |servers, name, result, cx| match result {
                Ok(()) => servers.report_change(name, &change, cx),
                Err(error) => servers.say(name, sentence(&error.to_string()), false, cx),
            },
            cx,
        );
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
                            "The server didn't finish saving, so no backup was made.",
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
                Ok(_) => servers.say(name, "Backed up. Your world is safe.", true, cx),
                Err(error) => servers.say(name, sentence(&error.to_string()), false, cx),
            },
            cx,
        );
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
            entry.restore_after_stop = Some(file_name);
            self.stop(name, cx);
            return self.say(name, "Stopping the server to put the world back…", true, cx);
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
                    Ok(restored) => servers.say(
                        name,
                        format!(
                            "Your world is back to {}. The world from before was backed up first.",
                            time::backup_time_in_sentence(restored.backup.created)
                        ),
                        true,
                        cx,
                    ),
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
        let Some(entry) = self.entry(name) else {
            return;
        };
        if entry.takes_commands() {
            match key {
                "difficulty" => self.send(name, &format!("difficulty {value}"), cx),
                "gamemode" => self.send(name, &format!("defaultgamemode {value}"), cx),
                _ => self.say(
                    name,
                    "Saved. It applies the next time the server starts.",
                    true,
                    cx,
                ),
            }
        } else if entry.is_running() {
            self.say(
                name,
                "Saved. It applies the next time the server starts.",
                true,
                cx,
            );
        }
        cx.notify();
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
            if entry.is_running() {
                self.say(
                    name,
                    "Saved. It applies the next time the server starts.",
                    true,
                    cx,
                );
            }
        }
        cx.notify();
    }

    /// Deletes a stopped server; its backups too if `with_backups`.
    pub fn delete(&mut self, name: &str, with_backups: bool, cx: &mut Context<Servers>) {
        if let Some(reason) = self.busy_reason(name) {
            return self.say(name, reason, false, cx);
        }
        if self.entry(name).is_some_and(|entry| entry.is_running()) {
            return self.say(name, "Stop the server first.", false, cx);
        }
        let owned_name = name.to_string();
        self.run_task(
            name,
            Task::Saving,
            move |oreyard| oreyard.delete_server(&owned_name, with_backups),
            |servers, name, result, cx| match result {
                Ok(_) => servers.refresh(cx),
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
            // A restore that was waiting for the stop isn't wanted anymore.
            entry.restore_after_stop = None;
            if let Some(console) = &entry.console {
                let _ = console.stop();
            }
        }
        self.quit_if_done(cx);
        cx.notify();
    }

    fn quit_if_done(&self, cx: &mut Context<Servers>) {
        if self.quitting && self.running() == 0 {
            cx.quit();
        }
    }

    // ----- Updates from a running server -----

    fn apply(&mut self, name: &str, updates: Vec<Update>, cx: &mut Context<Servers>) {
        let quitting = self.quitting;
        let now = time::now();
        let Some(entry) = self.entry_mut(name) else {
            return;
        };
        let mut lines = Vec::new();
        let mut then = None;
        let mut save_activity = false;
        for update in updates {
            match update {
                Update::Preparing(message) => entry.status = Status::Preparing(message),
                Update::Started(console) => {
                    // Quit was asked for while it was getting ready: stop it right away.
                    if quitting {
                        let _ = console.stop();
                    }
                    entry.console = Some(console);
                    entry.startup = Some(("Starting Minecraft", 10));
                }
                Update::Event(ServerEvent::Line(line)) => {
                    if let Some(event) = player_event(&line) {
                        entry.activity.record(&event, now);
                        save_activity |= !matches!(event, PlayerEvent::Id { .. });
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
                        dev_lines(&mut entry.activity, &mut lines, now);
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
                            lines.push(oreyard_line("Stopped. Your world is saved.", Tone::Good));
                            then = Some(match entry.restore_after_stop.take() {
                                Some(file_name) => Then::Restore(file_name),
                                None => Then::BackUpAfterStop,
                            });
                        }
                        ServerState::Crashed { .. } => {
                            entry.restore_after_stop = None;
                            lines.push(oreyard_line(
                                "The server stopped on its own. The lines above usually say why.",
                                Tone::Bad,
                            ));
                        }
                        _ => {}
                    }
                }
                Update::Failed(message) => {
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
        match then {
            Some(Then::BackUpAfterStop) => self.backup_after_stop(name, cx),
            Some(Then::Restore(file_name)) => self.restore_now(name, file_name, true, cx),
            Some(Then::BackUpRunning) => self.backup_running(name, cx),
            None => {}
        }
        self.quit_if_done(cx);
        cx.notify();
    }

    /// The automatic backup each time the server stops.
    fn backup_after_stop(&mut self, name: &str, cx: &mut Context<Servers>) {
        let owned_name = name.to_string();
        self.run_task(
            name,
            Task::BackingUp,
            move |oreyard| oreyard.backup_after_stop(&owned_name),
            |servers, name, result, cx| {
                let line = match result {
                    Ok(_) => oreyard_line("Backed up.", Tone::Good),
                    Err(error) => notice(&format!("Couldn't back up after stopping: {error}")),
                };
                if let Some(entry) = servers.entry(name) {
                    entry
                        .output
                        .update(cx, |output, cx| output.push_lines([line], cx));
                }
            },
            cx,
        );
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
                    Ok(_) => servers.say(name, "Backed up. Your world is safe.", true, cx),
                    Err(error) => servers.say(name, sentence(&error.to_string()), false, cx),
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
fn dev_lines(activity: &mut Activity, lines: &mut Vec<oreyard_ui::ConsoleLine>, now: i64) {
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
            activity.record(&event, now - ago);
        }
        lines.push(console_lines::classify(line));
    }
}

#[cfg(not(debug_assertions))]
fn dev_lines(_: &mut Activity, _: &mut Vec<oreyard_ui::ConsoleLine>, _: i64) {}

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
fn read_files(oreyard: &Oreyard, entry: &mut ServerEntry) {
    let name = entry.server.name.clone();
    entry.friends = oreyard.friends(&name).unwrap_or_default();
    entry.whitelist_on = oreyard.whitelist_on(&name);
    entry.backups = oreyard.backups(&name).unwrap_or_default();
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
        Err(error) => return send(Update::Failed(error)),
    };
    match oreyard.start_server(&server, &java) {
        Ok(process) => {
            send(Update::Started(process.console()));
            for event in process.events() {
                send(Update::Event(event));
            }
        }
        Err(error) => send(Update::Failed(error.to_string())),
    }
}

/// Uses a Java that's already there, or downloads the right one, reporting progress.
fn find_or_install_java(
    oreyard: &Oreyard,
    needed: u32,
    send: &impl Fn(Update),
) -> Result<Java, String> {
    if let Some(java) = oreyard.find_java(needed) {
        return Ok(java);
    }
    let major = java_to_install(needed);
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
}

/// A message from Oreyard itself in the console, in the warning colour.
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
