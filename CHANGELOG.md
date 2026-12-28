# Changelog

What's new in each version of Oreyard, in the [Keep a Changelog](https://keepachangelog.com/en/1.1.0/)
style.

## [Unreleased]

## [0.1.11] - 2026-12-28

### Added

- macOS 11 or newer, on Apple's chips and on Intel Macs: a `.dmg` to drag Oreyard to Applications.
  It has Oreyard's icon in the menu bar, notifications, the Mac's menus and keys, and a Quit (also
  from the Dock, or when the Mac shuts down) that stops your worlds safely first. It isn't signed by
  Apple yet, so the first time it needs Open Anyway in System Settings → Privacy & Security. A new
  version opens its release page instead of updating in one click.
- Help and ideas in Settings › You: Oreyard's Discord and GitHub. "Friend can't join?" has an Ask
  on Discord link at the bottom.

## [0.1.10] - 2026-12-26

### Added

- Oreyard is also the `oreyard` command, with nothing else to install: type `oreyard --help` in a
  terminal (`oreyard` on its own opens the app). On Windows the installer puts it on the `PATH`; on
  Linux the `.deb` and `.rpm` do, and the AppImage puts it in `~/.local/bin` once it has been
  opened. The separate downloads of the command stay on
  [oreyard-core's releases](https://github.com/oreyard/oreyard-core/releases), up to 0.1.9; its
  history until then is in
  [crates/oreyard-cli/CHANGELOG.md](https://github.com/oreyard/oreyard/blob/main/crates/oreyard-cli/CHANGELOG.md).
- Linux: a `.deb` (Ubuntu, Debian, Linux Mint, Pop!_OS) and an `.rpm` (Fedora, openSUSE) next to
  the AppImage. Both put Oreyard in your app menu.
- Worlds that were on when you click Restart to update start again by themselves afterwards. This
  works from the next update on, since the version you update from has to note them.

### Changed

- Oreyard Core and the `oreyard` command now live in this repository, so the app, the core and the
  command are changed, tested and released together.

### Fixed

- A new world's name is never one another world already has: a second "Alex's World" is called
  "Alex's World 2".
- The world's name stays readable at the top at the size Oreyard opens at and in half a screen,
  instead of being cut to its first letters.
- On the Mods page, messages no longer cover Pack for friends.

## [0.1.9] - 2026-12-26

### Added

- Mods. A new world can be Fabric, next to Paper and Vanilla, and a Vanilla world can change to
  Fabric while it's off. Its Mods page finds mods on Modrinth, by name or by kind, and puts them in
  with the mods they need; it keeps them up to date and takes them out again. A backup is made
  first, and a world that's on restarts for a moment.
- Pack for friends: one file with the mods your friends need, for the Modrinth App or Prism
  Launcher. The invite says the world has mods, and its page lets friends without a bought
  Minecraft download them as a .zip instead.
- Shaders, for any world: pick one, and it goes in the friends' pack with Iris and Sodium, turned
  on. The server doesn't change.
- Plugins: a Paper world's page is Plugins, and works the same way. Friends need nothing for them.
- Data packs, for any world, and a resource pack that Minecraft offers your friends when they join
  (they download it from Modrinth themselves). A Vanilla world's page is Data packs. Resource packs
  that only work with mods aren't offered.

### Fixed

- A new world can still get Java when Adoptium's download service is down: it then comes from Azul
  Zulu, checked the same way. Thanks to @hetbpatel369.

## [0.1.8] - 2026-12-22

### Added

- Backups in your own Google Drive. Connect your Google account in Settings, and the newest backup
  of each day goes up by itself; the newest five of each world are kept there. Upload now is on the
  Backups page, and a backup that's only in Drive can be restored from there too.
- Bring a world from Google Drive when you set up Oreyard on another PC.
- Save a backup as a .zip, to give your world to a friend: it opens as a single-player world.
- Rename a world, in Settings › Look.
- Update in one click: Oreyard downloads the new version, checks it, and restarts into it, after
  stopping and saving your worlds. This works from 0.1.8 on, so updating to 0.1.8 is still done by
  hand.

## [0.1.7] - 2026-12-14

### Added

- Invite, next to Copy: it copies a short message for your friends with the address, the Minecraft
  version, Paper or Vanilla, and a link to a page that shows them how to join. If joining fails, that
  page asks what they see and tells them what to do. It's also in the tray, on a new friend's profile
  and on the screen that says your new world is ready. Copy still copies only the address.

## [0.1.6] - 2026-12-12

### Added

- A whole new look. Home is now your world itself, in pixels: your friends stand round the fire, what
  they say is over their heads, and night falls when it's off.
- Themes: Emerald, Diamond, Amethyst, Copper, and Quartz, the light one. Point at one in Settings to
  try it on. "Less" motion is there too.
- Everyone stands in their own Minecraft skin, from head to shoes.
- Someone you haven't let in yet stands outside your world's gate, with "Let in" beside them.
- Everything can be used with the keyboard: Tab moves, Enter presses.
- "A world you have" when making a server: pick one of your single-player worlds, or a folder or
  .zip from another server. The server gets a copy, and in a single-player world you keep your items.
- Friends says who tried to join and couldn't, and why, with the fix right there.
- "Friend can't join?" checks your world and its address, and knows what to try about what your friend
  sees.

### Changed

- The logo is green.
- Every page is simpler, with fewer words, and fits a smaller window.
- Home's land fills the whole page. Who came today, your world and this PC are three small buttons at
  the bottom; each opens what's behind it.
- The charts of your PC's processor, memory and disk open from "This PC" on Home, and the logs are in
  the Console.
- Notifications and sharing numbers moved to Settings.
- Long lines in the Console wrap.

### Fixed

- Friends' faces no longer flash a made-up one when Oreyard opens.
- Friends without a bought account couldn't join a Vanilla world if they were added while it was
  running.

## [0.1.5] - 2026-12-11

### Security

- Servers no longer run on a Java with the "java4shell" bug (CVE-2026-114938): Oreyard downloads a
  safe one instead. Without internet, the old one runs with the unsafe part turned off.

## [0.1.4] - 2026-12-11

### Fixed

- Anonymous numbers: what's new is shared within 20 seconds, not up to 5 minutes later.

## [0.1.3] - 2026-12-11

### Added

- Oreyard shares anonymous numbers, to count how many people use it and see what breaks: no names,
  no chat, no addresses. In Europe it starts turned off. The README says
  [what's sent](https://github.com/oreyard/oreyard#anonymous-numbers).
- Click your name at the bottom of the sidebar to turn that or notifications off, or to change your
  name.

## [0.1.2] - 2026-12-11

### Fixed

- Linux: opening Oreyard again shows the one that's already open, instead of a second one.
- In a small window, the Stop button and the System card's numbers are no longer cut off.

### Changed

- Backups: a banner says at a glance whether your world is safe, with the last two weeks, and the
  list is grouped by day. The page also shows how much space backups use, and the
  settings for automatic backups moved there.
- Friends: everyone on the left, and on the right one friend's profile, with how much they played
  each day this week. Every player has a face, everywhere in Oreyard: their skin's, looked up by
  their name or account at Mojang or TLauncher, or else one that Oreyard draws.
- Settings: split into Look, Game, From anywhere and Server. Memory is a part of
  the whole PC's, next to what your other apps use, and a Restart button puts a change to use.
  The server's files open from here too, and a server that's on can be deleted: it stops first.
- Copying an invite copies only the server's address, not a whole message.
- Oreyard Desktop is now just Oreyard, at https://github.com/oreyard/oreyard.

## [0.1.1] - 2026-12-10

### Added

- Windows: Oreyard now runs on Windows 10 and 11, with an installer.

## [0.1.0] - 2026-12-10

The first version, for Linux.

### Added

- Make a Paper or Vanilla server in a few clicks: Oreyard picks the version you play and gets the
  right Java.
- Home: who's playing, how the server is doing, your PC's load, and who came today.
- Chat with your friends, and a console with command suggestions.
- Friends: choose who can join, and who can run commands.
- Backups by themselves after playing, and going back to one in a click.
- Let friends join from anywhere, through playit.gg.
- Notifications and a tray icon.
- A link when a newer Oreyard is out.
