# Changelog

## 1.2.0

For other plugins. Protection works as before; signs and settings stay as they are.

### Added

- The event `lockblock:owner`: whether a player owns the protection of a block.

### Changed

- `lockblock:check` also answers for players who are not on the server, by the UUID saved on a sign.
- The README says that the ender dragon is only kept out from Soulshale 0.1.0-beta.39 on.

## 1.1.0

Clearer messages and signs. Protection works as before; signs and settings stay as they are.

### Added

- A sound when a block is protected and when a player is kept out, and a few sparks on a new protection sign.
- New protection signs of dark oak, mangrove, crimson and warped wood get white, glowing writing.
- The settings `[feedback] sounds`, `particles` and `action-bar` and `[signs] light-text-on-dark-wood`, all on
  unless set to `false`. An existing `config.toml` does not list them: add them to change them.
- Message keys for the help and the kinds of blocks, which `[messages]` can replace too.

### Changed

- Refusals and other notices about a click show above the hotbar, and the same one not again for 2 seconds.
  `action-bar = false` puts them into the chat again. Texts of `[messages]` for these notices show there too.
- Chat lines of the translated messages start with `LockBlock` and use a few fixed colours.
- The help is translated, lists only your commands, and a click types one into the chat. `/lockblock set`
  without a line or a text says how to use it.
- `/lockblock info` names the kind of block in the player's language.
- The messages for a locked block, a new protection and a missing permission say more clearly what happened and
  what to do.

## 1.0.3

Fixes a way around protections:

- A stranger could open a protected copper door that had a redstone signal by waxing or breaking a copper door
  of another age, or one that differs only in wax, next to it. LockBlock now ignores a neighbour update only
  when it comes from exactly the same block, as the server does.

## 1.0.2

### Changed

- The README says that this is not an official Minecraft product and describes the hosting offer more
  precisely. The plugin behaves as in 1.0.1.

## 1.0.1

Fixes ways around protections:

- A block that holds several protections counts for all of them: a trapdoor or a second door can no longer be
  used to take over, open or break somebody's door.
- Breaking or moving a block that holds somebody's door or trapdoor is refused, also when it is a container.
- An own trapdoor or fence gate no longer opens the protected door or gate it hangs on.
- A copper chest or copper door of another age no longer joins somebody's protection; copper double doors of
  mixed age are protected as one.
- A powered shelf beside a protected shelf no longer swaps that shelf's items.
- Redstone no longer makes protected dispensers, droppers and crafters throw items out or craft. Add `[Redstone]`
  to the sign where your own contraption needs it.
- A sticky piston with slime and honey can no longer pull the block under a protected door.

Other fixes:

- A `[Private]` sign with an empty owner line no longer locks everybody out.
- `/lockblock set` no longer writes lines of any length; 32 characters are the most.
- `lockblock:check` cancels the event when it cannot answer, instead of looking like a yes.
- With `[expiry] days`, player files are read in the background instead of while the world waits.
- A second `/lockblock reload` while one runs is refused.
- A missing or wrong `[protect]` or `[signs]` entry keeps the shipped blocks and words instead of fewer.
- A `config.toml` the server cannot read no longer leaves the plugin unloaded: the defaults apply.

`config.toml` has a `config-version` now; old files work unchanged. The package holds the licences of the
compiled-in libraries.

## 1.0.0

First release: a port of BlockLocker to a native Soulshale plugin.

- Protects containers, doors, trapdoors and fence gates with `[Private]` and `[More Users]` signs; reads the signs of
  BlockLocker, Lockette and Deadbolt.
- Keeps out players, explosions, pistons, hoppers, fire, endermen, zombies, villagers, copper golems and redstone.
- `/lockblock info`, `set` and `reload`; permissions; nine placeholders.
- The events `lockblock:protect` and `lockblock:check`.
- Messages in 17 languages.

Needs Soulshale 0.1.0-beta.37 (Minecraft 26.4.1).
