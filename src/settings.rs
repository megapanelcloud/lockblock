//! The settings with everything looked up that the handlers need: block states, item types and
//! keys as numbers. Built once when the server starts, on `/lockblock reload` and after a data
//! pack reload, then only read.

use std::collections::{HashMap, HashSet};

use soulshale_plugin::{Key, Result, block_type, raw, tag_entries};

use crate::config::Values;
use crate::logic::states::{Class, Info, MAX_TYPES, StateTable, family, split_state};

/// The keys and states the handlers compare with.
#[derive(Clone, Copy, Debug)]
pub struct Keys {
    /// Air.
    pub air: u32,
    /// Air of caves.
    pub cave_air: u32,
    /// Air outside the world.
    pub void_air: u32,
    /// Water: its source state and the number of states after it.
    pub water: (u32, u32),
    /// Sticky pistons: their first state and the number of states.
    pub sticky_piston: (u32, u32),
    /// Slime blocks.
    pub slime: u32,
    /// Honey blocks.
    pub honey: u32,
    /// Chests: their first state and the number of states.
    pub chest: (u32, u32),
    /// `minecraft:block_open`.
    pub block_open: Key,
    /// `minecraft:container_open`.
    pub container_open: Key,
    /// `minecraft:copper_golem`.
    pub copper_golem: Key,
    /// `minecraft:player`.
    pub player: Key,
    /// `minecraft:creeper`.
    pub creeper: Key,
    /// `minecraft:tnt`.
    pub tnt: Key,
    /// `minecraft:tnt_minecart`.
    pub tnt_minecart: Key,
    /// `minecraft:fireball`.
    pub fireball: Key,
    /// `minecraft:enderman`.
    pub enderman: Key,
    /// Books that can lie on a lectern.
    pub books: [Key; 2],
}

/// A sign item and the block it places.
#[derive(Clone, Debug)]
pub struct SignItem {
    /// The item.
    pub item: Key,
    /// The wood: `minecraft:oak` for `minecraft:oak_sign` and `minecraft:oak_wall_sign`.
    pub wood: String,
}

/// The settings the handlers use.
#[derive(Debug)]
pub struct Settings {
    /// The values of `config.toml`.
    pub values: Values,
    /// What each block state is.
    pub states: StateTable,
    /// The sign items.
    pub signs: Vec<SignItem>,
    /// The states of signs of dark wood: first state and number of each block type.
    pub dark_signs: Vec<(u32, u32)>,
    /// Numbers of names.
    pub keys: Keys,
    /// How many block types can be protected.
    pub protectable: usize,
}

impl Settings {
    /// Looks everything up. `warn` hears about blocks and tags the server does not know.
    pub fn build(values: Values, warn: &mut impl FnMut(String)) -> Result<Settings> {
        let mut table = Builder {
            states: StateTable::default(),
            seen: HashSet::new(),
            types: HashMap::new(),
            warn,
        };
        // The first class a block is listed under counts, in BlockLocker's order.
        table.add(Class::Container, &values.containers);
        table.add(Class::Door, &values.doors);
        table.add(Class::Attachable, &values.attachables);
        let protectable = table.seen.len();
        table.add(
            Class::Sign,
            &[
                "#minecraft:standing_signs".to_owned(),
                "#minecraft:wall_signs".to_owned(),
            ],
        );
        let states = table.states;
        let signs = tag_entries("minecraft:item", "minecraft:signs")?
            .into_iter()
            .filter_map(|name| {
                Some(SignItem {
                    item: Key::of(&name).ok()?,
                    wood: name.strip_suffix("_sign")?.to_owned(),
                })
            })
            .collect();
        Ok(Settings {
            values,
            states,
            signs,
            dark_signs: dark_signs()?,
            keys: Keys::look_up()?,
            protectable,
        })
    }

    /// Whether a state is a sign of dark wood, where black writing is hard to read.
    pub fn is_dark_sign(&self, state: u32) -> bool {
        self.dark_signs.iter().any(|&range| is_one_of(state, range))
    }

    /// The sign an item places.
    pub fn sign_item(&self, item: Key) -> Option<&SignItem> {
        self.signs.iter().find(|s| s.item == item)
    }
}

/// The woods on which the game's black writing is hard to read.
const DARK_WOODS: [&str; 4] = ["dark_oak", "mangrove", "crimson", "warped"];

/// The block types of standing and wall signs of dark wood.
fn dark_signs() -> Result<Vec<(u32, u32)>> {
    DARK_WOODS
        .iter()
        .flat_map(|wood| ["sign", "wall_sign"].map(|kind| format!("minecraft:{wood}_{kind}")))
        .map(|name| {
            let sign = block_type(Key::of(&name)?)?;
            Ok((sign.first_state, sign.state_count))
        })
        .collect()
}

