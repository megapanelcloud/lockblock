//! Everything that is no player: explosions, pistons, fire, mobs, hoppers and redstone.

use soulshale_plugin::abi::ai::nav_flag;
use soulshale_plugin::abi::blocks::signal_kind;
use soulshale_plugin::event::Custom;
use soulshale_plugin::event::{
    ActionEvent, BlockChangeEvent, ChangeBlockEvent, ExplodeEvent, GameSignalEvent, ItemMoveEvent,
    PhysicsEvent, PistonEvent,
};
use soulshale_plugin::{
    Ctx, Event as _, EventKind, Key, Owner, Result, Uuid, World, raw, scheduler,
};

use crate::access::Visitor;
use crate::config::Attack;
use crate::doors::Sound;
use crate::finder::{Blocks as _, Search};
use crate::piston::{pulled, reaction};
use crate::pos::{Dir, Pos};
use crate::settings::Settings;
use crate::sign::parse_uuid;
use crate::state::{State, world_of};
use crate::states::{Class, Info};
use crate::world::{Snapshot, View};

/// What a copper golem forgets for a while when a chest is not for it: that it may carry
/// items. It then leaves the chest and looks for another one.
const GOLEM_PAUSE: &str =
    "{Brain:{memories:{\"minecraft:transport_items_cooldown_ticks\":{value:140}}}}";

/// The ticks a mob that opened a protected door uses no doors.
const DOOR_PAUSE: u64 = 200;

/// The attack of an explosion's source.
fn explosion(settings: &Settings, source: Option<Key>) -> Attack {
    let keys = &settings.keys;
    match source {
        None => Attack::BlockExplosion,
        Some(k) if k == keys.tnt || k == keys.tnt_minecart => Attack::Tnt,
        Some(k) if k == keys.creeper => Attack::Creeper,
        Some(k) if k == keys.fireball => Attack::Ghast,
        Some(_) => Attack::Unknown,
    }
}

impl State {
    /// An explosion breaks blocks: protected ones stay.
    pub fn on_explode(&self, ctx: &Ctx<'_>, e: &mut ExplodeEvent<'_>) -> Result<()> {
        let blocks = e.blocks();
        if blocks.is_empty() {
            return Ok(());
        }
        crate::view!(self, ctx, e.world() => settings, view);
        if !settings.values.allow.is_empty() {
            let source = (e.source().to_u128() != 0)
                .then(|| ctx.entity(e.source()).kind().unwrap_or(Key::NONE));
            if settings.values.allow.allows(explosion(&settings, source)) {
                return Ok(());
            }
        }
        let snapshot = Snapshot::around(view, blocks.iter().map(|&p| p.into()));
        if !snapshot.may_hold_protections() {
            return Ok(());
        }
        let finder = snapshot.finder();
        for (destroy, &pos) in e.destroy().iter_mut().zip(blocks) {
            if *destroy != 0 && finder.find(pos.into(), Search::All).is_some() {
                *destroy = 0;
            }
        }
        Ok(())
    }

    /// A piston moves or breaks blocks.
    pub fn on_piston(&self, ctx: &Ctx<'_>, e: &mut PistonEvent<'_>) -> Result<()> {
        let mut blocks: Vec<Pos> = (e.moved().iter().chain(e.broken()))
            .map(|&p| p.into())
            .collect();
        crate::view!(self, ctx, e.world() => settings, view);
        if blocks.is_empty() && !e.extending() {
            let keys = &settings.keys;
            if let Some(facing) = Dir::from_face(e.facing())
                && keys.is_sticky_piston(e.state())
            {
                blocks = pulled(e.pos().into(), facing, |p| reaction(&view, keys, p));
            }
        }
        if blocks.is_empty() {
            return Ok(());
        }
        let snapshot = Snapshot::around(view, blocks.iter().copied());
        if !snapshot.may_hold_protections() {
            return Ok(());
        }
        let finder = snapshot.finder();
        if blocks
            .iter()
            .any(|&p| finder.find(p, Search::All).is_some())
        {
            e.cancel();
        }
        Ok(())
    }

    /// A mob changes a block.
    pub fn on_change_block(&self, ctx: &Ctx<'_>, e: &mut ChangeBlockEvent<'_>) -> Result<()> {
        crate::view!(self, ctx, e.world() => settings, view);
        let kind = Key::from_raw(e.kind());
        if kind == settings.keys.player {
            return Ok(());
        }
        let attack = if kind == settings.keys.enderman {
            Attack::Enderman
        } else {
            Attack::Unknown
        };
        if !settings.values.allow.allows(attack)
            && view.finder().find(e.pos().into(), Search::All).is_some()
        {
            e.cancel();
        }
        Ok(())
    }

    /// Fire burns a block.
    pub fn on_burn(&self, ctx: &Ctx<'_>, e: &mut BlockChangeEvent<'_>) -> Result<()> {
        crate::view!(self, ctx, e.world() => settings, view);
        if view.finder().find(e.pos().into(), Search::All).is_some() {
            e.cancel();
        }
        Ok(())
    }

