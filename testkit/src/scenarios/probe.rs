//! What LockBlock takes for granted about the server, tried with handlers of the test kit. They
//! pass without LockBlock; when one fails after an update of the server, look here first.

use std::sync::atomic::{AtomicU32, Ordering};

use soulshale_plugin::abi::ai::nav_flag;
use soulshale_plugin::nbt::{Compound, Nbt};
use soulshale_plugin::prelude::*;
use soulshale_plugin::{Concurrent, raw};

use super::mobs;
use crate::packets::Face;
use crate::stage::{P, Stage};
use crate::{Shared, Step, TestKit, lock};

/// A block position that can be compared.
type Place = (i32, i32, i32);

fn place(p: BlockPos) -> Place {
    (p.x, p.y, p.z)
}

/// What the probes' handlers do, and what they saw.
#[derive(Debug, Default)]
pub struct Probe {
    /// Blocks that hear nothing of their neighbours.
    deaf: std::sync::Mutex<Vec<Place>>,
    /// Mob doors that are closed again at once.
    doors: std::sync::Mutex<Vec<Place>>,
    /// How often a mob opened one of them.
    opened: AtomicU32,
    /// Containers copper golems are sent away from.
    chests: std::sync::Mutex<Vec<Place>>,
    /// The handles of the handlers that rest unless a probe runs.
    handlers: std::sync::OnceLock<[u64; 3]>,
    /// How many probes need them.
    users: AtomicU32,
}

