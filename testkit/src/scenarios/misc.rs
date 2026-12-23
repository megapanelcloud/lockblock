//! Commands, placeholders and the events for other plugins.

use crate::packets::Face;
use crate::stage::{P, Stage};
use crate::{Step, lock};

const CHEST: P = (0, 0, 0);
const FRONT: P = (0, 0, 1);

pub fn set(s: &Stage) -> Step {
    s.private_chest(CHEST, &[])?;
    for player in [&s.owner, &s.other] {
        player.stand(s, (0.5, 0.0, 3.5), FRONT)?;
    }
    let third = s.third.name.as_str();
    s.yes(
        "the owner may",
        s.owner.runs(&format!("lockblock set 3 {third}"))?,
    );
    s.wait(2)?;
    s.eq(
        "writes the line",
        s.lines(FRONT, true)?[2].clone(),
        third.to_owned(),
    );
    s.yes(
        "the user gets in",
        s.third.opens(s, CHEST, Face::Up)?.is_some(),
    );
    s.other
        .command(&format!("lockblock set 4 {}", s.other.name))?;
    s.wait(2)?;
    s.eq(
        "strangers may not",
        s.lines(FRONT, true)?[3].clone(),
        String::new(),
    );
    s.owner.command("lockblock set 1 Hello")?;
    s.wait(2)?;
    s.eq(
        "line 1 is not for sale",
        s.lines(FRONT, true)?[0].clone(),
        "[Private]".to_owned(),
    );
    s.owner.types(s, "lb set 4 [Everyone]")?;
    s.eq(
        "/lb typed in chat works",
        s.lines(FRONT, true)?[3].clone(),
        "[Everyone]".to_owned(),
    );
    s.owner.grant(s, "lockblock.edit", false)?;
    s.owner.command("lockblock set 3 Nobody")?;
    s.wait(2)?;
    s.eq(
        "not without lockblock.edit",
        s.lines(FRONT, true)?[2].clone(),
        third.to_owned(),
    );
    s.owner.grant(s, "lockblock.edit", true)?;
    s.owner
        .command(&format!("lockblock set 3 [{}]", "a".repeat(200)))?;
    s.wait(2)?;
    s.eq(
        "no endless lines",
        s.lines(FRONT, true)?[2].clone(),
        third.to_owned(),
    );
    Ok(())
}

pub fn info_reload(s: &Stage) -> Step {
    s.private_chest(CHEST, &[])?;
    s.other.stand(s, (0.5, 0.0, 3.5), FRONT)?;
    s.yes("/lockblock", s.other.runs("lockblock")?);
    s.yes("/lockblock info", s.other.runs("lockblock info")?);
    s.yes("/lb info", s.other.runs("lb info")?);
    s.no(
        "reload is not for everyone",
        s.other.runs("lockblock reload")?,
    );
    s.other.grant(s, "lockblock.reload", true)?;
    s.yes(
        "reload with its permission",
        s.other.runs("lockblock reload")?,
    );
    s.yes("reload from the console", s.console("lockblock reload")?);
    s.wait(5)?;
    s.eq(
        "protections hold after a reload",
        s.other.opens(s, CHEST, Face::Up)?,
        None,
    );
    Ok(())
}

