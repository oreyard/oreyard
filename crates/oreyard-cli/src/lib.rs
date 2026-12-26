//! The `oreyard` command: a thin layer over `oreyard-core`.
//!
//! There is no separate program for it: the Oreyard app is the command too. Started with words
//! after its name (`oreyard list`, `oreyard --help`), the app hands them to [`run`] and ends,
//! without opening a window.

use std::ffi::OsString;
use std::io::{self, IsTerminal};
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use anyhow::{Result, anyhow, bail};
use clap::{Parser, Subcommand, ValueEnum};
use dialoguer::{Confirm, Input, Select};
use indicatif::{ProgressBar, ProgressStyle};
use oreyard_core::{
    Addon, BackupKind, Catalog, Flavor, Java, JavaSource, ModChange, Modrinth, NewServerOptions,
    Oreyard, PACK_EXTENSION, PlayerEvent, Server, ServerEvent, ServerKind, ServerState, Shelf,
    player_event,
};

/// Prints a line, like `println!`, but never crashes when nobody reads the output any more.
///
/// In `oreyard list | head -1`, `head` closes the pipe after one line, and the next `println!`
/// would panic with "Broken pipe". Most Unix tools let the system end them at that point instead,
/// but that would be dangerous here: `oreyard run` must stay alive to stop its server safely. So
/// output that can't be written is simply dropped.
macro_rules! out {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout(), $($arg)*);
    }};
}

// `bin_name`: help and errors say `oreyard`, whatever the program file is called
// (`oreyard-desktop`, `Oreyard.exe` or an AppImage). The `///` line below is the help's first line.

/// Create, run and manage Minecraft servers.
#[derive(Parser)]
#[command(name = "oreyard", bin_name = "oreyard", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

/// Each variant is one subcommand: `List` becomes `oreyard list`.
#[derive(Subcommand)]
enum Command {
    /// Show all servers
    List,

    /// Create a new server. Asks for anything not given as an option
    New {
        /// The server's name: lowercase letters, digits, - and _
        name: String,

        /// Server type
        #[arg(long = "type", value_enum)]
        kind: Option<KindArg>,

        /// Minecraft version, e.g. 26.3 (default: the latest release)
        #[arg(long)]
        version: Option<String>,

        /// Memory for the server, in megabytes
        #[arg(long, default_value_t = 2048, value_parser = clap::value_parser!(u32).range(512..))]
        memory: u32,

        /// Accept Mojang's EULA (https://aka.ms/MinecraftEULA) without being asked
        #[arg(long)]
        accept_eula: bool,

        /// Offline mode: players without a bought Minecraft account can join. Turns the
        /// whitelist on, because nobody's name is checked
        #[arg(long)]
        offline: bool,
    },

    /// Run a server with its live console. Type server commands; Ctrl+C stops it safely
    Run {
        /// The server's name
        name: String,
    },

    /// Pack a server's world into a dated backup. The server must be stopped
    Backup {
        /// The server's name
        name: String,
    },

    /// Put a backup back. Without <BACKUP>, lists the server's backups
    Restore {
        /// The server's name
        name: String,

        /// The backup's file name, or just its date part, e.g. 2026-12-08_19-30-05
        backup: Option<String>,

        /// Don't ask before replacing the world (it is still backed up first)
        #[arg(long, short)]
        yes: bool,
    },

    /// Delete a server and its world. Its backups are kept unless you say otherwise
    Delete {
        /// The server's name
        name: String,

        /// Delete the server's backups too
        #[arg(long)]
        with_backups: bool,

        /// Don't ask; backups are kept unless --with-backups is given
        #[arg(long, short)]
        yes: bool,
    },

    /// Fabric mods, Paper plugins, data packs, resource packs and shaders from Modrinth: list, search, add, remove, update,
    /// pick a shader
    Mods {
        #[command(subcommand)]
        action: ModsCommand,
    },
}

/// `oreyard mods <action>`. Changes need the server to be stopped; they count from its next start.
#[derive(Subcommand)]
enum ModsCommand {
    /// Show the mods (or plugins, or data packs) Oreyard put in a server
    List {
        /// The server's name
        name: String,

        /// Data packs instead (any type of server; into the world's datapacks folder)
        #[arg(long)]
        datapack: bool,
    },

    /// Search Modrinth for Fabric mods (or Paper plugins) for the server's Minecraft version
    Search {
        /// The server's name
        name: String,

        /// What to look for (nothing: the most downloaded)
        query: Vec<String>,

        /// Data packs instead (any type of server; into the world's datapacks folder)
        #[arg(long)]
        datapack: bool,
    },

    /// Add a mod, with the mods it needs. The world is backed up first
    Add {
        /// The server's name
        name: String,

        /// The mod's name on Modrinth, as `oreyard mods search` shows it, e.g. sodium
        r#mod: String,

        /// Data packs instead (any type of server; into the world's datapacks folder)
        #[arg(long)]
        datapack: bool,
    },

