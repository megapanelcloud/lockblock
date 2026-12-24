//! What a player sees and hears from the plugin: messages, short sounds and particles.

use soulshale_plugin::abi::players::sound_source;
use soulshale_plugin::{Player, Result, Uuid, Vec3};

use crate::config::Values;
use crate::logic::pos::Pos;
use crate::messages::Msg;
use crate::state::State;

/// The sound of a lock that holds, and of one that closes.
const LOCKED: (&str, f32) = ("minecraft:block.chest.locked", 1.0);
const LATCH: (&str, f32) = ("minecraft:block.iron_trapdoor.close", 1.4);

/// The sound that goes with a message.
const fn sound(msg: Msg) -> Option<(&'static str, f32)> {
    match msg {
        Msg::NoAccess | Msg::IsClaimedBy | Msg::CannotChangeSign => Some(LOCKED),
        Msg::ClaimedContainer | Msg::ClaimedManually | Msg::UpdatedSign => Some(LATCH),
        _ => None,
    }
}

impl State {
    /// Tells a player something. Notices go above the hotbar, and the same one not again right
    /// away. One who just left gets nothing.
    pub fn tell(&self, values: &Values, player: Uuid, msg: Msg, args: &[&str]) {
        let notice = msg.is_notice();
        if notice && !self.players.is_news(player, msg, args) {
            return;
        }
        let to = Player::new(player);
        let above_hotbar = notice && values.action_bar;
        if let Some(text) = msg.text(values, Some(player), args, !above_hotbar) {
            let _: Result<()> = if above_hotbar {
                to.action_bar(text)
            } else {
                to.send(text)
            };
        }
        if values.sounds
            && let Some((name, pitch)) = sound(msg)
            && let Ok(place) = to.position()
        {
            let _: Result<()> = to.sound(name, sound_source::BLOCK, place.eye, 0.6, pitch);
        }
    }

    /// A few sparks on a new protection sign, for the player who made it.
    pub fn sparkle(values: &Values, player: Uuid, sign: Pos) {
        if !values.particles {
            return;
        }
        let middle = |v: i32| f64::from(v) + 0.5;
        let at = Vec3 {
            x: middle(sign.x),
            y: middle(sign.y),
            z: middle(sign.z),
        };
        let spread = Vec3 {
            x: 0.3,
            y: 0.3,
            z: 0.3,
        };
        let _: Result<()> = Player::new(player).particles("minecraft:wax_on", at, spread, 1.0, 12);
    }
}
