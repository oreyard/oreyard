<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/oreyard/oreyard/main/docs/oreyard-logo-dark-bg.svg">
    <img src="https://raw.githubusercontent.com/oreyard/oreyard/main/docs/oreyard-logo-light-bg.svg" alt="Oreyard" width="320">
  </picture>
</p>

<p align="center">Create, run and back up Minecraft servers from your terminal.</p>

<p align="center">
  <a href="https://oreyard.suraniharsh.com/github"><b>Website</b></a> ·
  <a href="https://github.com/oreyard/oreyard/releases/latest"><b>Download</b></a> ·
  <a href="https://discord.gg/vnRXtwZqG2"><b>Discord</b></a>
</p>

Oreyard sets up a Paper, Vanilla or Fabric server with one command: it downloads the server, checks
it, and gets the right Java for it, so you never install Java by hand. Then it runs the server with
its live console and stops it safely, backs up and restores your worlds, and puts in mods, plugins,
data packs and shaders from Modrinth.

This folder is the `oreyard` command, written in Rust. It comes with the
[Oreyard](https://github.com/oreyard/oreyard) app: it's the same program, which does what the words
after its name say in the terminal instead of opening a window. It is part of the Oreyard
repository, next to the app and to Oreyard Core
([`crates/oreyard-core`](https://github.com/oreyard/oreyard/tree/main/crates/oreyard-core)), the part
that does the work for both. Until 0.1.9 the core and the command had their own repository,
`oreyard/oreyard-core`, where the command's own downloads for those versions still are.

> **Status: early.** For Linux and Windows, Java Edition only (Paper, Vanilla and Fabric).

## Install

Install [Oreyard](https://github.com/oreyard/oreyard/releases/latest): the command comes with it,
with nothing else to download.

- **Windows:** the installer adds it. Open a new Command Prompt or PowerShell after installing (one
  that was already open doesn't know it yet) and type `oreyard --help`. (`oreyard` on its own
  opens the app.)
- **Linux:** it appears in `~/.local/bin` once you've opened the AppImage. That folder has to be on
  your `PATH`: `command -v oreyard` shows where the command is, and shows nothing if your terminal
  can't find it. Then sign out and back in (many Linux systems add the folder at sign-in), or add
  `export PATH="$HOME/.local/bin:$PATH"` to your `~/.bashrc`. If `~/.local/bin/oreyard` is already a
  file of your own (like the separate `oreyard` download of 0.1.9 and before), Oreyard leaves it
  alone: delete it to use the app's. If `command -v oreyard` shows a place other than
  `~/.local/bin`, an older `oreyard` is found first: one built with `cargo install` lives in
  `~/.cargo/bin`, and `cargo uninstall oreyard` removes it.

On a Linux PC without a screen, where the app can't open, make the link yourself:

```sh
chmod +x Oreyard-<version>-x86_64.AppImage
mkdir -p ~/.local/bin
ln -s "$PWD/Oreyard-<version>-x86_64.AppImage" ~/.local/bin/oreyard
```

The AppImage needs two small libraries a desktop always has, which a server may not: on Debian or
Ubuntu, `sudo apt install libxcb1 libxkbcommon-x11-0`; on Fedora, `sudo dnf install libxcb
libxkbcommon-x11`. Without FUSE, set `APPIMAGE_EXTRACT_AND_RUN=1` first. It needs a Linux from 2022
or newer (glibc 2.35, like Ubuntu 22.04 or Debian 12), and doesn't run on Alpine. On older systems,
the separate `oreyard` command of 0.1.9 and before still works: it's on
[oreyard-core's releases](https://github.com/oreyard/oreyard-core/releases).

To build it yourself instead, you need [Rust](https://rustup.rs) and the libraries listed in
[the app's README](https://github.com/oreyard/oreyard#build-it-yourself):

```sh
git clone https://github.com/oreyard/oreyard.git
cd oreyard
cargo build --release -p oreyard-desktop
```

`target/release/oreyard-desktop` is then the app, and the command when you give it words:
`target/release/oreyard-desktop list`.

## Use

```sh
oreyard new survival          # asks for the type, the version and Mojang's EULA, then sets it up
oreyard list                  # all servers, and whether each is running
oreyard run survival          # starts it with its live console; Ctrl+C stops it safely
oreyard backup survival       # packs the world into a dated backup
oreyard restore survival      # lists the backups
oreyard restore survival 2026-12-08_19-30-05   # puts one back
oreyard delete survival       # deletes the server; asks whether to keep its backups
```

`oreyard delete` keeps a server's backups unless you say otherwise; `oreyard list` shows them, and
running `oreyard delete <name>` again removes them.

Run `oreyard help` or `oreyard <command> --help` for every option.

**Joining your server:** in Minecraft (the same version as the server), add a server with the address
`localhost`. Others on your network use your computer's local IP address instead.

### Creating servers

`oreyard new` asks for anything you don't give as an option:

```sh
oreyard new survival --type paper --version 26.3 --memory 4096 --accept-eula
```

- `--type paper`, `--type vanilla` or `--type fabric`. Paper is faster and supports plugins; Fabric is
  Mojang's server with Fabric Loader, for mods.
- `--version` defaults to the latest full release.
- `--memory` is in megabytes (default 2048).
- `--accept-eula` accepts [Mojang's EULA](https://aka.ms/MinecraftEULA), which every Minecraft server
  needs.
- `--offline` lets players without a bought Minecraft account join (see below).

Downloads are checked against the checksums Mojang, PaperMC, Fabric and Modrinth publish.

### Running servers

`oreyard run` shows the server's console: type commands like `list`, `say hello` or `op <name>`.
**Ctrl+C** (or closing the terminal) types `stop` for you, so the world is always saved; the server
is never killed. While a server runs, starting it again, backing it up, restoring or deleting it is
refused.

### Backups

Backups hold the world folders and are stored as `.tar.zst` files. Restoring needs the server stopped;
it backs up the current world first, so a restore can always be undone.

When a server stops, Oreyard also backs it up by itself. Each server's `oreyard.toml` decides when
and for how long:

```toml
[backups]
after_stop = "if-played"   # "if-played" (default), "always" or "never"
keep_for = "two-weeks"     # "week", "two-weeks" (default) or "month"
```

Older automatic backups are thinned out: the three newest and everything from the last two days
stay, then the last one of each day until `keep_for` runs out. Backups you make yourself are never
removed.

### Mods

Fabric servers (`--type fabric`) take mods from [Modrinth](https://modrinth.com), by the mod's
name there:

```sh
oreyard mods search survival biomes        # Fabric mods for the server's Minecraft version
oreyard mods add survival biomes-o-plenty  # with the mods it needs, and Fabric API
oreyard mods list survival
oreyard mods update survival
oreyard mods remove survival biomes-o-plenty   # and what was only there for it
```

The server must be stopped; changes count from its next start. Every file is checked against
Modrinth's SHA-512 before it goes in `mods/`, and the world is backed up first (unless the newest
backup already holds it as it is). Oreyard takes the newest release or beta made for the server's
Minecraft version. What it put in is listed in the server's `oreyard-addons.json`; mods you put in
`mods/` yourself are left alone. Mods that only run in players' Minecraft (like Sodium) are listed but
not put in the server.

Players need most mods in their own Minecraft too. `oreyard mods pack survival` saves
`survival.mrpack`, a small file that lists the server's Minecraft version, its Fabric version and
every mod that runs in players' Minecraft. Friends open it in the
[Modrinth App](https://modrinth.com/app) or [Prism Launcher](https://prismlauncher.org), which
download it all from Modrinth.

Paper servers take plugins the same way: `oreyard mods search survival` finds Paper (and Spigot and
Bukkit) plugins for its Minecraft version, and `oreyard mods add survival luckperms` puts one in
`plugins/` with the plugins it needs. Friends need nothing for them, so search leaves out plugins that
need a mod in players' Minecraft.

Data packs work in any server: `oreyard mods add survival terralith --datapack` puts one in the world's
`datapacks` folder (`list`, `search`, `remove` and `update` take `--datapack` too). A server can also
offer players a resource pack: `oreyard mods resourcepack survival low-on-fire` sets it in
`server.properties` with its SHA-1, and Minecraft downloads it from Modrinth when a player joins (they can
say no). Both count from the server's next start.

A world can also have a shader, which changes how it looks in players' Minecraft (light, shadows,
water). `oreyard mods shaders survival` finds them, `oreyard mods shader survival
complementary-reimagined` picks one. The server doesn't change: the shader goes in the friends' pack
with [Iris](https://modrinth.com/mod/iris) and Sodium, turned on. Any type of server can have one,
Vanilla and Paper too, since they let in players whose Minecraft runs Fabric.

### Offline mode

`oreyard new <name> --offline` sets `online-mode=false`, so players without a bought Minecraft
account can join. The server can then no longer check anyone's name, so anyone could join under
anyone's name, including yours. Oreyard therefore always turns the **whitelist** on with it. Let each
player in from the server console:

```
whitelist add <name>
```

## Where things live

```
~/.local/share/oreyard/
├── servers/<name>/   the server's files, plus oreyard.toml (type, version, memory, Java)
│                     and oreyard-addons.json (the mods Oreyard put in)
├── backups/<name>/   dated backups
├── java/<version>/   Java that Oreyard downloaded itself
├── faces/            players' faces, for the app
├── playit/           the app's playit.gg key and addresses
├── profile.toml      the app's settings (your Minecraft name, theme, notifications, sharing numbers)
└── stats.json        the anonymous numbers the app has sent
```

On Windows, the folder is `%LOCALAPPDATA%\oreyard`. The `oreyard` command itself sends nothing.

Set `OREYARD_HOME` to use another folder, e.g. to try things out:

```sh
OREYARD_HOME=/tmp/oreyard-test oreyard new test
```

### Java

Each Minecraft version needs a particular Java version. Oreyard uses a matching Java from your system
if there is one (`$JAVA_HOME`, your `PATH` or `/usr/lib/jvm`), and otherwise downloads
[Eclipse Temurin](https://adoptium.net) into its own folder, or
[Azul Zulu](https://www.azul.com/downloads/) if Temurin's download service doesn't work.

## Development

The command is two of the crates in this repository's Cargo workspace, and the app
([`crates/oreyard-desktop`](https://github.com/oreyard/oreyard/tree/main/crates/oreyard-desktop))
runs it:

- [`crates/oreyard-core`](https://github.com/oreyard/oreyard/tree/main/crates/oreyard-core): the library with all the logic, shared with the app:
  downloads and Java, running and stopping servers, players and the friends list, their faces (from
  their Minecraft skins) and play time, chat, backups, `server.properties`, the launcher's version,
  PC and server usage, playit.gg tunnels, and newer releases of Oreyard.
- [`crates/oreyard-cli`](https://github.com/oreyard/oreyard/tree/main/crates/oreyard-cli): the `oreyard` command, a thin layer over the core. It's a
  library: the app hands it the words it was started with.

From the top folder of the repository:

```sh
cargo test -p oreyard-core -p oreyard-cli    # unit tests, offline
cargo test -p oreyard-core -- --ignored      # also checks the live Mojang, TLauncher, PaperMC, Adoptium and Azul APIs
cargo clippy -p oreyard-core -p oreyard-cli --all-targets
cargo run -p oreyard-desktop -- list         # run without installing
```

## AI use

Most of Oreyard's code is written with AI. I decide what goes in and test releases on my own
servers. If something looks wrong, please [open an issue](https://github.com/oreyard/oreyard/issues).

## Help and ideas

Questions, ideas, or a world to show off: come to the [Oreyard Discord](https://discord.gg/vnRXtwZqG2).
Found something broken? [Open an issue](https://github.com/oreyard/oreyard/issues). Guides about
Minecraft servers are on [the website](https://oreyard.suraniharsh.com/learn).

## Licence

Oreyard is free software under the [GNU General Public License](https://github.com/oreyard/oreyard/blob/main/LICENSE), version 3 or (at your option)
any later version. You can use, change and share it. If you share it, changed or not, you have to
share its code under the same licence too. It comes with no warranty.

The libraries it is built with have their own licences, listed in
[THIRD-PARTY-LICENSES.txt](https://github.com/oreyard/oreyard/blob/main/THIRD-PARTY-LICENSES.txt).

## Not affiliated with Mojang

Oreyard is not an official Minecraft product and is not approved by or associated with Mojang or
Microsoft.
