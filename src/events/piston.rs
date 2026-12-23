//! Pistons that move or break protected blocks, signs or supporting blocks.

use soulshale_plugin::abi::data::{block_type_flag, push_reaction};
use soulshale_plugin::event::PistonEvent;
use soulshale_plugin::{Ctx, Event as _, Result, raw};

use crate::logic::piston::{Glue, Reaction, pulled};
use crate::logic::pos::{Dir, Pos};
use crate::settings::Keys;
use crate::state::State;
use crate::world::{Snapshot, View};

impl State {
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
        if blocks.iter().any(|&p| finder.lost_with(p).next().is_some()) {
            e.cancel();
        }
        Ok(())
    }
}

/// What pistons do with the block at a position.
pub fn reaction(view: &View<'_>, keys: &Keys, pos: Pos) -> Reaction {
    let Some(state) = view.state(pos) else {
        return Reaction::Stops;
    };
    if keys.is_air(state) {
        return Reaction::Air;
    }
    if state == keys.slime {
        return Reaction::Sticks(Glue::Slime);
    }
    if state == keys.honey {
        return Reaction::Sticks(Glue::Honey);
    }
    let Ok(info) = raw::data::block_state_info(state) else {
        return Reaction::Stops;
    };
    let has_block_entity = raw::blocks::state_type(state)
        .and_then(raw::data::block_type)
        .is_ok_and(|t| t.flags & block_type_flag::BLOCK_ENTITY != 0);
    if info.destroy_speed < 0.0 || has_block_entity {
        return Reaction::Stops;
    }
    match info.push_reaction {
        push_reaction::NORMAL => Reaction::Moves,
        push_reaction::DESTROY => Reaction::Breaks,
        push_reaction::PUSH_ONLY => Reaction::PushOnly,
        _ => Reaction::Stops,
    }
}