    /// Remove a mod, and the mods that were only there for it
    Remove {
        /// The server's name
        name: String,

        /// The mod's name on Modrinth, as `oreyard mods list` shows it
        r#mod: String,

        /// Data packs instead (any type of server; into the world's datapacks folder)
        #[arg(long)]
        datapack: bool,
    },

    /// Update every mod that has a newer version
    Update {
        /// The server's name
        name: String,

        /// Data packs instead (any type of server; into the world's datapacks folder)
        #[arg(long)]
        datapack: bool,
    },

    /// Search Modrinth for shaders (for Iris) for the server's Minecraft version
    Shaders {
        /// The server's name
        name: String,

        /// What to look for (nothing: the most downloaded)
        query: Vec<String>,
    },

    /// Show, pick or remove the world's shader. It runs only in players' Minecraft (through
    /// Iris), so it goes in the friends' pack, turned on; the server doesn't change. Any type
    /// of server can have one
    Shader {
        /// The server's name
        name: String,

        /// The shader's name on Modrinth, as `oreyard mods shaders` shows it
        shader: Option<String>,

        /// Take the shader away
        #[arg(long, conflicts_with = "shader")]
        remove: bool,
    },

    /// Search Modrinth for resource packs for the server's Minecraft version
    Resourcepacks {
        /// The server's name
        name: String,

        /// What to look for (nothing: the most downloaded)
        query: Vec<String>,
    },

    /// Show, pick or remove the world's resource pack. Minecraft offers it to players when they
    /// join and downloads it from Modrinth (set in server.properties)
    Resourcepack {
        /// The server's name
        name: String,

        /// The pack's name on Modrinth, as `oreyard mods resourcepacks` shows it
        pack: Option<String>,

        /// Stop offering it
        #[arg(long, conflicts_with = "pack")]
        remove: bool,
    },

    /// Save the friends' pack: a .mrpack file with the mods players need (and the shader), for
    /// the Modrinth App or Prism Launcher
    Pack {
        /// The server's name
        name: String,

        /// Where to save it (default: the server's name with .mrpack, in this folder)
        file: Option<std::path::PathBuf>,
    },
}

/// The `--type` values. Kept here so the core doesn't depend on clap.
#[derive(Clone, Copy, ValueEnum)]
enum KindArg {
    Paper,
    Vanilla,
    Fabric,
}

impl From<KindArg> for ServerKind {
    fn from(kind: KindArg) -> ServerKind {
        match kind {
            KindArg::Paper => ServerKind::Paper,
            KindArg::Vanilla => ServerKind::Vanilla,
            KindArg::Fabric => ServerKind::Fabric,
        }
    }
}

/// Runs the command `args` ask for, the program's own name first (as `std::env::args_os()`
/// gives them), and says how it went. Help, `--version` and wrong words print what they need
/// to and end the program, with exit code 0 or 2, like any command.
pub fn run<I, T>(args: I) -> ExitCode
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let cli = Cli::parse_from(args);

    let result = match cli.command {
        Command::List => list(),
        Command::New {
            name,
            kind,
            version,
            memory,
            accept_eula,
            offline,
        } => new(
            &name,
            kind.map(ServerKind::from),
            version,
            NewServerOptions {
                memory_mb: memory,
                offline,
            },
            accept_eula,
        ),
        Command::Run { name } => run_server(&name),
        Command::Backup { name } => backup(&name),
        Command::Restore { name, backup, yes } => restore(&name, backup.as_deref(), yes),
        Command::Delete {
            name,
            with_backups,
            yes,
        } => delete(&name, with_backups, yes),
        Command::Mods { action } => mods(action),
    };

    // Every command returns a `Result`. Errors end up here, once, as a message and exit code 1.
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn list() -> Result<()> {
    let oreyard = Oreyard::from_env()?;
    let servers = oreyard.list_servers()?;

    if servers.is_empty() {
        out!("No servers yet. Create one with `oreyard new <name>`.");
        out!("(Servers live in {})", oreyard.servers_dir().display());
    } else {
        print_table(&servers);
    }

    // Backups outlive `oreyard delete` on purpose; say they're there, so they aren't forgotten.
    let kept = oreyard.kept_backups()?;
    if !kept.is_empty() {
        out!();
        out!("Kept backups of deleted servers:");
        for (name, count) in &kept {
            out!("  {name}: {count} backup(s)  (delete with `oreyard delete {name}`)");
        }
    }
    Ok(())
}

