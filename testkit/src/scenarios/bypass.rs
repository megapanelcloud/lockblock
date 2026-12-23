//! Ways around a protection that do not go through the protected block.

use crate::Step;
use crate::packets::Face;
use crate::stage::{Entry, P, Stage};

const AIR: &str = "air";

/// A barrel under somebody's door takes the door with it.
pub fn floor(s: &Stage) -> Step {
    s.build(&[((0, 0, 0), "minecraft:barrel")])?;
    s.door((0, 1, 0), "oak_door", "north", "left")?;
    s.build(&[((0, 3, 0), "minecraft:stone")])?;
    s.private((0, 3, 1), "south", &[])?;
    s.other.smash(s, (0, 0, 0))?;
    s.eq(
        "the barrel holds the door",
        s.kind((0, 0, 0))?,
        "barrel".to_owned(),
    );
    s.eq("the door stands", s.kind((0, 1, 0))?, "oak_door".to_owned());
    Ok(())
}

/// A sign on a block between two doors counts for both.
pub fn shared_block(s: &Stage) -> Step {
    s.build(&[((0, 0, 0), "minecraft:stone")])?;
    s.door((-1, 0, 0), "oak_door", "north", "left")?;
    // The stranger's door on the side that is looked at first.
    s.door((1, 0, 0), "oak_door", "north", "right")?;
    for (x, player) in [(-1, &s.owner), (1, &s.other)] {
        s.build(&[((x, 2, 0), "minecraft:stone")])?;
        s.sign(
            (x, 2, 1),
            "minecraft:oak_wall_sign[facing=south]",
            "PRIVATE",
            std::slice::from_ref(&player.entry()),
        )?;
    }
    // The click leaves at most a blank sign, and writing on it is refused.
    let name = s.other.name.clone();
    s.other
        .write_sign(s, (0, 0, 0), Face::South, ["[More Users]", &name, "", ""])?;
    s.other.click(s, (-1, 0, 0), Face::South)?;
    s.no("the owner's door stays closed", s.is_open((-1, 0, 0))?);
    Ok(())
}

/// Copper chests of another age connect to each other.
pub fn copper(s: &Stage) -> Step {
    s.build(&[((0, 0, 0), "minecraft:oxidized_copper_chest[facing=south]")])?;
    s.private((0, 0, 1), "south", &[])?;
    let beside: P = (1, 0, 0);
    for kind in ["copper_chest", "waxed_exposed_copper_chest"] {
        s.other.hold(&format!("minecraft:{kind}"), 1)?;
        s.other.click(s, (1, -1, 0), Face::Up)?;
        s.eq(
            &format!("a stranger's {kind} does not join"),
            s.kind(beside)?,
            AIR.to_owned(),
        );
    }
    Ok(())
}

/// A door ignores updates from its own block only: a copper door of another age that is
/// waxed or broken beside a powered door makes it read the signal.
pub fn copper_door(s: &Stage) -> Step {
    for (x, theirs, broken) in [
        (-3, "exposed_copper_door", false),
        (2, "waxed_copper_door", true),
    ] {
        s.door((x, 0, 0), "copper_door", "north", "left")?;
        s.private((x, 1, 1), "south", &[])?;
        s.build(&[((x - 1, 0, 0), "minecraft:redstone_block")])?;
        s.wait(5)?;
        s.no(
            "redstone alone does not open the door",
            s.is_open((x, 0, 0))?,
        );
        // In front of the door and a step down: LockBlock guards the blocks left and right
        // of a door, and a stranger may not place a door at the same height.
        let beside = (x, 0, -1);
        s.build(&[((x, -1, -1), "minecraft:air")])?;
        s.other.stand(s, (f64::from(x) + 0.5, 0.0, -2.5), beside)?;
        s.other.hold(&format!("minecraft:{theirs}"), 1)?;
        s.other.click(s, (x, -2, -1), Face::Up)?;
        s.eq(
            "the stranger's door stands",
            s.kind(beside)?,
            theirs.to_owned(),
        );
        if broken {
            s.other.empty_hand()?;
            s.other.smash(s, beside)?;
            s.eq("the stranger broke it", s.kind(beside)?, AIR.to_owned());
        } else {
            // Without sneaking, the click would open the door instead.
            s.other.hold("minecraft:honeycomb", 1)?;
            s.other.sneak(s, true)?;
            s.other.click(s, beside, Face::North)?;
            s.other.sneak(s, false)?;
            s.eq(
                "the stranger waxed it",
                s.kind(beside)?,
                format!("waxed_{theirs}"),
            );
        }
        s.wait(5)?;
        let what = if broken { "breaks" } else { "is waxed" };
        s.no(
            &format!("the door stays closed when a {theirs} {what} beside it"),
            s.is_open((x, 0, 0))?,
        );
    }
    Ok(())
}

