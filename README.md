# LockBlock

Protects chests, doors and other blocks with `[Private]` signs on [Soulshale](https://github.com/hthoene/soulshale)
servers. LockBlock is a native port of the Bukkit plugin
[BlockLocker](https://github.com/rutgerkok/BlockLocker) by Rutger Kok and contributors, and keeps the signs
of worlds that used it.

![A chest with Alice's [Private] sign; above the hotbar another player reads that it is locked and whom to ask](docs/images/denied.png)

*Somebody else tries to open Alice's chest.*

> [!TIP]
> **Need a Minecraft server?** Host your Soulshale server at [MegaPanel](https://megapanel.cloud/): free Soulshale package, plugins, console and backups in one panel.

- **Signs are the only record.** No database: who may use a block is written on the sign, with the players'
  UUIDs hidden in it, so name changes do no harm.
- **Everything is protected as a whole**: both halves of a double chest or double door, the blocks around a
  door, the block a trapdoor or fence gate hangs on.
- **Keeps out more than players**: explosions, wind charges, pistons, hoppers, fire, endermen, zombies,
  villagers, copper golems and redstone, each of which can be allowed.
- **Doors open together** and can close themselves.
- **17 languages**, chosen by each player's client.
- **Permissions, groups, placeholders** and two events for other plugins.

## Install

1. Put `lockblock-<version>.soul` into the server's `plugins` folder.
2. Restart the server. `plugins/lockblock/config.toml` appears with every setting explained.

Needs Soulshale 0.1.0-beta.37 (Minecraft 26.4.1, plugin API 1.0) or later. A package holds the library for the
platforms it was built on; [build it yourself](docs/DEVELOPMENT.md) for others. Optional:
[soulshale-placeholders](https://github.com/MobilGame06/soulshale-placeholders) to show the placeholders, and a
permissions plugin such as soulshale-perms.

## For players

**Protect a block:** click it with a sign in your hand. The sign hangs itself on the block and reads
`[Private]` and your name. Or place a sign yourself and write `[Private]` on the first line: you become the
owner.

![The chat says that the chest is protected and how to let others in; the sign on it reads [Private] and Alex](docs/images/claim.png)

*Alex has clicked a chest with a sign.*

**Let others in:** lines 3 and 4 are for more names. For even more, click the block with another sign: it
becomes a `[More Users]` sign. Change lines later by editing the sign or with `/lockblock set`.

| Line | Lets in |
|---|---|
| `Alex` | the player Alex |
| `[Everyone]` | every player, and villagers |
| `[Builders]` | members of the group or team *Builders* |
| `+Builders+` | leaders of the group *Builders* |
| `[Redstone]` | redstone and hoppers: doors, and dispensers, droppers and crafters that redstone triggers |
| `[Golem]` | copper golems |
| `[Timer:3]` | nobody; the door closes itself after 3 seconds (1 to 9) |

The words work in every language of the plugin (`[Privat]`, `[Jeder]`, ...).

A group line counts only while the member is on the server: asked about somebody who is away, as shop
plugins do, LockBlock answers no. With a group as the first name, every member of it is an owner.

![A double door with a [Private] sign above it](docs/images/door.png)

*One sign protects both halves of a double door.*

**Remove a protection:** break the sign. Only the owner can.

**What players notice:** whoever is kept out reads above the hotbar who the owner is, with the sound of a locked
chest; clicking again does not fill the chat. A new protection clicks shut and sparkles. On dark oak, mangrove,
crimson and warped signs the writing of a new protection is white and glowing, so that it can be read; signs
you have dyed and signs that already stand stay as they are.

![Signs of twelve woods; on the dark ones the writing is white](docs/images/woods.png)

## Commands

`/lb` is short for `/lockblock`.

| Command | Permission | What it does |
|---|---|---|
| `/lockblock` | | Lists the commands you may use; a click types one into the chat |
| `/lockblock info` | `lockblock.info` | Who the block you look at belongs to, and who may use it |
| `/lockblock set <2-4> <text>` | `lockblock.edit` | Changes a line of the sign you look at, or clicked last |
| `/lockblock reload` | `lockblock.reload` | Reads `config.toml` again |

## Permissions

| Permission | Default | Allows |
|---|---|---|
| `lockblock.protect` | everyone | Creating protections at all |
| `lockblock.protect.container` | everyone | Protecting chests and other containers |
| `lockblock.protect.door` | everyone | Protecting doors |
| `lockblock.protect.attachable` | everyone | Protecting trapdoors and fence gates |
| `lockblock.edit` | everyone | `/lockblock set` on own signs |
| `lockblock.info` | everyone | `/lockblock info` |
| `lockblock.bypass` | operators | Using everybody's protected blocks |
| `lockblock.admin` | operators | Breaking and changing everybody's protections |
| `lockblock.reload` | operators | `/lockblock reload` |
| `lockblock.group.<name>` | nobody | Being let in by the line `[<name>]` |
| `lockblock.leader.<name>` | nobody | Being let in by the line `+<name>+` |

Creating a protection needs `lockblock.protect` and the node of the block's kind.

The line `[Builders]` also lets in the scoreboard team *Builders* and the group *builders* of the permissions
plugin; upper and lower case do not matter. Write `<name>` in lower case in the two group nodes. They work for names of
letters, digits, `_` and `-`. Operators are not in every group: they need the node like everybody else.

## Placeholders

Any plugin that uses the server's placeholder service can show them. With
[soulshale-placeholders](https://github.com/MobilGame06/soulshale-placeholders), try
`/papi parse me %lockblock_created%`.

| Placeholder | Value |
|---|---|
| `%lockblock_created%` | How many protections the player has created |
| `%lockblock_can_protect%` | `yes` or `no`: has `lockblock.protect` |
| `%lockblock_can_bypass%` | `yes` or `no`: has `lockblock.bypass` |
| `%lockblock_is_admin%` | `yes` or `no`: has `lockblock.admin` |
| `%lockblock_last_owner%` | The owner of the protection the player clicked last |
| `%lockblock_last_type%` | Its kind: `container`, `door` or `attachable` |
| `%lockblock_last_access%` | How it ended: `owner`, `allowed`, `expired`, `bypassed` or `denied` |
| `%lockblock_last_location%` | Its place: `x y z` |
| `%lockblock_version%` | The plugin's version |

The `last_...` values are empty until the player clicks a protection, and again after leaving. The other way
round, the texts in `[messages]` of the config may contain placeholders of any plugin.

## Configuration

`plugins/lockblock/config.toml` explains every setting; `/lockblock reload` applies changes. A missing or wrong
value is reported in the console, and the default is used.

| Section | Settings |
|---|---|
| `[protect]` | Which blocks can be protected (ids and `#tags`), whether one sign protects a row of containers, the hint for new chests |
| `[doors]` | Seconds after which opened doors close themselves |
| `[expiry]` | Days of absence after which an owner's protections keep nobody out |
| `[attacks]` | What may get past protections |
| `[signs]` | The words on the signs, light writing on dark wood |
| `[feedback]` | Sounds, sparks, and whether notices show above the hotbar or in chat |
| `[messages]` | Texts that replace the translated messages, with MiniMessage markup and placeholders |

## Performance

LockBlock keeps no list of protections and runs no timers, apart from doors that are about to close. Handlers look at
the block first, and almost every event ends there. Its share of a tick (a tick may take 50 ms), measured with
`scripts/e2e.sh --bench` on a desktop computer:

| Load | LockBlock's share |
|---|---|
| 400 hoppers that move items, no protections | 0.05 ms |
| 400 hoppers that move items between protected barrels with `[Redstone]` | 0.23 ms |
| 400 hoppers that try to empty protected barrels all the time | 0.61 ms |
| 400 iron doors on fast redstone clocks, no protections | 0.48 ms |
| 400 iron doors on fast redstone clocks, protected | 0.79 ms |
| 300 animals that walk | below 0.01 ms |
| 4 explosions a second beside a protected chest | 0.03 ms |

The server used up to 8 MiB more memory with LockBlock than without. Attacks you allow in the config cost nothing: their
handlers are switched off.

## Good to know

- Hoppers and golems use an answer that is remembered for up to 10 seconds. Changes by players count at once; a sign
  set by a command such as `/setblock` or by another plugin can take that long to count for them.
- Copper chests and copper doors of every age count as one type, as they connect and keep ageing.
- Redstone is stopped where it reaches the door, dispenser, dropper or crafter. A protected door that is open stays open when its power goes off.
- A sign that LockBlock places for a click fires no `BlockPlace` or `SignChange` event. Plugins that log or
  guard placed blocks see the click, and can use the event `lockblock:protect`.
- With `[expiry] days`, the server is asked in the background when an owner was last seen. The first use of
  an expired protection after a restart can still be refused; the next one works.
- LockBlock has no support for regions, towns or factions of its own. Plugins that cancel interactions or block
  changes come first, and others can use the [event](docs/DEVELOPMENT.md#events) `lockblock:protect`.
- What differs from BlockLocker is listed in [docs/MIGRATION.md](docs/MIGRATION.md).

## Known limitation

**Before Soulshale 0.1.0-beta.39 the ender dragon destroys protected blocks.** Those versions tell no plugin about
the blocks the dragon breaks, so LockBlock cannot keep it out. From beta.39 on protected blocks stay; in
`[attacks] allow` the dragon counts as `unknown`.

## Licence

MIT, see [LICENSE](LICENSE). LockBlock is based on BlockLocker (MIT, © Rutger Kok and contributors) and contains the
plugin SDK of Soulshale (Apache-2.0, © Hannes Thöne). [NOTICE](NOTICE) names everybody, including the translators.
The MegaPanel name and logo are not covered by the MIT license.

---
Made by [MegaPanel](https://megapanel.cloud/) · Host your Soulshale server now at [megapanel.cloud](https://megapanel.cloud/)

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