fn new(
    name: &str,
    kind: Option<ServerKind>,
    version: Option<String>,
    mut options: NewServerOptions,
    accept_eula: bool,
) -> Result<()> {
    let oreyard = Oreyard::from_env()?;
    // Check the name first, so nobody answers questions for a name that can't be used.
    oreyard.check_new_name(name)?;

    // Questions need a terminal. In a script, options replace them; check that before any
    // downloading starts. A missing version needs no question: it means the latest release.
    let interactive = std::io::stdin().is_terminal();
    if !interactive {
        if kind.is_none() {
            bail!(
                "no terminal to ask for the server type in: pass --type paper, --type vanilla or --type fabric"
            );
        }
        if !accept_eula {
            bail!(
                "no terminal to ask about Mojang's EULA (https://aka.ms/MinecraftEULA) in: \
                 pass --accept-eula to accept it"
            );
        }
    }
    let catalog = Catalog::new();

    let kind = match kind {
        Some(kind) => kind,
        None => ask_kind()?,
    };

    let version = match version {
        Some(version) => version,
        None => {
            let latest = with_spinner("Looking up the latest version", || {
                catalog.latest_version(kind)
            })?;
            if interactive {
                ask_version(&latest)?
            } else {
                latest
            }
        }
    };

    // Look the version up before the EULA question, so a typo is caught straight away.
    let jar = with_spinner(&format!("Finding {kind} {version}"), || {
        catalog.find_jar(kind, &version)
    })?;

    // Without --offline, ask in a terminal; in a script, no means no.
    if !options.offline && interactive {
        options.offline = ask_offline()?;
    }

    if !accept_eula && !ask_eula()? {
        bail!("Mojang's EULA was not accepted, so no server was created");
    }

    let bar = download_bar(jar.download_size(), &format!("{kind} {version}"))?;
    let server = oreyard.create_server(name, &jar, &options, &catalog, |bytes| {
        bar.set_position(bytes)
    });
    bar.finish_and_clear();
    let server = server?;

    out!(
        "Created \"{}\": {} {}, {} MB of memory, needs Java {}.",
        server.name,
        server.config.kind,
        server.config.version,
        server.config.memory_mb,
        server.config.java
    );
    out!("Folder: {}", oreyard.server_dir(name).display());
    if options.offline {
        out!(
            "Offline mode is on, with the whitelist. Once it runs, let each player in by typing \
             `whitelist add <their name>` in its console."
        );
    }

    // The server is there either way; a Java problem gets reported, and `run` retries it.
    let needed = server.config.java;
    let java = ensure_java(&oreyard, &catalog, needed).map_err(|error| {
        anyhow!("the server was created, but getting Java {needed} failed: {error}")
    })?;
    let from = match java.source {
        JavaSource::System => "already on this computer",
        JavaSource::Oreyard => "installed by Oreyard",
    };
    out!("Java {}: {} ({from})", java.major, java.path.display());
    Ok(())
}

fn run_server(name: &str) -> Result<()> {
    let oreyard = Oreyard::from_env()?;
    let server = oreyard.server(name)?;
    if let Some(pid) = oreyard.running_pid(name) {
        bail!(
            "\"{name}\" is already running or busy (process {pid}), probably in another terminal"
        );
    }
    let java = ensure_java(&oreyard, &Catalog::new(), server.config.java)?;

    out!(
        "Starting \"{name}\": {} {} with Java {}, {} MB of memory.",
        server.config.kind,
        server.config.version,
        java.major,
        server.config.memory_mb
    );
    warn_if_offline(&oreyard, name);
    out!("Type server commands here (e.g. `list`, `say hi`). Ctrl+C stops the server safely.");
    let process = oreyard.start_server(&server, &java)?;

    // Ctrl+C, closing the terminal and `kill` all land here, on a thread `ctrlc` runs for us.
    // Each one asks the core to stop the server, which types `stop` and so saves the world.
    // Pressing again sends `stop` again, which does no harm.
    let console = process.console();
    let server_name = name.to_string();
    let mut presses = 0;
    ctrlc::set_handler(move || {
        presses += 1;
        if presses == 1 {
            eprintln!("\nStopping \"{server_name}\" and saving the world...");
        } else {
            eprintln!(
                "Sent `stop` again to \"{server_name}\"; wait for the world to finish saving."
            );
        }
        if console.stop().is_err() {
            eprintln!("The server is no longer reading commands; it is already shutting down.");
        }
    })?;

    // A second thread passes each line typed on the keyboard to the server. A typed `stop`
    // goes through the core too, so it is sent again if the server was still starting.
    let console = process.console();
    thread::spawn(move || {
        for line in io::stdin().lines() {
            let Ok(line) = line else { break };
            let sent = if line.trim() == "stop" {
                console.stop()
            } else {
                console.send(&line)
            };
            if sent.is_err() {
                break;
            }
        }
    });

    // The main thread prints what the server says until it has ended.
    let mut end = ServerState::Crashed { code: None };
    // Whether anyone joined: the backup after stopping is only made then (by default).
    let mut someone_played = false;
    for event in process.events() {
        match event {
            ServerEvent::Line(line) => {
                if let Some(PlayerEvent::Joined(_)) = player_event(&line) {
                    someone_played = true;
                }
                out!("{line}")
            }
            ServerEvent::State(state) => end = state,
        }
    }
    match end {
        ServerState::Stopped => {
            out!("\"{name}\" stopped.");
            // A backup when the server stops (if its rules want one), so a world can always go
            // back to how it was at the end of a session. Older ones are thinned out.
            let backup = with_spinner(&format!("Backing up \"{name}\""), || {
                oreyard.backup_after_stop(name, someone_played)
            });
            match backup {
                Ok(Some(backup)) => out!(
                    "Backed up: {} ({}).",
                    backup.file_name,
                    human_size(backup.size)
                ),
                Ok(None) if !someone_played => out!("Not backed up: nobody played."),
                Ok(None) => {}
                // The world itself is fine; only the copy failed. Say so, but don't fail the run.
                Err(error) => eprintln!("Couldn't back up \"{name}\" after stopping: {error}"),
            }
            Ok(())
        }
        ServerState::Crashed { code: Some(code) } => {
            bail!(
                "\"{name}\" ended on its own with an error (exit code {code}); see the lines above"
            )
        }
        _ => bail!("\"{name}\" ended on its own, without being stopped; see the lines above"),
    }
}

