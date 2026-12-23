//! The event `lockblock:check` of other plugins.

use soulshale_plugin::event::Custom;
use soulshale_plugin::{Ctx, Event as _, EventKind, Result, Uuid, World};

use crate::access::Visitor;
use crate::logic::finder::Search;
use crate::logic::pos::Pos;
use crate::logic::sign::parse_uuid;
use crate::state::{State, world_of};

impl State {
    /// Another plugin asks whether somebody (`-`: anybody at all) may use a block; cancelled
    /// means no.
    pub fn on_check(&self, ctx: &Ctx<'_>, e: &mut <Custom as EventKind>::Event<'_>) -> Result<()> {
        // Refused first: whoever asks must not read a failure as a yes.
        let Some(query) = std::str::from_utf8(e.data()).ok().and_then(Query::parse) else {
            e.cancel();
            return Err(soulshale_plugin::Error::msg(
                "lockblock:check needs \"<player's UUID or -> <x> <y> <z> <world>\"",
            ));
        };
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
        let allowed = query.player.map(Uuid::from_u128).is_some_and(|uuid| {
            let who = world_of(uuid).ok().and_then(|w| Visitor::of(uuid, w));
            who.is_some_and(|who| {
                self.rules
                    .access(&protection, &who, settings.values.expiry_days)
                    .is_allowed()
            })
        });
        if !allowed {
            e.cancel();
        }
        Ok(())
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
