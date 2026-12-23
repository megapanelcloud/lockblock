//! Signs of worlds that ran BlockLocker, Lockette or LockettePro before.

use soulshale_plugin::nbt::Nbt;

use crate::Step;
use crate::packets::Face;
use crate::stage::{Entry, P, Stage};

const CHEST: P = (0, 0, 0);
const FRONT: P = (0, 0, 1);

fn who(s: &Stage, what: &str) -> Step {
    s.yes(
        &format!("{what}: the owner opens"),
        s.owner.opens(s, CHEST, Face::Up)?.is_some(),
    );
    s.no(
        &format!("{what}: strangers do not"),
        s.other.opens(s, CHEST, Face::Up)?.is_some(),
    );
    Ok(())
}

pub fn blocklocker(s: &Stage) -> Step {
    s.private_chest(CHEST, &[s.third.entry()])?;
    who(s, "saved by BlockLocker")?;
    s.yes(
        "the second user opens",
        s.third.opens(s, CHEST, Face::Up)?.is_some(),
    );
    s.eq("the data stays", s.header(FRONT)?, "PRIVATE".to_owned());
    Ok(())
}

pub fn lockette(s: &Stage) -> Step {
    let owner = s.owner.name.as_str();
    s.build(&[
        (CHEST, "minecraft:chest[facing=south]"),
        (FRONT, "minecraft:oak_wall_sign[facing=south]"),
    ])?;
    s.write(FRONT, true, ["[Private]", owner, "", ""])?;
    who(s, "plain text")?;
    let id = s
        .saved(FRONT)?
        .get("blocklocker:profile_1")
        .and_then(Nbt::as_compound)
        .and_then(|p| p.get("blocklocker:u").cloned());
    s.yes("the owner's uuid is added", id.is_some());

    s.build(&[
        (FRONT, "minecraft:air"),
        (FRONT, "minecraft:oak_wall_sign[facing=south]"),
    ])?;
    s.write(FRONT, true, ["[private]", &owner.to_lowercase(), "", ""])?;
    who(s, "other case")?;

    s.build(&[
        (FRONT, "minecraft:air"),
        (FRONT, "minecraft:oak_wall_sign[facing=south]"),
    ])?;
    let line = format!("{owner}#{}", crate::actor::hyphenated(s.owner.id));
    s.write(FRONT, true, ["[Private]", &line, "", ""])?;
    who(s, "LockettePro's name#uuid")
}

pub fn renamed(s: &Stage) -> Step {
    s.build(&[(CHEST, "minecraft:chest[facing=south]")])?;
    let sign = "minecraft:oak_wall_sign[facing=south]";
    s.sign(
        FRONT,
        sign,
        "PRIVATE",
        &[Entry::Player("OldName".into(), s.owner.id)],
    )?;
    who(s, "an old name")?;
    s.eq(
        "the name is brought up to date",
        s.lines(FRONT, true)?[1].clone(),
        s.owner.name.clone(),
    );
    // The stranger has the name now, the owner still the UUID.
    s.sign(
        FRONT,
        sign,
        "PRIVATE",
        &[Entry::Player(s.other.name.clone(), s.owner.id)],
    )?;
    who(s, "a name somebody else took")
}

pub fn back_side(s: &Stage) -> Step {
    s.private_chest(CHEST, &[])?;
    s.write(
        FRONT,
        false,
        ["[More Users]", s.third.name.as_str(), "", ""],
    )?;
    who(s, "both sides")?;
    s.yes(
        "a user on the back opens",
        s.third.opens(s, CHEST, Face::Up)?.is_some(),
    );
    s.write(FRONT, false, ["Hello", s.other.name.as_str(), "", ""])?;
    s.no(
        "a back without a header means nothing",
        s.other.opens(s, CHEST, Face::Up)?.is_some(),
    );
    Ok(())
}
