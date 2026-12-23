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
