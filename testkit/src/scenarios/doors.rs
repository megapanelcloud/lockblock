//! Doors, trapdoors and fence gates.

use crate::Step;
use crate::packets::Face;
use crate::stage::{Entry, P, Stage};

const LEFT: P = (0, 0, 0);
const RIGHT: P = (1, 0, 0);
const POWER: &str = "minecraft:redstone_block";
const AIR: &str = "minecraft:air";

/// A door at `p` with a stone above it that carries the owner's sign.
fn private_door(s: &Stage, p: P, kind: &str, more: &[Entry]) -> Step {
    s.door(p, kind, "north", "left")?;
    s.build(&[((p.0, p.1 + 2, p.2), "minecraft:stone")])?;
    s.private((p.0, p.1 + 2, p.2 + 1), "south", more)
}

/// Doors a player's click changed are open or closed right after it.
fn both(s: &Stage) -> Step<(bool, bool)> {
    Ok((s.is_open(LEFT)?, s.is_open(RIGHT)?))
}

pub fn double(s: &Stage) -> Step {
    private_door(s, LEFT, "oak_door", &[])?;
    s.door(RIGHT, "oak_door", "north", "right")?;
    s.other.click(s, LEFT, Face::South)?;
    s.other.click(s, RIGHT, Face::South)?;
    s.eq("strangers open neither half", both(s)?, (false, false));
    s.owner.click(s, LEFT, Face::South)?;
    s.eq("the owner opens both", both(s)?, (true, true));
    s.owner.click(s, RIGHT, Face::South)?;
    s.eq("and closes both", both(s)?, (false, false));
    s.owner.click(s, (0, 1, 0), Face::South)?;
    s.eq("the upper half works too", both(s)?, (true, true));
    Ok(())
}

pub fn iron(s: &Stage) -> Step {
    private_door(s, LEFT, "iron_door", &[])?;
    s.door(RIGHT, "iron_door", "north", "right")?;
    s.other.click(s, LEFT, Face::South)?;
    s.eq("strangers do not open it", both(s)?, (false, false));
    s.owner.click(s, LEFT, Face::South)?;
    s.eq("the owner opens it by hand", both(s)?, (true, true));
    s.owner.click(s, LEFT, Face::South)?;
    s.eq("and closes it", both(s)?, (false, false));
    Ok(())
}

pub fn timer(s: &Stage) -> Step {
    private_door(s, LEFT, "oak_door", &[Entry::Timer(3)])?;
    s.door(RIGHT, "oak_door", "north", "right")?;
    s.owner.click(s, LEFT, Face::South)?;
    s.eq("opens", both(s)?, (true, true));
    s.wait(30)?;
    s.eq("is still open after 1.5 s", both(s)?, (true, true));
    s.wait(35)?;
    s.eq("is closed after 3 s", both(s)?, (false, false));
    Ok(())
}

/// Powers the block at `at` beside something that opens, and tells whether it did.
fn powered(s: &Stage, at: P, opens: P) -> Step<bool> {
    s.build(&[(at, POWER)])?;
    s.wait(3)?;
    let open = s.is_open(opens)?;
    s.build(&[(at, AIR)])?;
    s.wait(3)?;
    if s.is_open(opens)? {
        s.check("closes without power", false, "closed", "open");
    }
    Ok(open)
}

pub fn redstone(s: &Stage) -> Step {
    for (kind, x) in [("oak_door", 0), ("iron_door", 5)] {
        let door = (x, 0, 0);
        let side = (x - 1, 0, 0);
        s.door(door, kind, "north", "left")?;
        s.yes(
            &format!("{kind} without a sign opens"),
            powered(s, side, door)?,
        );
        private_door(s, door, kind, &[])?;
        s.no(
            &format!("protected {kind} does not"),
            powered(s, side, door)?,
        );
        private_door(s, door, kind, &[Entry::Redstone])?;
        s.yes(
            &format!("{kind} with [Redstone] opens"),
            powered(s, side, door)?,
        );
        private_door(s, door, kind, &[Entry::Everyone])?;
        s.yes(
            &format!("{kind} with [Everyone] opens"),
            powered(s, side, door)?,
        );
        // Power through the upper half.
        private_door(s, door, kind, &[])?;
        s.no(
            &format!("protected {kind}, upper half"),
            powered(s, (x - 1, 1, 0), door)?,
        );
    }
    Ok(())
}

