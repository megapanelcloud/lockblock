//! What breaks, burns or moves blocks without a player: explosions, fire, mobs.

use soulshale_plugin::event::{ActionEvent, BlockChangeEvent, ChangeBlockEvent, ExplodeEvent};
use soulshale_plugin::{Ctx, Event as _, Key, Result};

use crate::config::Attack;
use crate::logic::finder::Search;
use crate::settings::Settings;
use crate::state::State;
use crate::world::Snapshot;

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
}
