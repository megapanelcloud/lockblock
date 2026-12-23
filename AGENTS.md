# Agent guide for LockBlock

LockBlock is a plugin for [Soulshale](https://github.com/hthoene/soulshale), a Minecraft Java server, ported
from [BlockLocker](https://github.com/rutgerkok/BlockLocker). Before you change anything, read the guide
[Building plugins with an AI agent](https://github.com/hthoene/soulshale/blob/dev/docs/plugins-agents.md) and
[docs/DEVELOPMENT.md](docs/DEVELOPMENT.md).

## This plugin

- Kind: native (Rust, edition 2024, toolchain in `rust-toolchain.toml`)
- Oldest Soulshale release supported: `v0.1.0-beta.37+mc26.4.1` (the SDK is pinned to it in `Cargo.toml`)
- Build: `cargo build --release`; package: `scripts/package.sh`
- Test: `cargo test` for the rules; `scripts/e2e.sh` on a server of its own

## Soulshale rules

- **Look it up, don't guess.** Check every API in the SDK source; do not assume a Paper API exists.
- **No main thread.** Callbacks run on the owner of their subject with a context valid only during the call.
  Never block in a callback; files, databases and HTTP go to the background.
- **Release your own locks before calling into the server.**
- **No panics on input.** Signs, commands and configs are input from players and admins.
- **No dupes.** Take and check items first, then give.
- **Hot paths stay cheap.** `on_physics`, `on_signal` and `on_move_item` run very often: look at the block state
  first and allocate nothing.
- **Compatibility.** SemVer, a changelog entry per release. Keep the sign format and the config keys: worlds and
  servers depend on them.

## Code rules

- Everything in the repository is in English; only `lang/` holds translations, English always among them.
- At most 400 lines per file and 80 per function (tests do not count).
- Before every handover: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.
- No `unwrap`, `expect` or `panic` outside tests; return errors and log them readably.
- No credentials in code, no dead code, no copied blocks.
- Dependencies only when really needed, with a fitting licence and a fixed version; `Cargo.lock` is committed.
  After a change of dependencies or toolchain run `scripts/third-party-licenses.py`.
- Unit tests for all logic, and a run on a test server with two worlds and players.

## Layout

| Place | Job |
|---|---|
| `src/lib.rs` | Start and registration, nothing else |
| `src/config.rs` | Typed settings with defaults and `config-version` |
| `src/logic/` | Rules without server calls, fully testable; it uses nothing else of the plugin |
| `src/events/`, `src/commands/` | The connection to the game, one job per file |
| `src/storage.rs` | Saving and loading |
| `src/placeholders.rs` | The placeholders |

A new feature gets a file of its own. A new message goes into `src/messages.rs` and `lang/en_us.json`; a test
compares them. Keep README, `config.toml` and the changelog true. Keep `LICENSE`, `NOTICE` and `LICENSES/`;
name new sources there.