impl Keys {
    fn look_up() -> Result<Keys> {
        let state = |name: &str| -> Result<u32> { Ok(block_type(Key::of(name)?)?.default_state) };
        let water = block_type(Key::of("minecraft:water")?)?;
        let piston = block_type(Key::of("minecraft:sticky_piston")?)?;
        let chest = block_type(Key::of("minecraft:chest")?)?;
        Ok(Keys {
            air: state("minecraft:air")?,
            cave_air: state("minecraft:cave_air")?,
            void_air: state("minecraft:void_air")?,
            water: (water.first_state, water.state_count),
            sticky_piston: (piston.first_state, piston.state_count),
            slime: state("minecraft:slime_block")?,
            honey: state("minecraft:honey_block")?,
            chest: (chest.first_state, chest.state_count),
            block_open: Key::of("minecraft:block_open")?,
            container_open: Key::of("minecraft:container_open")?,
            copper_golem: Key::of("minecraft:copper_golem")?,
            player: Key::of("minecraft:player")?,
            creeper: Key::of("minecraft:creeper")?,
            tnt: Key::of("minecraft:tnt")?,
            tnt_minecart: Key::of("minecraft:tnt_minecart")?,
            fireball: Key::of("minecraft:fireball")?,
            enderman: Key::of("minecraft:enderman")?,
            books: [
                Key::of("minecraft:writable_book")?,
                Key::of("minecraft:written_book")?,
            ],
        })
    }

    /// Whether a state is one of a chest.
    pub fn is_chest(&self, state: u32) -> bool {
        is_one_of(state, self.chest)
    }

    /// Whether a state is one of a sticky piston.
    pub fn is_sticky_piston(&self, state: u32) -> bool {
        is_one_of(state, self.sticky_piston)
    }

    /// Whether a state is air.
    pub fn is_air(&self, state: u32) -> bool {
        [self.air, self.cave_air, self.void_air].contains(&state)
    }

    /// Whether a sign can be placed into a block with this state, and whether it is then
    /// waterlogged.
    pub fn room_for_sign(&self, state: u32) -> Option<bool> {
        if self.is_air(state) {
            return Some(false);
        }
        is_one_of(state, self.water).then_some(state == self.water.0)
    }
}

/// Whether a state is one of a block type, given by its first state and their number.
fn is_one_of(state: u32, (first, count): (u32, u32)) -> bool {
    (first..first + count).contains(&state)
}

struct Builder<'w, W> {
    states: StateTable,
    seen: HashSet<String>,
    /// The number of each type or family of blocks.
    types: HashMap<String, usize>,
    warn: &'w mut W,
}

impl<W: FnMut(String)> Builder<'_, W> {
    fn add(&mut self, class: Class, entries: &[String]) {
        for entry in entries {
            let entry = entry.trim();
            if let Some(tag) = entry.strip_prefix('#') {
                match tag_entries("minecraft:block", &qualified(tag)) {
                    Ok(blocks) if !blocks.is_empty() => {
                        blocks.iter().for_each(|block| self.add_block(class, block));
                    }
                    _ => (self.warn)(format!("the block tag {entry} is unknown or empty")),
                }
            } else {
                self.add_block(class, &qualified(entry));
            }
        }
    }

    fn add_block(&mut self, class: Class, block: &str) {
        if self.seen.contains(block) {
            return;
        }
        // The server resolves any well-formed name: only one with states is a block.
        let Ok(info) = Key::of(block).and_then(block_type) else {
            (self.warn)(format!("{block} is no block"));
            return;
        };
        // 0 is the type of states without facts.
        let next = self.types.len() + 1;
        let index = *self.types.entry(family(block).to_owned()).or_insert(next);
        if index >= MAX_TYPES {
            (self.warn)(format!("too many protectable blocks, {block} is left out"));
            return;
        }
        for state in info.first_state..info.first_state + info.state_count {
            let facts = raw::blocks::state_text(state).ok().and_then(|text| {
                let (name, properties) = split_state(&text);
                Info::new(class, index, name, properties)
            });
            let Some(facts) = facts else {
                (self.warn)(format!("{block} cannot be protected as a {}", class.name()));
                return;
            };
            self.states.set(state, facts);
        }
        self.states.add_block(info.first_state);
        self.seen.insert(block.to_owned());
    }
}

fn qualified(name: &str) -> String {
    if name.contains(':') {
        name.to_owned()
    } else {
        format!("minecraft:{name}")
    }
}