/// Powered shelves swap their items as one row.
pub fn shelf(s: &Stage) -> Step {
    const SHELF: &str = "minecraft:oak_shelf[facing=south]";
    s.build(&[((0, 0, 0), SHELF)])?;
    s.private((0, 0, 1), "south", &[])?;
    s.put((0, 0, 0), "minecraft:diamond", 5)?;
    s.build(&[
        ((1, 0, 0), SHELF),
        ((0, -1, 0), "minecraft:redstone_block"),
        ((1, -1, 0), "minecraft:redstone_block"),
    ])?;
    s.wait(5)?;
    s.eq(
        "the shelves connect",
        s.prop((1, 0, 0), "side_chain")? != "unconnected",
        true,
    );
    s.other.hold("minecraft:dirt", 1)?;
    s.other.click(s, (1, 0, 0), Face::South)?;
    s.eq("the owner's items stay", s.items((0, 0, 0))?, 5);
    Ok(())
}

/// Redstone makes a dropper throw its items out.
pub fn dropper(s: &Stage) -> Step {
    for (x, more, left) in [(-3, None, 5), (3, Some(Entry::Redstone), 4)] {
        s.build(&[((x, 0, 0), "minecraft:dropper[facing=up]")])?;
        s.private((x, 0, 1), "south", more.as_slice())?;
        s.put((x, 0, 0), "minecraft:cobblestone", 5)?;
        s.build(&[((x + 1, 0, 0), "minecraft:redstone_block")])?;
        s.wait(10)?;
        s.eq("items left", s.items((x, 0, 0))?, left);
    }
    Ok(())
}

/// A wind charge opens wooden trapdoors without touching them.
pub fn wind(s: &Stage) -> Step {
    for (x, protected) in [(-4, false), (4, true)] {
        s.build(&[
            ((x, 0, -1), "minecraft:stone"),
            (
                (x, 0, 0),
                "minecraft:oak_trapdoor[facing=south,half=bottom]",
            ),
        ])?;
        if protected {
            s.private((x, 0, -2), "north", &[])?;
        }
        let above = s.point(f64::from(x) + 0.5, 1.5, 0.5);
        s.spawn("minecraft:wind_charge", above, "{Motion:[0.0,-1.0,0.0]}")?;
        s.wait(20)?;
        let what = if protected {
            "a protected trapdoor stays closed"
        } else {
            "a free trapdoor opens"
        };
        s.eq(what, s.is_open((x, 0, 0))?, !protected);
    }
    Ok(())
}

/// A trapdoor beside the block under somebody's door adds a protection, it does not replace
/// the door's.
pub fn attached(s: &Stage) -> Step {
    s.build(&[((0, 0, 0), "minecraft:stone")])?;
    s.door((0, 1, 0), "oak_door", "north", "left")?;
    s.build(&[((0, 3, 0), "minecraft:stone")])?;
    s.private((0, 3, 1), "south", &[])?;
    s.build(&[((1, 0, 0), "minecraft:oak_trapdoor[facing=east,half=bottom]")])?;
    s.sign(
        (1, 0, 1),
        "minecraft:oak_wall_sign[facing=south]",
        "PRIVATE",
        std::slice::from_ref(&s.other.entry()),
    )?;
    let name = s.other.name.clone();
    s.other
        .write_sign(s, (0, 0, 0), Face::South, ["[More Users]", &name, "", ""])?;
    s.other.click(s, (0, 1, 0), Face::South)?;
    s.no("the door stays closed", s.is_open((0, 1, 0))?);
    s.other.smash(s, (0, 0, 0))?;
    s.eq(
        "and keeps its floor",
        s.kind((0, 0, 0))?,
        "stone".to_owned(),
    );
    Ok(())
}

