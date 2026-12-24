//! Hangs a finished sign on the block a player clicks with a sign.

use soulshale_plugin::abi::blocks::set_mode;
use soulshale_plugin::abi::{game_mode, hand};
use soulshale_plugin::event::InteractEvent;
use soulshale_plugin::{BlockState, Result, raw};

use crate::access::Visitor;
use crate::logic::pos::{Dir, Pos};
use crate::logic::sign::{Entry, Kind, Profile, Sign};
use crate::messages::Msg;
use crate::settings::SignItem;
use crate::state::State;
use crate::world::View;

/// The `rotation` of a standing sign that faces a player with this yaw.
#[allow(clippy::cast_possible_truncation, reason = "from 0 to 16")]
fn rotation(yaw: f32) -> u8 {
    let sixteenths = (f64::from(yaw) + 180.0).rem_euclid(360.0) * 16.0 / 360.0;
    (sixteenths + 0.5).floor() as u8 % 16
}

/// The state of a placed sign.
fn sign_state(wood: &str, face: Dir, yaw: f32, waterlogged: bool) -> String {
    if face == Dir::Up {
        let rotation = rotation(yaw);
        format!("{wood}_sign[rotation={rotation},waterlogged={waterlogged}]")
    } else {
        let facing = face.name();
        format!("{wood}_wall_sign[facing={facing},waterlogged={waterlogged}]")
    }
}

impl State {
    /// Hangs a finished sign on the block a player clicked with a sign in the hand, when the
    /// player may protect it. Returns whether a sign was placed.
    pub fn place_sign(&self, view: &View<'_>, e: &InteractEvent<'_>, kind: Kind) -> Result<bool> {
        if e.item().is_empty() {
            return Ok(false);
        }
        let Some(item) = view.settings.sign_item(e.item().kind()?) else {
            return Ok(false);
        };
        let player = view.ctx.player(e.player());
        let info = player.player().info()?;
        if !matches!(info.game_mode, game_mode::SURVIVAL | game_mode::CREATIVE)
            || player.entity().sneaking()?
        {
            return Ok(false);
        }
        let holder: Pos = e.pos().into();
        let finder = view.finder();
        let Some((block, protectable)) = finder.protectable(holder) else {
            return Ok(false);
        };
        let Some(face) = Dir::from_face(e.face()).filter(|&f| f != Dir::Down) else {
            return Ok(false);
        };
        let Some(who) = Visitor::of(e.player(), view.world) else {
            return Ok(false);
        };
        if !State::may_protect(&who, protectable.class()) {
            return Ok(false);
        }
        let at = holder.step(face);
        let Some(old) = view.state(at) else {
            return Ok(false);
        };
        let Some(waterlogged) = view.settings.keys.room_for_sign(old) else {
            return Ok(false);
        };
        // The sign could also count for a door or container beside the block.
        if finder
            .joined_by_sign_on(holder)
            .any(|other| !self.rules.is_owner(&other, &who))
        {
            self.tell(&view.settings.values, who.uuid, Msg::CannotChangeSign, &[]);
            return Ok(false);
        }
        if !State::may_build(&who, at) || !self.announce(view.ctx, &who, block)? {
            return Ok(false);
        }
        if !Self::write_new_sign(view, at, old, item, (face, waterlogged), kind, &who)? {
            return Ok(false);
        }
        self.cache.clear();
        if info.game_mode != game_mode::CREATIVE {
            let slot = if e.hand() == hand::OFF {
                "weapon.offhand"
            } else {
                "weapon.mainhand"
            };
            let entity = player.entity();
            let stack = entity.slot(slot)?;
            stack.set_count(stack.count()?.saturating_sub(1))?;
            entity.set_slot(slot, &stack)?;
        }
        let values = &view.settings.values;
        if let Err(e) = view.light_up(at) {
            soulshale_plugin::warn!("cannot colour the sign at {at:?}: {e}");
        }
        State::sparkle(values, who.uuid, at);
        if kind == Kind::Private {
            self.count_created(view.ctx, who.uuid)?;
            self.tell(values, who.uuid, Msg::ClaimedContainer, &[&who.name]);
        }
        Ok(true)
    }

    /// Puts a written sign into the free block `at`; `false` when it does not hold there.
    fn write_new_sign(
        view: &View<'_>,
        at: Pos,
        old: u32,
        item: &SignItem,
        (face, waterlogged): (Dir, bool),
        kind: Kind,
        who: &Visitor,
    ) -> Result<bool> {
        let (ctx, world) = (view.ctx, view.world);
        let yaw = ctx.entity(who.uuid).location()?.yaw;
        let state = BlockState::parse(&sign_state(&item.wood, face, yaw, waterlogged))?;
        if !raw::blocks::can_survive(ctx, world, at.into(), state.0)?
            || !raw::blocks::set(ctx, world, at.into(), state.0, set_mode::UPDATE)?
        {
            return Ok(false);
        }
        let tags = &view.settings.values.tags;
        let first = match kind {
            Kind::Private => Profile::player(who.name.clone(), Some(who.uuid.to_u128())),
            Kind::MoreUsers => Profile::Redstone,
        };
        let empty = || Entry::new(tags, Profile::player("", None));
        let sign = Sign {
            pos: at,
            kind,
            entries: vec![Entry::new(tags, first), empty(), empty()],
            stale: true,
        };
        if let Err(e) = view.save_sign(&sign) {
            // No sign without its text: the player keeps the item.
            raw::blocks::set(ctx, world, at.into(), old, set_mode::UPDATE)?;
            return Err(e);
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standing_signs_face_the_player() {
        // A player who looks south (0) reads a sign that faces north (8).
        for (yaw, expected) in [(0.0, 8), (180.0, 0), (-180.0, 0), (90.0, 12), (-90.0, 4)] {
            assert_eq!(rotation(yaw), expected, "{yaw}");
        }
        assert_eq!(rotation(168.0), 15);
        assert_eq!(rotation(170.0), 0);
        assert_eq!(rotation(720.0 + 45.0), 10);
    }

    #[test]
    fn signs_are_placed_on_the_clicked_side() {
        assert_eq!(
            sign_state("minecraft:oak", Dir::Up, 180.0, true),
            "minecraft:oak_sign[rotation=0,waterlogged=true]"
        );
        assert_eq!(
            sign_state("minecraft:oak", Dir::East, 0.0, false),
            "minecraft:oak_wall_sign[facing=east,waterlogged=false]"
        );
    }
}
