//! Finds the protection a block belongs to.
//!
//! Nothing is stored: the signs in the world are the only record of a protection. A search
//! reads the few blocks around the one it starts from.

use crate::pos::{Dir, Pos};
use crate::sign::{Entry, Kind, Profile, Sign};
use crate::states::{Class, Info};

/// How far connected containers are followed in each direction.
const MAX_ROW: usize = 10;

/// The blocks a search reads.
pub trait Blocks {
    /// The facts of the block at a position; [`Info::NONE`] where no chunk is loaded.
    fn info(&self, pos: Pos) -> Info;
    /// The protection sign at a position.
    fn sign(&self, pos: Pos) -> Option<Sign>;
}

/// How far a search goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Search {
    /// Protected blocks, their signs and the blocks that hold them.
    All,
    /// Protected blocks only.
    Main,
}

/// A protected container, door or attachable with its signs.
#[derive(Clone, Debug)]
pub struct Protection {
    /// What is protected.
    pub class: Class,
    /// The protected blocks: a container's halves, the halves of a door, an attachable.
    pub blocks: Vec<Pos>,
    /// Its signs; at least one.
    pub signs: Vec<Sign>,
}

impl Protection {
    /// The owner's line: the first name of the `[Private]` sign.
    pub fn owner(&self) -> Option<&Entry> {
        self.signs.iter().find_map(Sign::owner)
    }

    /// The owner's name for messages.
    pub fn owner_name(&self) -> &str {
        self.owner().map_or("?", |o| o.text.as_str())
    }

    /// Every line of every sign.
    pub fn profiles(&self) -> impl Iterator<Item = &Profile> {
        self.signs
            .iter()
            .flat_map(|s| s.entries.iter().map(|e| &e.profile))
    }

    /// Whether hoppers and redstone may use it.
    pub fn lets_redstone(&self) -> bool {
        self.lets(|p| matches!(p, Profile::Redstone | Profile::Everyone))
    }

    /// Whether copper golems may use it.
    pub fn lets_golems(&self) -> bool {
        self.lets(|p| matches!(p, Profile::Golem | Profile::Everyone))
    }

    /// Whether everybody may use it.
    pub fn lets_everyone(&self) -> bool {
        self.lets(|p| matches!(p, Profile::Everyone))
    }

    /// A protection without a `[Private]` sign is broken and keeps nobody out.
    fn lets(&self, f: impl Fn(&Profile) -> bool) -> bool {
        self.owner().is_none() || self.profiles().any(f)
    }

    /// The seconds after which it closes itself, from a `[Timer:X]` line.
    pub fn timer(&self) -> Option<u8> {
        self.profiles().find_map(|p| match p {
            Profile::Timer(seconds) => Some(*seconds),
            _ => None,
        })
    }

    /// The main sign.
    pub fn main_sign(&self) -> Option<&Sign> {
        self.signs.iter().find(|s| s.kind == Kind::Private)
    }
}

/// The search over some blocks.
#[derive(Clone, Copy, Debug)]
pub struct Finder<'a, B> {
    /// The blocks.
    pub blocks: &'a B,
    /// Whether one sign protects all containers of the same type next to each other.
    pub connect: bool,
}

/// The parts of a protectable block.
struct Parts {
    /// The blocks themselves.
    blocks: Vec<Pos>,
    /// The blocks a sign can hang on.
    hold_signs: Vec<Pos>,
}

