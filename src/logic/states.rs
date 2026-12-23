//! What the plugin has to know about block states, packed into four bytes each.
//!
//! The hot events (redstone, hoppers, explosions) only look a state up here: a state that has
//! nothing to do with a protection costs two array reads and no call to the server.

use crate::logic::pos::Dir;

/// What a block is for the plugin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Class {
    /// Nothing the plugin cares about.
    None = 0,
    /// A protectable container.
    Container = 1,
    /// A protectable door.
    Door = 2,
    /// A protectable block that hangs on another one (trapdoors, fence gates).
    Attachable = 3,
    /// A standing sign or wall sign.
    Sign = 4,
}

impl Class {
    /// The name placeholders and messages use.
    pub const fn name(self) -> &'static str {
        match self {
            Class::None => "none",
            Class::Container => "container",
            Class::Door => "door",
            Class::Attachable => "attachable",
            Class::Sign => "sign",
        }
    }
}

const NO_DIR: u32 = 7;
const PAIR: u32 = 3;
const SUPPORT: u32 = 6;
const FACING: u32 = 9;
const UPPER: u32 = 1 << 12;
const OPEN: u32 = 1 << 13;
const OPENABLE: u32 = 1 << 14;
const HINGE_RIGHT: u32 = 1 << 15;
const LECTERN: u32 = 1 << 16;
const HAS_BOOK: u32 = 1 << 17;
const POWERED: u32 = 1 << 18;
const CHAINED: u32 = 1 << 19;
const TYPE: u32 = 20;

/// The most block types one table can tell apart.
pub const MAX_TYPES: usize = 1 << (32 - TYPE);

/// The packed facts of one block state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Info(u32);

impl Info {
    /// A state the plugin does not care about.
    pub const NONE: Info = Info(0);

    /// The facts of a state from its properties. `None` when the block cannot be used as
    /// `class`: a door needs the properties of a door.
    pub fn new<'a>(
        class: Class,
        type_index: usize,
        block: &str,
        properties: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Option<Info> {
        let (mut facing, mut face, mut kind) = (None, None, None);
        let (mut half, mut hinge, mut open) = (None, None, None);
        let (mut gate, mut has_book, mut powered, mut chained) = (false, false, false, false);
        for (name, value) in properties {
            match name {
                "facing" => facing = Dir::from_name(value),
                "face" => face = Some(value),
                "type" => kind = Some(value),
                "half" => half = Some(value),
                "hinge" => hinge = Some(value),
                "open" => open = Some(value == "true"),
                "in_wall" => gate = true,
                "has_book" => has_book = value == "true",
                "powered" => powered = value == "true",
                // Shelves that redstone connects.
                "side_chain" => chained = value != "unconnected",
                _ => {}
            }
        }
        let mut bits = class as u32 | (u32::try_from(type_index).ok()? << TYPE);
        let mut pair = None;
        let mut support = None;
        match class {
            Class::None => return Some(Info::NONE),
            Class::Container => {
                // The other half of a double chest: "left" and "right" are seen from the chest.
                pair = match (kind, facing) {
                    (Some("left"), Some(f)) => Some(f.clockwise()),
                    (Some("right"), Some(f)) => Some(f.clockwise().opposite()),
                    _ => None,
                };
                bits |= if chained { CHAINED } else { 0 };
                if block == "minecraft:lectern" {
                    bits |= LECTERN | if has_book { HAS_BOOK } else { 0 };
                }
            }
            Class::Door => {
                let right = hinge? == "right";
                let to_right = facing?.clockwise();
                pair = Some(if right { to_right.opposite() } else { to_right });
                bits |= if right { HINGE_RIGHT } else { 0 };
                bits |= if half? == "upper" { UPPER } else { 0 };
                open?;
            }
            Class::Attachable => {
                support = Some(match (face, facing) {
                    (Some("floor"), _) => Dir::Down,
                    (Some("ceiling"), _) => Dir::Up,
                    (_, Some(f)) if !gate => f.opposite(),
                    _ => Dir::Down,
                });
            }
            Class::Sign => support = Some(facing.map_or(Dir::Down, Dir::opposite)),
        }
        if matches!(class, Class::Door | Class::Attachable)
            && let Some(open) = open
        {
            bits |= OPENABLE | if open { OPEN } else { 0 };
            bits |= if powered { POWERED } else { 0 };
        }
        let dir = |d: Option<Dir>| d.map_or(NO_DIR, |d| d as u32);
        Some(Info(
            bits | (dir(pair) << PAIR) | (dir(support) << SUPPORT) | (dir(facing) << FACING),
        ))
    }

