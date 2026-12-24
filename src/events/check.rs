//! The events `lockblock:check` and `lockblock:owner` of other plugins.

use soulshale_plugin::event::Custom;
use soulshale_plugin::{Ctx, Event as _, EventKind, Result, Uuid, World};

use crate::access::{Visitor, counts_absent};
use crate::logic::finder::{Finder, Protection, Search};
use crate::logic::pos::Pos;
use crate::logic::sign::parse_uuid;
use crate::state::{State, world_of};

/// A player on the server, with the world they are in.
fn visitor(uuid: u128) -> Option<Visitor> {
    let uuid = Uuid::from_u128(uuid);
    world_of(uuid).ok().and_then(|w| Visitor::of(uuid, w))
}

fn read<'a>(data: &'a [u8], event: &str) -> Result<Query<'a>> {
    std::str::from_utf8(data)
        .ok()
        .and_then(Query::parse)
        .ok_or_else(|| {
            soulshale_plugin::Error::msg(format!(
                "{event} needs \"<player's UUID or -> <x> <y> <z> <world>\""
            ))
        })
}

impl State {
    /// Another plugin asks whether somebody (`-`: anybody at all) may use a block; cancelled
    /// means no. Also answers for players who are not on the server.
    pub fn on_check(&self, ctx: &Ctx<'_>, e: &mut <Custom as EventKind>::Event<'_>) -> Result<()> {
        // Refused first: whoever asks must not read a failure as a yes.
        let query = read(e.data(), "lockblock:check").inspect_err(|_| e.cancel())?;
        let World(world) = World::find(query.world).inspect_err(|_| e.cancel())?;
        crate::view!(self, ctx, world => settings, view);
        if view.state(query.pos).is_none() {
            // Not the owner of the block, or no chunk: no answer is a refusal.
            e.cancel();
            return Ok(());
        }
        let Some(protection) = view.finder().find(query.pos, Search::All) else {
            return Ok(());
        };
        let days = settings.values.expiry_days;
        let allowed = query.player.is_some_and(|uuid| match visitor(uuid) {
            Some(who) => self.rules.access(&protection, &who, days).is_allowed(),
            None => self.rules.lets_absent(&protection, uuid, days),
        });
        if !allowed {
            e.cancel();
        }
        Ok(())
    }

    /// Another plugin asks whether a player owns the protection of a block; cancelled means
    /// yes, so that no answer is a no.
    pub fn on_owner(&self, ctx: &Ctx<'_>, e: &mut <Custom as EventKind>::Event<'_>) -> Result<()> {
        let query = read(e.data(), "lockblock:owner")?;
        let Some(player) = query.player else {
            return Ok(());
        };
        let World(world) = World::find(query.world)?;
        crate::view!(self, ctx, world => settings, view);
        // Only signs on the block itself: a sign on a connected container makes nobody the
        // owner of this one.
        let finder = Finder {
            connect: false,
            ..view.finder()
        };
        let protection = finder.find(query.pos, Search::Main);
        if protection.is_some_and(|p| self.owned_by(&p, player)) {
            e.cancel();
        }
        Ok(())
    }

    fn owned_by(&self, protection: &Protection, player: u128) -> bool {
        let Some(owner) = protection.owner() else {
            return false;
        };
        match visitor(player) {
            Some(who) => self.rules.is_owner(protection, &who),
            None => counts_absent(&owner.profile, player),
        }
    }
}

/// The data of a `lockblock:check` event.
#[derive(Debug, PartialEq)]
struct Query<'a> {
    player: Option<u128>,
    pos: Pos,
    world: &'a str,
}

impl<'a> Query<'a> {
    fn parse(text: &'a str) -> Option<Query<'a>> {
        let mut words = text.splitn(5, ' ');
        let player = match words.next()? {
            "-" => None,
            uuid => Some(parse_uuid(uuid)?),
        };
        let mut number = || words.next()?.parse::<i32>().ok();
        let pos = Pos::new(number()?, number()?, number()?);
        let world = words.next().filter(|w| !w.is_empty())?;
        Some(Query { player, pos, world })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::sign::format_uuid;

    #[test]
    fn queries_are_read_strictly() {
        let query = Query::parse("- 1 -64 3 minecraft:overworld").unwrap();
        assert_eq!(query.player, None);
        assert_eq!(query.pos, Pos::new(1, -64, 3));
        assert_eq!(query.world, "minecraft:overworld");
        let uuid = "00000000-0000-0000-0000-000000000007";
        let text = format!("{uuid} 1 2 3 world");
        let query = Query::parse(&text).unwrap();
        assert_eq!(format_uuid(query.player.unwrap()), uuid);
        for wrong in ["", "x 1 2 3 w", "- 1 2 3", "- 1 2 z w", "- 1 2 3 "] {
            assert_eq!(Query::parse(wrong), None, "{wrong}");
        }
    }
}
