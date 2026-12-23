//! Ticks under load: what a server pays for LockBlock where it is asked the most. Every phase
//! has ground of its own; the player goes there, and what it left behind stops to tick.
//!
//! Run the script once with and once without the plugin to compare; `soulshale lag plugins`
//! shows the plugin's own share.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use soulshale_plugin::abi::worlds::explode_flag;
use soulshale_plugin::prelude::*;
use soulshale_plugin::{BlockState, run_console, scheduler};

use crate::actor::Actor;
use crate::report::Report;
use crate::runner::{self, GROUND};
use crate::stage::{Entry, P, Stage};
use crate::{Shared, Step};

/// Hoppers of the hopper phases.
const HOPPERS: (i32, i32) = (20, 20);
/// Observer clocks of the door phases; each moves two doors.
const CLOCKS: (i32, i32) = (10, 20);
/// Animals of the walking phase.
const ANIMALS: i32 = 300;

/// The signs of the protected phases.
const WALL_SIGN: &str = "minecraft:oak_wall_sign[facing=south]";

/// One load.
struct Phase {
    name: &'static str,
    build: fn(&Stage) -> Step,
    /// Shows that the load is there, so that a small number is not the number of nothing.
    proof: fn(&Stage) -> Step<String>,
}

const PHASES: &[Phase] = &[
    Phase {
        name: "idle",
        build: |_| Ok(()),
        proof: |_| Ok("nothing".to_owned()),
    },
    Phase {
        name: "hoppers, no signs",
        build: |s| hoppers(s, None),
        proof: moved,
    },
    Phase {
        name: "hoppers, refused",
        build: |s| hoppers(s, Some(Entry::Nobody)),
        proof: moved,
    },
    Phase {
        name: "hoppers, [Redstone]",
        build: |s| hoppers(s, Some(Entry::Redstone)),
        proof: moved,
    },
    Phase {
        name: "door clocks, no signs",
        build: |s| clocks(s, false),
        proof: flips,
    },
    Phase {
        name: "door clocks, refused",
        build: |s| clocks(s, true),
        proof: flips,
    },
    Phase {
        name: "walking animals",
        build: animals,
        proof: walked,
    },
    Phase {
        name: "explosions",
        build: explosions,
        proof: |s| {
            Ok(format!(
                "the earth at the centre is {}",
                s.kind((0, 2, -5))?
            ))
        },
    },
];

/// Measures every phase for `seconds`.
pub fn run(shared: &Arc<Shared>, seconds: u32) {
    if let Err(e) = phases(shared, seconds) {
        soulshale_plugin::error!("LBBENCH stopped: {e}");
    }
    soulshale_plugin::info!("LBBENCH DONE");
}

