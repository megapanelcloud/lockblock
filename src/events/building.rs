//! Players who break and place blocks.

use std::sync::Arc;

use soulshale_plugin::event::PlayerBlockEvent;
use soulshale_plugin::{Ctx, Event as _, Owner, Result, Uuid, WorldHandle, scheduler};

use crate::access::Visitor;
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
        let finder = view.finder();
        let lost: Vec<Protection> = finder.lost_with(at).collect();
        if lost.is_empty() {
            return Ok(());
        }
        let Some(who) = Visitor::of(e.player(), e.world()) else {
            return Ok(());
        };
        if !self.may_break(&view, e, &who, &lost) {
            return Ok(());
        }
        self.cache.clear();
        for protection in &lost {
            if protection.main_sign().is_some_and(|s| s.pos == at) {
                self.break_other_signs(e.world(), at, protection, who.uuid)?;
            }
        }
        Ok(())
    }

    /// Whether a player may end all these protections; cancels the event when not.
    fn may_break(
        &self,
        view: &View<'_>,
        e: &mut PlayerBlockEvent<'_>,
        who: &Visitor,
        lost: &[Protection],
    ) -> bool {
        let values = &view.settings.values;
        let mut others = lost.iter().filter(|p| !self.rules.is_owner(p, who));
        let Some(first) = others.clone().next() else {
            return true;
        };
        if who.can(node::ADMIN) {
            self.tell(values, who.uuid, Msg::Bypassed, &[first.owner_name()]);
        } else if let Some(kept) = others.find(|p| !self.rules.is_expired(p, values.expiry_days)) {
            e.cancel();
            self.tell(values, who.uuid, Msg::NoAccess, &[kept.owner_name()]);
            return false;
        } else {
            self.tell(values, who.uuid, Msg::Expired, &[]);
        }
        true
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
                self.tell(values, who.uuid, Msg::Bypassed, &[protection.owner_name()]);
            } else {
                e.cancel();
                self.tell(values, who.uuid, Msg::NoAccess, &[protection.owner_name()]);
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
            self.tell(values, who.uuid, Msg::ChestHint, &[]);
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