pub fn place(s: &Stage) -> Step {
    private_door(s, LEFT, "oak_door", &[])?;
    s.other.hold("minecraft:oak_door", 2)?;
    s.other.click(s, (1, -1, 0), Face::Up)?;
    s.eq(
        "a stranger's door does not join",
        s.kind(RIGHT)?,
        "air".to_owned(),
    );
    s.other.click(s, (3, -1, 0), Face::Up)?;
    s.eq(
        "elsewhere it can be placed",
        s.kind((3, 0, 0))?,
        "oak_door".to_owned(),
    );
    s.build(&[((1, 1, 0), AIR), (RIGHT, AIR)])?;
    s.owner.hold("minecraft:oak_door", 1)?;
    s.owner.click(s, (1, -1, 0), Face::Up)?;
    s.eq("the owner's joins", s.kind(RIGHT)?, "oak_door".to_owned());
    Ok(())
}

pub fn breaking(s: &Stage) -> Step {
    let floor = (0, 0, 0);
    let door = (0, 1, 0);
    s.build(&[(floor, "minecraft:stone")])?;
    private_door(s, door, "oak_door", &[])?;
    let parts = [
        ("the lower half", door, "oak_door"),
        ("the upper half", (0, 2, 0), "oak_door"),
        ("the block below", floor, "stone"),
        ("the block above", (0, 3, 0), "stone"),
        ("the sign", (0, 3, 1), "oak_wall_sign"),
    ];
    for (what, at, kind) in parts {
        s.other.smash(s, at)?;
        s.eq(
            &format!("strangers do not break {what}"),
            s.kind(at)?,
            kind.to_owned(),
        );
    }
    if s.kind(door)? == "oak_door" {
        s.owner.smash(s, door)?;
        s.eq("the owner does", s.kind(door)?, "air".to_owned());
    }
    Ok(())
}

pub fn gate(s: &Stage) -> Step {
    let (block, gate, sign) = ((0, 0, 0), (0, 1, 0), (0, 0, 1));
    s.build(&[
        (block, "minecraft:stone"),
        (gate, "minecraft:oak_fence_gate[facing=south]"),
    ])?;
    s.yes(
        "unprotected opens by redstone",
        powered(s, (-1, 1, 0), gate)?,
    );
    s.private(sign, "south", &[])?;
    s.other.click(s, gate, Face::South)?;
    s.no(
        "a sign on the block below keeps strangers out",
        s.is_open(gate)?,
    );
    s.no("and redstone", powered(s, (-1, 1, 0), gate)?);
    s.owner.click(s, gate, Face::South)?;
    s.yes("the owner opens it", s.is_open(gate)?);
    s.owner.click(s, gate, Face::South)?;
    s.other.smash(s, gate)?;
    s.eq(
        "strangers do not break it",
        s.kind(gate)?,
        "oak_fence_gate".to_owned(),
    );
    s.other.smash(s, block)?;
    s.eq("nor the block below", s.kind(block)?, "stone".to_owned());
    s.private(sign, "south", &[Entry::Redstone])?;
    s.yes("[Redstone] opens it", powered(s, (-1, 1, 0), gate)?);
    Ok(())
}

pub fn trapdoor(s: &Stage) -> Step {
    let (block, sign) = ((0, 1, 0), (1, 1, 0));
    let flap = (0, 1, 1);
    for (kind, by_hand) in [("oak_trapdoor", true), ("iron_trapdoor", false)] {
        s.build(&[
            (sign, AIR),
            (flap, AIR),
            (block, "minecraft:stone"),
            (flap, &format!("minecraft:{kind}[facing=south,half=bottom]")),
        ])?;
        s.yes(
            &format!("unprotected {kind} opens by redstone"),
            powered(s, (-1, 1, 1), flap)?,
        );
        s.other.click(s, flap, Face::Up)?;
        s.eq(
            &format!("unprotected {kind} by hand"),
            s.is_open(flap)?,
            by_hand,
        );
        if by_hand {
            s.other.click(s, flap, Face::Up)?;
        }
        s.private(sign, "east", &[])?;
        s.other.click(s, flap, Face::Up)?;
        s.no(&format!("{kind}: strangers are kept out"), s.is_open(flap)?);
        s.no(
            &format!("{kind}: and redstone"),
            powered(s, (-1, 1, 1), flap)?,
        );
        s.owner.click(s, flap, Face::Up)?;
        s.yes(&format!("{kind}: the owner opens it"), s.is_open(flap)?);
        s.other.smash(s, block)?;
        s.eq(
            &format!("{kind}: its block is safe"),
            s.kind(block)?,
            "stone".to_owned(),
        );
    }
    Ok(())
}
