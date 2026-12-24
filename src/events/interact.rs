//! Right clicks on protected blocks and signs.

use std::sync::Arc;

use soulshale_plugin::abi::events::interact;
use soulshale_plugin::abi::game_mode;
use soulshale_plugin::abi::hand;
use soulshale_plugin::event::{InteractEvent, LecternEvent};
use soulshale_plugin::{Ctx, Event as _, Player, Result, Uuid};

use crate::access::{Access, Visitor};
use crate::events::doors::{self, Sound};
use crate::logic::finder::{Protection, Search};
use crate::logic::pos::{Dir, Pos};
use crate::logic::sign::Kind;
use crate::logic::states::{Class, Info};
use crate::messages::Msg;
use crate::permissions as node;
use crate::players::Last;
use crate::state::{State, world_of};
use crate::world::View;

/// A click on a protected block.
struct Click<'a> {
    view: &'a View<'a>,
    who: &'a Visitor,
    at: Pos,
    info: Info,
    off_hand: bool,
    access: Access,
}

impl State {
    /// A player clicks a block.
    pub fn on_interact(self: &Arc<State>, ctx: &Ctx<'_>, e: &mut InteractEvent<'_>) -> Result<()> {
        if e.action() != interact::USE_ON_BLOCK {
            return Ok(());
        }
        crate::view!(self, ctx, e.world() => settings, view);
        let at: Pos = e.pos().into();
        if self.keeps_shelf_row(&view, e, at)? {
            return Ok(());
        }
        let Some(mut protection) = view.finder().find(at, Search::All) else {
            if self.place_sign(&view, e, Kind::Private)? {
                e.cancel();
            }
            return Ok(());
        };
        let Some(who) = Visitor::of(e.player(), e.world()) else {
            return Ok(());
        };
        self.update_signs(&view, &mut protection);
        let info = settings.states.get(e.state());
        let mut access = self
            .rules
            .access(&protection, &who, settings.values.expiry_days);
        if access == Access::Denied && info.class() == Class::Sign && who.can(node::ADMIN) {
            // Admins change signs, also without the permission to use what they protect.
            access = Access::Bypassed;
        }
        let click = Click {
            view: &view,
            who: &who,
            at,
            info,
            off_hand: e.hand() == hand::OFF,
            access,
        };
        if !click.off_hand {
            self.players.set_last(
                who.uuid,
                Last {
                    owner: protection.owner_name().to_owned(),
                    class: protection.class,
                    access,
                    pos: at,
                },
            );
        }
        if access.is_allowed() {
            self.allowed(&click, &protection, e)
        } else {
            self.denied(&click, &protection, e)
        }
    }

    /// Keeps a player from a shelf that would swap items with somebody else's shelf.
    fn keeps_shelf_row(&self, view: &View<'_>, e: &mut InteractEvent<'_>, at: Pos) -> Result<bool> {
        let info = view.settings.states.get(e.state());
        if !info.chained() {
            return Ok(false);
        }
        let Some(who) = Visitor::of(e.player(), view.world) else {
            return Ok(false);
        };
        let values = &view.settings.values;
        let Some(kept) = view
            .finder()
            .shelf_row(at, info)
            .find(|p| !self.rules.access(p, &who, values.expiry_days).is_allowed())
        else {
            return Ok(false);
        };
        e.cancel();
        if e.hand() != hand::OFF {
            self.tell(values, who.uuid, Msg::NoAccess, &[kept.owner_name()]);
        }
        Ok(true)
    }

