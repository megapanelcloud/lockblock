//! Chests and their relatives: signs by one click, who may open, break and extend them.

use crate::Step;
use crate::packets::Face;
use crate::stage::{Entry, P, Stage};

const CHEST: P = (0, 0, 0);
const FRONT: P = (0, 0, 1);
const AIR: &str = "air";

/// Every kind of container with a menu: strangers are kept out, the owner is not.
pub fn kinds(s: &Stage) -> Step {
    let kinds = [
        "chest",
        "trapped_chest",
        "copper_chest",
        "barrel",
        "furnace",
        "blast_furnace",
        "smoker",
        "dispenser",
        "dropper",
        "hopper",
        "crafter",
        "crafting_table",
        "enchanting_table",
        "shulker_box",
        "red_shulker_box",
        "beacon",
        "anvil",
    ];
    let mut x = 0;
    for kind in kinds {
        let at = (x, 0, 0);
        s.build(&[(at, &format!("minecraft:{kind}"))])?;
        s.private((x, 0, 1), "south", &[])?;
        for player in [&s.other, &s.owner] {
            player.stand(s, (f64::from(x) + 0.5, 0.0, 3.5), at)?;
        }
        // On the top: the sign covers the front.
        s.eq(
            &format!("{kind} is closed to strangers"),
            s.other.opens(s, at, Face::Up)?,
            None,
        );
        s.yes(
            &format!("{kind} opens for the owner"),
            s.owner.opens(s, at, Face::Up)?.is_some(),
        );
        x += 2;
    }
    Ok(())
}

pub fn auto_sign(s: &Stage) -> Step {
    s.build(&[(CHEST, "minecraft:chest[facing=south]")])?;
    s.owner.hold("minecraft:oak_sign", 2)?;
    s.eq(
        "the click opens no menu",
        s.owner.opens(s, CHEST, Face::South)?,
        None,
    );
    s.eq(
        "sign",
        s.state(FRONT)?,
        "minecraft:oak_wall_sign[facing=south,waterlogged=false]".into(),
    );
    if s.kind(FRONT)? != "oak_wall_sign" {
        return Ok(());
    }
    let expected = ["[Private]", s.owner.name.as_str(), "", ""].map(str::to_owned);
    s.eq("lines", s.lines(FRONT, true)?, expected);
    s.eq("one sign is used up", s.owner.held()?, 1);
    let saved = s.saved(FRONT)?;
    s.eq("header is saved", s.header(FRONT)?, "PRIVATE".to_owned());
    let profile = saved
        .get("blocklocker:profile_1")
        .and_then(|p| p.as_compound())
        .cloned()
        .unwrap_or_default();
    s.eq(
        "name is saved",
        profile
            .get("blocklocker:n")
            .and_then(|n| n.as_str())
            .map(str::to_owned),
        Some(s.owner.name.clone()),
    );
    let Entry::Player(_, id) = s.owner.entry() else {
        return Ok(());
    };
    let halves =
        soulshale_plugin::nbt::Nbt::LongArray(vec![id.hi.cast_signed(), id.lo.cast_signed()]);
    s.eq(
        "uuid is saved",
        profile.get("blocklocker:u").cloned(),
        Some(halves),
    );

    s.owner.click(s, CHEST, Face::East)?;
    let more = (1, 0, 0);
    s.eq("second sign", s.kind(more)?, "oak_wall_sign".to_owned());
    if s.kind(more)? == "oak_wall_sign" {
        let lines = s.lines(more, true)?;
        s.eq(
            "second sign's header",
            lines[0].clone(),
            "[More Users]".to_owned(),
        );
        s.eq(
            "second sign's line",
            lines[1].clone(),
            "[Redstone]".to_owned(),
        );
        s.eq(
            "second sign is saved",
            s.header(more)?,
            "MORE_USERS".to_owned(),
        );
        s.eq("both signs are used up", s.owner.held()?, 0);
    }
    s.owner.empty_hand()?;
    s.eq(
        "strangers are kept out",
        s.other.opens(s, CHEST, Face::Up)?,
        None,
    );
    s.yes(
        "the owner gets in",
        s.owner.opens(s, CHEST, Face::Up)?.is_some(),
    );
    Ok(())
}

