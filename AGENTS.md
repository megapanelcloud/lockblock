# Guide for coding agents

LockBlock is a native Rust plugin for [Soulshale](https://github.com/hthoene/soulshale), ported from
[BlockLocker](https://github.com/rutgerkok/BlockLocker). Read
[docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) first, and Soulshale's
[plugin guide](https://github.com/hthoene/soulshale/blob/dev/docs/plugins-agents.md).

- The SDK is pinned in `Cargo.toml` to the oldest supported Soulshale release. Look functions up in its source
  instead of guessing; there is no Paper API.
- Handlers run on many threads at once. A `Ctx` is valid only during the call. Release locks before calling the server.
- `on_physics`, `on_signal` and `on_move_item` run very often: look at the block state first and allocate nothing.
- No `unwrap`, `expect` or panics outside tests. Signs, commands and configs are input from players.
- A new message goes into `src/messages.rs` and `lang/en_us.json`; a test compares them.
- After a change: `cargo fmt`, `cargo clippy --all-targets`, `cargo test`, then `scripts/e2e.sh` with a filter that fits.
- Keep README, `config.toml` and the changelog true. Keep `LICENSE`, `NOTICE` and `LICENSES/`; name new sources there.
