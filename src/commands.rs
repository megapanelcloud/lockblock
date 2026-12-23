//! `/lockblock` and its short form `/lb`.

use std::sync::Arc;

use soulshale_plugin::abi::worlds::{ray_hit, raytrace_flag};
use soulshale_plugin::{ArgType, Command, Invocation, Sender};
use soulshale_plugin::{Concurrent, Ctx, Load, Player, Result, Text, Uuid, Vec3};

use crate::LockBlock;
use crate::access::Visitor;
use crate::finder::{Blocks, Search};
use crate::messages::Msg;
use crate::permissions as node;
use crate::pos::Pos;
use crate::settings::Settings;
use crate::sign::{Entry, Kind, MAX_NAME, Profile, strip_codes};
use crate::state::State;
use crate::states::Class;
use crate::world::View;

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
    fn show_info(&self, ctx: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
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

    fn set_line(self: &Arc<State>, ctx: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
        let Some(settings) = self.settings() else {
            return Ok(0);
        };
        let Sender::Player(uuid) = inv.sender() else {
            reply(inv, &settings, Msg::CannotBeUsedByConsole, &[])?;
            return Ok(0);
        };
        let result = self.try_set_line(ctx, inv, &settings, uuid)?;
        reply(inv, &settings, result, &[])?;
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
        if matches!(entry.profile, Profile::Player { .. }) && entry.text.chars().count() > MAX_NAME
        {
            return Ok(Msg::PlayerNameTooLong);
        }
        let looked = looked_at(ctx, uuid)?.filter(|&at| view.sign(at).is_some());
        let Some(at) = looked.or_else(|| self.players.selected(uuid, world)) else {
            return Ok(Msg::NoSignSelected);
        };
        let Some(who) = Visitor::of(uuid, world) else {
            return Ok(Msg::NoSignSelected);
        };
        let Some(mut protection) = view.finder().find(at, Search::All) else {
            return Ok(Msg::NoSignSelected);
        };
        let admin = who.can(node::ADMIN);
        if !admin && !self.rules.is_owner(&protection, &who) {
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