pub fn auto_sign_top(s: &Stage) -> Step {
    s.build(&[(CHEST, "minecraft:barrel[facing=south]")])?;
    s.owner.hold("minecraft:spruce_sign", 1)?;
    s.owner.click(s, CHEST, Face::Up)?;
    s.eq(
        "a standing sign on top",
        s.kind((0, 1, 0))?,
        "spruce_sign".to_owned(),
    );
    s.eq(
        "strangers are kept out",
        s.other.opens(s, CHEST, Face::South)?,
        None,
    );
    // The one face a sign cannot go on.
    s.build(&[((3, 2, 0), "minecraft:barrel[facing=south]")])?;
    s.owner.stand(s, (3.5, 0.0, 2.5), (3, 2, 0))?;
    s.owner.hold("minecraft:oak_sign", 1)?;
    s.owner.click(s, (3, 2, 0), Face::Down)?;
    s.eq("none below", s.kind((3, 1, 0))?, AIR.to_owned());
    Ok(())
}

pub fn auto_sign_water(s: &Stage) -> Step {
    s.fill((-1, 0, 0), (1, 0, 2), "minecraft:glass")?;
    s.build(&[
        (CHEST, "minecraft:chest[facing=south]"),
        (FRONT, "minecraft:water"),
    ])?;
    s.owner.hold("minecraft:oak_sign", 1)?;
    s.owner.click(s, CHEST, Face::South)?;
    s.eq("sign", s.kind(FRONT)?, "oak_wall_sign".to_owned());
    s.eq(
        "keeps the water",
        s.prop(FRONT, "waterlogged")?,
        "true".to_owned(),
    );
    Ok(())
}

pub fn no_permission(s: &Stage) -> Step {
    s.build(&[
        (CHEST, "minecraft:chest[facing=south]"),
        ((3, 0, 0), "minecraft:chest[facing=south]"),
    ])?;
    for (node, player) in [
        ("lockblock.protect", &s.owner),
        ("lockblock.protect.container", &s.other),
    ] {
        player.grant(s, node, false)?;
        player.hold("minecraft:oak_sign", 1)?;
        player.click(s, CHEST, Face::South)?;
        s.eq(
            &format!("without {node} no sign"),
            s.kind(FRONT)?,
            AIR.to_owned(),
        );
        s.eq(
            &format!("without {node} it stays in hand"),
            player.held()?,
            1,
        );
        player.empty_hand()?;
    }
    let at = s
        .owner
        .write_sign(s, (3, 0, 0), Face::South, ["[Private]", "", "", ""])?;
    s.yes(
        "a written sign protects nothing either",
        s.other.can_open(s, (3, 0, 0))?,
    );
    let header = if s.kind(at)? == AIR {
        "none".to_owned()
    } else {
        s.header(at)?
    };
    s.eq("and saves nothing", header, "none".to_owned());
    Ok(())
}

pub fn access(s: &Stage) -> Step {
    s.private_chest(CHEST, &[])?;
    s.eq(
        "owner",
        s.owner.opens(s, CHEST, Face::Up)?.as_deref(),
        Some("minecraft:generic_9x3"),
    );
    s.eq("stranger", s.other.opens(s, CHEST, Face::Up)?, None);
    s.third.grant(s, "lockblock.bypass", true)?;
    s.yes("bypass opens", s.third.opens(s, CHEST, Face::Up)?.is_some());
    s.third.smash(s, CHEST)?;
    s.eq("bypass does not break", s.kind(CHEST)?, "chest".to_owned());
    if s.kind(CHEST)? == "chest" {
        s.third.smash(s, FRONT)?;
        s.eq("nor the sign", s.kind(FRONT)?, "oak_wall_sign".to_owned());
    }
    s.other.grant(s, "lockblock.admin", true)?;
    s.other.smash(s, CHEST)?;
    s.eq("admin breaks", s.kind(CHEST)?, AIR.to_owned());
    Ok(())
}

