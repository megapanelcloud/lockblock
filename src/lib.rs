//! LockBlock: chests, doors and other blocks protected by `[Private]` signs.
//!
//! A native SoulShale port of the Bukkit plugin BlockLocker by Rutger Kok and contributors
//! (MIT licence, see `LICENSE` and `NOTICE`). The signs in the world are the only record of a
//! protection: there is no database, and worlds that used BlockLocker keep their signs.

use std::sync::Arc;

use soulshale_plugin::event;
use soulshale_plugin::{Concurrent, ConcurrentPlugin, Ctx, Load, Priority, Result, Subscription};

use crate::config::Attack;
use crate::state::State;

pub mod access;
pub mod commands;
pub mod config;
pub mod events;
pub mod feedback;
pub mod logic;
pub mod messages;
pub mod permissions;
pub mod placeholders;
pub mod players;
pub mod settings;
pub mod state;
pub mod storage;
pub mod world;

/// The plugin.
#[derive(Debug)]
pub struct LockBlock(Arc<State>);

/// The attacks of an explosion.
const EXPLOSIONS: &[Attack] = &[
    Attack::BlockExplosion,
    Attack::Creeper,
    Attack::Tnt,
    Attack::Ghast,
    Attack::Unknown,
];

/// The handlers of what players do.
fn register_players(load: &mut Load<LockBlock, Concurrent>) -> Result<()> {
    // Players. Region plugins decide first, so that nobody creates a protection where
    // they may not build.
    load.on::<event::PlayerInteract>()
        .priority(Priority::HIGH)
        .ignore_cancelled()
        .handle(|p, ctx, e| p.0.on_interact(ctx, e))?;
    load.on::<event::LecternTake>()
        .ignore_cancelled()
        .handle(|p, ctx, e| p.0.on_lectern(ctx, e))?;
    load.on::<event::LecternInsert>()
        .ignore_cancelled()
        .handle(|p, ctx, e| p.0.on_lectern(ctx, e))?;
    load.on::<event::SignChange>()
        .priority(Priority::HIGH)
        .ignore_cancelled()
        .handle(|p, ctx, e| p.0.on_sign_change(ctx, e))?;
    load.on::<event::BlockBreak>()
        .priority(Priority::HIGH)
        .ignore_cancelled()
        .nested()
        .handle(|p, ctx, e| p.0.on_break(ctx, e))?;
    load.on::<event::BlockPlace>()
        .priority(Priority::HIGH)
        .ignore_cancelled()
        .nested()
        .handle(|p, ctx, e| p.0.on_place(ctx, e))?;
    load.on::<event::PlayerJoin>().handle(|p, ctx, e| {
        p.0.load_created(ctx, e.player());
        Ok(())
    })?;
    load.on::<event::PlayerLeave>().handle(|p, _, e| {
        p.0.players.forget(e.player());
        Ok(())
    })?;
    Ok(())
}

/// The handlers that only keep attacks out, with those attacks.
fn register_guards(
    load: &mut Load<LockBlock, Concurrent>,
) -> Result<Vec<(Subscription, &'static [Attack])>> {
    // Everything else. These handlers rest while the config lets the attacks through.
    let guards = vec![
        (
            load.on::<event::EntityExplode>()
                .ignore_cancelled()
                .nested()
                .handle(|p, ctx, e| p.0.on_explode(ctx, e))?,
            EXPLOSIONS,
        ),
        (
            load.on::<event::BlockPiston>()
                .ignore_cancelled()
                .nested()
                .handle(|p, ctx, e| p.0.on_piston(ctx, e))?,
            &[Attack::Piston][..],
        ),
        (
            load.on::<event::EntityChangeBlock>()
                .ignore_cancelled()
                .nested()
                .handle(|p, ctx, e| p.0.on_change_block(ctx, e))?,
            &[Attack::Enderman, Attack::Unknown],
        ),
        (
            load.on::<event::BlockBurn>()
                .ignore_cancelled()
                .nested()
                .handle(|p, ctx, e| p.0.on_burn(ctx, e))?,
            &[Attack::Fire],
        ),
        (
            load.on::<event::action::BreakDoor>()
                .ignore_cancelled()
                .nested()
                .handle(|p, ctx, e| p.0.on_break_door(ctx, e))?,
            &[Attack::Zombie],
        ),
        (
            load.on::<event::InventoryMoveItem>()
                .ignore_cancelled()
                .nested()
                .handle(|p, ctx, e| p.0.on_move_item(ctx, e))?,
            &[Attack::Hopper],
        ),
        (
            load.on::<event::BlockDispense>()
                .ignore_cancelled()
                .nested()
                .handle(|p, ctx, e| p.0.on_dispense(ctx, e))?,
            &[Attack::Redstone],
        ),
        (
            load.on::<event::CrafterCraft>()
                .ignore_cancelled()
                .nested()
                .handle(|p, ctx, e| p.0.on_craft(ctx, e))?,
            &[Attack::Redstone],
        ),
        (
            load.on::<event::BlockPhysics>()
                .ignore_cancelled()
                .nested()
                .handle(|p, ctx, e| p.0.on_physics(ctx, e))?,
            &[Attack::Redstone],
        ),
        (
            load.on::<event::GenericGameEvent>()
                .ignore_cancelled()
                .nested()
                .handle(|p, ctx, e| p.0.on_signal(ctx, e))?,
            &[Attack::Villager, Attack::Golem],
        ),
    ];
    Ok(guards)
}

impl ConcurrentPlugin for LockBlock {
    fn load(load: &mut Load<Self, Concurrent>) -> Result<Self> {
        for (node, default) in permissions::ALL {
            load.permission(node, default)?;
        }
        // A plugin that does not load protects nothing: a broken file means the defaults.
        if let Err(e) = load.config(config::DEFAULTS) {
            soulshale_plugin::error!(
                "config.toml: {e}; the default settings are used until /lockblock reload"
            );
        }
        let state = Arc::new(State::new(load.event_kind("lockblock:protect")?));

        register_players(load)?;
        state.set_guards(register_guards(load)?);

        load.on_custom("lockblock:check")?
            .ignore_cancelled()
            .nested()
            .handle(|p, ctx, e| p.0.on_check(ctx, e))?;
        load.on_custom("lockblock:owner")?
            .ignore_cancelled()
            .nested()
            .handle(|p, ctx, e| p.0.on_owner(ctx, e))?;
        // Data packs change block tags.
        load.on::<event::ResourcesReloaded>()
            .handle(|p, _, _| p.0.apply())?;

        commands::register(load)?;
        placeholders::register(&state)?;
        Ok(LockBlock(state))
    }

    fn enable(&self, _ctx: &Ctx<'_>) -> Result<()> {
        self.0.apply()
    }
}

soulshale_plugin::export_plugin!(concurrent LockBlock);
