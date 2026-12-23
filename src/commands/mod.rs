//! `/lockblock` and its short form `/lb`.

mod info;
mod set;

use soulshale_plugin::abi::worlds::{ray_hit, raytrace_flag};
use soulshale_plugin::{ArgType, Command, Invocation, Sender};
use soulshale_plugin::{Concurrent, Ctx, Load, Player, Result, Text, Uuid, Vec3};

use crate::LockBlock;
use crate::logic::pos::Pos;
use crate::messages::Msg;
use crate::permissions as node;
use crate::settings::Settings;
use crate::state::State;

/// How far a player can look at a block, in blocks.
const REACH: f64 = 6.0;

type Tree = Command<LockBlock, Concurrent>;

/// Registers the commands.
pub fn register(load: &mut Load<LockBlock, Concurrent>) -> Result<()> {
    load.command(tree("lockblock"))?;
    load.command(tree("lb"))
}

fn tree(name: &str) -> Tree {
    let set = Command::argument("text", ArgType::GreedyString)
        .executes(|p: &LockBlock, ctx, inv| p.0.set_line(ctx, inv));
    let line = Command::argument(
        "line",
        ArgType::Integer {
            min: None,
            max: None,
        },
    )
    .suggests(|_, _, _| Ok(["2", "3", "4"].map(str::to_owned).to_vec()));
    Command::literal(name)
        .executes(|_, _, inv| help(inv))
        .then(Command::literal("help").executes(|_, _, inv| help(inv)))
        .then(
            Command::literal("info")
                .requires(node::INFO)
                .executes(|p: &LockBlock, ctx, inv| p.0.show_info(ctx, inv)),
        )
        .then(
            Command::literal("set")
                .requires(node::EDIT)
                .then(line.then(set)),
        )
        .then(
            Command::literal("reload")
                .requires(node::RELOAD)
                .executes(|p: &LockBlock, _, inv| p.0.reload_command(inv)),
        )
}

fn help(inv: &Invocation<'_>) -> Result<i32> {
    let mut lines = vec![format!("LockBlock {}", env!("CARGO_PKG_VERSION"))];
    let sender = match inv.sender() {
        Sender::Player(uuid) => Some(Player::new(uuid)),
        _ => None,
    };
    for (usage, about, node) in [
        ("info", "whose block you look at", node::INFO),
        (
            "set <2-4> <text>",
            "changes a line of the sign you look at or clicked last",
            node::EDIT,
        ),
        ("reload", "reads config.toml again", node::RELOAD),
    ] {
        if sender.is_none_or(|p| p.has_permission(node).unwrap_or(false)) {
            lines.push(format!("/lockblock {usage}: {about}"));
        }
    }
    inv.reply(&Text::plain(lines.join("\n")))?;
    Ok(1)
}

/// Replies with a message; consoles read English.
fn reply(inv: &Invocation<'_>, settings: &Settings, msg: Msg, args: &[&str]) -> Result<()> {
    let player = match inv.sender() {
        Sender::Player(uuid) => uuid,
        _ => return inv.reply(&Text::plain(msg.english(args))),
    };
    match msg.text(&settings.values, Some(player), args) {
        Some(text) => inv.reply(&text),
        None => Ok(()),
    }
}

/// The block a player looks at.
fn looked_at(ctx: &Ctx<'_>, player: Uuid) -> Result<Option<Pos>> {
    let place = Player::new(player).position()?;
    let direction = direction(place.yaw, place.pitch);
    let to = Vec3 {
        x: direction.x.mul_add(REACH, place.eye.x),
        y: direction.y.mul_add(REACH, place.eye.y),
        z: direction.z.mul_add(REACH, place.eye.z),
    };
    let world = ctx.world(place.world);
    let hit = world.raytrace(
        place.eye,
        to,
        raytrace_flag::BLOCKS | raytrace_flag::OUTLINE,
        player,
    )?;
    Ok((hit.kind == ray_hit::BLOCK).then(|| hit.block.into()))
}

/// The unit vector of a view.
fn direction(yaw: f32, pitch: f32) -> Vec3 {
    let (yaw, pitch) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    Vec3 {
        x: -yaw.sin() * pitch.cos(),
        y: -pitch.sin(),
        z: yaw.cos() * pitch.cos(),
    }
}

impl State {
    fn reload_command(&self, inv: &Invocation<'_>) -> Result<i32> {
        let result = self.reload();
        let Some(settings) = self.settings() else {
            return Ok(0);
        };
        match result {
            Ok(()) => {
                reply(inv, &settings, Msg::PluginReloaded, &[])?;
                Ok(1)
            }
            Err(e) => {
                let why = e.message().unwrap_or("?").to_owned();
                reply(inv, &settings, Msg::ReloadFailed, &[&why])?;
                Ok(0)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn views_point_where_players_look() {
        let near = |v: Vec3, x: f64, y: f64, z: f64| {
            (v.x - x).abs() < 1e-9 && (v.y - y).abs() < 1e-9 && (v.z - z).abs() < 1e-9
        };
        assert!(near(direction(0.0, 0.0), 0.0, 0.0, 1.0), "south");
        assert!(near(direction(90.0, 0.0), -1.0, 0.0, 0.0), "west");
        assert!(near(direction(0.0, 90.0), 0.0, -1.0, 0.0), "down");
    }
}
