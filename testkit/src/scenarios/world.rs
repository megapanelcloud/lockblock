//! What happens to protections without a player: hoppers, explosions, the ender dragon, pistons.

use soulshale_plugin::Uuid;
use soulshale_plugin::abi::worlds::explode_flag;

use crate::Step;
use crate::stage::{Entry, P, Stage};

pub fn hopper(s: &Stage) -> Step {
    // Out of the chest above: source chest, hopper, chest below.
    let out = [
        ("no sign", None, true),
        ("[Private]", Some(Entry::Nobody), false),
        ("[Redstone]", Some(Entry::Redstone), true),
        ("[Everyone]", Some(Entry::Everyone), true),
    ];
    for (i, (_, entry, _)) in (0..).zip(&out) {
        let x = i * 2 - 8;
        s.build(&[
            ((x, 0, 0), "minecraft:barrel"),
            ((x, 1, 0), "minecraft:hopper[facing=down]"),
            ((x, 2, 0), "minecraft:barrel"),
        ])?;
        if let Some(entry) = entry {
            s.private((x, 2, 1), "south", std::slice::from_ref(entry))?;
        }
    }
    // Into the chest below: a hopper with items on top of it.
    for (i, (_, entry, _)) in (0..).zip(&out) {
        let x = i * 2 + 2;
        s.build(&[
            ((x, 0, 0), "minecraft:barrel"),
            ((x, 1, 0), "minecraft:hopper[facing=down]"),
        ])?;
        if let Some(entry) = entry {
            s.private((x, 0, 1), "south", std::slice::from_ref(entry))?;
        }
    }
    for i in 0..4 {
        s.put((i * 2 - 8, 2, 0), "minecraft:cobblestone", 5)?;
        s.put((i * 2 + 2, 1, 0), "minecraft:cobblestone", 5)?;
    }
    s.wait(60)?;
    for (i, (what, _, moves)) in (0..).zip(&out) {
        let left = s.items((i * 2 - 8, 2, 0))?;
        s.eq(
            &format!("out of {what} (left)"),
            left,
            if *moves { 0 } else { 5 },
        );
        let arrived = s.items((i * 2 + 2, 0, 0))?;
        s.eq(
            &format!("into {what} (arrived)"),
            arrived,
            if *moves { 5 } else { 0 },
        );
    }

    // A decision may be remembered for a while, but not past a change of the sign.
    s.build(&[((-6, 2, 1), "minecraft:air")])?;
    let moved = s.until(260, || Ok(s.items((-6, 2, 0))? == 0))?;
    s.yes("moves on once the sign is gone", moved);
    Ok(())
}

pub fn hopper_cart(s: &Stage) -> Step {
    for (x, protected) in [(-2, false), (2, true)] {
        s.build(&[
            ((x, 0, 0), "minecraft:rail"),
            ((x, 1, 0), "minecraft:barrel"),
        ])?;
        if protected {
            s.private((x, 1, 1), "south", &[])?;
        }
        s.put((x, 1, 0), "minecraft:cobblestone", 5)?;
        let at = s.point(f64::from(x) + 0.5, 0.1, 0.5);
        s.spawn("minecraft:hopper_minecart", at, "")?;
    }
    s.wait(40)?;
    s.eq("takes from a free barrel", s.items((-2, 1, 0))?, 0);
    s.eq("not from a protected one", s.items((2, 1, 0))?, 5);
    Ok(())
}

pub fn explosion(s: &Stage) -> Step {
    for player in [&s.owner, &s.other, &s.third] {
        player.stand(s, (0.5, 0.0, 14.5), (0, 0, 0))?;
    }
    let sites = [("an explosion", -14), ("tnt", 0), ("a creeper", 14)];
    for (_, x) in sites {
        s.private_chest((x, 0, 0), &[])?;
        s.build(&[
            ((x + 4, 0, 0), "minecraft:chest[facing=south]"),
            ((x, 0, -4), "minecraft:stone"),
        ])?;
        s.door((x, 1, -4), "oak_door", "north", "left")?;
        s.build(&[((x, 3, -4), "minecraft:stone")])?;
        s.private((x, 3, -3), "south", &[])?;
    }
    let middle = |x: i32| s.point(f64::from(x) + 2.5, 0.5, -1.5);
    let at = middle(-14);
    s.on(move |_, w| w.explode(at, 5.0, explode_flag::BREAK_BLOCKS, Uuid::from_u128(0)))?;
    s.spawn("minecraft:tnt", middle(0), "{fuse:5}")?;
    s.spawn(
        "minecraft:creeper",
        middle(14),
        "{ignited:1b,Fuse:5s,ExplosionRadius:5b}",
    )?;
    s.wait(30)?;
    for (what, x) in sites {
        let gone = s.kind((x + 4, 0, 0))? != "chest";
        s.yes(&format!("{what} destroys a free chest"), gone);
        s.eq(
            &format!("{what} spares the chest"),
            s.kind((x, 0, 0))?,
            "chest".to_owned(),
        );
        s.eq(
            &format!("{what} spares its sign"),
            s.kind((x, 0, 1))?,
            "oak_wall_sign".to_owned(),
        );
        s.eq(
            &format!("{what} spares the door"),
            s.kind((x, 1, -4))?,
            "oak_door".to_owned(),
        );
        s.eq(
            &format!("{what} spares its floor"),
            s.kind((x, 0, -4))?,
            "stone".to_owned(),
        );
        s.eq(
            &format!("{what} spares its sign block"),
            s.kind((x, 3, -4))?,
            "stone".to_owned(),
        );
    }
    Ok(())
}