impl<B: Blocks> Finder<'_, B> {
    /// The protection of a block.
    pub fn find(&self, pos: Pos, search: Search) -> Option<Protection> {
        let info = self.blocks.info(pos);
        if info.protectable() {
            return self.at_protectable(pos, info);
        }
        if search == Search::Main {
            return None;
        }
        if info.class() == Class::Sign {
            // Reading the sign first rules out all the signs that protect nothing.
            self.blocks.sign(pos)?;
            let holder = pos.step(info.support()?);
            return self
                .candidates(holder)
                .filter_map(|(at, info)| self.at_protectable(at, info))
                .find(|p| p.signs.iter().any(|s| s.pos == pos));
        }
        self.held_by(pos)
            .find_map(|(at, info)| self.at_protectable(at, info))
    }

    /// The protection a sign belongs to or would join, whatever is written on it.
    pub fn for_new_sign(&self, sign: Pos) -> Option<Protection> {
        self.for_sign_on(sign.step(self.sign_support(sign)?))
    }

    /// The protection a new sign on `holder` would join. Every protection that would count the
    /// sign is looked at, so nobody gets into one from a block next to it.
    pub fn for_sign_on(&self, holder: Pos) -> Option<Protection> {
        self.candidates(holder)
            .find_map(|(at, info)| self.at_protectable(at, info))
    }

    /// The protectable block a sign at `sign` would protect.
    pub fn protectable_for_sign(&self, sign: Pos) -> Option<(Pos, Info)> {
        self.protectable(sign.step(self.sign_support(sign)?))
    }

    /// The protectable block a sign on `holder` would protect: the block itself, or a door or
    /// attachable it holds.
    pub fn protectable(&self, holder: Pos) -> Option<(Pos, Info)> {
        self.candidates(holder).next()
    }

    fn sign_support(&self, sign: Pos) -> Option<Dir> {
        let info = self.blocks.info(sign);
        (info.class() == Class::Sign)
            .then(|| info.support())
            .flatten()
    }

    /// The protectable blocks a sign on `holder` belongs to: the block itself first, then the
    /// doors and attachables it holds.
    fn candidates(&self, holder: Pos) -> impl Iterator<Item = (Pos, Info)> {
        let info = self.blocks.info(holder);
        info.protectable()
            .then_some((holder, info))
            .into_iter()
            .chain(self.held_by(holder))
    }

    /// The doors and attachables around a block that would lose their hold, or a sign, with it.
    fn held_by(&self, holder: Pos) -> impl Iterator<Item = (Pos, Info)> {
        Dir::ALL.into_iter().filter_map(move |dir| {
            let at = holder.step(dir);
            let info = self.blocks.info(at);
            let held = match info.class() {
                Class::Attachable => info.support() == Some(dir.opposite()),
                Class::Door => self.door(at, info).hold_signs.contains(&holder),
                _ => false,
            };
            held.then_some((at, info))
        })
    }

    fn at_protectable(&self, pos: Pos, info: Info) -> Option<Protection> {
        let parts = match info.class() {
            Class::Container => {
                let blocks = self.container(pos, info);
                Parts {
                    hold_signs: blocks.clone(),
                    blocks,
                }
            }
            Class::Door => self.door(pos, info),
            Class::Attachable => Parts {
                blocks: vec![pos],
                hold_signs: std::iter::once(pos)
                    .chain(info.support().map(|d| pos.step(d)))
                    .collect(),
            },
            Class::None | Class::Sign => return None,
        };
        let mut signs = Vec::new();
        for &holder in &parts.hold_signs {
            for dir in Dir::SIGN_FACES {
                let at = holder.step(dir);
                let sign = self.blocks.info(at);
                if sign.class() == Class::Sign && sign.support() == Some(dir.opposite()) {
                    signs.extend(self.blocks.sign(at));
                }
            }
        }
        (!signs.is_empty()).then_some(Protection {
            class: info.class(),
            blocks: parts.blocks,
            signs,
        })
    }

    /// The blocks that share a container's protection.
    pub fn container(&self, pos: Pos, info: Info) -> Vec<Pos> {
        let mut blocks = vec![pos];
        let other = info
            .pair()
            .map(|d| pos.step(d))
            .filter(|&p| self.blocks.info(p).same_type(info));
        if !self.connect {
            blocks.extend(other);
            return blocks;
        }
        self.column(pos, info, &mut blocks);
        for dir in Dir::HORIZONTAL {
            self.row(pos, dir, info, &mut blocks);
        }
        if let (Some(other), Some(pair)) = (other, info.pair()) {
            let side = pair.clockwise();
            self.row(other, side, info, &mut blocks);
            self.row(other, side.opposite(), info, &mut blocks);
        }
        blocks
    }

    fn row(&self, from: Pos, dir: Dir, info: Info, blocks: &mut Vec<Pos>) {
        let mut at = from;
        for _ in 0..MAX_ROW {
            at = at.step(dir);
            if !self.blocks.info(at).same_type(info) {
                return;
            }
            blocks.push(at);
            self.column(at, info, blocks);
        }
    }

    fn column(&self, from: Pos, info: Info, blocks: &mut Vec<Pos>) {
        for dir in [Dir::Up, Dir::Down] {
            let mut at = from;
            for _ in 0..MAX_ROW {
                at = at.step(dir);
                if !self.blocks.info(at).same_type(info) {
                    break;
                }
                blocks.push(at);
            }
        }
    }

    /// The (double) door of a door block. The blocks are the lower halves first.
    fn door(&self, pos: Pos, info: Info) -> Parts {
        let lower = if info.upper() {
            pos.step(Dir::Down)
        } else {
            pos
        };
        let mut parts = Parts {
            blocks: Vec::with_capacity(4),
            hold_signs: Vec::with_capacity(12),
        };
        let is_part = |at: Pos, upper: bool| {
            let other = self.blocks.info(at);
            other.same_type(info) && other.upper() == upper
        };
        let pair = info.pair().map(|dir| (dir, lower.step(dir))).filter(|p| {
            let other = self.blocks.info(p.1);
            other.same_type(info)
                && !other.upper()
                && other.facing() == info.facing()
                && other.hinge_right() != info.hinge_right()
        });
        let doors = [Some(lower), pair.map(|p| p.1)];
        for upper in [false, true] {
            for door in doors.into_iter().flatten() {
                let at = if upper { door.step(Dir::Up) } else { door };
                if !is_part(at, upper) {
                    continue;
                }
                parts.blocks.push(at);
                parts.hold_signs.push(at);
                parts
                    .hold_signs
                    .push(at.step(if upper { Dir::Up } else { Dir::Down }));
                // The blocks left and right of the door, but not its other half.
                if let Some(to_pair) = info.pair() {
                    let sides = match pair {
                        Some(_) if door == lower => [Some(to_pair.opposite()), None],
                        Some(_) => [Some(to_pair), None],
                        None => [Some(to_pair), Some(to_pair.opposite())],
                    };
                    parts
                        .hold_signs
                        .extend(sides.into_iter().flatten().map(|d| at.step(d)));
                }
            }
        }
        parts
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::sign::tests::{plain_sign, tags};
    use crate::states::tests::info;

    /// A world of a few blocks.
    #[derive(Default)]
    pub struct World {
        blocks: HashMap<Pos, Info>,
        signs: HashMap<Pos, [&'static str; 4]>,
    }

    impl Blocks for World {
        fn info(&self, pos: Pos) -> Info {
            self.blocks.get(&pos).copied().unwrap_or(Info::NONE)
        }

        fn sign(&self, pos: Pos) -> Option<Sign> {
            let lines = self.signs.get(&pos)?;
            Sign::parse(&tags(), pos, &plain_sign(*lines, [""; 4]))
        }
    }

    impl World {
        fn put(&mut self, at: (i32, i32, i32), class: Class, ty: usize, state: &str) {
            self.blocks
                .insert(Pos::new(at.0, at.1, at.2), info(class, ty, state));
        }

        fn chest(&mut self, at: (i32, i32, i32), kind: &str) {
            let state = format!("minecraft:chest[facing=north,type={kind}]");
            self.put(at, Class::Container, 1, &state);
        }

        fn door(&mut self, at: (i32, i32, i32), hinge: &str) {
            for (dy, half) in [(0, "lower"), (1, "upper")] {
                let state = format!(
                    "minecraft:oak_door[facing=north,half={half},hinge={hinge},open=false]"
                );
                self.put((at.0, at.1 + dy, at.2), Class::Door, 2, &state);
            }
        }

        fn wall_sign(&mut self, at: (i32, i32, i32), facing: &str, lines: [&'static str; 4]) {
            let state = format!("minecraft:oak_wall_sign[facing={facing}]");
            self.put(at, Class::Sign, 9, &state);
            self.signs.insert(Pos::new(at.0, at.1, at.2), lines);
        }

        fn find(&self, at: (i32, i32, i32)) -> Option<Protection> {
            self.search(at, Search::All, false)
        }

        fn search(&self, at: (i32, i32, i32), search: Search, connect: bool) -> Option<Protection> {
            Finder {
                blocks: self,
                connect,
            }
            .find(Pos::new(at.0, at.1, at.2), search)
        }
    }

    const ALEX: [&str; 4] = ["[Private]", "Alex", "", ""];

    #[test]
    fn a_sign_protects_both_halves_of_a_chest() {
        let mut w = World::default();
        // Facing north, the left half's partner is to the east.
        w.chest((0, 0, 0), "left");
        w.chest((1, 0, 0), "right");
        w.chest((2, 0, 0), "single");
        w.wall_sign((0, 0, -1), "north", ALEX);
        for at in [(0, 0, 0), (1, 0, 0), (0, 0, -1)] {
            let p = w.find(at).unwrap();
            assert_eq!(p.owner_name(), "Alex");
            assert_eq!(p.blocks.len(), 2);
        }
        assert!(w.find((2, 0, 0)).is_none());
        assert!(w.search((0, 0, -1), Search::Main, false).is_none());
    }

    #[test]
    fn signs_count_only_where_they_hang() {
        let mut w = World::default();
        w.chest((0, 0, 0), "single");
        // Next to the chest, but attached to the block behind it.
        w.wall_sign((0, 0, -1), "south", ALEX);
        assert!(w.find((0, 0, 0)).is_none());
        assert!(w.find((0, 0, -1)).is_none());
        // A standing sign on top.
        w.put((0, 1, 0), Class::Sign, 8, "minecraft:oak_sign[rotation=0]");
        w.signs.insert(Pos::new(0, 1, 0), ALEX);
        assert!(w.find((0, 0, 0)).is_some());
        // An ordinary sign protects nothing.
        w.signs.insert(Pos::new(0, 1, 0), ["Shop", "", "", ""]);
        assert!(w.find((0, 0, 0)).is_none());
    }

    #[test]
    fn connected_containers_share_a_sign() {
        let mut w = World::default();
        for x in 0..4 {
            w.chest((x, 0, 0), "single");
        }
        w.chest((3, 1, 0), "single");
        w.chest((6, 0, 0), "single");
        w.wall_sign((0, 0, -1), "north", ALEX);
        assert!(
            w.search((3, 1, 0), Search::Main, true).is_none(),
            "around a corner"
        );
        assert_eq!(
            w.search((3, 0, 0), Search::Main, true)
                .unwrap()
                .blocks
                .len(),
            5
        );
        assert!(w.search((6, 0, 0), Search::Main, true).is_none());
        assert!(w.search((3, 0, 0), Search::Main, false).is_none());
    }

    #[test]
    fn a_double_door_is_one_protection() {
        let mut w = World::default();
        w.door((0, 0, 0), "left");
        w.door((1, 0, 0), "right");
        // The sign hangs on the block above the left door.
        w.wall_sign((0, 2, -1), "north", ALEX);
        for at in [
            (0, 0, 0),
            (0, 1, 0),
            (1, 0, 0),
            (1, 1, 0),
            (0, 2, 0),
            (1, 2, 0),
            (0, -1, 0),
            (1, -1, 0),
            (-1, 0, 0),
            (2, 1, 0),
            (0, 2, -1),
        ] {
            let p = w.find(at).unwrap_or_else(|| panic!("{at:?} is protected"));
            assert_eq!(p.blocks.len(), 4, "{at:?}");
            assert_eq!(p.blocks[0].y, 0);
        }
        for free in [(0, 0, 1), (0, 0, -1), (-2, 0, 0), (0, 3, 0)] {
            assert!(w.find(free).is_none(), "{free:?}");
        }
    }

    #[test]
    fn doors_with_the_same_hinge_are_two_doors() {
        let mut w = World::default();
        w.door((0, 0, 0), "left");
        w.door((1, 0, 0), "left");
        w.wall_sign((0, 1, -1), "north", ALEX);
        assert_eq!(w.find((0, 0, 0)).unwrap().blocks.len(), 2);
        // The first door is the block beside the second one, so its sign counts there too.
        assert_eq!(w.find((1, 0, 0)).unwrap().blocks.len(), 2);
    }

    #[test]
    fn nobody_joins_a_protection_from_a_block_beside_it() {
        let mut w = World::default();
        w.door((0, 0, 0), "left");
        // Alex's sign hangs above the door, where the block beside the door does not see it.
        w.wall_sign((0, 2, -1), "north", ALEX);
        // Somebody puts another kind of door beside it and a sign on that door.
        for (y, half) in [(0, "lower"), (1, "upper")] {
            let state =
                format!("minecraft:birch_door[facing=north,half={half},hinge=left,open=false]");
            w.put((1, y, 0), Class::Door, 5, &state);
        }
        assert!(w.find((1, 0, 0)).is_none());
        w.wall_sign((1, 0, -1), "north", ["", "", "", ""]);
        let finder = Finder {
            blocks: &w,
            connect: false,
        };
        let joined = finder.for_new_sign(Pos::new(1, 0, -1)).unwrap();
        assert_eq!(joined.owner_name(), "Alex");
    }

    #[test]
    fn an_unprotected_door_hides_no_other_one() {
        let mut w = World::default();
        // The block at (0, -1, 0) carries a protected door and stands beside a free one.
        w.door((0, 0, 0), "left");
        w.door((1, -1, 0), "left");
        w.wall_sign((0, 1, -1), "north", ALEX);
        assert!(w.find((0, -1, 0)).is_some());
    }

    #[test]
    fn gates_and_trapdoors_share_signs_with_their_support() {
        let mut w = World::default();
        w.put(
            (0, 1, 0),
            Class::Attachable,
            3,
            "minecraft:oak_fence_gate[facing=north,in_wall=false,open=false]",
        );
        w.wall_sign((0, 0, -1), "north", ALEX);
        assert!(w.find((0, 1, 0)).is_some());
        assert!(w.find((0, 0, 0)).is_some(), "the block below the gate");
        assert!(w.find((0, 2, 0)).is_none());
        let finder = Finder {
            blocks: &w,
            connect: false,
        };
        assert_eq!(
            finder.protectable_for_sign(Pos::new(0, 0, -1)).unwrap().0,
            Pos::new(0, 1, 0)
        );
        assert!(finder.for_new_sign(Pos::new(0, 0, -1)).is_some());
    }

    #[test]
    fn tags_let_machines_in() {
        let mut w = World::default();
        w.chest((0, 0, 0), "single");
        w.wall_sign(
            (0, 0, -1),
            "north",
            ["[Private]", "Alex", "[Golem]", "[Timer:4]"],
        );
        let p = w.find((0, 0, 0)).unwrap();
        assert!(p.lets_golems() && !p.lets_redstone() && !p.lets_everyone());
        assert_eq!(p.timer(), Some(4));
        w.wall_sign((0, 0, 1), "south", ["[More Users]", "[Redstone]", "", ""]);
        assert!(w.find((0, 0, 0)).unwrap().lets_redstone());
        // Without the main sign nobody is kept out.
        w.blocks.remove(&Pos::new(0, 0, -1));
        let p = w.find((0, 0, 0)).unwrap();
        assert!(p.lets_everyone() && p.owner().is_none());
        assert_eq!(p.owner_name(), "?");
    }
}
