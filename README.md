<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/oreyard-logo-dark-bg.svg">
    <img src="docs/oreyard-logo-light-bg.svg" alt="Oreyard" width="320">
  </picture>
</p>

<p align="center">Make a Minecraft world on your own PC and play it with your friends.</p>

Oreyard Desktop sets up a Minecraft server for you and keeps it running: no commands, no config
files, no Java to install. Type your Minecraft name, pick a version, and a minute later your world
is ready, with your friends on the list.

It is part of the [Oreyard](https://github.com/oreyard) ecosystem and is built on the
[Oreyard core](https://github.com/oreyard/oreyard), written in Rust with [GPUI](https://www.gpui.rs).

> **Status: early.** For Linux and Windows, Java Edition only (Paper and Vanilla).

<p align="center"><img src="docs/home.png" alt="Oreyard Desktop: the Home screen of a running server" width="860"></p>

## What it does

- **First run:** finds your Minecraft name and version in your launcher (the official one or
  TLauncher), so your friends match. Paper or Vanilla, memory, and the right Java, downloaded if
  you don't have it. Works for friends with bought accounts and for those without.
- **Invite:** the address to join and a ready-made invite message to send on WhatsApp or Discord.
  Friends on your Wi-Fi join straight away.
- **From anywhere:** one click gives each server an address that works from any network, through
  [playit.gg](https://playit.gg) (a free account; you approve Oreyard in your browser once). No
  router settings, nothing to install: Oreyard runs playit.gg's open-source agent itself.
- **Home:** players now and today's peak, how smoothly it runs, its memory, how long it's been on,
  the PC's CPU, memory and disk over the last five minutes, who's playing, who came today, your
  world's age and size, the last backup, and the server's logs.
- **Chat:** read what everyone says in the game, with joins and leaves in between, and reply.
- **Friends:** only people on your list can join. Add someone by their Minecraft name, and make
  them an admin with one switch.
- **Console:** every line the server prints, and a command box that suggests commands, player
  names and items as you type (Tab fills in).
- **Backups:** automatic when the server stops (if someone played, every time, or never: you
  choose per world), kept for a week, two weeks or a month. Restoring backs up the current world
  first.
- **Settings:** how your server looks in Minecraft's server list (name and icon), difficulty, game
  mode, PvP, players, memory and backups.
- **Notifications:** "Riya joined", "Sunny Hills is ready", and when someone who isn't on your list
  tries to join, with a button to add them. Only while Oreyard's window isn't in front, and never
  the same one twice in a short while. Turn them off in the tray.
- **Tray:** the icon gets a green dot while a server is on; its menu starts, stops and opens each
  server and copies its invite. Closing the window while a server runs asks whether to stop it or
  keep it running in the tray. Quitting, logging out or shutting down stops servers safely, so
  worlds are never cut off mid-save.
- **Updates:** when a newer Oreyard is out, a link to it appears in the sidebar. Oreyard asks GitHub
  when it opens and every 12 hours, and sends nothing about you or your servers.

<p align="center"><img src="docs/chat.png" alt="The Chat tab" width="860"></p>

<p align="center"><img src="docs/friends.png" alt="The Friends tab" width="860"></p>

## Install

Get the newest version from [Releases](https://github.com/oreyard/oreyard-desktop/releases).

- **Windows 10 or 11:** download the `Setup.exe` and double-click it. Windows doesn't know Oreyard
  yet, so it may say it protected your PC: click More info → Run anyway. The first time a server
  starts, its firewall asks about Java ("OpenJDK Platform binary"): click Allow, or friends on your
  Wi-Fi can't join.
- **Linux:** download the `.AppImage`, allow it to run (right-click → Properties → Executable), and
  double-click it. It's one file for 64-bit Linux, and needs a graphics driver with Vulkan. On its
  first start it adds itself to your app menu.

## Build it yourself

You need [Rust](https://rustup.rs) (a recent stable version), a C compiler, `pkg-config` and the
X11 keyboard libraries. On Debian or Ubuntu:

```sh
sudo apt install build-essential pkg-config cmake libfontconfig1-dev libfreetype-dev \
    libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev
```

It runs on Wayland and on X11.

```sh
git clone https://github.com/oreyard/oreyard-desktop.git
cd oreyard-desktop
cargo run --release -p oreyard-desktop
```

The first build takes a few minutes.

## Where things live

The app and the [`oreyard` command](https://github.com/oreyard/oreyard) share one folder, so
servers made with one show up in the other:

```
~/.local/share/oreyard/
├── servers/<name>/   the server's files, plus oreyard.toml
├── backups/<name>/   dated backups
├── java/<version>/   Java that Oreyard downloaded itself
├── playit/           the playit.gg key (readable only by you) and each server's address
└── profile.toml      your Minecraft name, and whether you want notifications
```

Set `OREYARD_HOME` to use another folder, e.g. to try things out.

## Development

- `crates/oreyard-desktop`: the app (its screens are in `src/views`).
- `crates/oreyard-ui`: Oreyard's own components (buttons, cards, text boxes, switches, the console),
  drawn with GPUI and themed in one place.
- `packaging/`: what's needed to install the app: the Linux AppImage and the Windows installer.

```sh
cargo test
cargo clippy --all-targets
cargo run -p oreyard-desktop --example gate   # the GPUI prototype checked first
```

## Thanks

Addresses that work from anywhere come from [playit.gg](https://playit.gg). Oreyard builds in their
[agent](https://github.com/playit-cloud/playit-agent), which is open source under the BSD 2-Clause
licence.

## Licence

Oreyard Desktop is free software under the [GNU General Public License](LICENSE), version 3 or (at your option)
any later version. You can use, change and share it. If you share it, changed or not, you have to
share its code under the same licence too. It comes with no warranty.

The libraries and fonts it is built with have their own licences, listed in
[THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).

## Not affiliated with Mojang

Oreyard is not an official Minecraft product and is not approved by or associated with Mojang or
Microsoft.
