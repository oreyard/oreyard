<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/oreyard-logo-dark-bg.svg">
    <img src="docs/oreyard-logo-light-bg.svg" alt="Oreyard" width="320">
  </picture>
</p>

<p align="center">Make a Minecraft world on your own PC and play it with your friends.</p>

<p align="center">
  <a href="https://oreyard.suraniharsh.com/github"><b>Website</b></a> ·
  <a href="https://github.com/oreyard/oreyard/releases/latest"><b>Download</b></a> ·
  <a href="https://discord.gg/vnRXtwZqG2"><b>Discord</b></a>
</p>

Oreyard sets up a Minecraft server for you and keeps it running: no commands, no config
files, no Java to install. Type your Minecraft name, pick a version, and a minute later your world
is ready, with your friends on the list.

It is written in Rust with [GPUI](https://www.gpui.rs), on top of Oreyard Core, the part that does
the work, which lives in [`crates/oreyard-core`](crates/oreyard-core) of this repo.

> **Status: early.** For Linux, Windows and macOS (the newest: tell us how it goes), Java Edition
> only (Paper, Vanilla and Fabric).

<p align="center"><img src="docs/home.png" alt="Oreyard: your world, with friends round the fire" width="860"></p>

## What it does

- **First run:** finds your Minecraft name and version in your launcher (the official one or
  TLauncher), so your friends match. Paper, Vanilla or Fabric, memory, and the right Java,
  downloaded if you don't have it. Works for friends with bought accounts and for those without.
- **Your own world:** start from one you already have: a single-player world, or a folder or .zip
  from another server. Your original stays as it is, and you keep your items.
- **Mods, plugins and more:** a Fabric world's Mods page finds mods on [Modrinth](https://modrinth.com)
  and puts them in with the mods they need, keeps them up to date and takes them out again. A backup
  is made first, and a world that's on restarts for a moment. A Paper world's page does the same
  with plugins. Any world can also have data packs, a resource pack that Minecraft offers your
  friends when they join, and a shader.
- **Pack for friends:** one file with the mods your friends need and the shader, turned on, for the
  Modrinth App or Prism Launcher. Friends without a bought Minecraft get the same as a .zip from the
  invite page. Plugins and data packs stay in your world: friends need nothing for them.
- **Invite:** copy the server's address with one click and send it to your friends. The ones on your
  Wi-Fi join straight away. Or press Invite: it copies a short message with the address, the
  version and a link to a page that shows your friend how to join, and what to do if it fails.
- **From anywhere:** one click gives each server an address that works from any network, through
  [playit.gg](https://playit.gg) (a free account; you approve Oreyard in your browser once). No
  router settings, nothing to install: Oreyard runs playit.gg's open-source agent itself.
- **Home:** your world, in pixels. Your friends stand round the fire with what they say over their
  heads, and night falls when it's off. Below: who came today, your world's numbers, and how your
  PC is doing (with charts of the last five minutes).
- **Themes:** Emerald, Diamond, Amethyst, Copper, and Quartz, the light one.
- **Chat:** read what everyone says in the game, with joins and leaves in between, and reply.
- **Friends:** only people on your list can join. Add someone by their Minecraft name, see who's
  playing and how much each friend played this week, and make them an admin with one switch.
  Everyone shows up with their Minecraft face.
- **Friend can't join?** When the server turns someone away, Friends says who and why: not on your
  list, their account couldn't be checked, their game gave up joining, banned, or the server is
  full. "Friend can't join?" checks the way from your friend to your world step by step, and when
  that's all fine, lists what to try on their side, with a message you can send them.
- **Console:** every line the server prints, and a command box that suggests commands, player
  names and items as you type (Tab fills in).
- **Backups:** one look tells you whether your world is safe. They're made by themselves when the
  server stops (if someone played, every time, or never: you choose per world), and kept for a
  week, two weeks or a month. Restoring backs up the current world first.
- **Settings:** how your server looks in Minecraft's server list (name and icon), difficulty, game
  mode, PvP and players; how much of your PC's memory it gets, next to what your other apps use;
  its files, one click away; and deleting it, with or without its backups.
- **Notifications:** "Riya joined", "Sunny Hills is ready", and when someone who isn't on your list
  tries to join, with a button to add them. Only while Oreyard's window isn't in front, and never
  the same one twice in a short while. Turn them off in Settings or the tray.
- **Tray:** the icon gets a green dot while a server is on; its menu starts, stops and opens each
  server and copies its address. Closing the window while a server runs asks whether to stop it or
  keep it running in the tray. Quitting, logging out or shutting down stops servers safely, so
  worlds are never cut off mid-save.
- **Updates:** when a newer Oreyard is out, a button for it appears at the bottom left. Oreyard asks GitHub
  when it opens and every 12 hours.

<p align="center"><img src="docs/friends.png" alt="The Friends tab: a friend at the gate to let in, who's here now and who's away" width="860"></p>

<p align="center"><img src="docs/backups.png" alt="The Backups tab: the world is safe, and every backup by day" width="860"></p>

<p align="center"><img src="docs/chat.png" alt="The Chat tab" width="860"></p>

<p align="center"><img src="docs/mods.png" alt="The Mods tab: mods, a data pack and a shader on the left, Modrinth's mods on the right" width="860"></p>

<p align="center"><img src="docs/settings.png" alt="The Settings tab: five themes to choose from" width="860"></p>

### Where the faces come from

Players' faces are cut out of their Minecraft skins, which Oreyard looks up:

- **If only bought accounts can join your server,** at Mojang, by the account's ID.
- **If any account can,** at TLauncher and then at Mojang, by the player's name. If someone else has
  an account with that name, you see that person's face.

Whoever has no skin there gets a face that Oreyard draws itself.

### Anonymous numbers

Oreyard counts how many people use it, and what breaks. While it's open, every few minutes and when
something happens, it sends a few numbers to `oreyard.suraniharsh.com`. **To turn this off,** go to
Settings → You. In Europe it starts turned off.

| Sent | For example |
|---|---|
| What's going on now | 1 server on, 3 playing |
| What happened, and how often | a server started, a world was made, a backup was made, a friend joined, a start failed for lack of memory |
| Which parts of Oreyard were used that day | Chat, Friends |
| What kind of servers you have | Paper 26.3, 2–4 GB of memory, easy, 3–5 friends, a 100–500 MB world |
| What kind of PC it is | Windows 11, about 16 GB of memory, 5–8 processor cores, English, Oreyard 0.1.3 |
| How often you open Oreyard | last opened 2 days ago |

Your country, state and internet company are worked out from the internet address the numbers come
from. The address itself is never saved.

**Never sent:** names (yours, your friends', your servers' or worlds'), chat, the console, addresses,
files, or whether anyone's Minecraft account is bought. Nothing sent says which PC it's from: your PC
remembers for itself what it has sent, so everyone is counted once without a code that could follow
you. It's all in [one file](crates/oreyard-core/src/stats.rs).

## Install

Get the newest version from [the website](https://oreyard.suraniharsh.com/download) or from
[Releases](https://github.com/oreyard/oreyard/releases).

- **Windows 10 or 11:** download the `Setup.exe` and double-click it. Windows doesn't know Oreyard
  yet, so it may say it protected your PC: click More info → Run anyway. The first time a server
  starts, its firewall asks about Java ("OpenJDK Platform binary"): click Allow, or friends on your
  Wi-Fi can't join.
- **Ubuntu, Debian, Linux Mint, Pop!_OS:** download the `.deb` and open it, or in a terminal
  `sudo apt install ./Oreyard-<version>-amd64.deb`.
- **Fedora, openSUSE:** download the `.rpm` and open it, or in a terminal
  `sudo dnf install ./Oreyard-<version>-x86_64.rpm` (on openSUSE:
  `sudo zypper install --allow-unsigned-rpm ./Oreyard-<version>-x86_64.rpm`).
- **Any other Linux:** download the `.AppImage`, allow it to run (right-click → Properties →
  Executable), and double-click it. It's one file for 64-bit Linux; on its first start it adds itself
  to your app menu.
- **macOS 11 or newer** (Apple's chips and Intel): download the `.dmg`, open it and drag Oreyard to
  Applications. Oreyard isn't signed by Apple yet, so the first time you open it macOS says it can't
  check it: close that message, then go to System Settings → Privacy & Security, scroll down to
  Oreyard and click Open Anyway. If the Mac's firewall is on, it asks about Java the first time a
  server starts: allow it, or friends on your Wi-Fi can't join. A new version shows a button in the
  app that opens the release page.

On Linux, Oreyard needs a graphics driver with Vulkan, and Ubuntu 22.04, Debian 12, Fedora 36 or
newer (glibc 2.35). A new version shows a button in the app; with the `.deb` or `.rpm`, it opens the
release page to download the new package.

## The `oreyard` command

Oreyard is also a command, for a terminal or a PC without a screen. It's the same program as the
app, so there's nothing else to download: given words after its name, it does what they say in the
terminal instead of opening a window. It makes servers, runs them with their live console and stops
them safely, backs them up and puts in mods, plugins and data packs.

- **Windows:** the installer adds it. Open a new Command Prompt or PowerShell after installing (one
  that was already open doesn't know it yet) and type `oreyard --help`. (`oreyard` on its own
  opens the app.)
- **Linux, with the `.deb` or `.rpm`:** it's there as soon as Oreyard is installed.
- **macOS:** it's the program inside the app: `/Applications/Oreyard.app/Contents/MacOS/Oreyard --help`.
  To type just `oreyard`, link it once:
  `sudo mkdir -p /usr/local/bin && sudo ln -s /Applications/Oreyard.app/Contents/MacOS/Oreyard /usr/local/bin/oreyard`.
- **Linux, with the AppImage:** it appears in `~/.local/bin` once you've opened the AppImage. That folder has to be on
  your `PATH`: `command -v oreyard` shows where the command is, and shows nothing if your terminal
  can't find it. Then sign out and back in (many Linux systems add the folder at sign-in), or add
  `export PATH="$HOME/.local/bin:$PATH"` to your `~/.bashrc`. You can also give the AppImage the
  words yourself: `./Oreyard-<version>-x86_64.AppImage list`. If `~/.local/bin/oreyard` is already
  a file of your own (like the separate `oreyard` download of 0.1.9 and before), Oreyard leaves it
  alone: delete it to use the app's. If `command -v oreyard` shows a place other than
  `~/.local/bin`, an older `oreyard` is found first: one built with `cargo install` lives in
  `~/.cargo/bin`, and `cargo uninstall oreyard` removes it. On a PC without a screen, see
  [the command's README](crates/oreyard-cli/README.md#install).

```sh
oreyard new survival          # asks for the type, the version and Mojang's EULA, then sets it up
oreyard list                  # all servers, and whether each is running
oreyard run survival          # starts it with its live console; Ctrl+C stops it safely
oreyard backup survival       # packs the world into a dated backup
oreyard mods add survival biomes-o-plenty
oreyard --help                # everything else
```

Everything it can do is in [its README](crates/oreyard-cli/README.md).

## Build it yourself

You need [Rust](https://rustup.rs) (a recent stable version), a C compiler, `pkg-config` and the
X11 keyboard libraries. On Debian or Ubuntu:

```sh
sudo apt install build-essential pkg-config cmake libfontconfig1-dev libfreetype-dev \
    libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev
```

It runs on Wayland and on X11.

On a Mac you need Xcode from the App Store (the Command Line Tools alone aren't enough: GPUI builds
its Metal shaders with it). With Xcode 26 or newer, also run
`xcodebuild -downloadComponent MetalToolchain` once.

```sh
git clone https://github.com/oreyard/oreyard.git
cd oreyard
cargo run --release -p oreyard-desktop
```

The first build takes a few minutes.

## Where things live

The app and the [`oreyard` command](#the-oreyard-command) share one folder, so
servers made with one show up in the other:

```
~/.local/share/oreyard/
├── servers/<name>/   the server's files, plus oreyard.toml
├── backups/<name>/   dated backups
├── java/<version>/   Java that Oreyard downloaded itself
├── faces/            your friends' faces
├── playit/           the playit.gg key (readable only by you) and each server's address
├── profile.toml      your Minecraft name, your theme, and whether you want notifications and share numbers
└── stats.json        the numbers it has sent
```

On Windows, the folder is `%LOCALAPPDATA%\oreyard`, and on a Mac
`~/Library/Application Support/oreyard`. A copy of `stats.json` is in `~/.config/oreyard`
(`%APPDATA%\oreyard` on Windows, `~/Library/Preferences/oreyard` on a Mac), so that nobody is counted
twice.

Set `OREYARD_HOME` to use another folder, e.g. to try things out.

## Development

- `crates/oreyard-desktop`: the app (its screens are in `src/views`).
- `crates/oreyard-core`: Oreyard Core, the library that does the work for the app and the command:
  downloads and Java, running servers, players, backups, mods, playit.gg tunnels and updates.
- `crates/oreyard-cli`: the `oreyard` command, a thin layer over the core. It's a library: the app
  runs it when it's started with words after its name.
- `crates/oreyard-land`: paints the pixel land, as plain pictures.
- `crates/oreyard-ui`: Oreyard's own components (buttons, cards, text boxes, switches, the console),
  drawn with GPUI and themed in one place.
- `packaging/`: what's needed to install the app: the Linux AppImage, `.deb` and `.rpm`, the
  Windows installer, which also puts the `oreyard` command on the `PATH`, and the Mac's `.dmg`.

```sh
cargo test
cargo clippy --all-targets
cargo test -p oreyard-core -- --ignored       # also checks the live Mojang, PaperMC, Modrinth… APIs
cargo run -p oreyard-desktop -- list          # the command, without installing it
cargo run -p oreyard-desktop --example gate   # the GPUI prototype checked first
```

How to help is in [CONTRIBUTING.md](CONTRIBUTING.md).

## AI use

Most of Oreyard's code is written with AI. I decide what goes in and test releases on my own
servers. If something looks wrong, please [open an issue](https://github.com/oreyard/oreyard/issues).

## Help and ideas

Questions, ideas, or a world to show off: come to the [Oreyard Discord](https://discord.gg/vnRXtwZqG2).
Found something broken? [Open an issue](https://github.com/oreyard/oreyard/issues). Guides about
Minecraft servers, and how to use Oreyard, are on [the website](https://oreyard.suraniharsh.com/guide).

## Thanks

Addresses that work from anywhere come from [playit.gg](https://playit.gg). Oreyard builds in their
[agent](https://github.com/playit-cloud/playit-agent), which is open source under the BSD 2-Clause
licence.

## Licence

Oreyard is free software under the [GNU General Public License](LICENSE), version 3 or (at your option)
any later version. You can use, change and share it. If you share it, changed or not, you have to
share its code under the same licence too. It comes with no warranty.

The libraries and fonts it is built with have their own licences, listed in
[THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).

## Not affiliated with Mojang

Oreyard is not an official Minecraft product and is not approved by or associated with Mojang or
Microsoft.
