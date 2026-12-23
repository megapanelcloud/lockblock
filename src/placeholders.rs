//! The placeholders `%lockblock_...%`, for every plugin that uses the server's placeholder
//! service, such as soulshale-placeholders.

use std::sync::Arc;

use soulshale_plugin::services::{self, ServicePriority};
use soulshale_plugin::{Player, Result, Uuid};

use crate::permissions as node;
use crate::state::State;

/// Registers the namespace.
pub fn register(state: &Arc<State>) -> Result<()> {
    let state = Arc::clone(state);
    services::register_placeholders("lockblock", ServicePriority::Normal, move |player, name| {
        value(&state, player, name)
    })
}

/// A value; `None` for a placeholder that does not exist. Without a player, or before the
/// player did anything, the text is empty.
fn value(state: &State, player: Option<Uuid>, name: &str) -> Option<String> {
    let may = |node: &str| {
        let answer = player.map(|p| Player::new(p).has_permission(node).unwrap_or(false));
        Some(
            answer
                .map_or("", |yes| if yes { "yes" } else { "no" })
                .to_owned(),
        )
    };
    let last = |f: fn(&crate::players::Last) -> String| {
        Some(
            player
                .and_then(|p| state.players.last(p, f))
                .unwrap_or_default(),
        )
    };
    match name {
        "version" => Some(env!("CARGO_PKG_VERSION").to_owned()),
        "can_protect" => may(node::PROTECT),
        "can_bypass" => may(node::BYPASS),
        "is_admin" => may(node::ADMIN),
        "created" => Some(player.map_or(String::new(), |p| state.players.created(p).to_string())),
        "last_owner" => last(|l| l.owner.clone()),
        "last_type" => last(|l| l.class.name().to_owned()),
        "last_access" => last(|l| l.access.name().to_owned()),
        "last_location" => last(|l| format!("{} {} {}", l.pos.x, l.pos.y, l.pos.z)),
        _ => None,
    }
}
