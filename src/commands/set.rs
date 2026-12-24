//! `/lockblock set`: changes a line of a sign.

use std::sync::Arc;

use soulshale_plugin::{Ctx, Invocation, Player, Result, Sender, Uuid};

use super::{looked_at, reply};
use crate::access::Visitor;
use crate::logic::finder::{Blocks, Search};
use crate::logic::sign::{Entry, Kind, MAX_LINE, MAX_NAME, Profile, strip_codes};
use crate::messages::Msg;
use crate::permissions as node;
use crate::settings::Settings;
use crate::state::State;
use crate::world::View;

impl State {
    pub(super) fn set_line(self: &Arc<State>, ctx: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
        let Some(settings) = self.settings() else {
            return Ok(0);
        };
        let Sender::Player(uuid) = inv.sender() else {
            reply(inv, &settings, Msg::CannotBeUsedByConsole, &[])?;
            return Ok(0);
        };
        let result = self.try_set_line(ctx, inv, &settings, uuid)?;
        self.tell(&settings.values, uuid, result, &[]);
        Ok(i32::from(result == Msg::UpdatedSign))
    }

    fn try_set_line(
        &self,
        ctx: &Ctx<'_>,
        inv: &Invocation<'_>,
        settings: &Settings,
        uuid: Uuid,
    ) -> Result<Msg> {
        let tags = &settings.values.tags;
        let world = Player::new(uuid).info()?.world;
        let view = View::new(ctx, world, settings);
        let line = inv.int("line").unwrap_or(0);
        let Some(index) = usize::try_from(line)
            .ok()
            .filter(|line| (2..=4).contains(line))
            .map(|line| line - 2)
        else {
            return Ok(Msg::LineNumberOutOfBounds);
        };
        let written = strip_codes(inv.string("text").unwrap_or_default());
        let entry = Entry::written(tags, &written);
        if let Some(refusal) = too_long(&entry) {
            return Ok(refusal);
        }
        let looked = looked_at(ctx, uuid)?.filter(|&at| view.sign(at).is_some());
        let Some(at) = looked.or_else(|| self.players.selected(uuid, world)) else {
            return Ok(Msg::NoSignSelected);
        };
        let Some(who) = Visitor::of(uuid, world) else {
            return Ok(Msg::NoSignSelected);
        };
        let finder = view.finder();
        let Some(mut protection) = finder.find(at, Search::All) else {
            return Ok(Msg::NoSignSelected);
        };
        let admin = who.can(node::ADMIN);
        // A sign that also counts for somebody else's door is not the player's to change.
        if !admin && finder.lost_with(at).any(|p| !self.rules.is_owner(&p, &who)) {
            return Ok(Msg::CannotChangeSign);
        }
        let Some(sign) = protection.signs.iter_mut().find(|s| s.pos == at) else {
            return Ok(Msg::NoSignSelected);
        };
        if index == 0 && sign.kind == Kind::Private && !admin {
            return Ok(Msg::CannotEditOwner);
        }
        let Some(slot) = sign.entries.get_mut(index) else {
            return Ok(Msg::LineNumberOutOfBounds);
        };
        *slot = entry;
        sign.stale = true;
        self.update_signs(&view, &mut protection);
        self.cache.clear();
        Ok(Msg::UpdatedSign)
    }
}

/// Why a line is too long for a sign, if it is.
fn too_long(entry: &Entry) -> Option<Msg> {
    let length = entry.text.chars().count();
    match entry.profile {
        Profile::Player { .. } => (length > MAX_NAME).then_some(Msg::PlayerNameTooLong),
        _ => (length > MAX_LINE).then_some(Msg::LineTooLong),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_kind_of_line_grows_without_bound() {
        let line = |profile, length| Entry {
            profile,
            text: "a".repeat(length),
        };
        let group = Profile::Group(String::new());
        assert_eq!(too_long(&line(group.clone(), MAX_LINE)), None);
        assert_eq!(too_long(&line(group, MAX_LINE + 1)), Some(Msg::LineTooLong));
        assert_eq!(
            too_long(&line(Profile::player("", None), MAX_NAME + 1)),
            Some(Msg::PlayerNameTooLong)
        );
    }
}