fn phases(shared: &Arc<Shared>, seconds: u32) -> Step {
    let report = Arc::new(Report::default());
    let world = runner::quiet_world(&report)?;
    let origin = |i: usize| -> Step<BlockPos> {
        let i = i32::try_from(i).map_err(|e| e.to_string())?;
        Ok(BlockPos {
            x: 5000,
            y: GROUND,
            z: 600 * i,
        })
    };
    let home = Location {
        world,
        pos: Vec3 {
            x: 5000.0,
            y: f64::from(GROUND),
            z: 0.0,
        },
        yaw: 0.0,
        pitch: 0.0,
    };
    let owner = Actor::join("Bench".to_owned(), 0xbe, home, shared)?;
    for (i, phase) in PHASES.iter().enumerate() {
        let stage = Stage {
            name: phase.name,
            world,
            origin: origin(i)?,
            report: Arc::clone(&report),
            shared: Arc::clone(shared),
            grants: Mutex::new(Vec::new()),
            owner: owner.clone(),
            other: owner.clone(),
            third: owner.clone(),
        };
        let (cx, cz) = (stage.origin.x >> 4, stage.origin.z >> 4);
        stage.on(move |_, w| {
            for x in cx - 3..=cx + 3 {
                for z in cz - 3..=cz + 3 {
                    w.load_chunk(x, z)?;
                }
            }
            Ok(())
        })?;
        owner.reset()?;
        owner.stand(&stage, (-6.5, 0.0, -6.5), (0, 0, 0))?;
        (phase.build)(&stage)?;
        stage.wait(60)?;
        run_console(&format!("soulshale lag {seconds}")).map_err(|e| e.to_string())?;
        stage.wait(u64::from(seconds) * 20)?;
        let ticks = soulshale_plugin::raw::server::tick_window(seconds * 20, 0.99)
            .map_err(|e| e.to_string())?;
        let proof = (phase.proof)(&stage)?;
        soulshale_plugin::info!(
            "LBBENCH {}: mean={:.3} ms median={:.3} p95={:.3} max={:.3} ({proof})",
            phase.name,
            ticks.mean,
            ticks.median,
            ticks.p95,
            ticks.max
        );
        // The report of the lag finder follows its last tick; then the script asks for more.
        std::thread::sleep(Duration::from_millis(700));
        soulshale_plugin::info!("LBBENCH LOOK");
        std::thread::sleep(Duration::from_millis(500));
        for task in crate::lock(&shared.tasks).drain(..) {
            let _ = task.cancel();
        }
    }
    owner.leave()
}

/// Barrels full of items over hoppers over barrels.
fn hoppers(s: &Stage, sign: Option<Entry>) -> Step {
    let places: Vec<P> = (0..HOPPERS.0 * HOPPERS.1)
        .map(|i| ((i % HOPPERS.0) * 2, 0, (i / HOPPERS.0) * 3))
        .collect();
    let mut blocks: Vec<(P, &str)> = Vec::new();
    for &(x, y, z) in &places {
        blocks.push(((x, y, z), "minecraft:barrel"));
        blocks.push(((x, y + 2, z), "minecraft:barrel"));
        blocks.push(((x, y + 1, z), "minecraft:hopper[facing=down]"));
    }
    s.build(&blocks)?;
    if let Some(entry) = sign {
        let signs: Vec<P> = places.iter().map(|p| (p.0, 2, p.2 + 1)).collect();
        s.signs(&signs, WALL_SIGN, "PRIVATE", &[s.owner.entry(), entry])?;
    }
    let full: Vec<BlockPos> = places.iter().map(|p| s.at((p.0, 2, p.2))).collect();
    s.on(move |_, w| {
        let items: Vec<ItemStack> = (0..27)
            .map(|_| ItemStack::of("minecraft:cobblestone", 64))
            .collect::<Result<_>>()?;
        for pos in full {
            w.block_entity_at(pos).set_contents(0, &items)?;
        }
        Ok(())
    })
}

/// Items that arrived below the first hopper.
fn moved(s: &Stage) -> Step<String> {
    Ok(format!(
        "{} items through the first hopper",
        s.items((0, 0, 0))?
    ))
}

/// Two observers that watch each other never rest; each powers the door behind it.
fn clocks(s: &Stage, protect: bool) -> Step {
    let places: Vec<P> = (0..CLOCKS.0 * CLOCKS.1)
        .map(|i| ((i % CLOCKS.0) * 6, 0, (i / CLOCKS.0) * 3))
        .collect();
    let doors: Vec<P> = places
        .iter()
        .flat_map(|p| [(p.0 - 1, 0, p.2), (p.0 + 2, 0, p.2)])
        .collect();
    let mut blocks: Vec<(P, &str)> = Vec::new();
    for &(x, _, z) in &doors {
        blocks.push(((x, 0, z), "minecraft:iron_door[facing=north,half=lower]"));
        blocks.push(((x, 1, z), "minecraft:iron_door[facing=north,half=upper]"));
        blocks.push(((x, 2, z), "minecraft:stone"));
    }
    s.build_quietly(&blocks)?;
    if protect {
        let signs: Vec<P> = doors.iter().map(|p| (p.0, 2, p.2 + 1)).collect();
        s.signs(&signs, WALL_SIGN, "PRIVATE", &[s.owner.entry()])?;
    }
    let mut observers: Vec<(P, &str)> = Vec::new();
    for &(x, _, z) in &places {
        observers.push(((x, 0, z), "minecraft:observer[facing=east]"));
        observers.push(((x + 1, 0, z), "minecraft:observer[facing=west]"));
    }
    s.build(&observers)
}

