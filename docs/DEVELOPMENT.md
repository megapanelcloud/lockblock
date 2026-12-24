# For developers

## Events

LockBlock uses three events of the server's plugin event bus. Their data is plain UTF-8 text, so plugins in every
language can use them without a library.

### `lockblock:protect`

Fired by LockBlock before a player creates a protection. Cancel it to refuse; the player reads "You cannot create a
protection here."

Data: `<player's UUID> <x> <y> <z> <world>`, the block that would be protected.

```rust
load.on_custom("lockblock:protect")?
    .handle(|plugin, ctx, e| {
        let data = std::str::from_utf8(e.data()).unwrap_or_default();
        if !plugin.may_build(data) {
            e.cancel();
        }
        Ok(())
    })?;
```

### `lockblock:check`

Fire it to ask whether a player may use a block. LockBlock cancels it when not. It also answers for players who
are not on the server: for them only a UUID saved on a sign, `[Everyone]` or an expired protection counts.
A sign learns the UUID of a name while that player is online and the sign is used.

Data: `<player's UUID or -> <x> <y> <z> <world>`. With `-` in place of the UUID it asks whether the block is
protected at all.

```rust
let kind = load.event_kind("lockblock:check")?;
// Later, where the block's world is the current one:
let refused = ctx.fire(kind, format!("{uuid} {x} {y} {z} minecraft:overworld").as_bytes())?;
```

Fire it from a callback that owns the block. When LockBlock cannot read the block, the answer is no.

### `lockblock:owner`

Fire it to ask whether a player owns the protection of a block. **LockBlock cancels it when they do**, so a
server without the answer reads as no.

Data: `<player's UUID> <x> <y> <z> <world>`, fired like `lockblock:check`.

The owner is the first name of the `[Private]` sign on the block itself (or on the other half of a double
chest). With `connect-containers`, a sign on a connected container does not make its owner the owner of this
one. Members on further lines and the bypass permission do not count. For a player who is not on the server only
a saved UUID counts.

## How it works

| Module | Job |
|---|---|
| `logic/states` | One 4 byte record for each block state: what it is, where it faces, what it hangs on |
| `logic/sign` | Reads and writes the lines and the hidden data of signs, also BlockLocker's |
| `logic/finder` | From a block to its protections: the blocks that belong together and their signs |
| `logic/cache` | Answers for hoppers and golems, remembered for 10 seconds, and for doors within one tick |
| `logic/piston`, `logic/doors` | What a sticky piston pulls, door timers and sounds |
| `logic/last_seen` | When owners were last on the server, for `[expiry]` |
| `access` | Who may use a protection |
| `events/interact`, `events/place_sign`, `events/sign_change`, `events/building` | What players do |
| `events/environment`, `events/piston`, `events/machines` | What everything else does |
| `events/doors` | Opens, closes and times doors |
| `events/check` | The events `lockblock:check` and `lockblock:owner` |
| `feedback` | Messages, sounds and sparks for a player |
| `commands/` | `/lockblock` |
| `storage` | What is saved: the data on signs and each player's count of protections |
| `config`, `settings`, `messages` | `config.toml`, and what is worked out from it once per reload |

Everything in `logic` runs without a server; its unit tests run with `cargo test`.

Rules that keep it fast and safe:

- Handlers first look up the block state in the table. Almost all blocks end there, without a look at a block entity.
- No lock of the plugin is held while it calls the server.
- Handlers of attacks that the config allows are switched off.
- Nothing runs on a timer, except for doors that are about to close.

## Build

Rust 1.99 or later:

```sh
cargo build --release      # target/release/liblockblock.so
cargo test
cargo clippy --all-targets -- -D warnings
scripts/package.sh         # dist/lockblock-<version>.soul for this platform
```

The package holds `THIRD_PARTY_LICENSES`; `scripts/third-party-licenses.py` writes it again after a change of
dependencies or toolchain.

A package can hold libraries for several platforms: build it on each and put the folders `native/<target>/` into one
archive. Only Linux on x86-64 has been tested.

## Live tests

`testkit/` is a second plugin that plays scenarios with invented players on a real server: clicks, signs, doors, hoppers,
explosions, the ender dragon, pistons and mobs. `world.dragon` needs Soulshale 0.1.0-beta.39 or later.
The script starts a server of its own, on a free port of this machine only:

```sh
cargo build --release
SOULSHALE_BIN=/path/to/soulshale scripts/e2e.sh          # everything
SOULSHALE_BIN=/path/to/soulshale scripts/e2e.sh door     # scenarios with "door" in the name
SOULSHALE_BIN=/path/to/soulshale scripts/e2e.sh --bench  # ticks under load
```

Starting a server means accepting [Minecraft's EULA](https://aka.ms/MinecraftEULA). Never install the test kit on a server
that people use. The head of the script lists its settings; with a `LOCKBLOCK_E2E_DIR` for each, several runs
work side by side.
