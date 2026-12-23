# Coming from BlockLocker

Install LockBlock and use the world as it is. LockBlock reads the data BlockLocker hid in its signs, including the
UUIDs. Signs without that data, such as those of Lockette and Deadbolt, work by the names on them until somebody uses the block; then
the UUIDs of the named players are looked up and saved.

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
| `/blocklocker <line> <name>` | `/lockblock set <line> <name>`, or `/lb set ...` |
| `/blocklocker reload` | `/lockblock reload` |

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

- **Doors.** All doors that belong together and every block where a sign for them can hang are searched, so a door cannot be
  taken over from the block beside it. Only blocks where signs can hang count as supporting a door.
- **Signs beside somebody else's protection** are refused.
- **Sneaking** follows Minecraft: a sneaking player with an item in the hand uses the item, not the door.
- **`[Everyone]`** also lets villagers through doors.
- **Denied breaking** tells the player whose block it is.
- **Signs whose owner line is empty** belong to nobody and can be claimed again.
- **Hoppers and redstone** can be allowed for the whole server.
- **Not there:** the update checker, and the links to Towny, Factions and other Bukkit plugins. Use the permissions, or the
  [events](DEVELOPMENT.md#events).