pub fn tags(s: &Stage) -> Step {
    s.private_chest(CHEST, &[s.third.entry()])?;
    s.yes(
        "a second user",
        s.third.opens(s, CHEST, Face::Up)?.is_some(),
    );
    s.no("nobody else", s.other.opens(s, CHEST, Face::Up)?.is_some());

    s.private_chest(CHEST, &[Entry::Everyone])?;
    s.yes(
        "[Everyone] opens",
        s.other.opens(s, CHEST, Face::Up)?.is_some(),
    );
    s.other.smash(s, CHEST)?;
    s.eq(
        "[Everyone] does not break",
        s.kind(CHEST)?,
        "chest".to_owned(),
    );

    s.private_chest(CHEST, &[Entry::Group("Builders".into())])?;
    s.no(
        "[group] without the group",
        s.other.opens(s, CHEST, Face::Up)?.is_some(),
    );
    s.other.grant(s, "lockblock.group.builders", true)?;
    s.yes(
        "[group] by permission",
        s.other.opens(s, CHEST, Face::Up)?.is_some(),
    );

    s.private_chest(CHEST, &[Entry::Leader("Guild".into())])?;
    s.no(
        "+group+ for others",
        s.other.opens(s, CHEST, Face::Up)?.is_some(),
    );
    s.other.grant(s, "lockblock.leader.guild", true)?;
    s.yes(
        "+group+ by permission",
        s.other.opens(s, CHEST, Face::Up)?.is_some(),
    );

    // A scoreboard team is a group too.
    s.private_chest(CHEST, &[Entry::Group(format!("team{}", s.third.name))])?;
    s.no(
        "[team] without the team",
        s.third.opens(s, CHEST, Face::Up)?.is_some(),
    );
    s.console(&format!("team add team{}", s.third.name))?;
    s.console(&format!("team join team{0} {0}", s.third.name))?;
    s.yes(
        "[team] by scoreboard team",
        s.third.opens(s, CHEST, Face::Up)?.is_some(),
    );
    s.console(&format!("team remove team{}", s.third.name))?;
    Ok(())
}

pub fn double(s: &Stage) -> Step {
    let partner = (-1, 0, 0);
    s.build_quietly(&[
        (CHEST, "minecraft:chest[facing=south,type=left]"),
        (partner, "minecraft:chest[facing=south,type=right]"),
    ])?;
    s.private(FRONT, "south", &[])?;
    s.eq(
        "owner opens the other half",
        s.owner.opens(s, partner, Face::Up)?.as_deref(),
        Some("minecraft:generic_9x6"),
    );
    s.eq(
        "stranger does not",
        s.other.opens(s, partner, Face::Up)?,
        None,
    );
    s.other.smash(s, partner)?;
    s.eq("nor breaks it", s.kind(partner)?, "chest".to_owned());
    Ok(())
}

