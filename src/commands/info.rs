//! `/lockblock info`: whose block the player looks at.

use soulshale_plugin::{Ctx, Invocation, Player, Result, Sender};

use super::{looked_at, reply};
use crate::logic::finder::Search;
use crate::logic::sign::Profile;
use crate::logic::states::Class;
use crate::messages::Msg;
use crate::state::State;
use crate::world::View;

impl State {
    pub(super) fn show_info(&self, ctx: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
        let Some(settings) = self.settings() else {
            return Ok(0);
        };
        let Sender::Player(uuid) = inv.sender() else {
            reply(inv, &settings, Msg::CannotBeUsedByConsole, &[])?;
            return Ok(0);
        };
        let world = Player::new(uuid).info()?.world;
        let view = View::new(ctx, world, &settings);
        let finder = view.finder();
        let Some(at) = looked_at(ctx, uuid)? else {
            reply(inv, &settings, Msg::NoProtection, &[])?;
            return Ok(0);
        };
        let Some(protection) = finder.find(at, Search::All) else {
            let free = finder.protectable(at).is_some();
            let msg = if free {
                Msg::InfoUnclaimed
            } else {
                Msg::NoProtection
            };
            reply(inv, &settings, msg, &[])?;
            return Ok(0);
        };
        let class = protection.class.name();
        reply(
            inv,
            &settings,
            Msg::InfoTitle,
            &[protection.owner_name(), class],
        )?;
        let users: Vec<&str> = protection
            .signs
            .iter()
            .flat_map(|s| &s.entries)
            .filter(|e| !matches!(e.profile, Profile::Timer(_)) && !e.profile.is_empty())
            .map(|e| e.text.as_str())
            .collect();
        reply(inv, &settings, Msg::InfoUsers, &[&users.join(", ")])?;
        let seconds = protection
            .timer()
            .map_or(settings.values.close_after, u32::from);
        if seconds > 0 && protection.class != Class::Container {
            reply(inv, &settings, Msg::InfoTimer, &[&seconds.to_string()])?;
        }
        Ok(1)
    }
}
