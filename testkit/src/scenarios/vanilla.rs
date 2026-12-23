//! What works without LockBlock too: these fail only when the kit or the server changed.

use crate::Step;
use crate::packets::Face;
use crate::stage::Stage;

pub fn use_blocks(s: &Stage) -> Step {
    s.build(&[
        ((0, 0, 0), "minecraft:chest[facing=south]"),
        ((2, 0, 0), "minecraft:barrel[facing=south]"),
    ])?;
    s.eq(
        "chest opens",
        s.other.opens(s, (0, 0, 0), Face::South)?.as_deref(),
        Some("minecraft:generic_9x3"),
    );
    s.yes("barrel opens", s.other.can_open(s, (2, 0, 0))?);
    s.door((-2, 0, 0), "oak_door", "north", "left")?;
    s.other.click(s, (-2, 0, 0), Face::South)?;
    s.yes("door opens", s.is_open((-2, 0, 0))?);
    s.door((-2, 0, 0), "iron_door", "north", "left")?;
    s.other.click(s, (-2, 0, 0), Face::South)?;
    s.no("iron door stays closed", s.is_open((-2, 0, 0))?);
    Ok(())
}

pub fn sneak(s: &Stage) -> Step {
    s.build(&[((0, 0, 0), "minecraft:chest[facing=south]")])?;
    s.other.sneak(s, true)?;
    s.yes("empty hands open a chest", s.other.can_open(s, (0, 0, 0))?);
    s.other.hold("minecraft:oak_sign", 1)?;
    s.no("an item in hand does not", s.other.can_open(s, (0, 0, 0))?);
    s.eq(
        "the sign is placed",
        s.kind((0, 0, 1))?,
        "oak_wall_sign".to_owned(),
    );
    s.eq("and used up", s.other.held()?, 0);
    s.yes("its editor opens", s.other.took_editor());
    s.other.sneak(s, false)
}

pub fn sign(s: &Stage) -> Step {
    s.build(&[((0, 0, 0), "minecraft:stone")])?;
    let at = s
        .other
        .write_sign(s, (0, 0, 0), Face::South, ["Hello", "world", "", "!"])?;
    s.eq(
        "text",
        s.lines(at, true)?,
        ["Hello", "world", "", "!"].map(str::to_owned),
    );
    s.eq("no protection data", s.header(at)?, "none".to_owned());
    Ok(())
}

pub fn breaking(s: &Stage) -> Step {
    s.build(&[
        ((0, 0, 0), "minecraft:chest[facing=south]"),
        ((1, 0, 0), "minecraft:dirt"),
    ])?;
    s.other.smash(s, (0, 0, 0))?;
    s.eq(
        "creative breaks at once",
        s.kind((0, 0, 0))?,
        "air".to_owned(),
    );
    s.other.dig(s, (1, 0, 0), 20)?;
    s.eq("survival digs", s.kind((1, 0, 0))?, "air".to_owned());
    Ok(())
}

pub fn lectern(s: &Stage) -> Step {
    s.build(&[((0, 0, 0), "minecraft:lectern[facing=south]")])?;
    s.other.hold("minecraft:writable_book", 1)?;
    s.other.click(s, (0, 0, 0), Face::South)?;
    s.eq(
        "takes a book",
        s.prop((0, 0, 0), "has_book")?,
        "true".to_owned(),
    );
    let menu = s.other.open(s, (0, 0, 0), Face::South)?;
    s.eq(
        "opens",
        menu.as_ref().map(|m| m.menu.as_str()),
        Some("minecraft:lectern"),
    );
    if let Some(menu) = menu {
        s.other.press(s, &menu, 3)?;
        s.eq(
            "gives it back",
            s.prop((0, 0, 0), "has_book")?,
            "false".to_owned(),
        );
        s.other.close(s, &menu)?;
    }
    Ok(())
}