    /// What the block is.
    pub const fn class(self) -> Class {
        match self.0 & 7 {
            1 => Class::Container,
            2 => Class::Door,
            3 => Class::Attachable,
            4 => Class::Sign,
            _ => Class::None,
        }
    }

    /// Whether the block itself can be protected.
    pub const fn protectable(self) -> bool {
        matches!(
            self.class(),
            Class::Container | Class::Door | Class::Attachable
        )
    }

    /// Where the other half of a double chest is, or where the second door of a double door
    /// would be.
    pub const fn pair(self) -> Option<Dir> {
        Dir::from_face((self.0 >> PAIR) & 7)
    }

    /// Where the block is that holds a sign or an attachable.
    pub const fn support(self) -> Option<Dir> {
        Dir::from_face((self.0 >> SUPPORT) & 7)
    }

    /// Its `facing`.
    pub const fn facing(self) -> Option<Dir> {
        Dir::from_face((self.0 >> FACING) & 7)
    }

    /// Whether it is the upper half of a door.
    pub const fn upper(self) -> bool {
        self.0 & UPPER != 0
    }

    /// Whether it is a door, trapdoor or fence gate that opens.
    pub const fn openable(self) -> bool {
        self.0 & OPENABLE != 0
    }

    /// Whether it is open.
    pub const fn open(self) -> bool {
        self.0 & OPEN != 0
    }

    /// Whether a door, trapdoor or fence gate has a redstone signal already.
    pub const fn powered(self) -> bool {
        self.0 & POWERED != 0
    }

    /// Whether a shelf is connected to the shelves beside it.
    pub const fn chained(self) -> bool {
        self.0 & CHAINED != 0
    }

    /// Whether a door's hinge is on its right side.
    pub const fn hinge_right(self) -> bool {
        self.0 & HINGE_RIGHT != 0
    }

    /// Whether it is a lectern.
    pub const fn lectern(self) -> bool {
        self.0 & LECTERN != 0
    }

    /// Whether it is a lectern with a book.
    pub const fn has_book(self) -> bool {
        self.0 & HAS_BOOK != 0
    }

    /// Whether both are states of the same block type.
    pub const fn same_type(self, other: Info) -> bool {
        self.0 & 7 != 0 && self.0 >> TYPE == other.0 >> TYPE
    }
}

const PAGE: usize = 64;

/// The facts of every block state. States without facts share one empty page, so the table
/// takes a few dozen kilobytes for all of Vanilla's states.
#[derive(Debug)]
pub struct StateTable {
    index: Vec<u16>,
    pages: Vec<[Info; PAGE]>,
    /// The first state of every block with facts, sorted: a block's states follow each other.
    blocks: Vec<u32>,
}

impl Default for StateTable {
    fn default() -> StateTable {
        StateTable {
            index: Vec::new(),
            pages: vec![[Info::NONE; PAGE]],
            blocks: Vec::new(),
        }
    }
}

impl StateTable {
    /// The facts of a state.
    #[inline]
    pub fn get(&self, state: u32) -> Info {
        let state = state as usize;
        self.index
            .get(state / PAGE)
            .and_then(|&page| self.pages.get(usize::from(page)))
            .map_or(Info::NONE, |page| page[state % PAGE])
    }

    /// Sets the facts of a state.
    pub fn set(&mut self, state: u32, info: Info) {
        let state = state as usize;
        let slot = state / PAGE;
        if self.index.len() <= slot {
            self.index.resize(slot + 1, 0);
        }
        if self.index[slot] == 0 {
            let Ok(page) = u16::try_from(self.pages.len()) else {
                return;
            };
            self.pages.push([Info::NONE; PAGE]);
            self.index[slot] = page;
        }
        self.pages[usize::from(self.index[slot])][state % PAGE] = info;
    }

    /// Notes where the states of one more block begin.
    pub fn add_block(&mut self, first_state: u32) {
        let at = self.blocks.partition_point(|&first| first < first_state);
        self.blocks.insert(at, first_state);
    }

    /// Whether two states with facts belong to exactly the same block. A type can hold
    /// several blocks, see [`family`].
    pub fn same_block(&self, a: u32, b: u32) -> bool {
        let block = |state| self.blocks.partition_point(|&first| first <= state);
        self.get(a).same_type(self.get(b)) && block(a) == block(b)
    }

    /// The memory it takes in bytes.
    pub fn bytes(&self) -> usize {
        self.index.len() * size_of::<u16>()
            + self.pages.len() * size_of::<[Info; PAGE]>()
            + self.blocks.len() * size_of::<u32>()
    }
}

