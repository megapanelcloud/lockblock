//! Creates protections: with a click of a sign and with a sign written by hand.

use std::sync::Arc;

use soulshale_plugin::abi::blocks::{destroy_flag, set_mode};
use soulshale_plugin::abi::{game_mode, hand, item_stack};
use soulshale_plugin::event::{InteractEvent, SignChangeEvent};
use soulshale_plugin::{
    BlockState, Ctx, Event as _, Owner, Player, Result, Text, Uuid, WorldHandle, raw, scheduler,
};

use crate::access::Visitor;
use crate::finder::{Blocks, Protection, Search};
use crate::messages::Msg;
use crate::permissions as node;
use crate::pos::{Dir, Pos};
use crate::settings::SignItem;
use crate::sign::{Entry, Kind, Profile, Sign, side_lines, strip_codes};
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
        // The sign could also count for a door beside the block.
        if kind == Kind::Private
            && let Some(other) = finder.for_sign_on(holder)
            && !self.rules.is_owner(&other, &who)
        {
            Msg::CannotChangeSign.send(&view.settings.values, who.uuid, &[]);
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
        if kind == Kind::Private {
            self.count_created(view.ctx, who.uuid)?;
            Msg::ClaimedContainer.send(&view.settings.values, who.uuid, &[&who.name]);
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

    /// A player wrote on a sign.
    pub fn on_sign_change(
        self: &Arc<State>,
        ctx: &Ctx<'_>,
        e: &mut SignChangeEvent<'_>,
    ) -> Result<()> {
        crate::view!(self, ctx, e.world() => settings, view);
        let values = &settings.values;
        let at: Pos = e.pos().into();
        let mut change = Change::new(&view, at, e);
        if change.new.is_none() && change.old.is_none() {
            return Ok(());
        }
        let Some(who) = Visitor::of(e.player(), e.world()) else {
            return Ok(());
        };
        let outcome = match view.finder().for_new_sign(at) {
            Some(p) if p.main_sign().is_some() => self.edit(&who, &p, &mut change),
            other => self.claim(&view, &who, at, other.as_ref(), &mut change)?,
        };
        let before = match outcome {
            Outcome::Keep(note) => {
                if let Some(note) = note {
                    note.send(values, who.uuid, &[&who.name]);
                }
                change.write(e);
                Before::Save
            }
            Outcome::Refuse { note, remove } => {
                e.cancel();
                if let Some(note) = note {
                    note.send(values, who.uuid, &[]);
                }
                if !remove {
                    return Ok(());
                }
                Before::Remove(who.uuid)
            }
        };
        self.cache.clear();
        self.settle(e.world(), at, before)
    }

    /// The text of a sign at a protection changes.
    fn edit(&self, who: &Visitor, protection: &Protection, change: &mut Change) -> Outcome {
        let admin = who.can(node::ADMIN);
        if !admin && !self.rules.is_owner(protection, who) {
            return Outcome::refuse(Msg::CannotChangeSign);
        }
        if let Some(old) = change.old {
            if change.new != Some(old) {
                // The kind of a sign stays: it has to be broken for that.
                change.lines[0].clone_from(&change.old_header);
                change.new = Some(old);
            }
            if old == Kind::Private
                && change.front
                && !admin
                && let Some(owner) = protection.owner()
                && change.lines[1] != owner.text
            {
                let same = change.lines[1].trim() == owner.text.trim();
                change.lines[1].clone_from(&owner.text);
                return Outcome::Keep((!same).then_some(Msg::CannotEditOwner));
            }
            return Outcome::Keep(None);
        }
        if change.new == Some(Kind::Private) {
            return Outcome::Refuse {
                note: Some(Msg::AddMoreUsersSignInstead),
                // Not when the other side holds the names.
                remove: !change.is_protection,
            };
        }
        if !change.front && !change.is_protection {
            return Outcome::refuse(Msg::NotNearby);
        }
        Outcome::Keep(None)
    }

    /// The text of a sign makes a protection where there is none.
    fn claim(
        self: &Arc<State>,
        view: &View<'_>,
        who: &Visitor,
        at: Pos,
        ownerless: Option<&Protection>,
        change: &mut Change,
    ) -> Result<Outcome> {
        let refuse = |note: Msg, remove: bool| {
            Ok(Outcome::Refuse {
                note: Some(note),
                remove,
            })
        };
        let Some(kind) = change.new else {
            // An old protection sign that protects nothing any more becomes a plain one.
            if change.front {
                self.settle(view.world, at, Before::Clear)?;
            }
            return Ok(Outcome::Keep(None));
        };
        let remove = !change.is_protection;
        if !who.can(node::PROTECT) {
            return refuse(Msg::NoPermissionForClaim, remove);
        }
        if kind != Kind::Private || !change.front {
            // A `[More Users]` sign that lost its main sign may still be edited.
            return if ownerless.is_some() && change.old == Some(kind) {
                Ok(Outcome::Keep(None))
            } else {
                refuse(Msg::NotNearby, remove)
            };
        }
        let Some((block, protectable)) = view.finder().protectable_for_sign(at) else {
            return refuse(Msg::NotNearby, remove);
        };
        if !State::may_protect(who, protectable.class()) {
            return refuse(Msg::NoPermissionForClaim, remove);
        }
        if !State::may_build(who, at) {
            return refuse(Msg::CannotClaimHere, remove);
        }
        if !self.announce(view.ctx, who, block)? {
            return Ok(Outcome::Refuse { note: None, remove });
        }
        change.lines[1].clone_from(&who.name);
        self.count_created(view.ctx, who.uuid)?;
        Ok(Outcome::Keep(Some(Msg::ClaimedManually)))
    }

    /// Finishes a changed sign in the next tick, when the server has written its text.
    fn settle(self: &Arc<State>, world: WorldHandle, at: Pos, what: Before) -> Result<()> {
        let state = Arc::clone(self);
        scheduler::run_on(Owner::of_block(world, at.into()), 1, move |ctx| {
            crate::view!(state, ctx, world => settings, view);
            match what {
                Before::Save => {
                    if let Some(mut protection) = view.finder().find(at, Search::All) {
                        state.update_signs(&view, &mut protection);
                    }
                }
                Before::Clear => {
                    if let Some(tree) = view.block_entity(at) {
                        let changes = Sign::forget(&tree);
                        raw::blocks::merge_entity_nbt_bytes(
                            ctx,
                            world,
                            at.into(),
                            &changes.to_bytes(),
                        )?;
                    }
                }
                Before::Remove(player) => {
                    destroy_sign(&view, at, player)?;
                }
            }
            state.cache.clear();
            Ok(())
        })?;
        Ok(())
    }
}

/// Breaks a sign as a player would; other blocks stay.
pub fn destroy_sign(view: &View<'_>, at: Pos, player: Uuid) -> Result<()> {
    if view.info(at).class() == crate::states::Class::Sign {
        raw::blocks::destroy(
            view.ctx,
            view.world,
            at.into(),
            item_stack::EMPTY,
            player,
            destroy_flag::DROP_ITEMS | destroy_flag::EFFECTS,
        )?;
    }
    Ok(())
}

/// What happens to a changed sign in the next tick.
#[derive(Clone, Copy, Debug)]
enum Before {
    /// Names and UUIDs are saved.
    Save,
    /// The saved names are removed.
    Clear,
    /// The sign breaks.
    Remove(Uuid),
}

enum Outcome {
    Keep(Option<Msg>),
    Refuse { note: Option<Msg>, remove: bool },
}

impl Outcome {
    fn refuse(note: Msg) -> Outcome {
        Outcome::Refuse {
            note: Some(note),
            remove: false,
        }
    }
}

/// A side of a sign that gets a new text.
struct Change {
    front: bool,
    lines: [String; 4],
    /// The text the player sent.
    sent: [String; 4],
    old_header: String,
    /// The kind this side has now.
    old: Option<Kind>,
    /// The kind the new text makes.
    new: Option<Kind>,
    /// Whether the sign is one of a protection now, on any side.
    is_protection: bool,
}

impl Change {
    fn new(view: &View<'_>, at: Pos, e: &SignChangeEvent<'_>) -> Change {
        let tags = &view.settings.values.tags;
        let front = e.front();
        let mut lines: [String; 4] = Default::default();
        for (line, sent) in lines.iter_mut().zip(e.lines()) {
            *line = strip_codes(sent);
        }
        let tree = view.block_entity(at);
        let sign = tree.as_ref().and_then(|t| Sign::parse(tags, at, t));
        let [old_header, ..] = tree
            .as_ref()
            .map(|t| side_lines(t, front))
            .unwrap_or_default();
        let old = if front {
            sign.as_ref().map(|s| s.kind)
        } else {
            sign.as_ref().and_then(|_| tags.kind(&old_header))
        };
        Change {
            front,
            new: tags.kind(&lines[0]),
            old,
            // The word that stands there is kept, also one in another language.
            old_header: old.map_or(String::new(), |kind| kind.header(tags, &old_header)),
            is_protection: sign.is_some(),
            sent: lines.clone(),
            lines,
        }
    }

    /// Writes the lines back when the plugin changed them.
    fn write(&self, e: &mut SignChangeEvent<'_>) {
        if self.lines != self.sent {
            let lines: Vec<String> = self.lines.iter().map(|l| json_string(l)).collect();
            e.set_lines(&Text::json(format!("[{}]", lines.join(","))));
        }
    }
}

/// A text as a JSON string: the server takes no components here.
fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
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
    fn texts_become_json() {
        assert_eq!(json_string("a\"b\\é\n"), "\"a\\\"b\\\\é\\u000a\"");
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
