# Contributing to Oreyard

Thanks for wanting to help. This repository holds the app (`crates/oreyard-desktop`, with
`crates/oreyard-ui` and `crates/oreyard-land`), Oreyard Core (`crates/oreyard-core`) and the
`oreyard` command (`crates/oreyard-cli`, which the app runs when it's started with words after its
name).

## Issues and ideas

- Something broken, or an idea for the app, the core or the command:
  [open an issue](https://github.com/oreyard/oreyard/issues) here. Say what you did, what you
  expected, and what happened instead; your Oreyard version and your system help too.
- Questions, or not sure yet: ask on the [Oreyard Discord](https://discord.gg/vnRXtwZqG2).
- For a bigger change, open an issue first, so we can agree on it before you build it.

## Build and test

You need [Rust](https://rustup.rs): it picks the version in `rust-toolchain.toml` by itself. The app
also needs a few system libraries; on Debian or Ubuntu, `sudo packaging/linux/build-deps.sh`
installs them.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p oreyard-desktop           # the app
cargo run -p oreyard-desktop -- list   # the command: the app, with words after its name
```

The tests need no internet. The ones that talk to Mojang, PaperMC, Modrinth and others are left
out unless you ask for them: `cargo test -p oreyard-core -- --ignored`. Every pull request runs
the same checks on Linux and Windows.

Set `OREYARD_HOME` to a test folder while trying things out, so your own worlds stay untouched.

## Commits and pull requests

- Work on a branch, and open a pull request into `main`.
- One commit per change, with a message in the
  [Conventional Commits](https://www.conventionalcommits.org) style: `type(scope): message`, for
  example `fix(backups): scroll only the list`. Types: `feat`, `fix`, `refactor`, `docs`, `test`,
  `build`, `ci`, `chore`.
- Keep `cargo fmt` and `cargo clippy` clean, and add a test with a fix when you can.
- Pull requests are merged with a merge commit, so every commit keeps its author.

## Licence

Oreyard is under the GNU General Public License, version 3 or (at your option) any later version
(`GPL-3.0-or-later`, see [LICENSE](LICENSE)). By sending a change, you agree that it is shared under
the same licence.

A new library must have a licence from the list in `about.toml`. After adding or updating one, run
`python3 packaging/third-party-licenses.py` (it needs `cargo-about`) and commit the new
`THIRD-PARTY-LICENSES.txt`.
