//! Hoppers, redstone, and mobs that open doors and chests.

use soulshale_plugin::abi::ai::nav_flag;
use soulshale_plugin::abi::blocks::signal_kind;
use soulshale_plugin::event::{
    CrafterCraftEvent, DispenseEvent, GameSignalEvent, ItemMoveEvent, PhysicsEvent,
};
use soulshale_plugin::{Ctx, Event as _, Key, Owner, Result, raw, scheduler};

use crate::config::Attack;
use crate::events::doors::Sound;
use crate::logic::finder::Blocks as _;
use crate::logic::pos::{Dir, Pos};
use crate::logic::states::{Class, Info};
use crate::state::State;
use crate::world::View;

/// What a copper golem forgets for a while when a chest is not for it: that it may carry
/// items. It then leaves the chest and looks for another one.
const GOLEM_PAUSE: &str =
    "{Brain:{memories:{\"minecraft:transport_items_cooldown_ticks\":{value:140}}}}";

/// The ticks a mob that opened a protected door uses no doors.
const DOOR_PAUSE: u64 = 200;

impl State {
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

    /// Redstone makes a dispenser or dropper throw an item out.
    pub fn on_dispense(&self, ctx: &Ctx<'_>, e: &mut DispenseEvent<'_>) -> Result<()> {
        crate::view!(self, ctx, e.world() => settings, view);
        if !self.machines(&view, e.pos().into()).redstone {
            e.cancel();
        }
        Ok(())
    }

    /// Redstone makes a crafter craft, which throws the result out.
    pub fn on_craft(&self, ctx: &Ctx<'_>, e: &mut CrafterCraftEvent<'_>) -> Result<()> {
        crate::view!(self, ctx, e.world() => settings, view);
        if !self.machines(&view, e.pos().into()).redstone {
            e.cancel();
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
        let own_block = settings.states.same_block(e.state(), e.source_state());
        if would_move(&view, at, info, own_block)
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
}

/// Whether a neighbour update opens or closes a door, trapdoor or fence gate. Most updates
/// do not, and this costs far less than a search. `own_block` says that the update comes from
/// exactly the same block; a door ignores those, but not those of a copper door of another age.
fn would_move(view: &View<'_>, at: Pos, info: Info, own_block: bool) -> bool {
    let is_door = info.class() == Class::Door;
    if is_door && own_block {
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
