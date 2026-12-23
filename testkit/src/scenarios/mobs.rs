//! Mobs that use doors and chests.

use soulshale_plugin::prelude::*;
use soulshale_plugin::{raw, scheduler};

use crate::Step;
use crate::stage::{Entry, P, Stage};

pub const SOURCE: P = (-3, 0, 0);
const TARGET: P = (3, 0, 0);
/// Long enough for a golem to carry something: it looks around, walks and waits 3 s per chest.
const GOLEM_TICKS: u64 = 500;

/// A pen with a copper chest full of items, an empty chest and a copper golem.
pub fn golem_pen(s: &Stage, protect: Option<P>, more: &[Entry]) -> Step<Uuid> {
    for player in [&s.owner, &s.other, &s.third] {
        player.stand(s, (0.5, 0.0, 8.5), (0, 0, 0))?;
    }
    s.fill((-5, 0, -2), (5, 1, 4), "minecraft:glass")?;
    s.fill((-4, 0, -1), (4, 1, 3), "minecraft:air")?;
    s.build(&[
        (SOURCE, "minecraft:copper_chest[facing=south]"),
        (TARGET, "minecraft:chest[facing=south]"),
    ])?;
    if let Some(p) = protect {
        s.private((p.0, p.1, p.2 + 1), "south", more)?;
    }
    s.put(SOURCE, "minecraft:cobblestone", 32)?;
    s.spawn(
        "minecraft:copper_golem",
        s.point(0.5, 0.0, 1.5),
        "{PersistenceRequired:1b}",
    )
}

/// Watches the pen; how many items are left and how many arrived.
pub fn carried(s: &Stage, golem: Uuid) -> Step<(u32, u32)> {
    let mut first = None;
    let mut waited = 0;
    s.until(GOLEM_TICKS, || {
        waited += 2;
        let (left, arrived) = (s.items(SOURCE)?, s.items(TARGET)?);
        if left < 32 && first.is_none() {
            first = Some(waited);
        }
        Ok(arrived > 0)
    })?;
    let brain = s.on(move |ctx, _| ctx.entity(golem).nbt())?;
    let brain = brain.find("Brain").map_or("", |at| &brain[at..]);
    s.note(
        "observed",
        &format!(
            "first item taken after {first:?} ticks, watched for {waited}; {}",
            brain.chars().take(220).collect::<String>()
        ),
    );
    Ok((s.items(SOURCE)?, s.items(TARGET)?))
}

pub fn golem_vanilla(s: &Stage) -> Step {
    let golem = golem_pen(s, None, &[])?;
    let (left, arrived) = carried(s, golem)?;
    s.check(
        "a golem carries items",
        arrived > 0 && left < 32,
        "items carried",
        &format!("{left} left, {arrived} arrived"),
    );
    Ok(())
}

pub fn golem_source(s: &Stage) -> Step {
    let golem = golem_pen(s, Some(SOURCE), &[])?;
    s.eq("takes nothing (left, arrived)", carried(s, golem)?, (32, 0));
    Ok(())
}

pub fn golem_target(s: &Stage) -> Step {
    let golem = golem_pen(s, Some(TARGET), &[])?;
    let (_, arrived) = carried(s, golem)?;
    s.eq("puts nothing in", arrived, 0);
    Ok(())
}

pub fn golem_allowed(s: &Stage) -> Step {
    let golem = golem_pen(s, Some(SOURCE), &[Entry::Golem])?;
    let (left, arrived) = carried(s, golem)?;
    s.check(
        "[Golem] lets it",
        arrived > 0,
        "items carried",
        &format!("{left} left, {arrived} arrived"),
    );
    Ok(())
}

/// A room cut in two by a wall with a door; a villager on one side, its bed on the other.
pub fn villager_room(s: &Stage, protect: bool) -> Step<Uuid> {
    for player in [&s.owner, &s.other, &s.third] {
        player.stand(s, (0.5, 0.0, 8.5), (0, 0, 0))?;
    }
    s.fill((-5, 0, -3), (5, 2, 3), "minecraft:glass")?;
    s.fill((-4, 0, -2), (-1, 2, 2), "minecraft:air")?;
    s.fill((1, 0, -2), (4, 2, 2), "minecraft:air")?;
    s.build(&[((0, 0, 0), "minecraft:air"), ((0, 1, 0), "minecraft:air")])?;
    s.door((0, 0, 0), "oak_door", "east", "left")?;
    s.build(&[((0, 2, 0), "minecraft:stone")])?;
    if protect {
        s.private((-1, 2, 0), "west", &[])?;
    }
    s.build_quietly(&[((3, 0, 1), "minecraft:red_bed[facing=east,part=foot]")])?;
    s.build(&[((4, 0, 1), "minecraft:red_bed[facing=east,part=head]")])?;
    let bed = s.at((4, 0, 1));
    let brain = format!(
        "{{PersistenceRequired:1b,Brain:{{memories:{{\"minecraft:home\":{{value:{{dimension:\"minecraft:overworld\",pos:[I;{},{},{}]}}}}}}}}}}",
        bed.x, bed.y, bed.z
    );
    s.spawn("minecraft:villager", s.point(-2.5, 0.0, 0.5), &brain)
}