fn backup(name: &str) -> Result<()> {
    let oreyard = Oreyard::from_env()?;
    let backup = with_spinner(&format!("Backing up \"{name}\""), || oreyard.backup(name))?;
    out!(
        "Backed up \"{name}\": {} ({})",
        backup.file_name,
        human_size(backup.size)
    );
    out!("Folder: {}", oreyard.backups_dir(name).display());
    Ok(())
}

fn restore(name: &str, wanted: Option<&str>, yes: bool) -> Result<()> {
    let oreyard = Oreyard::from_env()?;
    oreyard.server(name)?;

    // No backup named: show which ones there are.
    let Some(wanted) = wanted else {
        let backups = oreyard.backups(name)?;
        if backups.is_empty() {
            out!("\"{name}\" has no backups yet. Make one with `oreyard backup {name}`.");
        } else {
            out!("Backups of \"{name}\", newest first:");
            for backup in &backups {
                let why = match backup.kind {
                    BackupKind::Manual => "made by hand",
                    BackupKind::AfterStop => "when it stopped",
                    BackupKind::BeforeRestore => "before a restore",
                    BackupKind::BeforeMods => "before mods changed",
                };
                out!(
                    "  {}  ({}, {why})",
                    backup.file_name,
                    human_size(backup.size)
                );
            }
            out!("Put one back with `oreyard restore {name} <backup>`.");
        }
        return Ok(());
    };

    // Check everything that can be checked before asking, so a "yes" isn't wasted.
    let backup = oreyard.find_backup(name, wanted)?;
    if let Some(pid) = oreyard.running_pid(name) {
        bail!("\"{name}\" is running or busy (process {pid}); stop it first");
    }
    if !yes {
        if !io::stdin().is_terminal() {
            bail!("no terminal to ask for confirmation in: pass --yes to restore without asking");
        }
        let confirmed = Confirm::new()
            .with_prompt(format!(
                "Replace the world of \"{name}\" with {}? The current world is backed up first",
                backup.file_name
            ))
            .default(false)
            .interact()
            .map_err(prompt_error)?;
        if !confirmed {
            bail!("nothing was restored");
        }
    }

    let restored = with_spinner(&format!("Restoring \"{name}\""), || {
        oreyard.restore(name, &backup.file_name)
    })?;
    if let Some(safety) = &restored.safety_backup {
        out!("Saved the world it replaced as {}.", safety.file_name);
    }
    out!("Restored \"{name}\" from {}.", restored.backup.file_name);
    Ok(())
}

fn delete(name: &str, with_backups: bool, yes: bool) -> Result<()> {
    let oreyard = Oreyard::from_env()?;
    let server = match oreyard.server(name) {
        Ok(server) => server,
        // The server is gone, but its backups may have been kept: those can be deleted too.
        Err(error @ oreyard_core::Error::NoSuchServer { .. }) => {
            return delete_kept_backups(&oreyard, name, with_backups, yes, error);
        }
        Err(error) => return Err(error.into()),
    };
    if let Some(pid) = oreyard.running_pid(name) {
        bail!("\"{name}\" is running or busy (process {pid}); stop it first");
    }
    let backup_count = oreyard.backups(name)?.len();

    let mut with_backups = with_backups;
    if !yes {
        if !io::stdin().is_terminal() {
            bail!("no terminal to ask for confirmation in: pass --yes to delete without asking");
        }
        let confirmed = Confirm::new()
            .with_prompt(format!(
                "Delete \"{name}\" ({} {}) and its world for good?",
                server.config.kind, server.config.version
            ))
            .default(false)
            .interact()
            .map_err(prompt_error)?;
        if !confirmed {
            bail!("nothing was deleted");
        }
        if backup_count > 0 && !with_backups {
            with_backups = Confirm::new()
                .with_prompt(format!("Also delete its {backup_count} backup(s)?"))
                .default(false)
                .interact()
                .map_err(prompt_error)?;
        }
    }

    let deleted = with_spinner(&format!("Deleting \"{name}\""), || {
        oreyard.delete_server(name, with_backups)
    })?;
    if with_backups {
        out!("Deleted \"{name}\" and its {deleted} backup(s).");
    } else if backup_count > 0 {
        out!("Deleted \"{name}\". Its {backup_count} backup(s) are kept in:");
        out!("  {}", oreyard.backups_dir(name).display());
        out!("Delete them later with `oreyard delete {name}`.");
    } else {
        out!("Deleted \"{name}\".");
    }
    Ok(())
}