    /// A zombie breaks a door.
    pub fn on_break_door(&self, ctx: &Ctx<'_>, e: &mut ActionEvent<'_>) -> Result<()> {
        let world = ctx.entity(e.entity()).location()?.world;
        crate::view!(self, ctx, world => settings, view);
        if view.finder().find(e.pos().into(), Search::All).is_some() {
            e.cancel();
        }
        Ok(())
    }

    /// A hopper moves an item.
    pub fn on_move_item(&self, ctx: &Ctx<'_>, e: &mut ItemMoveEvent<'_>) -> Result<()> {
        crate::view!(self, ctx, e.world() => settings, view);
        for place in [e.from(), e.to()] {
            if !self.machines(&view, Pos::containing(place)).redstone {
                e.cancel();
                return Ok(());
            }
        }
        Ok(())
    }

    /// A block next to a door changes: redstone may move the door.
    pub fn on_physics(&self, ctx: &Ctx<'_>, e: &mut PhysicsEvent<'_>) -> Result<()> {
        let Some(info) = self.peek(|s| s.states.get(e.state())) else {
            return Ok(());
        };
        if !info.openable() {
            return Ok(());
        }
        crate::view!(self, ctx, e.world() => settings, view);
        let at = e.pos().into();
        if would_move(&view, at, info, settings.states.get(e.source_state()))
            && !self.machines_at_door(&view, at, info).redstone
        {
            e.cancel();
        }
        Ok(())
    }

    /// A mob opened a door or chest: the server asks nobody before it does.
    pub fn on_signal(&self, ctx: &Ctx<'_>, e: &GameSignalEvent<'_>) -> Result<()> {
        let event = Key::from_raw(e.event());
        let Some((is_door, is_chest)) = self.peek(|s| {
            let allow = s.values.allow;
            (
                event == s.keys.block_open && !allow.allows(Attack::Villager),
                event == s.keys.container_open && !allow.allows(Attack::Golem),
            )
        }) else {
            return Ok(());
        };
        if !(is_door || is_chest) || e.entity().to_u128() == 0 {
            return Ok(());
        }
        crate::view!(self, ctx, e.world() => settings, view);
        let (at, mob) = (Pos::containing(e.at()), e.entity());
        let kind = ctx.entity(mob).kind()?;
        if kind == settings.keys.player || (is_chest && kind != settings.keys.copper_golem) {
            return Ok(());
        }
        let machines = if is_door {
            self.machines_at_door(&view, at, view.info(at))
        } else {
            self.machines(&view, at)
        };
        if machines.everyone || (is_chest && machines.golems) {
            return Ok(());
        }
        if is_chest {
            return raw::entities::merge_nbt(ctx, mob, GOLEM_PAUSE);
        }
        self.close(ctx, e.world(), at, Sound::Silent)?;
        // A mob walks in this tick as if the door stood open: it has to lose its path, and
        // finds none through doors for a while.
        let flags = raw::ai::nav_flags(ctx, mob)?;
        raw::ai::set_nav_flags(ctx, mob, flags & !nav_flag::OPEN_DOORS)?;
        // No path to where it stands already is fine too.
        let _ = raw::ai::navigate(ctx, mob, ctx.entity(mob).location()?.pos, 0.5);
        scheduler::run_on(Owner::of_entity(mob), DOOR_PAUSE, move |ctx| {
            let flags = raw::ai::nav_flags(ctx, mob)?;
            raw::ai::set_nav_flags(ctx, mob, flags | nav_flag::OPEN_DOORS)
        })?;
        Ok(())
    }

    /// Another plugin asks whether somebody (`-`: anybody at all) may use a block; cancelled
    /// means no.
    pub fn on_check(&self, ctx: &Ctx<'_>, e: &mut <Custom as EventKind>::Event<'_>) -> Result<()> {
        let Some(query) = std::str::from_utf8(e.data()).ok().and_then(Query::parse) else {
            return Err(soulshale_plugin::Error::msg(
                "lockblock:check needs \"<player's UUID or -> <x> <y> <z> <world>\"",
            ));
        };
        let World(world) = World::find(query.world)?;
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

/// Whether a neighbour update from a block of the kind `source` opens or closes a door,
/// trapdoor or fence gate. Most updates do not, and this costs far less than a search.
fn would_move(view: &View<'_>, at: Pos, info: Info, source: Info) -> bool {
    let is_door = info.class() == Class::Door;
    if is_door && source.same_type(info) {
        return false;
    }
    // When the server does not say, the protection decides.
    let signal = |pos: Pos| {
        raw::blocks::signal(view.ctx, view.world, pos.into(), 0, signal_kind::NEIGHBOR)
            .map_or(!info.powered(), |strength| strength > 0)
    };
    let other = if info.upper() { Dir::Down } else { Dir::Up };
    let powered = signal(at) || (is_door && signal(at.step(other)));
    powered != info.powered()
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
    use crate::sign::format_uuid;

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