/// Registers the handlers, resting.
pub fn register(load: &mut Load<TestKit, Concurrent>, shared: &Shared) -> Result<()> {
    let physics = load
        .on::<event::BlockPhysics>()
        .nested()
        .handle(|this, _ctx, e| {
            if lock(&this.shared.probe.deaf).contains(&place(e.pos())) {
                e.cancel();
            }
            Ok(())
        })?;
    let (open, chest) = (
        Key::of("minecraft:block_open")?.raw(),
        Key::of("minecraft:container_open")?.raw(),
    );
    let game_events = load
        .on::<event::GenericGameEvent>()
        .handle(move |this, ctx, e| {
            let at = e.at();
            let pos = BlockPos {
                x: at.x.floor() as i32,
                y: at.y.floor() as i32,
                z: at.z.floor() as i32,
            };
            if e.event() == open && lock(&this.shared.probe.doors).contains(&place(pos)) {
                // A mob walks as if the door it opens this tick stood open, whatever is there: it
                // has to lose its path, and find no new one through doors for a while.
                let (w, mob) = (ctx.world(e.world()), e.entity());
                w.set_block(pos, w.block(pos)?.with_property("open", "false")?)?;
                this.shared.probe.opened.fetch_add(1, Ordering::Relaxed);
                let flags = raw::ai::nav_flags(ctx, mob)?;
                raw::ai::set_nav_flags(ctx, mob, flags & !nav_flag::OPEN_DOORS)?;
                raw::ai::navigate(ctx, mob, ctx.entity(mob).location()?.pos, 0.5)?;
            }
            if e.event() == chest && lock(&this.shared.probe.chests).contains(&place(pos)) {
                ctx.entity(e.entity()).merge_nbt(
                    "{Brain:{memories:{\"minecraft:transport_items_cooldown_ticks\":{value:140}}}}",
                )?;
            }
            Ok(())
        })?;
    let signs = load.on::<event::SignChange>().handle(|_, ctx, e| {
        let Some(command) = e.lines().first().map(|l| (*l).to_owned()) else {
            return Ok(());
        };
        let w = ctx.world(e.world());
        match command.as_str() {
            "probe rewrite" => {
                e.set_lines(&Text::json(r#"["one","two","three","four"]"#));
                let saved = Compound::new().with("lockblock-testkit:probe", "yes");
                let data = Compound::new().with("PublicBukkitValues", Nbt::Compound(saved));
                raw::blocks::merge_entity_nbt_bytes(ctx, e.world(), e.pos(), &data.to_bytes())
            }
            "probe cancel" => {
                e.cancel();
                Ok(())
            }
            "probe break" => {
                e.cancel();
                w.set_block(
                    e.pos(),
                    soulshale_plugin::BlockState::parse("minecraft:air")?,
                )
                .map(drop)
            }
            _ => Ok(()),
        }
    })?;
    for handler in [physics.0, game_events.0, signs.0] {
        raw::events::set_armed(handler, false)?;
    }
    let _ = shared
        .probe
        .handlers
        .set([physics.0, game_events.0, signs.0]);
    Ok(())
}

/// Arms the handlers while `f` runs.
fn armed(s: &Stage, f: impl FnOnce(&Probe) -> Step) -> Step {
    let probe = &s.shared.probe;
    let arm = |on: bool| -> Step {
        for handler in probe.handlers.get().ok_or("no handlers")? {
            raw::events::set_armed(*handler, on).map_err(|e| e.to_string())?;
        }
        Ok(())
    };
    if probe.users.fetch_add(1, Ordering::AcqRel) == 0 {
        arm(true)?;
    }
    let result = f(probe);
    if probe.users.fetch_sub(1, Ordering::AcqRel) == 1 {
        arm(false)?;
    }
    result
}

/// A cancelled `BLOCK_PHYSICS` keeps power from doors, trapdoors and gates.
pub fn physics(s: &Stage) -> Step {
    armed(s, |probe| {
        s.door((-4, 0, 0), "iron_door", "north", "left")?;
        s.build(&[
            (
                (-1, 0, 0),
                "minecraft:iron_trapdoor[facing=south,half=bottom]",
            ),
            ((2, 0, 0), "minecraft:oak_fence_gate[facing=south]"),
        ])?;
        let blocks: [(&str, P); 3] = [
            ("door", (-4, 0, 0)),
            ("trapdoor", (-1, 0, 0)),
            ("gate", (2, 0, 0)),
        ];
        lock(&probe.deaf).extend(blocks.map(|(_, p)| place(s.at(p))));
        lock(&probe.deaf).push(place(s.at((-4, 1, 0))));
        for (what, p) in blocks {
            s.build(&[((p.0 + 1, 0, 0), "minecraft:redstone_block")])?;
            s.wait(3)?;
            s.no(&format!("{what} stays closed"), s.is_open(p)?);
            s.build(&[((p.0 + 1, 0, 0), "minecraft:air")])?;
        }
        lock(&probe.deaf).clear();
        for (what, p) in blocks {
            s.build(&[((p.0 + 1, 0, 0), "minecraft:redstone_block")])?;
            s.wait(3)?;
            s.yes(&format!("{what} hears again"), s.is_open(p)?);
        }
        Ok(())
    })
}

/// What a handler of `SIGN_CHANGE` writes stays; a cancelled change does not.
pub fn sign_change(s: &Stage) -> Step {
    armed(s, |_| {
        s.build(&[((0, 0, 0), "minecraft:stone")])?;
        let at = s
            .owner
            .write_sign(s, (0, 0, 0), Face::South, ["probe rewrite", "", "", ""])?;
        let expected = ["one", "two", "three", "four"].map(str::to_owned);
        s.eq("new lines", s.lines(at, true)?, expected.clone());
        s.yes(
            "data written beside them",
            s.saved(at)?.get("lockblock-testkit:probe").is_some(),
        );
        s.owner.click(s, at, Face::South)?;
        s.owner.edit(s, at, true, ["probe cancel", "", "", ""])?;
        s.eq("a cancelled change", s.lines(at, true)?, expected);
        s.owner.click(s, at, Face::South)?;
        s.owner.edit(s, at, true, ["probe break", "", "", ""])?;
        s.eq(
            "the sign removed in the event",
            s.kind(at)?,
            "air".to_owned(),
        );
        Ok(())
    })
}

/// A door a villager opened, closed again in the game event `block_open`.
pub fn villager(s: &Stage) -> Step {
    armed(s, |probe| {
        let villager = mobs::villager_room(s, false)?;
        lock(&probe.doors).push(place(s.at((0, 0, 0))));
        let (opened, longest, through) = mobs::door_diary(s, villager, 300)?;
        let events = probe.opened.load(Ordering::Relaxed);
        s.note(
            "observed",
            &format!("{events} openings, seen open {opened} times"),
        );
        s.eq("the door is closed again (ticks open)", longest, 0);
        s.yes("the villager stays outside", !through);
        Ok(())
    })
}

/// A golem that opens a container gets the memory of a golem that found nothing.
pub fn golem(s: &Stage) -> Step {
    armed(s, |probe| {
        let golem = mobs::golem_pen(s, None, &[])?;
        lock(&probe.chests).push(place(s.at(mobs::SOURCE)));
        s.eq(
            "leaves without items (left, arrived)",
            mobs::carried(s, golem)?,
            (32, 0),
        );
        Ok(())
    })
}