/// `oreyard delete <name>` for a server that no longer exists but whose backups were kept.
fn delete_kept_backups(
    oreyard: &Oreyard,
    name: &str,
    with_backups: bool,
    yes: bool,
    no_such_server: oreyard_core::Error,
) -> Result<()> {
    let count = match oreyard.kept_backups()?.into_iter().find(|(n, _)| n == name) {
        Some((_, count)) => count,
        None => return Err(no_such_server.into()),
    };
    let interactive = io::stdin().is_terminal();

    // `--yes` alone keeps backups everywhere else, so it must not delete them here either.
    if !with_backups && (yes || !interactive) {
        bail!(
            "there is no server called \"{name}\" any more, only its {count} kept backup(s); \
             pass --with-backups to delete them"
        );
    }
    if !yes {
        if !interactive {
            bail!("no terminal to ask for confirmation in: pass --yes to delete without asking");
        }
        let confirmed = Confirm::new()
            .with_prompt(format!(
                "There is no server called \"{name}\" any more, only its {count} kept backup(s). \
                 Delete them for good?"
            ))
            .default(false)
            .interact()
            .map_err(prompt_error)?;
        if !confirmed {
            bail!("nothing was deleted");
        }
    }

    let deleted = oreyard.delete_kept_backups(name)?;
    out!("Deleted the {deleted} kept backup(s) of \"{name}\".");
    Ok(())
}

/// Sizes as people read them: "812 KB", "61.8 MB", "1.2 GB".
fn human_size(bytes: u64) -> String {
    const KB: f64 = 1000.0;
    let bytes = bytes as f64;
    if bytes < KB * KB {
        format!("{:.0} KB", (bytes / KB).ceil())
    } else if bytes < KB * KB * KB {
        format!("{:.1} MB", bytes / (KB * KB))
    } else {
        format!("{:.1} GB", bytes / (KB * KB * KB))
    }
}

/// Finds a Java that can run a server needing Java `needed`, downloading one if there's no
/// safe one on this computer.
fn ensure_java(oreyard: &Oreyard, catalog: &Catalog, needed: u32) -> Result<Java> {
    let looking = spinner(&format!("Looking for Java {needed}"));
    let java = oreyard.java_for(needed, |major| {
        looking.finish_and_clear();
        let download = with_spinner(&format!("Finding Java {major}"), || {
            catalog.find_java(major)
        })?;
        let bar = download_bar(download.size, &format!("Java {major}"))?;
        let java = oreyard.install_java(&download, catalog, |bytes| {
            bar.set_position(bytes);
            if bytes == download.size {
                bar.set_message(format!("Java {major}, unpacking"));
            }
        });
        bar.finish_and_clear();
        Ok(java?)
    });
    looking.finish_and_clear();
    java
}