/// A trapdoor on somebody's door moves alone.
pub fn hung_on(s: &Stage) -> Step {
    s.door((0, 0, 0), "oak_door", "north", "left")?;
    s.build(&[((0, 2, 0), "minecraft:stone")])?;
    s.private((0, 2, 1), "south", &[])?;
    s.build(&[((0, 0, 1), "minecraft:oak_trapdoor[facing=south,half=top]")])?;
    s.sign(
        (0, 0, 2),
        "minecraft:oak_wall_sign[facing=south]",
        "PRIVATE",
        std::slice::from_ref(&s.other.entry()),
    )?;
    s.other.click(s, (0, 0, 1), Face::Up)?;
    s.yes("the own trapdoor opens", s.is_open((0, 0, 1))?);
    s.no("the door does not", s.is_open((0, 0, 0))?);
    Ok(())
}

/// Redstone makes dispensers throw items out and crafters craft.
pub fn machines(s: &Stage) -> Step {
    for (x, kind, item) in [
        (-3, "dispenser[facing=up]", "minecraft:cobblestone"),
        (3, "crafter[orientation=up_north]", "minecraft:oak_log"),
    ] {
        s.build(&[((x, 0, 0), &format!("minecraft:{kind}"))])?;
        s.private((x, 0, 1), "south", &[])?;
        s.put((x, 0, 0), item, 5)?;
        s.build(&[((x + 1, 0, 0), "minecraft:redstone_block")])?;
        s.wait(10)?;
        s.eq(&format!("{item} stays"), s.items((x, 0, 0))?, 5);
    }
    Ok(())
}

/// Honey does not stick to slime: a column of it does not keep a sticky piston from pulling
/// what sticks to the slime. Built in the air, as slime would stick to the ground.
pub fn honey(s: &Stage) -> Step {
    s.build(&[
        ((-1, 3, 0), "minecraft:sticky_piston[facing=east]"),
        ((-2, 3, 0), "minecraft:redstone_block"),
    ])?;
    s.wait(6)?;
    s.build(&[((1, 3, -1), "minecraft:stone")])?;
    s.door((1, 4, -1), "oak_door", "north", "left")?;
    s.build(&[((1, 6, -1), "minecraft:stone")])?;
    s.private((1, 6, -2), "north", &[])?;
    s.build(&[((1, 3, 0), "minecraft:slime_block")])?;
    s.fill((1, 4, 0), (1, 15, 0), "minecraft:honey_block")?;
    s.build(&[((-2, 3, 0), "minecraft:air")])?;
    s.wait(8)?;
    s.eq(
        "the door keeps its floor",
        s.kind((1, 3, -1))?,
        "stone".to_owned(),
    );
    s.eq("and stands", s.kind((1, 4, -1))?, "oak_door".to_owned());
    Ok(())
}

/// A `[Private]` sign with an empty owner line keeps nobody out.
pub fn nobody(s: &Stage) -> Step {
    s.build(&[((0, 0, 0), "minecraft:chest[facing=south]")])?;
    s.sign(
        (0, 0, 1),
        "minecraft:oak_wall_sign[facing=south]",
        "PRIVATE",
        &[Entry::Nobody],
    )?;
    s.yes(
        "a stranger opens",
        s.other.opens(s, (0, 0, 0), Face::Up)?.is_some(),
    );
    s.other.smash(s, (0, 0, 0))?;
    s.eq("and breaks", s.kind((0, 0, 0))?, AIR.to_owned());
    Ok(())
}