/// How often the first clock and its door change in two seconds.
fn flips(s: &Stage) -> Step<String> {
    let (clock, door) = (s.at((0, 0, 0)), s.at((-1, 0, 0)));
    let seen = s.sample(40, move |_, w| {
        Ok((
            w.block(clock)?.property("powered")?,
            w.block(door)?.property("open")?,
        ))
    })?;
    let clock = seen.windows(2).filter(|w| w[0].0 != w[1].0).count();
    let door = seen.windows(2).filter(|w| w[0].1 != w[1].1).count();
    Ok(format!(
        "in 40 ticks the clock changes {clock} times, its door {door} times"
    ))
}

/// Animals in a pen: their steps are game events.
fn animals(s: &Stage) -> Step {
    s.fill((-2, 0, -2), (42, 1, 42), "minecraft:glass")?;
    s.fill((-1, 0, -1), (41, 1, 41), "minecraft:air")?;
    let origin = s.point(0.5, 0.0, 0.5);
    let animals = s.on(move |_, w| {
        let kind = Key::of("minecraft:chicken")?;
        let mut animals = Vec::new();
        for i in 0..ANIMALS {
            let at = Vec3 {
                x: origin.x + f64::from(i % 20) * 2.0,
                y: origin.y,
                z: origin.z + f64::from(i / 20) * 2.5,
            };
            animals.push(w.spawn(kind, at, 0.0, 0.0, "{PersistenceRequired:1b}")?);
        }
        Ok(animals)
    })?;
    *crate::lock(&s.shared.animals) = animals;
    Ok(())
}

/// How many animals change their place within two seconds.
fn walked(s: &Stage) -> Step<String> {
    let animals = crate::lock(&s.shared.animals).clone();
    let places = || {
        let animals = animals.clone();
        s.on(move |ctx, _| {
            animals
                .iter()
                .map(|a| Ok(ctx.entity(*a).location()?.pos))
                .collect::<Result<Vec<Vec3>>>()
        })
    };
    let before = places()?;
    s.wait(40)?;
    let after = places()?;
    let far = |(a, b): &(&Vec3, &Vec3)| (a.x - b.x).abs() + (a.z - b.z).abs() > 0.1;
    let count = before.iter().zip(&after).filter(far).count();
    Ok(format!("{count} of {} walk within 40 ticks", before.len()))
}

/// Four explosions a second in a block of earth beside a protected chest.
fn explosions(s: &Stage) -> Step {
    s.private_chest((0, 1, 0), &[])?;
    let (from, to) = (s.at((-3, 0, -8)), s.at((3, 5, -2)));
    let center = s.point(0.5, 2.5, -4.5);
    let earth = BlockState::parse("minecraft:dirt").map_err(|e| e.to_string())?;
    let world = s.world;
    let volume = 7 * 6 * 7;
    let task = scheduler::every(Owner::World(world), 0, 5, move |ctx| {
        let w = ctx.world(world);
        let area = soulshale_plugin::BlockBox { min: from, max: to };
        w.set_blocks(area, &vec![earth.0; volume])?;
        w.explode(center, 4.0, explode_flag::BREAK_BLOCKS, Uuid::from_u128(0))
    })
    .map_err(|e| e.to_string())?;
    crate::lock(&s.shared.tasks).push(task);
    Ok(())
}
