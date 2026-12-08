//! The servers the app knows about, and the ones it runs.
//!
//! This lives outside the window on purpose: closing the window doesn't touch a running
//! server, and a window opened again shows everything as it is.

use std::thread;

use async_channel::Sender;
use gpui::{AppContext, Context, Entity};
use oreyard_core::{
    Catalog, Console as ServerConsole, Java, Oreyard, Server, ServerEvent, ServerState,
    java_to_install,
};
use oreyard_ui::{Console, Tone};

use crate::console_lines;

/// Console lines kept per server.
const MAX_LINES: usize = 5_000;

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

/// One server and what the app knows about it.
pub struct ServerEntry {
    pub server: Server,
    pub status: Status,
    /// Types commands into the server, while the app runs it.
    console: Option<ServerConsole>,
    /// Everything the server printed, for the console screen.
    pub output: Entity<Console>,
}

impl ServerEntry {
    /// Is the app running (or about to run) this server?
    pub fn is_ours(&self) -> bool {
        self.console.is_some() || matches!(self.status, Status::Preparing(_))
    }

    pub fn can_start(&self) -> bool {
        !self.is_ours() && !matches!(self.status, Status::RunningElsewhere { .. })
    }

    pub fn can_stop(&self) -> bool {
        self.console.is_some() && !matches!(self.status, Status::Live(ServerState::Stopping))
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
}

/// What a server's background thread tells the app.
enum Update {
    Preparing(String),
    Started(ServerConsole),
    Event(ServerEvent),
    Failed(String),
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
        };
        servers.refresh(cx);
        servers
    }

    /// Reads the list of servers again: some may have been made, deleted, started or stopped
    /// from a terminal meanwhile. Servers the app runs keep their state.
    pub fn refresh(&mut self, cx: &mut Context<Servers>) {
        let Some(oreyard) = &self.oreyard else {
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
                    server,
                    status: Status::Stopped,
                    console: None,
                    output: cx.new(|_cx| {
                        Console::new(MAX_LINES)
                            .placeholder("Start the server and everything it says shows up here.")
                    }),
                },
            };
            if !entry.is_ours() {
                if let Some(pid) = oreyard.running_pid(&entry.server.name) {
                    entry.status = Status::RunningElsewhere { pid };
                } else if matches!(entry.status, Status::RunningElsewhere { .. }) {
                    entry.status = Status::Stopped;
                }
            }
            self.entries.push(entry);
        }
        cx.notify();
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
        let Some(entry) = self.entries.iter_mut().find(|e| e.server.name == name) else {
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
        let entry = self.entries.iter().find(|e| e.server.name == name);
        if let Some(console) = entry.and_then(|entry| entry.console.as_ref()) {
            // An error means it's already ending, which is what we want anyway.
            let _ = console.stop();
        }
    }

    pub fn entry(&self, name: &str) -> Option<&ServerEntry> {
        self.entries.iter().find(|entry| entry.server.name == name)
    }

    /// Types a command into a running server and shows it in its console. A typed `stop`
    /// goes through the safe stop.
    pub fn send(&mut self, name: &str, command: &str, cx: &mut Context<Servers>) {
        let command = command.trim();
        let Some(entry) = self.entries.iter().find(|e| e.server.name == name) else {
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

    /// The server's folder, to open in the file manager.
    pub fn server_dir(&self, name: &str) -> Option<std::path::PathBuf> {
        Some(self.oreyard.as_ref()?.server_dir(name))
    }

    /// The address friends on the same Wi-Fi type into Minecraft.
    pub fn lan_address(&self, name: &str) -> Option<String> {
        self.oreyard.as_ref()?.lan_address(name)
    }

    /// Can players without a bought account join?
    pub fn is_offline(&self, name: &str) -> bool {
        self.oreyard
            .as_ref()
            .is_some_and(|oreyard| oreyard.is_offline(name))
    }

    /// How many servers the app is running or starting.
    pub fn running(&self) -> usize {
        self.entries.iter().filter(|entry| entry.is_ours()).count()
    }

    /// Quits the app, but only after every server it runs has stopped and saved its world.
    pub fn quit(&mut self, cx: &mut Context<Servers>) {
        self.quitting = true;
        for console in self.entries.iter().filter_map(|e| e.console.as_ref()) {
            let _ = console.stop();
        }
        if self.running() == 0 {
            cx.quit();
        }
        cx.notify();
    }

    fn apply(&mut self, name: &str, updates: Vec<Update>, cx: &mut Context<Servers>) {
        let quitting = self.quitting;
        let Some(entry) = self.entries.iter_mut().find(|e| e.server.name == name) else {
            return;
        };
        let mut lines = Vec::new();
        for update in updates {
            match update {
                Update::Preparing(message) => entry.status = Status::Preparing(message),
                Update::Started(console) => {
                    // Quit was asked for while it was getting ready: stop it right away.
                    if quitting {
                        let _ = console.stop();
                    }
                    entry.console = Some(console);
                }
                Update::Event(ServerEvent::Line(line)) => {
                    lines.push(console_lines::classify(&line))
                }
                Update::Event(ServerEvent::State(state)) => {
                    entry.status = Status::Live(state);
                    if state.is_over() {
                        entry.console = None;
                    }
                    // Say how it ended in plain words, at the bottom where the eye already is.
                    match state {
                        ServerState::Stopped => {
                            lines.push(oreyard_line("Stopped. Your world is saved.", Tone::Good))
                        }
                        ServerState::Crashed { .. } => lines.push(oreyard_line(
                            "The server stopped on its own. The lines above usually say why.",
                            Tone::Bad,
                        )),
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
        if !lines.is_empty() {
            entry
                .output
                .update(cx, |output, cx| output.push_lines(lines, cx));
        }
        if self.quitting && self.running() == 0 {
            cx.quit();
        }
        cx.notify();
    }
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
