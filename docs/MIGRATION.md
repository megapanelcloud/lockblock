# Coming from BlockLocker

Install LockBlock and use the world as it is. LockBlock reads the data BlockLocker hid in its signs, including the
UUIDs. Signs without that data, such as those of Lockette and Deadbolt, work by the names on them. When somebody uses the block,
the UUIDs of the named players who are online at that moment are saved; the others count by name until then.

## Permissions

| BlockLocker | LockBlock |
|---|---|
| `blocklocker.protect` | `lockblock.protect` and `lockblock.protect.container`, `.door`, `.attachable` |
| `blocklocker.bypass` | `lockblock.bypass` |
| `blocklocker.admin` | `lockblock.admin` |
| `blocklocker.reload` | `lockblock.reload` |
| `blocklocker.group.<name>` | `lockblock.group.<name>` |
| `blocklocker.wilderness` | gone, it was for Towny |
| | `lockblock.leader.<name>`, `lockblock.edit`, `lockblock.info` |

## Commands

| BlockLocker | LockBlock |
|---|---|
| `/blocklocker reload` | `/lockblock reload` |
| | `/lockblock set <line> <text>` and `/lockblock info`; `/lb` is short for `/lockblock` |

## Config

| `config.yml` | `config.toml` |
|---|---|
| `languageFile` | gone: every player reads the language of their client |
| `updater` | gone: LockBlock contacts no website |
| `protectableContainers` | `[protect] containers` |
| `protectableDoors` | `[protect] doors` |
| `protectableAttachables` | `[protect] attachables` |
| `connectContainers` | `[protect] connect-containers` |
| `defaultDoorOpenSeconds` | `[doors] close-after-seconds` |
| `autoExpireDays` | `[expiry] days` |
| `allowDestroyBy` | `[attacks] allow`, in lower case |
| `tags` in a translation file | `[signs]` |
| messages in a translation file | `[messages]` |

`allow` knows two names more, because they are not explosions or mobs: `hopper` and `redstone`. `sapling` is accepted but
does nothing: trees never replace protected blocks.

## What behaves differently

### Ways around protections that are closed

- **Every protection of a block counts.** A block can hold two doors, or a door and a trapdoor. Breaking it, hanging
  a sign on it, changing that sign and `/lockblock set` are allowed only to who owns all of them.
- **Trapdoors and fence gates** take the block they hang on along only when that block is nobody's or their owner's,
  so an own trapdoor does not open somebody else's door.
- **Powered shelves** swap the hotbar with a whole row. A click is refused when you may not use every shelf of it.
- **Redstone** also has to be let in for dispensers, droppers and crafters to do anything: add `[Redstone]` to the
  sign where your own contraption needs it, or allow `redstone` in the config.
- **Sticky pistons** that pull slime and honey are stopped when a protected block is among what they would move.
- **Copper chests and copper doors** of every age count as one type, so a chest of another age does not join
  somebody's protection.

### Other differences

- **Doors.** All doors that belong together and every block where a sign for them can hang are searched, so a door cannot be
  taken over from the block beside it. Only blocks where signs can hang count as supporting a door.
- **Signs beside somebody else's protection** are refused.
- **A sign placed by a click** fires no `BlockPlace` and `SignChange` event, only the click and `lockblock:protect`.
- **Sneaking** follows Minecraft: a sneaking player with an item in the hand uses the item, not the door.
- **`[Everyone]`** also lets villagers through doors.
- **Denied breaking** tells the player whose block it is.
- **Signs whose owner line is empty** belong to nobody and can be claimed again.
- **Lines** written with `/lockblock set` are at most 32 characters long.
- **Hoppers and redstone** can be allowed for the whole server.
- **Not there:** the update checker, and the links to Towny, Factions and other Bukkit plugins. Use the permissions, or the
  [events](DEVELOPMENT.md#events).

The ender dragon counts as `unknown`. It is only kept out on Soulshale 0.1.0-beta.39 or later: see the
[known limitation](../README.md#known-limitation).