pub fn placeholders(s: &Stage) -> Step {
    let value =
        |player: &crate::actor::Actor, name: &str| player.resolve(&format!("%lockblock_{name}%"));
    let version = value(&s.owner, "version")?;
    s.check(
        "version",
        version.starts_with(|c: char| c.is_ascii_digit()),
        "a version",
        &version,
    );
    s.eq("can_protect", value(&s.owner, "can_protect")?, "yes".into());
    s.owner.grant(s, "lockblock.protect", false)?;
    s.eq(
        "can_protect without permission",
        value(&s.owner, "can_protect")?,
        "no".into(),
    );
    for (name, node) in [
        ("can_bypass", "lockblock.bypass"),
        ("is_admin", "lockblock.admin"),
    ] {
        s.eq(name, value(&s.third, name)?, "no".into());
        s.third.grant(s, node, true)?;
        s.eq(
            &format!("{name} with permission"),
            value(&s.third, name)?,
            "yes".into(),
        );
    }
    s.eq(
        "unknown ones stay",
        value(&s.owner, "no_such_thing")?,
        "%lockblock_no_such_thing%".into(),
    );

    s.private_chest(CHEST, &[])?;
    s.other.opens(s, CHEST, Face::Up)?;
    s.eq(
        "last_owner",
        value(&s.other, "last_owner")?,
        s.owner.name.clone(),
    );
    s.eq(
        "last_type",
        value(&s.other, "last_type")?,
        "container".into(),
    );
    s.eq(
        "last_access of a stranger",
        value(&s.other, "last_access")?,
        "denied".into(),
    );
    let at = s.at(CHEST);
    s.eq(
        "last_location",
        value(&s.other, "last_location")?,
        format!("{} {} {}", at.x, at.y, at.z),
    );
    s.owner.opens(s, CHEST, Face::Up)?;
    s.eq(
        "last_access of the owner",
        value(&s.owner, "last_access")?,
        "owner".into(),
    );

    let created = |player| value(player, "created").map(|n| n.parse::<u32>().ok());
    let before = created(&s.other)?;
    s.build(&[((3, 0, 0), "minecraft:chest[facing=south]")])?;
    s.other.hold("minecraft:oak_sign", 1)?;
    s.other.click(s, (3, 0, 0), Face::South)?;
    s.eq("created counts", created(&s.other)?, before.map(|n| n + 1));
    Ok(())
}

pub fn protect_event(s: &Stage) -> Step {
    s.build(&[(CHEST, "minecraft:chest[facing=south]")])?;
    lock(&s.shared.vetoes).push(s.owner.id.to_u128());
    s.owner.hold("minecraft:oak_sign", 1)?;
    s.owner.click(s, CHEST, Face::South)?;
    s.eq("a veto stops the click", s.kind(FRONT)?, "air".to_owned());
    s.eq("and the sign stays in hand", s.owner.held()?, 1);
    let at = s
        .owner
        .write_sign(s, CHEST, Face::South, ["[Private]", "", "", ""])?;
    let header = if s.kind(at)? == "air" {
        "none".to_owned()
    } else {
        s.header(at)?
    };
    s.eq("a veto stops a written sign", header, "none".to_owned());
    lock(&s.shared.vetoes).retain(|id| *id != s.owner.id.to_u128());

    s.build(&[(FRONT, "minecraft:air")])?;
    s.owner.hold("minecraft:oak_sign", 1)?;
    s.owner.click(s, CHEST, Face::South)?;
    s.eq(
        "without a veto it protects",
        s.kind(FRONT)?,
        "oak_wall_sign".to_owned(),
    );
    let me = crate::actor::hyphenated(s.owner.id);
    let seen = lock(&s.shared.protects)
        .iter()
        .rev()
        .find(|seen| seen.payload.starts_with(&me))
        .map(|seen| seen.payload.clone());
    let at = s.at(CHEST);
    let start = format!("{me} {} {} {} ", at.x, at.y, at.z);
    let got = seen.unwrap_or_else(|| "no event".to_owned());
    s.check(
        "the payload names player and block",
        got.starts_with(&start),
        &start,
        &got,
    );
    Ok(())
}

pub fn check_event(s: &Stage) -> Step {
    s.private_chest(CHEST, &[])?;
    s.build(&[((3, 0, 0), "minecraft:chest[facing=south]")])?;
    s.yes(
        "a stranger is refused",
        s.check_event(Some(s.other.id), CHEST)?,
    );
    s.no("the owner is not", s.check_event(Some(s.owner.id), CHEST)?);
    s.yes("the block is protected", s.check_event(None, CHEST)?);
    s.no("a free block is not", s.check_event(None, (3, 0, 0))?);
    s.yes("nonsense is refused", s.ask(b"nonsense")?);
    s.yes("an unknown world too", s.ask(b"- 0 0 0 no:such_world")?);
    s.no(
        "and open to all",
        s.check_event(Some(s.other.id), (3, 0, 0))?,
    );
    Ok(())
}
