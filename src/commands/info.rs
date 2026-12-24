//! `/lockblock info`: whose block the player looks at.

use soulshale_plugin::{Component, Ctx, Invocation, Player, Result, Sender, Uuid};

use super::{looked_at, reply};
use crate::logic::finder::Search;
use crate::logic::sign::Profile;
use crate::logic::states::Class;
use crate::messages::{Msg, prefixed};
use crate::settings::Settings;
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
        title(inv, &settings, protection.owner_name(), protection.class)?;
        let users: Vec<&str> = protection
            .signs
            .iter()
            .flat_map(|s| &s.entries)
            .filter(|e| !matches!(e.profile, Profile::Timer(_)) && !e.profile.is_empty())
            .map(|e| e.text.as_str())
            .collect();
        detail(inv, &settings, uuid, Msg::InfoUsers, &users.join(", "))?;
        let seconds = protection
            .timer()
            .map_or(settings.values.close_after, u32::from);
        if seconds > 0 && protection.class != Class::Container {
            detail(inv, &settings, uuid, Msg::InfoTimer, &seconds.to_string())?;
        }
        Ok(1)
    }
}

/// The first line: the owner and the kind of block, the latter in the player's language.
fn title(inv: &Invocation<'_>, settings: &Settings, owner: &str, class: Class) -> Result<()> {
    let (msg, values) = (Msg::InfoTitle, &settings.values);
    let Sender::Player(uuid) = inv.sender() else {
        return Ok(());
    };
    let text = match msg.own(values, Some(uuid), Some(owner)) {
        Some(own) => own,
        None => {
            let kind = match class {
                Class::Door => Msg::KindDoor,
                Class::Attachable => Msg::KindAttachable,
                _ => Msg::KindContainer,
            };
            let args = [Component::text(owner), kind.component([])];
            Some(prefixed(msg.component(args)).into())
        }
    };
    text.map_or(Ok(()), |text| inv.reply(&text))
}

/// A further line, set back under the first.
fn detail(
    inv: &Invocation<'_>,
    settings: &Settings,
    player: Uuid,
    msg: Msg,
    value: &str,
) -> Result<()> {
    let text = match msg.own(&settings.values, Some(player), Some(value)) {
        Some(own) => own,
        None => {
            let line = msg.component([Component::text(value)]);
            Some(Component::text("  ").append(line).into())
        }
    };
    text.map_or(Ok(()), |text| inv.reply(&text))
}