/// Needs Soulshale 0.1.0-beta.39: older servers tell no plugin what the dragon breaks.
pub fn dragon(s: &Stage) -> Step {
    s.private_chest((0, 0, 0), &[])?;
    s.build(&[
        ((2, 0, 0), "minecraft:chest[facing=south]"),
        ((2, 3, 0), "minecraft:stone"),
        ((-2, 0, -1), "minecraft:stone"),
    ])?;
    s.door((-2, 1, -1), "oak_door", "north", "left")?;
    s.build(&[((-2, 3, -1), "minecraft:stone")])?;
    s.private((-2, 3, 0), "south", &[])?;
    // Hovering where it appears, its body reaches over all of these.
    let dragon = s.spawn(
        "minecraft:ender_dragon",
        s.point(0.5, 0.0, 0.5),
        "{DragonPhase:10}",
    )?;
    s.wait(20)?;
    s.on(move |ctx, _| ctx.entity(dragon).remove())?;
    for (what, p, kind) in [
        ("a free chest", (2, 0, 0), "chest"),
        ("a free block", (2, 3, 0), "stone"),
    ] {
        let gone = s.kind(p)? != kind;
        s.yes(&format!("the dragon destroys {what}"), gone);
    }
    for (what, p, kind) in [
        ("the chest", (0, 0, 0), "chest"),
        ("its sign", (0, 0, 1), "oak_wall_sign"),
        ("the door", (-2, 1, -1), "oak_door"),
        ("the door's upper half", (-2, 2, -1), "oak_door"),
        ("its floor", (-2, 0, -1), "stone"),
        ("its sign block", (-2, 3, -1), "stone"),
        ("the door's sign", (-2, 3, 0), "oak_wall_sign"),
    ] {
        s.eq(
            &format!("the dragon spares {what}"),
            s.kind(p)?,
            kind.to_owned(),
        );
    }
    Ok(())
}

pub fn piston(s: &Stage) -> Step {
    const POWER: &str = "minecraft:redstone_block";
    const STONE: &str = "minecraft:stone";
    // A crafting table can be pushed, and its sign would fall off. (Chests and signs cannot.)
    let push_table = |x: i32, protected: bool| -> Step<String> {
        let table: P = (x, 0, 0);
        s.build(&[(table, "minecraft:crafting_table")])?;
        if protected {
            s.private((x, 0, 1), "south", &[])?;
        }
        s.build(&[
            ((x + 1, 0, 0), "minecraft:piston[facing=west]"),
            ((x + 2, 0, 0), POWER),
        ])?;
        s.wait(8)?;
        s.kind(table)
    };
    let moved = push_table(-8, false)?;
    s.check(
        "pushes a free crafting table",
        moved != "crafting_table",
        "gone",
        &moved,
    );
    s.eq(
        "not a protected one",
        push_table(-3, true)?,
        "crafting_table".to_owned(),
    );

    // The block a door stands on, pushed away from below it.
    let push_floor = |x: i32, protected: bool| -> Step<String> {
        s.build(&[((x, 0, 0), STONE)])?;
        s.door((x, 1, 0), "oak_door", "north", "left")?;
        s.build(&[((x, 3, 0), STONE)])?;
        if protected {
            s.private((x, 3, 1), "south", &[])?;
        }
        s.build(&[
            ((x - 1, 0, 0), "minecraft:piston[facing=east]"),
            ((x - 2, 0, 0), POWER),
        ])?;
        s.wait(8)?;
        s.kind((x, 1, 0))
    };
    s.check(
        "takes the floor of a free door",
        push_floor(6, false)? != "oak_door",
        "gone",
        "there",
    );
    s.eq(
        "not that of a protected one",
        push_floor(11, true)?,
        "oak_door".to_owned(),
    );

    // A sticky piston that pulls it away.
    s.build(&[
        ((0, 0, -6), STONE),
        ((-1, 0, -6), "minecraft:sticky_piston[facing=east]"),
        ((-2, 0, -6), POWER),
    ])?;
    s.wait(6)?;
    s.build(&[((2, 0, -6), "minecraft:air")])?;
    s.door((1, 1, -6), "oak_door", "north", "left")?;
    s.build(&[((1, 3, -6), STONE)])?;
    s.private((1, 3, -5), "south", &[])?;
    s.build(&[((-2, 0, -6), "minecraft:air")])?;
    s.wait(8)?;
    s.eq(
        "a sticky piston does not pull it",
        s.kind((1, 1, -6))?,
        "oak_door".to_owned(),
    );
    Ok(())
}
