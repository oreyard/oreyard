# Changelog

What was new in each version of Oreyard Core and the `oreyard` command while they had their own
repository, `oreyard/oreyard-core`, in the [Keep a Changelog](https://keepachangelog.com/en/1.1.0/)
style. They now live in the Oreyard repository and are released with the app: newer versions are in
its [CHANGELOG.md](https://github.com/oreyard/oreyard/blob/main/CHANGELOG.md).

## [0.1.9] - 2026-12-26

### Added

- Fabric servers: `oreyard new --type fabric`, with Mojang's server and Fabric's libraries, all
  checked. A Vanilla world can change to Fabric and back, keeping its mods.
- Mods from Modrinth: `oreyard mods list|search|add|remove|update`. A mod comes with the mods it
  needs (and Fabric API), each file is checked by its SHA-512, and the world is backed up first.
  Mods only players need are kept for them, not put in the server.
- `oreyard mods pack`: the friends' pack, a `.mrpack` with the server's Minecraft and Fabric version
  and the mods players need, for the Modrinth App or Prism Launcher.
- Shaders: `oreyard mods shaders` and `oreyard mods shader`. A world's shader goes in the friends'
  pack with Iris and Sodium, turned on, for any type of server.
- Plugins: on a Paper server the same `oreyard mods` commands find and put in Paper, Spigot and
  Bukkit plugins, into `plugins/`. Plugins that need a mod in players' Minecraft are left out.
- Data packs for any server (`--datapack`), into the world's `datapacks` folder, and a resource
  pack that Minecraft offers players when they join: `oreyard mods resourcepacks` and
  `oreyard mods resourcepack`. Packs made for mods are left out, judged by their files.

### Fixed

- When Adoptium's download service is down, Java comes from Azul Zulu instead, so new servers can
  still be made.

## [0.1.8] - 2026-12-22

For the app; the `oreyard` command works as before.

### Added

- Backups can go to the owner's own Google Drive: sign in with Google, upload a backup, list,
  download and delete them. Oreyard only sees the files it made itself.
- A world can be brought to a new PC straight from a backup in Google Drive.
- A backup can be saved as a .zip that opens as a single-player world, to give a world to a friend.
- The update check also finds the file that installs the new version on this PC, and downloads it
  checked against GitHub's SHA-256.

## [0.1.6] - 2026-12-12

For the app; the `oreyard` command works as before.

### Added

- A new server can start from a world you already have: from single player, from another server, or
  a .zip of either. In a single-player world, the owner keeps their items.
- The theme and the motion setting the owner picked are kept in `profile.toml`.
- Next to each face, the player's whole figure from the front, cut out of their skin.
- Why someone couldn't join, and whether friends can reach a world through its address.

### Fixed

- Friends without a bought account couldn't join a Vanilla world if they were added while it was
  running.

## [0.1.5] - 2026-12-11

### Security

- Servers no longer run on a Java with the "java4shell" bug (CVE-2026-114938): Oreyard downloads a
  safe one instead. Without internet, the old one runs with the unsafe part turned off.

## [0.1.4] - 2026-12-11

For the app; the `oreyard` command works as before, and shares nothing.

### Fixed

- Anonymous numbers: what's new is shared within 20 seconds, not up to 5 minutes later.

## [0.1.3] - 2026-12-11

For the app; the `oreyard` command works as before, and shares nothing.

### Added

- Anonymous numbers about how Oreyard is used, for the app to share.

## [0.1.2] - 2026-12-11

For the app; the `oreyard` command works as before.

### Added

- How long each player played, day by day.
- Players' faces, cut out of their skins: from Mojang, and in offline mode from TLauncher first.

### Changed

- Oreyard Core has its own address now: https://github.com/oreyard/oreyard-core.

## [0.1.1] - 2026-12-10

### Added

- Windows: the core, and the `oreyard` command, now work there too.

## [0.1.0] - 2026-12-10

The first version, for Linux: the `oreyard` command, and the core that the Oreyard app is built on.

### Added

- `oreyard new`: set up a Paper or Vanilla server with one command, with the right Java for it.
- `oreyard run`: run it with its live console. Ctrl+C stops it safely, so the world is always saved.
- `oreyard backup` and `oreyard restore`: dated backups of the world. A backup is also made by itself
  after someone played.
- `oreyard list` and `oreyard delete`.
- Offline mode (`--offline`) for players without a bought Minecraft account, with the whitelist on.