/// The block and the properties of a state's text (`minecraft:oak_door[facing=east,half=lower]`).
pub fn split_state(text: &str) -> (&str, impl Iterator<Item = (&str, &str)>) {
    let (block, properties) = text.split_once('[').unwrap_or((text, ""));
    let properties = properties
        .trim_end_matches(']')
        .split(',')
        .filter_map(|p| p.split_once('='));
    (block, properties)
}

/// Blocks that count as one type although they are several: copper chests and copper doors
/// of every age, waxed or not. They connect to each other and keep changing while they age.
pub fn family(block: &str) -> &str {
    ["copper_chest", "copper_door"]
        .into_iter()
        .find(|family| block.ends_with(family))
        .unwrap_or(block)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The facts of a state's text.
    pub(crate) fn info(class: Class, type_index: usize, text: &str) -> Info {
        let (block, properties) = split_state(text);
        Info::new(class, type_index, block, properties).unwrap()
    }

    #[test]
    fn chests_know_their_other_half() {
        let chest = |s: &str| info(Class::Container, 1, s);
        let left = chest("minecraft:chest[facing=north,type=left,waterlogged=false]");
        assert_eq!(left.pair(), Some(Dir::East));
        let right = chest("minecraft:chest[facing=north,type=right,waterlogged=false]");
        assert_eq!(right.pair(), Some(Dir::West));
        assert_eq!(
            chest("minecraft:chest[facing=north,type=single]").pair(),
            None
        );
        assert!(left.same_type(right));
        assert!(!left.openable());
    }

    #[test]
    fn copper_of_every_age_is_one_type() {
        for block in [
            "minecraft:copper_chest",
            "minecraft:waxed_oxidized_copper_chest",
        ] {
            assert_eq!(family(block), "copper_chest");
        }
        assert_eq!(family("minecraft:exposed_copper_door"), "copper_door");
        assert_eq!(
            family("minecraft:copper_trapdoor"),
            "minecraft:copper_trapdoor"
        );
        assert_eq!(family("minecraft:chest"), "minecraft:chest");
    }

    #[test]
    fn copper_doors_of_another_age_are_another_block() {
        const DOOR: &str = "minecraft:copper_door[facing=east,half=lower,hinge=left,open=false]";
        let door = info(Class::Door, 2, DOOR);
        let mut table = StateTable::default();
        // Two blocks of one type, such as `copper_door` and `waxed_copper_door`.
        for first in [200, 100] {
            table.add_block(first);
            table.set(first, door);
            table.set(first + 63, door);
        }
        assert!(table.same_block(100, 163));
        assert!(!table.same_block(163, 200));
        assert!(table.get(163).same_type(table.get(200)));
        assert!(!table.same_block(0, 0));
    }

    #[test]
    fn doors_know_their_halves() {
        let door = info(
            Class::Door,
            2,
            "minecraft:oak_door[facing=east,half=upper,hinge=left,open=true,powered=false]",
        );
        assert!(door.upper() && door.open() && door.openable() && !door.hinge_right());
        assert_eq!(door.pair(), Some(Dir::South));
        assert!(Info::new(Class::Door, 2, "minecraft:stone", []).is_none());
    }

    #[test]
    fn attachables_know_what_holds_them() {
        let support = |s: &str| info(Class::Attachable, 3, s).support();
        assert_eq!(
            support("minecraft:oak_trapdoor[facing=north,half=top,open=false]"),
            Some(Dir::South)
        );
        assert_eq!(
            support("minecraft:oak_fence_gate[facing=north,in_wall=false,open=false]"),
            Some(Dir::Down)
        );
        assert_eq!(
            support("minecraft:lever[face=ceiling,facing=north,powered=false]"),
            Some(Dir::Up)
        );
        assert_eq!(
            support("minecraft:lever[face=wall,facing=north,powered=false]"),
            Some(Dir::South)
        );
        assert_eq!(support("minecraft:stone_pressure_plate"), Some(Dir::Down));
    }

    #[test]
    fn signs_hang_on_the_block_behind_them_or_below() {
        let wall = info(Class::Sign, 4, "minecraft:oak_wall_sign[facing=west]");
        assert_eq!(wall.support(), Some(Dir::East));
        let standing = info(Class::Sign, 5, "minecraft:oak_sign[rotation=3]");
        assert_eq!(standing.support(), Some(Dir::Down));
        assert!(!wall.protectable());
    }

    #[test]
    fn the_table_shares_empty_pages() {
        let mut table = StateTable::default();
        let sign = info(Class::Sign, 5, "minecraft:oak_sign[rotation=3]");
        table.set(20_000, sign);
        table.set(20_001, sign);
        assert_eq!(table.get(20_000), sign);
        assert_eq!(table.get(19_999), Info::NONE);
        assert_eq!(table.get(u32::MAX), Info::NONE);
        assert!(table.bytes() < 2048);
    }
}
