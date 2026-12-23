//! Runs the scenarios: several at once, each on ground of its own with its own players.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use soulshale_plugin::prelude::*;
use soulshale_plugin::{World, WorldHandle};

use crate::actor::Actor;
use crate::report::Report;
use crate::scenarios::{ALL, Scenario};
use crate::stage::{Stage, on_world};
use crate::{Shared, Step, lock};

/// Scenarios at a time.
const LANES: usize = 12;
/// Blocks between two lanes, and between two plots of a lane.
const LANE_WIDTH: i32 = 96;
const PLOT_LENGTH: i32 = 48;
/// The air above the grass of the flat world.
pub const GROUND: i32 = -60;

/// The game rules of a quiet world.
const RULES: [(&str, &str); 6] = [
    ("spawn_mobs", "false"),
    ("advance_time", "false"),
    ("advance_weather", "false"),
    ("random_tick_speed", "0"),
    ("mob_griefing", "true"),
    ("block_drops", "true"),
];

/// Prepares the main world.
pub fn quiet_world(report: &Report) -> Step<WorldHandle> {
    let world = World::all()
        .map_err(|e| e.to_string())?
        .first()
        .copied()
        .ok_or("no world")?;
    for (rule, value) in RULES {
        if let Err(e) = world.set_game_rule(rule, value) {
            report.note("game rule", &format!("{rule}: {e}"));
        }
    }
    // Night: villagers go home, which takes them through doors.
    world.set_time(14_000).map_err(|e| e.to_string())?;
    Ok(world.0)
}

/// Runs every scenario whose name contains `filter`.
pub fn run(shared: &Arc<Shared>, filter: &str) {
    let started = Instant::now();
    let report = Arc::new(Report::default());
    let chosen: Vec<&'static Scenario> = ALL.iter().filter(|s| s.name.contains(filter)).collect();
    match quiet_world(&report) {
        Ok(world) => run_lanes(shared, &report, world, &chosen),
        Err(e) => report.fail("setup", "a quiet world", &e),
    }
    report.done(started.elapsed().as_secs_f64());
}

fn run_lanes(shared: &Arc<Shared>, report: &Arc<Report>, world: WorldHandle, all: &[&Scenario]) {
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for lane in 0..LANES.min(all.len()) {
            let next = &next;
            scope.spawn(move || {
                if let Err(e) = run_lane(shared, report, world, lane, all, next) {
                    report.fail("lane", "players to join", &e);
                }
            });
        }
    });
}

fn run_lane(
    shared: &Arc<Shared>,
    report: &Arc<Report>,
    world: WorldHandle,
    lane: usize,
    all: &[&Scenario],
    next: &AtomicUsize,
) -> Step {
    let number = u32::try_from(lane).map_err(|e| e.to_string())?;
    let x = 8 + LANE_WIDTH * i32::try_from(lane).map_err(|e| e.to_string())?;
    let home = Location {
        world,
        pos: Vec3 {
            x: f64::from(x),
            y: f64::from(GROUND),
            z: 8.0,
        },
        yaw: 0.0,
        pitch: 0.0,
    };
    let join =
        |role: &str, n: u32| Actor::join(format!("{role}{lane}"), number * 4 + n + 1, home, shared);
    let (owner, other, third) = (join("Owner", 0)?, join("Other", 1)?, join("Third", 2)?);
    let players = [owner.clone(), other.clone(), third.clone()];
    let mut plot = 0;
    while let Some(scenario) = all.get(next.fetch_add(1, Ordering::Relaxed)) {
        let stage = Stage {
            name: scenario.name,
            world,
            origin: BlockPos {
                x,
                y: GROUND,
                z: 8 + plot * PLOT_LENGTH,
            },
            report: Arc::clone(report),
            shared: Arc::clone(shared),
            grants: Mutex::new(Vec::new()),
            owner: owner.clone(),
            other: other.clone(),
            third: third.clone(),
        };
        plot += 1;
        if let Err(e) = prepare(&stage, &players).and_then(|()| (scenario.run)(&stage)) {
            report.fail(&format!("{}/error", scenario.name), "no error", &e);
        }
        for grant in lock(&stage.grants).drain(..) {
            let _ = soulshale_plugin::raw::commands::revoke(grant);
        }
    }
    players.iter().try_for_each(Actor::leave)
}

/// Loads the plot and brings the players to it.
fn prepare(stage: &Stage, players: &[Actor]) -> Step {
    let (cx, cz) = (stage.origin.x >> 4, stage.origin.z >> 4);
    on_world(stage.world, 0, move |_, w| {
        for x in cx - 1..=cx + 1 {
            for z in cz - 1..=cz + 1 {
                w.load_chunk(x, z)?;
            }
        }
        Ok(())
    })?;
    for player in players {
        player.reset()?;
        player.stand(stage, (0.5, 0.0, 3.5), (0, 0, 0))?;
    }
    // The chunks around the players start to tick.
    stage.wait(5)
}
