//! What players write on signs: new protections, changes and refusals.

use std::sync::Arc;

use soulshale_plugin::abi::blocks::destroy_flag;
use soulshale_plugin::abi::item_stack;
use soulshale_plugin::event::SignChangeEvent;
use soulshale_plugin::{Ctx, Event as _, Owner, Result, Text, Uuid, WorldHandle, raw, scheduler};

use crate::access::Visitor;
use crate::logic::finder::{Blocks, Protection, Search};
use crate::logic::pos::Pos;
use crate::logic::sign::{Kind, Sign, side_lines, strip_codes};
use crate::messages::Msg;
use crate::permissions as node;
use crate::state::State;
use crate::world::View;

impl State {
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
        let joined: Vec<Protection> = view.finder().joined_by_new_sign(at).collect();
        // One that is somebody else's decides.
        let owned = joined.iter().filter(|p| p.main_sign().is_some());
        let protection = owned
            .clone()
            .find(|p| !self.rules.is_owner(p, &who))
            .or_else(|| owned.clone().next());
        let outcome = match protection {
            Some(p) => self.edit(&who, p, &mut change),
            None => self.claim(&view, &who, at, joined.first(), &mut change)?,
        };
        let before = match outcome {
            Outcome::Keep(note) => {
                if let Some(note) = note {
                    self.tell(values, who.uuid, note, &[&who.name]);
                }
                change.write(e);
                if change.makes_a_protection_side() {
                    State::sparkle(values, who.uuid, at);
                    Before::Light
                } else {
                    Before::Save
                }
            }
            Outcome::Refuse { note, remove } => {
                e.cancel();
                if let Some(note) = note {
                    self.tell(values, who.uuid, note, &[]);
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
                Before::Save | Before::Light => {
                    if let Some(mut protection) = view.finder().find(at, Search::All) {
                        state.update_signs(&view, &mut protection);
                        if matches!(what, Before::Light) {
                            view.light_up(at)?;
                        }
                    }
                }
                Before::Clear => view.forget_sign(at)?,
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
    if view.info(at).class() == crate::logic::states::Class::Sign {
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
    /// The same, for a new protection sign: its writing is made readable.
    Light,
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

    /// Whether the front of a sign becomes part of a protection.
    fn makes_a_protection_side(&self) -> bool {
        self.front && self.old.is_none() && self.new.is_some()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_become_json() {
        assert_eq!(json_string("a\"b\\é\n"), "\"a\\\"b\\\\é\\u000a\"");
    }
}
