//! Players who break and place blocks.

use std::sync::Arc;

use soulshale_plugin::event::PlayerBlockEvent;
use soulshale_plugin::{Ctx, Event as _, Owner, Result, Uuid, WorldHandle, scheduler};

use crate::access::{Visitor, is_expired};
use crate::events::sign_change::destroy_sign;
use crate::logic::finder::{Blocks, Protection, Search};
use crate::logic::pos::{Dir, Pos};
use crate::logic::sign::Kind;
use crate::logic::states::Class;
use crate::messages::Msg;
use crate::permissions as node;
use crate::state::State;
use crate::world::View;

impl State {
    /// A player breaks a block.
    pub fn on_break(self: &Arc<State>, ctx: &Ctx<'_>, e: &mut PlayerBlockEvent<'_>) -> Result<()> {
        crate::view!(self, ctx, e.world() => settings, view);
        let at: Pos = e.pos().into();
        let Some(protection) = view.finder().find(at, Search::All) else {
            return Ok(());
        };
        let Some(who) = Visitor::of(e.player(), e.world()) else {
            return Ok(());
        };
        let values = &settings.values;
        if !self.rules.is_owner(&protection, &who) {
            if who.can(node::ADMIN) {
                Msg::Bypassed.send(values, who.uuid, &[protection.owner_name()]);
            } else if is_expired(&protection, values.expiry_days) {
                Msg::Expired.send(values, who.uuid, &[]);
            } else {
                e.cancel();
                Msg::NoAccess.send(values, who.uuid, &[protection.owner_name()]);
                return Ok(());
            }
        }
        self.cache.clear();
        if protection.main_sign().is_some_and(|s| s.pos == at) {
            self.break_other_signs(e.world(), at, &protection, who.uuid)?;
        }
        Ok(())
    }

    /// The `[More Users]` signs go with the main sign, once that is really gone.
    fn break_other_signs(
        self: &Arc<State>,
        world: WorldHandle,
        main: Pos,
        protection: &Protection,
        player: Uuid,
    ) -> Result<()> {
        let others = protection.signs.iter().filter(|s| s.pos != main);
        if others.clone().any(|s| s.kind == Kind::Private) {
            return Ok(());
        }
        let others: Vec<Pos> = others.map(|s| s.pos).collect();
        if others.is_empty() {
            return Ok(());
        }
        let state = Arc::clone(self);
        scheduler::run_on(Owner::of_block(world, main.into()), 1, move |ctx| {
            crate::view!(state, ctx, world => settings, view);
            if view.sign(main).is_none() {
                for &at in &others {
                    if view.sign(at).is_some_and(|s| s.kind == Kind::MoreUsers) {
                        destroy_sign(&view, at, player)?;
                    }
                }
            }
            state.cache.clear();
            Ok(())
        })?;
        Ok(())
    }

    /// A player places a block.
    pub fn on_place(&self, ctx: &Ctx<'_>, e: &mut PlayerBlockEvent<'_>) -> Result<()> {
        let Some(info) = self.peek(|s| s.states.get(e.state())) else {
            return Ok(());
        };
        if info.class() == Class::None {
            return Ok(());
        }
        self.cache.clear();
        if !info.protectable() {
            return Ok(());
        }
        crate::view!(self, ctx, e.world() => settings, view);
        let at: Pos = e.pos().into();
        let Some(who) = Visitor::of(e.player(), e.world()) else {
            return Ok(());
        };
        let values = &settings.values;
        if let Some(protection) = self.joins_someone_elses(&view, at, e.state(), &who) {
            if who.can(node::ADMIN) {
                Msg::Bypassed.send(values, who.uuid, &[protection.owner_name()]);
            } else {
                e.cancel();
                Msg::NoAccess.send(values, who.uuid, &[protection.owner_name()]);
            }
            return Ok(());
        }
        if values.chest_hint
            && settings.keys.is_chest(e.state())
            && State::may_protect(&who, Class::Container)
            && self.players.wants_hint(who.uuid)
            && State::may_build(&who, at)
            && view.finder().find(at, Search::Main).is_none()
        {
            Msg::ChestHint.send(values, who.uuid, &[]);
        }
        Ok(())
    }

    /// The protection of somebody else that a placed container or door would become a part of.
    fn joins_someone_elses(
        &self,
        view: &View<'_>,
        at: Pos,
        placed: u32,
        who: &Visitor,
    ) -> Option<Protection> {
        let info = view.settings.states.get(placed);
        let finder = view.finder();
        let sides: &[Dir] = match info.class() {
            Class::Container if finder.connect => &Dir::ALL,
            Class::Container => &[info.pair()?],
            Class::Door => &Dir::HORIZONTAL,
            _ => &[],
        };
        sides
            .iter()
            .map(|&side| at.step(side))
            .filter(|&next| view.info(next).same_type(info))
            .filter_map(|next| finder.find(next, Search::Main))
            .find(|protection| !self.rules.is_owner(protection, who))
    }
}