fn mods(action: ModsCommand) -> Result<()> {
    let oreyard = Oreyard::from_env()?;
    let modrinth = Modrinth::new();
    match action {
        ModsCommand::List { name, datapack } => {
            let mods = oreyard.list_of(&name, shelf(datapack))?;
            let what = match datapack {
                true => "data packs",
                false => what_it_takes(&oreyard, &name)?,
            };
            if mods.is_empty() {
                let flag = if datapack { " --datapack" } else { "" };
                out!(
                    "\"{name}\" has no {what} from Oreyard yet. Find some with `oreyard mods search {name}{flag}`."
                );
                return Ok(());
            }
            out!("{} in \"{name}\":", capitalized(what));
            for addon in &mods {
                out!("  {}", describe_mod(addon));
            }
        }
        ModsCommand::Search {
            name,
            query,
            datapack,
        } => {
            let config = oreyard.server(&name)?.config;
            let version = config.version;
            let query = query.join(" ");
            let plugins = Flavor::of(config.kind) == Some(Flavor::Plugins);
            let what = match (datapack, plugins) {
                (true, _) => "data packs",
                (false, true) => "Paper plugins",
                (false, false) => "Fabric mods",
            };
            let page = with_spinner("Searching Modrinth", || match (datapack, plugins) {
                (true, _) => modrinth.search_datapacks(&query, &version, 0),
                (false, true) => modrinth.search_plugins(&query, &version, None, 0),
                (false, false) => modrinth.search(&query, &version, None, 0),
            })?;
            if page.found.is_empty() {
                out!("No {what} for Minecraft {version} match \"{query}\".");
                return Ok(());
            }
            out!(
                "{} of {} {what} for Minecraft {version}:",
                page.found.len(),
                page.total
            );
            for found in &page.found {
                out!(
                    "  {}  ({}, {} downloads)",
                    found.slug,
                    found.title,
                    human_count(found.downloads)
                );
                if !found.description.is_empty() {
                    out!("      {}", found.description);
                }
            }
            let flag = if datapack { " --datapack" } else { "" };
            out!("Add one with `oreyard mods add {name} <name>{flag}`.");
        }
        ModsCommand::Add {
            name,
            r#mod,
            datapack,
        } => {
            let change = change_mods(&r#mod, |on_progress| {
                oreyard.add_to(&name, shelf(datapack), &r#mod, &modrinth, on_progress)
            })?;
            if change.added.is_empty() {
                out!("{} is in already.", r#mod);
            }
            report(&change);
        }
        ModsCommand::Remove {
            name,
            r#mod,
            datapack,
        } => {
            let change = oreyard.remove_from(&name, shelf(datapack), &r#mod)?;
            if change.removed.is_empty() {
                out!("{} isn't one of the ones Oreyard put in.", r#mod);
            }
            report(&change);
        }
        ModsCommand::Update { name, datapack } => {
            let updates = with_spinner("Looking for updates", || {
                oreyard.updates_in(&name, shelf(datapack), &modrinth)
            })?;
            if updates.is_empty() {
                out!("Everything is up to date.");
                return Ok(());
            }
            let projects: Vec<String> = updates.iter().map(|u| u.project_id.clone()).collect();
            let change = change_mods("the updates", |on_progress| {
                oreyard.update_in(&name, shelf(datapack), &projects, &modrinth, on_progress)
            })?;
            report(&change);
        }
        ModsCommand::Shaders { name, query } => {
            let version = oreyard.server(&name)?.config.version;
            let query = query.join(" ");
            let page = with_spinner("Searching Modrinth", || {
                modrinth.search_shaders(&query, &version, 0)
            })?;
            if page.found.is_empty() {
                out!("No shaders for Minecraft {version} match \"{query}\".");
                return Ok(());
            }
            out!(
                "{} of {} shaders for Minecraft {version}:",
                page.found.len(),
                page.total
            );
            for found in &page.found {
                out!(
                    "  {}  ({}, {} downloads)",
                    found.slug,
                    found.title,
                    human_count(found.downloads)
                );
                if !found.description.is_empty() {
                    out!("      {}", found.description);
                }
            }
            out!("Pick one with `oreyard mods shader {name} <name>`.");
        }
        ModsCommand::Shader {
            name,
            shader: None,
            remove: false,
        } => match oreyard.shader(&name)? {
            Some(shader) => out!(
                "\"{name}\" has the shader {} ({}), with {}.",
                shader.pack.title,
                shader.pack.version_number,
                shader
                    .with
                    .iter()
                    .map(|a| a.title.as_str())
                    .collect::<Vec<_>>()
                    .join(" and ")
            ),
            None => out!("\"{name}\" has no shader. Find one with `oreyard mods shaders {name}`."),
        },
        ModsCommand::Shader {
            name, remove: true, ..
        } => match oreyard.remove_shader(&name)? {
            Some(shader) => out!("{} is out of the friends' pack.", shader.pack.title),
            None => out!("\"{name}\" has no shader."),
        },
        ModsCommand::Shader {
            name,
            shader: Some(project),
            ..
        } => {
            let shader = with_spinner("Asking Modrinth", || {
                oreyard.set_shader(&name, &project, &modrinth)
            })?;
            out!(
                "{} ({}) is the world's shader. It goes in the friends' pack with {}, turned on.",
                shader.pack.title,
                shader.pack.version_number,
                shader
                    .with
                    .iter()
                    .map(|a| a.title.as_str())
                    .collect::<Vec<_>>()
                    .join(" and ")
            );
        }
        ModsCommand::Resourcepacks { name, query } => {
            let version = oreyard.server(&name)?.config.version;
            let query = query.join(" ");
            let page = with_spinner("Searching Modrinth", || {
                modrinth.search_resource_packs(&query, &version, 0)
            })?;
            if page.found.is_empty() {
                out!("No resource packs for Minecraft {version} match \"{query}\".");
                return Ok(());
            }
            out!(
                "{} of {} resource packs for Minecraft {version}:",
                page.found.len(),
                page.total
            );
            for found in &page.found {
                out!(
                    "  {}  ({}, {} downloads)",
                    found.slug,
                    found.title,
                    human_count(found.downloads)
                );
                if !found.description.is_empty() {
                    out!("      {}", found.description);
                }
            }
            out!("Pick one with `oreyard mods resourcepack {name} <name>`.");
        }
        ModsCommand::Resourcepack {
            name,
            pack: None,
            remove: false,
        } => match oreyard.resource_pack(&name)? {
            Some(pack) => out!(
                "\"{name}\" offers the resource pack {} ({}).",
                pack.pack.title,
                pack.pack.version_number
            ),
            None => out!(
                "\"{name}\" has no resource pack from Oreyard. Find one with `oreyard mods resourcepacks {name}`."
            ),
        },
        ModsCommand::Resourcepack {
            name, remove: true, ..
        } => match oreyard.remove_resource_pack(&name)? {
            Some(pack) => out!(
                "{} is no longer offered. It counts from the server's next start.",
                pack.pack.title
            ),
            None => out!("\"{name}\" has no resource pack from Oreyard."),
        },
        ModsCommand::Resourcepack {
            name,
            pack: Some(project),
            ..
        } => {
            let pack = with_spinner("Asking Modrinth", || {
                oreyard.set_resource_pack(&name, &project, &modrinth)
            })?;
            out!(
                "{} ({}) is offered to players when they join, from the server's next start.",
                pack.pack.title,
                pack.pack.version_number
            );
        }
        ModsCommand::Pack { name, file } => {
            let file = file.unwrap_or_else(|| format!("{name}.{PACK_EXTENSION}").into());
            let pack = with_spinner("Making the friends' pack", || {
                oreyard.save_friends_pack(&name, &modrinth, &file)
            })?;
            let friends = oreyard.for_friends(&name)?;
            let what = match &pack.shader {
                Some(shader) => format!("{} mods and the shader {shader}", pack.mods),
                None => format!("{} mods", pack.mods),
            };
            out!("Saved {} ({what}).", file.display());
            out!(
                "Friends open it in the Modrinth App or Prism Launcher. It brings Minecraft {}, Fabric {} and the rest.",
                friends.game,
                friends.loader
            );
        }
    }
    Ok(())
}

fn shelf(datapack: bool) -> Shelf {
    if datapack {
        Shelf::DataPacks
    } else {
        Shelf::Mods
    }
}

/// "plugins" for a Paper server, "mods" otherwise.
fn what_it_takes(oreyard: &Oreyard, name: &str) -> Result<&'static str> {
    Ok(match Flavor::of(oreyard.server(name)?.config.kind) {
        Some(Flavor::Plugins) => "plugins",
        _ => "mods",
    })
}

fn capitalized(word: &str) -> String {
    let mut letters = word.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

/// Runs a change that downloads, with a progress bar once the download starts.
fn change_mods(
    label: &str,
    work: impl FnOnce(&mut dyn FnMut(u64, u64)) -> oreyard_core::Result<ModChange>,
) -> Result<ModChange> {
    let spinner = spinner("Asking Modrinth");
    let mut bar: Option<ProgressBar> = None;
    let mut on_progress = |done: u64, total: u64| {
        let bar = bar.get_or_insert_with(|| {
            spinner.finish_and_clear();
            download_bar(total, label).unwrap_or_else(|_| ProgressBar::new(total))
        });
        bar.set_position(done);
    };
    let result = work(&mut on_progress);
    spinner.finish_and_clear();
    if let Some(bar) = bar {
        bar.finish_and_clear();
    }
    Ok(result?)
}

fn report(change: &ModChange) {
    if let Some(backup) = &change.backup {
        out!("Backed up the world first: {}", backup.file_name);
    }
    for addon in &change.added {
        out!("Added: {}", describe_mod(addon));
    }
    for addon in &change.updated {
        out!("Updated: {}", describe_mod(addon));
    }
    for addon in &change.removed {
        out!("Removed: {} ({})", addon.title, addon.slug);
    }
    if change != &ModChange::default() {
        out!("It counts from the server's next start.");
    }
}

fn describe_mod(addon: &Addon) -> String {
    let mut text = format!("{} {}  ({})", addon.title, addon.version_number, addon.slug);
    if !addon.picked {
        text.push_str(", needed by another mod");
    }
    if !addon.on_server() {
        text.push_str(", for players' Minecraft only");
    }
    text
}

/// 40154570 as "40.2M".
fn human_count(count: u64) -> String {
    match count {
        0..1_000 => count.to_string(),
        1_000..1_000_000 => format!("{:.1}k", count as f64 / 1e3),
        _ => format!("{:.1}M", count as f64 / 1e6),
    }
}

/// A progress bar for a download of `size` bytes.
fn download_bar(size: u64, label: &str) -> Result<ProgressBar> {
    let bar = ProgressBar::new(size);
    bar.set_style(
        ProgressStyle::with_template("Downloading {msg} [{bar:30}] {bytes}/{total_bytes} ({eta})")?
            .progress_chars("=> "),
    );
    bar.set_message(label.to_string());
    Ok(bar)
}

fn ask_kind() -> Result<ServerKind> {
    let choice = Select::new()
        .with_prompt("Server type")
        .items([
            "Paper   (faster, supports plugins)",
            "Vanilla (Mojang's own server)",
            "Fabric  (Mojang's server with mods)",
        ])
        .default(0)
        .interact()
        .map_err(prompt_error)?;
    Ok([ServerKind::Paper, ServerKind::Vanilla, ServerKind::Fabric][choice])
}

fn ask_version(latest: &str) -> Result<String> {
    Input::new()
        .with_prompt("Minecraft version")
        .default(latest.to_string())
        .interact_text()
        .map_err(prompt_error)
}

fn ask_offline() -> Result<bool> {
    Confirm::new()
        .with_prompt(
            "Let players without a bought Minecraft account join (offline mode, with a whitelist)?",
        )
        .default(false)
        .interact()
        .map_err(prompt_error)
}

/// In offline mode, the server can't check anyone's name, so say what protects it.
fn warn_if_offline(oreyard: &Oreyard, name: &str) {
    if oreyard.server_property(name, "online-mode").as_deref() != Some("false") {
        return;
    }
    out!("Offline mode: players don't need a bought account, but anyone can use any name.");
    if oreyard.server_property(name, "white-list").as_deref() == Some("true") {
        out!("Only whitelisted players can join. Add one with `whitelist add <name>`.");
    } else {
        out!(
            "WARNING: the whitelist is off, so anyone who can reach this server can join, even \
             under your name. Turn it on by typing `whitelist on`, then `whitelist add <name>`."
        );
    }
}

fn ask_eula() -> Result<bool> {
    out!("Minecraft servers may only run if you accept Mojang's EULA:");
    out!("  https://aka.ms/MinecraftEULA");
    Confirm::new()
        .with_prompt("Do you accept it?")
        .default(false)
        .interact()
        .map_err(prompt_error)
}

fn prompt_error(error: dialoguer::Error) -> anyhow::Error {
    anyhow!("could not read your answer: {error}")
}

/// Shows a spinner with `message` while `work` runs.
fn with_spinner<T>(
    message: &str,
    work: impl FnOnce() -> oreyard_core::Result<T>,
) -> oreyard_core::Result<T> {
    let spinner = spinner(message);
    let result = work();
    spinner.finish_and_clear();
    result
}

fn spinner(message: &str) -> ProgressBar {
    let spinner = ProgressBar::new_spinner();
    spinner.set_message(format!("{message}..."));
    spinner.enable_steady_tick(Duration::from_millis(100));
    spinner
}

/// Prints servers as a table whose columns fit the longest value.
fn print_table(servers: &[Server]) {
    let name_width = column_width("NAME", servers.iter().map(|s| s.name.len()));
    let version_width = column_width("VERSION", servers.iter().map(|s| s.config.version.len()));
    let kind_width = "VANILLA".len();

    out!(
        "{:<name_width$}  {:<kind_width$}  {:<version_width$}  STATUS",
        "NAME",
        "TYPE",
        "VERSION"
    );
    for server in servers {
        let status = if server.running { "running" } else { "stopped" };
        out!(
            "{:<name_width$}  {:<kind_width$}  {:<version_width$}  {status}",
            server.name,
            server.config.kind,
            server.config.version
        );
    }
}

/// The width of a column: its longest value, but never narrower than its heading.
fn column_width(heading: &str, lengths: impl Iterator<Item = usize>) -> usize {
    lengths.max().unwrap_or(0).max(heading.len())
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    #[test]
    fn the_commands_are_well_formed() {
        Cli::command().debug_assert();
    }

    #[test]
    fn help_names_the_command_oreyard_whatever_the_file_is_called() {
        let error = Cli::try_parse_from(["/opt/Oreyard-0.2.0-x86_64.AppImage", "--help"])
            .err()
            .unwrap();
        assert_eq!(error.kind(), clap::error::ErrorKind::DisplayHelp);
        let help = error.to_string();
        assert!(help.contains("Usage: oreyard <COMMAND>"), "{help}");
        assert!(!help.contains("AppImage"), "{help}");
    }

    #[test]
    fn words_become_commands() {
        let cli =
            Cli::try_parse_from(["Oreyard.exe", "mods", "add", "survival", "sodium"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Mods {
                action: ModsCommand::Add { name, r#mod, datapack: false }
            } if name == "survival" && r#mod == "sodium"
        ));
    }
}
