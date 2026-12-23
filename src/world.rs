//! The server's blocks as the finder reads them, and writing signs back.

use soulshale_plugin::nbt::Compound;
use soulshale_plugin::{BlockBox, Ctx, Error, Result, World, WorldHandle, raw};

use crate::finder::{Blocks, Finder};
use crate::pos::Pos;
use crate::settings::Settings;
use crate::sign::Sign;
use crate::states::Info;

/// The blocks of a world on its owner.
#[derive(Clone, Copy, Debug)]
pub struct View<'a> {
    /// The context of the callback.
    pub ctx: &'a Ctx<'a>,
    /// The world.
    pub world: WorldHandle,
    /// The settings.
    pub settings: &'a Settings,
}

impl<'a> View<'a> {
    /// The blocks of `world`.
    pub fn new(ctx: &'a Ctx<'a>, world: WorldHandle, settings: &'a Settings) -> View<'a> {
        View {
            ctx,
            world,
            settings,
        }
    }

    /// The search over these blocks.
    pub fn finder(&self) -> Finder<'_, View<'a>> {
        Finder {
            blocks: self,
            connect: self.settings.values.connect,
        }
    }

    /// The state of a block; `None` where no chunk is loaded.
    pub fn state(&self, pos: Pos) -> Option<u32> {
        raw::blocks::get(self.ctx, self.world, pos.into())
            .ok()
            .filter(|&s| s != soulshale_plugin::abi::block_state::NONE)
    }

    /// A block entity's data.
    pub fn block_entity(&self, pos: Pos) -> Option<Compound> {
        let bytes = raw::blocks::entity_nbt_bytes(self.ctx, self.world, pos.into()).ok()?;
        Compound::from_bytes(&bytes).ok()
    }

    /// Writes a protection sign: its text and its saved data in one step.
    pub fn save_sign(&self, sign: &Sign) -> Result<()> {
        let tree = self
            .block_entity(sign.pos)
            .ok_or_else(|| Error::msg("the sign is gone"))?;
        let changes = sign.changes(&self.settings.values.tags, &tree);
        raw::blocks::merge_entity_nbt_bytes(
            self.ctx,
            self.world,
            sign.pos.into(),
            &changes.to_bytes(),
        )
    }
}

impl Blocks for View<'_> {
    fn info(&self, pos: Pos) -> Info {
        self.state(pos)
            .map_or(Info::NONE, |state| self.settings.states.get(state))
    }

    fn sign(&self, pos: Pos) -> Option<Sign> {
        Sign::parse(&self.settings.values.tags, pos, &self.block_entity(pos)?)
    }
}

/// A copy of the states of a box around many blocks (an explosion), read with one call. Blocks
/// outside the box are read from the world.
#[derive(Debug)]
pub struct Snapshot<'a> {
    view: View<'a>,
    min: Pos,
    size: [usize; 3],
    states: Vec<u32>,
}

/// The largest box worth a copy; blocks further apart are read one by one.
const MAX_VOLUME: usize = 1 << 16;

impl<'a> Snapshot<'a> {
    /// The box around `blocks` with a margin of two blocks: a protected door's signs and
    /// supporting blocks are that far away.
    pub fn around(view: View<'a>, blocks: impl IntoIterator<Item = Pos>) -> Snapshot<'a> {
        let mut blocks = blocks.into_iter();
        let Some(first) = blocks.next() else {
            return Snapshot {
                view,
                min: Pos::new(0, 0, 0),
                size: [0; 3],
                states: Vec::new(),
            };
        };
        let (min, max) = blocks.fold((first, first), |(a, b), p| {
            (
                Pos::new(a.x.min(p.x), a.y.min(p.y), a.z.min(p.z)),
                Pos::new(b.x.max(p.x), b.y.max(p.y), b.z.max(p.z)),
            )
        });
        let min = Pos::new(min.x - 2, min.y - 2, min.z - 2);
        let max = Pos::new(max.x + 2, max.y + 2, max.z + 2);
        Snapshot::of_box(view, min, max)
    }

    /// The blocks from `min` to `max`.
    fn of_box(view: View<'a>, min: Pos, max: Pos) -> Snapshot<'a> {
        let mut empty = Snapshot {
            view,
            min,
            size: [0; 3],
            states: Vec::new(),
        };
        let len = |a: i32, b: i32| usize::try_from(b - a + 1).unwrap_or(usize::MAX);
        let size = [len(min.x, max.x), len(min.y, max.y), len(min.z, max.z)];
        let volume = size.iter().try_fold(1usize, |v, &s| v.checked_mul(s));
        let Some(volume) = volume.filter(|&v| v <= MAX_VOLUME) else {
            return empty;
        };
        let mut states = vec![soulshale_plugin::abi::block_state::NONE; volume];
        let area = BlockBox {
            min: min.into(),
            max: max.into(),
        };
        if raw::blocks::get_box(view.ctx, view.world, area, &mut states).is_ok() {
            empty.size = size;
            empty.states = states;
        }
        empty
    }

    /// Whether a block of the box can be protected at all. What is protected otherwise (signs,
    /// supporting blocks) is at most two blocks away from such a block.
    pub fn may_hold_protections(&self) -> bool {
        let table = &self.view.settings.states;
        self.states.is_empty() || self.states.iter().any(|&s| table.get(s).protectable())
    }

    /// The search over these blocks.
    pub fn finder(&self) -> Finder<'_, Snapshot<'a>> {
        Finder {
            blocks: self,
            connect: self.view.settings.values.connect,
        }
    }
}

impl Blocks for Snapshot<'_> {
    fn info(&self, pos: Pos) -> Info {
        let at = |v: i32, min: i32, size: usize| {
            usize::try_from(v.wrapping_sub(min))
                .ok()
                .filter(|&i| i < size)
        };
        let [sx, sy, sz] = self.size;
        let (Some(x), Some(y), Some(z)) = (
            at(pos.x, self.min.x, sx),
            at(pos.y, self.min.y, sy),
            at(pos.z, self.min.z, sz),
        ) else {
            return self.view.info(pos);
        };
        self.states
            .get((y * sz + z) * sx + x)
            .map_or(Info::NONE, |&s| self.view.settings.states.get(s))
    }

    fn sign(&self, pos: Pos) -> Option<Sign> {
        self.view.sign(pos)
    }
}

/// The names of a world.
#[derive(Clone, Debug, Default)]
pub struct Names {
    /// Its dimension key, which `World::find` knows again.
    pub dimension: String,
    /// Its folder, the name permission plugins use.
    pub folder: String,
}

/// The names of a world; `None` when it was unloaded.
pub fn names(world: WorldHandle) -> Option<Names> {
    let mut names = None;
    World(world)
        .info(|info| {
            names = Some(Names {
                dimension: text(info.dimension),
                folder: text(info.folder),
            });
        })
        .ok()?;
    names
}

#[allow(
    unsafe_code,
    reason = "the SDK has no safe reader for the strings of a world's record"
)]
fn text(s: soulshale_plugin::abi::Str) -> String {
    // SAFETY: only called on the strings of the record while the server lends it (`names`).
    unsafe { s.to_str() }.unwrap_or_default().to_owned()
}