    fn allowed(
        self: &Arc<State>,
        click: &Click<'_>,
        protection: &Protection,
        e: &mut InteractEvent<'_>,
    ) -> Result<()> {
        let (view, who) = (click.view, click.who);
        let values = &view.settings.values;
        let clicked_sign = click.info.class() == Class::Sign;
        if !click.off_hand {
            match click.access {
                Access::Expired => self.tell(values, who.uuid, Msg::Expired, &[]),
                // Everybody may read a lectern.
                Access::Bypassed if !clicked_sign && !click.info.has_book() => {
                    self.tell(values, who.uuid, Msg::Bypassed, &[protection.owner_name()]);
                }
                _ => {}
            }
        }
        if clicked_sign {
            if click.access != Access::Owner && !who.can(node::ADMIN) {
                e.cancel();
                return Ok(());
            }
            self.players.select(who.uuid, view.world, click.at);
            if click.off_hand || view.ctx.entity(who.uuid).sneaking()? {
                e.cancel();
            }
            return Ok(());
        }
        // A protection nobody owns is claimed like a free block.
        let kind = match protection.owner() {
            Some(_) => Kind::MoreUsers,
            None => Kind::Private,
        };
        if click.access == Access::Owner && self.place_sign(view, e, kind)? {
            e.cancel();
            return Ok(());
        }
        if !click.info.protectable() {
            return Ok(());
        }
        let Some(open) = doors::is_open(view, protection) else {
            return Ok(());
        };
        if uses_item_sneaking(view.ctx, who.uuid)? || is_spectator(who.uuid)? {
            return Ok(());
        }
        e.cancel();
        if click.off_hand {
            return Ok(());
        }
        let towards = Dir::from_yaw(view.ctx.entity(who.uuid).location()?.yaw);
        doors::set_open(
            view,
            protection,
            !open,
            Some(towards),
            Sound::ClickedBy(who.uuid),
        )?;
        if open {
            return Ok(());
        }
        self.close_later(view, protection)
    }

    /// Keeps a player out.
    fn denied(
        &self,
        click: &Click<'_>,
        protection: &Protection,
        e: &mut InteractEvent<'_>,
    ) -> Result<()> {
        if click.info.lectern() {
            // Everybody may read; the events of the lectern keep the book on it.
            let item = e.item();
            let is_book =
                !item.is_empty() && click.view.settings.keys.books.contains(&item.kind()?);
            if click.info.has_book() || !is_book {
                return Ok(());
            }
        }
        e.cancel();
        if !click.off_hand {
            let message = if click.info.class() == Class::Sign {
                Msg::IsClaimedBy
            } else {
                Msg::NoAccess
            };
            let values = &click.view.settings.values;
            self.tell(values, click.who.uuid, message, &[protection.owner_name()]);
        }
        Ok(())
    }

    /// A player takes a book from a lectern or puts one on it. Reading is free.
    pub fn on_lectern(&self, ctx: &Ctx<'_>, e: &mut LecternEvent<'_>) -> Result<()> {
        let world = world_of(e.player())?;
        crate::view!(self, ctx, world => settings, view);
        let Some(protection) = view.finder().find(e.pos().into(), Search::All) else {
            return Ok(());
        };
        let Some(who) = Visitor::of(e.player(), world) else {
            return Ok(());
        };
        let values = &settings.values;
        match self.rules.access(&protection, &who, values.expiry_days) {
            Access::Denied => {
                e.cancel();
                self.tell(values, who.uuid, Msg::NoAccess, &[protection.owner_name()]);
            }
            Access::Bypassed => {
                self.tell(values, who.uuid, Msg::Bypassed, &[protection.owner_name()]);
            }
            Access::Expired => self.tell(values, who.uuid, Msg::Expired, &[]),
            Access::Owner | Access::Allowed => {}
        }
        Ok(())
    }
}

/// Whether a player looks at a block with something in a hand that sneaking would use.
pub fn uses_item_sneaking(ctx: &Ctx<'_>, player: Uuid) -> Result<bool> {
    let entity = ctx.entity(player);
    Ok(entity.sneaking()?
        && (!entity.slot("weapon.mainhand")?.is_empty()
            || !entity.slot("weapon.offhand")?.is_empty()))
}

/// Whether a player is a spectator, who moves nothing.
pub fn is_spectator(player: Uuid) -> Result<bool> {
    Ok(Player::new(player).info()?.game_mode == game_mode::SPECTATOR)
}
