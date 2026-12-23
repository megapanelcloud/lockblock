//! Signs written by hand.

use crate::Step;
use crate::packets::Face;
use crate::stage::{P, Stage};

const CHEST: P = (0, 0, 0);
const FRONT: P = (0, 0, 1);

pub fn handwritten(s: &Stage) -> Step {
    s.build(&[(CHEST, "minecraft:chest[facing=south]")])?;
    let lines = ["[Private]", "", s.third.name.as_str(), ""];
    let at = s.owner.write_sign(s, CHEST, Face::South, lines)?;
    s.eq("stands", s.kind(at)?, "oak_wall_sign".to_owned());
    if s.kind(at)? != "oak_wall_sign" {
        return Ok(());
    }
    let got = s.lines(at, true)?;
    let expected = [
        "[Private]",
        s.owner.name.as_str(),
        s.third.name.as_str(),
        "",
    ];
    s.eq(
        "the author becomes the owner",
        got,
        expected.map(str::to_owned),
    );
    s.eq("is saved", s.header(at)?, "PRIVATE".to_owned());
    s.yes(
        "the owner opens",
        s.owner.opens(s, CHEST, Face::Up)?.is_some(),
    );
    s.yes(
        "the second user opens",
        s.third.opens(s, CHEST, Face::Up)?.is_some(),
    );
    s.no(
        "strangers do not",
        s.other.opens(s, CHEST, Face::Up)?.is_some(),
    );

    // Somebody else's name does not make them the owner.
    s.build(&[((3, 0, 0), "minecraft:chest[facing=south]")])?;
    let lines = ["[Private]", s.third.name.as_str(), "", ""];
    let at = s.owner.write_sign(s, (3, 0, 0), Face::South, lines)?;
    if s.kind(at)? == "oak_wall_sign" {
        s.eq(
            "line two is the author",
            s.lines(at, true)?[1].clone(),
            s.owner.name.clone(),
        );
    } else {
        s.yes("a sign with a name stands", false);
    }
    Ok(())
}

pub fn more_users(s: &Stage) -> Step {
    s.build(&[(CHEST, "minecraft:chest[facing=south]")])?;
    let lines = ["[More Users]", s.third.name.as_str(), "", ""];
    let at = s.owner.write_sign(s, CHEST, Face::South, lines)?;
    s.eq(
        "refused without a protection",
        s.kind(at)?,
        "air".to_owned(),
    );
    s.private_chest(CHEST, &[])?;
    let at = s.owner.write_sign(s, CHEST, Face::East, lines)?;
    s.eq("stands with one", s.kind(at)?, "oak_wall_sign".to_owned());
    s.yes(
        "and lets the user in",
        s.third.opens(s, CHEST, Face::Up)?.is_some(),
    );
    s.no("nobody else", s.other.opens(s, CHEST, Face::Up)?.is_some());
    Ok(())
}

pub fn second_private(s: &Stage) -> Step {
    s.private_chest(CHEST, &[])?;
    let at = s
        .owner
        .write_sign(s, CHEST, Face::East, ["[Private]", "", "", ""])?;
    s.eq("is refused", s.kind(at)?, "air".to_owned());
    s.eq(
        "the first stays",
        s.kind(FRONT)?,
        "oak_wall_sign".to_owned(),
    );
    Ok(())
}

pub fn foreign(s: &Stage) -> Step {
    s.private_chest(CHEST, &[])?;
    for header in ["[More Users]", "[Private]"] {
        let lines = [header, s.other.name.as_str(), "", ""];
        let at = s.other.write_sign(s, CHEST, Face::East, lines)?;
        s.eq(
            &format!("a stranger's {header} is refused"),
            s.kind(at)?,
            "air".to_owned(),
        );
        s.no(
            &format!("{header} lets nobody in"),
            s.other.opens(s, CHEST, Face::Up)?.is_some(),
        );
        s.build(&[(at, "minecraft:air")])?;
    }
    // A sign that stood there before the chest was protected.
    s.build(&[((0, 1, 0), "minecraft:oak_sign")])?;
    s.other.click(s, (0, 1, 0), Face::South)?;
    s.other.edit(
        s,
        (0, 1, 0),
        true,
        ["[More Users]", s.other.name.as_str(), "", ""],
    )?;
    s.no(
        "an old sign lets nobody in",
        s.other.opens(s, CHEST, Face::Up)?.is_some(),
    );
    Ok(())
}

pub fn edit(s: &Stage) -> Step {
    s.private_chest(CHEST, &[])?;
    let owner = s.owner.name.as_str();
    let third = s.third.name.as_str();
    let text = |lines: [&str; 4]| lines.map(str::to_owned);
    let before = text(["[Private]", owner, "", ""]);

    s.other.click(s, FRONT, Face::South)?;
    s.no("no editor for strangers", s.other.took_editor());
    s.other.edit(
        s,
        FRONT,
        true,
        ["[Private]", owner, s.other.name.as_str(), ""],
    )?;
    s.eq(
        "strangers change nothing",
        s.lines(FRONT, true)?,
        before.clone(),
    );

    s.owner.click(s, FRONT, Face::South)?;
    s.yes("an editor for the owner", s.owner.took_editor());
    s.owner
        .edit(s, FRONT, true, ["[Private]", owner, third, ""])?;
    s.eq(
        "the owner adds a user",
        s.lines(FRONT, true)?,
        text(["[Private]", owner, third, ""]),
    );
    s.yes("who gets in", s.third.opens(s, CHEST, Face::Up)?.is_some());

    s.owner.click(s, FRONT, Face::South)?;
    s.owner.edit(s, FRONT, true, ["Hello", owner, third, ""])?;
    s.eq(
        "the header stays",
        s.lines(FRONT, true)?[0].clone(),
        "[Private]".to_owned(),
    );
    s.owner.click(s, FRONT, Face::South)?;
    s.owner.edit(s, FRONT, true, ["[Private]", third, "", ""])?;
    s.eq(
        "the owner stays the owner",
        s.lines(FRONT, true)?[1].clone(),
        owner.to_owned(),
    );

    s.other.grant(s, "lockblock.admin", true)?;
    s.other.click(s, FRONT, Face::South)?;
    s.yes("an editor for the admin", s.other.took_editor());
    s.other.edit(s, FRONT, true, ["[Private]", third, "", ""])?;
    s.eq(
        "who changes the owner",
        s.lines(FRONT, true)?[1].clone(),
        third.to_owned(),
    );
    s.yes(
        "the new owner gets in",
        s.third.opens(s, CHEST, Face::Up)?.is_some(),
    );
    s.no(
        "the old one does not",
        s.owner.opens(s, CHEST, Face::Up)?.is_some(),
    );
    Ok(())
}