pub fn breaking(s: &Stage) -> Step {
    s.private_chest(CHEST, &[])?;
    s.sign(
        (1, 0, 0),
        "minecraft:oak_wall_sign[facing=east]",
        "MORE_USERS",
        &[Entry::Redstone],
    )?;
    s.other.smash(s, CHEST)?;
    s.eq(
        "strangers do not break the chest",
        s.kind(CHEST)?,
        "chest".to_owned(),
    );
    s.other.smash(s, FRONT)?;
    s.eq("nor its sign", s.kind(FRONT)?, "oak_wall_sign".to_owned());
    s.other.smash(s, (1, 0, 0))?;
    s.eq(
        "nor its second sign",
        s.kind((1, 0, 0))?,
        "oak_wall_sign".to_owned(),
    );
    if s.kind(CHEST)? != "chest" || s.kind(FRONT)? != "oak_wall_sign" {
        return Ok(());
    }
    s.owner.smash(s, FRONT)?;
    s.eq("the owner breaks the sign", s.kind(FRONT)?, AIR.to_owned());
    s.wait(2)?;
    s.eq(
        "the second sign breaks with it",
        s.kind((1, 0, 0))?,
        AIR.to_owned(),
    );
    s.yes(
        "the chest is free again",
        s.other.opens(s, CHEST, Face::Up)?.is_some(),
    );

    // In survival, at the speed of a hand.
    s.private_chest((3, 0, 0), &[])?;
    s.other.hold("minecraft:netherite_axe", 1)?;
    s.other.stand(s, (3.5, 0.0, 3.5), (3, 0, 0))?;
    s.other.dig(s, (3, 0, 0), 20)?;
    s.eq(
        "digging does not help",
        s.kind((3, 0, 0))?,
        "chest".to_owned(),
    );
    s.owner.hold("minecraft:netherite_axe", 1)?;
    s.owner.stand(s, (3.5, 0.0, 3.5), (3, 0, 0))?;
    s.owner.dig(s, (3, 0, 0), 20)?;
    s.eq("the owner digs it", s.kind((3, 0, 0))?, AIR.to_owned());
    Ok(())
}

pub fn place(s: &Stage) -> Step {
    s.private_chest(CHEST, &[])?;
    let beside = (1, 0, 0);
    s.other.hold("minecraft:chest", 2)?;
    s.other.click(s, (1, -1, 0), Face::Up)?;
    s.eq(
        "a stranger's chest does not join",
        s.kind(beside)?,
        AIR.to_owned(),
    );
    s.eq("and stays in hand", s.other.held()?, 2);
    s.other.click(s, (3, -1, 0), Face::Up)?;
    s.eq(
        "elsewhere it can be placed",
        s.kind((3, 0, 0))?,
        "chest".to_owned(),
    );
    s.build(&[(beside, "minecraft:air")])?;
    s.owner.hold("minecraft:chest", 1)?;
    s.owner.click(s, (1, -1, 0), Face::Up)?;
    s.eq(
        "the owner's chest joins",
        s.prop(beside, "type")?,
        "left".to_owned(),
    );
    Ok(())
}

pub fn lectern(s: &Stage) -> Step {
    let has_book = || s.prop(CHEST, "has_book");
    s.build(&[(CHEST, "minecraft:lectern[facing=south]")])?;
    s.private((1, 0, 0), "east", &[])?;
    s.other.hold("minecraft:writable_book", 1)?;
    s.other.click(s, CHEST, Face::South)?;
    s.eq(
        "a stranger's book is refused",
        has_book()?,
        "false".to_owned(),
    );
    s.other.empty_hand()?;
    s.build(&[(CHEST, "minecraft:lectern[facing=south]")])?;
    s.owner.hold("minecraft:writable_book", 1)?;
    s.owner.click(s, CHEST, Face::South)?;
    s.eq("the owner's is not", has_book()?, "true".to_owned());
    let menu = s.other.open(s, CHEST, Face::South)?;
    s.yes("strangers read", menu.is_some());
    if let Some(menu) = menu {
        s.other.press(s, &menu, 3)?;
        s.eq("but do not take the book", has_book()?, "true".to_owned());
        s.other.close(s, &menu)?;
    }
    if let Some(menu) = s.owner.open(s, CHEST, Face::South)? {
        s.owner.press(s, &menu, 3)?;
        s.eq("the owner takes it", has_book()?, "false".to_owned());
        s.owner.close(s, &menu)?;
    } else {
        s.yes("the owner reads", false);
    }
    Ok(())
}