/// Looks at the door every tick: how often it opened, the longest time it stayed open, and
/// whether the villager got through.
pub fn door_diary(s: &Stage, villager: Uuid, ticks: usize) -> Step<(u32, u32, bool)> {
    let door = s.at((0, 0, 0));
    let wall = f64::from(s.origin.x) + 1.0;
    let seen = s.sample(ticks, move |ctx, w| {
        let open = w.block(door)?.property("open")?.as_deref() == Some("true");
        Ok((open, ctx.entity(villager).location()?.pos.x > wall))
    })?;
    let (mut opened, mut longest, mut run) = (0, 0, 0);
    for (open, _) in &seen {
        if *open {
            opened += u32::from(run == 0);
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    let through = seen.iter().any(|(_, through)| *through);
    s.note(
        "observed",
        &format!("opened {opened} times, longest {longest} ticks, got through: {through}"),
    );
    Ok((opened, longest, through))
}

pub fn villager_vanilla(s: &Stage) -> Step {
    let villager = villager_room(s, false)?;
    let (opened, _, through) = door_diary(s, villager, 400)?;
    s.check(
        "goes home through a door",
        opened > 0 && through,
        "opened, got through",
        &format!("opened {opened} times, through: {through}"),
    );
    Ok(())
}

pub fn villager(s: &Stage) -> Step {
    let villager = villager_room(s, true)?;
    let (_, longest, through) = door_diary(s, villager, 400)?;
    s.check(
        "the door closes at once",
        longest <= 1,
        "at most 1 tick open",
        &format!("{longest} ticks"),
    );
    s.no("the villager stays outside", through);
    s.no("the door is closed in the end", s.is_open((0, 0, 0))?);
    Ok(())
}

pub fn zombie(s: &Stage) -> Step {
    s.console("difficulty hard")?;
    let mut hunters = Vec::new();
    for (x, protect, player) in [(0, false, &s.owner), (16, true, &s.third)] {
        s.fill((x - 5, 0, -3), (x + 5, 2, 3), "minecraft:glass")?;
        s.fill((x - 4, 0, -2), (x - 1, 2, 2), "minecraft:air")?;
        s.fill((x + 1, 0, -2), (x + 4, 2, 2), "minecraft:air")?;
        s.build(&[((x, 0, 0), "minecraft:air"), ((x, 1, 0), "minecraft:air")])?;
        s.door((x, 0, 0), "oak_door", "east", "left")?;
        s.build(&[((x, 2, 0), "minecraft:stone")])?;
        if protect {
            s.private((x - 1, 2, 0), "west", &[])?;
        }
        player.stand(s, (f64::from(x) + 3.5, 0.0, 0.5), (x, 0, 0))?;
        player.vulnerable(true)?;
        for i in 0..3 {
            let at = s.point(f64::from(x) - 1.0 - f64::from(i) * 0.7, 0.0, 0.5);
            let zombie = s.spawn(
                "minecraft:zombie",
                at,
                "{PersistenceRequired:1b,CanBreakDoors:1b,IsBaby:0b}",
            )?;
            hunters.push((zombie, player.id));
        }
    }
    // They forget whom they cannot see behind the door.
    let hunt = scheduler::every(Owner::World(s.world), 1, 10, move |ctx| {
        for (zombie, player) in &hunters {
            // Those at the free door are removed once it is broken.
            if ctx.entity(*zombie).location().is_ok() {
                raw::ai::set_target(ctx, *zombie, *player)?;
            }
        }
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    let gone = |x: i32| Ok(s.kind((x, 0, 0))? != "oak_door");
    let start = std::time::Instant::now();
    let broken = s.until(460, || gone(0))?;
    if broken {
        // Before they reach the owner.
        s.owner.vulnerable(false)?;
        remove_zombies(s, -6.0, 6.0)?;
        // The others started at the same time, but may have noticed their player later.
        let ticks = u64::try_from(start.elapsed().as_millis() / 50).unwrap_or(400);
        let other = s.until(ticks.max(200), || gone(16))?;
        s.note(
            "observed",
            &format!("the free door broke after {ticks} ticks"),
        );
        s.yes("a free door breaks, a protected one stands", !other);
    } else {
        s.skip("breaking doors", "no zombie broke the free door in time");
    }
    hunt.cancel().map_err(|e| e.to_string())?;
    s.owner.vulnerable(false)?;
    s.third.vulnerable(false)?;
    remove_zombies(s, -6.0, 24.0)
}

/// Removes the zombies of a stretch of the plot.
fn remove_zombies(s: &Stage, from: f64, to: f64) -> Step {
    let (min, max) = (s.point(from, -1.0, -4.0), s.point(to, 4.0, 4.0));
    s.on(move |ctx, w| {
        let kind = Key::of("minecraft:zombie")?;
        for zombie in w.entities_in(soulshale_plugin::Aabb { min, max }, kind)? {
            ctx.entity(zombie.uuid).remove()?;
        }
        Ok(())
    })
}

pub fn enderman(s: &Stage) -> Step {
    s.skip(
        "taking blocks",
        "endermen pick blocks up at random, too rarely for a short test",
    );
    Ok(())
}
