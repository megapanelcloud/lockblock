//! Remembers for a few seconds whether machines may use a block.
//!
//! Hoppers ask several times a second. The memory is a small
//! table per world in which a new answer replaces an older one of the same slot: it never
//! grows and needs no cleaning.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use soulshale_plugin::WorldHandle;

use crate::logic::pos::Pos;

/// How long an answer counts, in seconds. Signs changed by players count at once; this is for
/// what changes them without the plugin noticing (`/setblock`, a world edit).
const LIFETIME: u32 = 10;
/// Answers per world (32 bytes each).
const SLOTS: usize = 2048;
/// Worlds with a table of their own; further worlds share.
const TABLES: usize = 16;

/// What machines may do with a block.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Machines {
    /// Whether the block belongs to a protection.
    pub protected: bool,
    /// Whether hoppers and redstone may use it.
    pub redstone: bool,
    /// Whether copper golems may use it.
    pub golems: bool,
    /// Whether every mob and player may use it.
    pub everyone: bool,
}

impl Machines {
    /// A block without a protection.
    pub const FREE: Machines = Machines {
        protected: false,
        redstone: true,
        golems: true,
        everyone: true,
    };
}

/// The tick of a door, the world and the count of changes: an answer holds for exactly these.
type Circumstances = (u32, u32, u32);

#[derive(Clone, Copy)]
struct Slot {
    pos: Pos,
    /// 0 for an empty slot.
    until: u32,
    /// The world, the epoch and the moment in one number.
    circumstances: Circumstances,
    answer: Machines,
}

const EMPTY: Slot = Slot {
    pos: Pos::new(0, 0, 0),
    until: 0,
    circumstances: (0, 0, 0),
    answer: Machines::FREE,
};

/// The answers of all worlds.
#[derive(Debug)]
pub struct Cache {
    start: Instant,
    epoch: AtomicU32,
    /// Allocated when a world asks for the first time.
    tables: [Mutex<Vec<Slot>>; TABLES],
}

impl std::fmt::Debug for Slot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}: {:?}", self.pos, self.answer)
    }
}

impl Default for Cache {
    fn default() -> Cache {
        Cache {
            start: Instant::now(),
            epoch: AtomicU32::new(0),
            tables: [const { Mutex::new(Vec::new()) }; TABLES],
        }
    }
}

impl Cache {
    /// Seconds since the plugin started, from 1.
    #[allow(clippy::cast_possible_truncation, reason = "136 years")]
    pub fn now(&self) -> u32 {
        self.start.elapsed().as_secs() as u32 + 1
    }

    /// Forgets every answer: a sign or a protectable block changed.
    pub fn clear(&self) {
        self.epoch.fetch_add(1, Ordering::Relaxed);
    }

    /// The remembered answer for a block, else the one `ask` finds. With a `moment`
    /// other than 0 the answer counts only for that moment.
    pub fn get(
        &self,
        world: WorldHandle,
        pos: Pos,
        moment: u32,
        ask: impl FnOnce() -> Machines,
    ) -> Machines {
        self.get_at(self.now(), world, pos, moment, ask)
    }

    fn get_at(
        &self,
        now: u32,
        world: WorldHandle,
        pos: Pos,
        moment: u32,
        ask: impl FnOnce() -> Machines,
    ) -> Machines {
        let table = &self.tables[world.index as usize % TABLES];
        // Worlds that share a table differ in the index: it is part of the generation here.
        let generation = world.generation.rotate_left(16) ^ world.index;
        let epoch = self.epoch.load(Ordering::Relaxed);
        let circumstances = (moment, generation, epoch);
        let slot = slot_of(pos);
        {
            let slots = table.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(s) = slots.get(slot)
                && s.until > now
                && s.pos == pos
                && s.circumstances == circumstances
            {
                return s.answer;
            }
        }
        // Not locked while the world is read.
        let answer = ask();
        let mut slots = table.lock().unwrap_or_else(PoisonError::into_inner);
        if slots.is_empty() {
            slots.resize(SLOTS, EMPTY);
        }
        slots[slot] = Slot {
            pos,
            until: now + LIFETIME,
            circumstances,
            answer,
        };
        answer
    }
}

/// Spreads neighbouring blocks over the table.
fn slot_of(pos: Pos) -> usize {
    let mixed = (pos.x.cast_unsigned())
        .wrapping_mul(0x9e37_79b1)
        .wrapping_add(pos.z.cast_unsigned().wrapping_mul(0x85eb_ca77))
        .wrapping_add(pos.y.cast_unsigned().wrapping_mul(0xc2b2_ae3d));
    (mixed ^ (mixed >> 15)) as usize % SLOTS
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    const WORLD: WorldHandle = WorldHandle {
        index: 1,
        generation: 1,
    };

    #[test]
    fn answers_are_remembered_for_a_while() {
        let cache = Cache::default();
        let asked = Cell::new(0);
        let ask = || {
            asked.set(asked.get() + 1);
            Machines::FREE
        };
        let at = Pos::new(5, 64, -5);
        cache.get_at(1, WORLD, at, 7, ask);
        cache.get_at(LIFETIME, WORLD, at, 7, ask);
        assert_eq!(asked.get(), 1);
        cache.get_at(LIFETIME + 1, WORLD, at, 7, ask);
        assert_eq!(asked.get(), 2, "it expired");
        cache.clear();
        cache.get_at(LIFETIME + 1, WORLD, at, 7, ask);
        assert_eq!(asked.get(), 3, "a sign changed");
        let other = WorldHandle {
            index: 1 + TABLES as u32,
            generation: 1,
        };
        cache.get_at(LIFETIME + 1, other, at, 7, ask);
        assert_eq!(asked.get(), 4, "another world with the same table");
        cache.get_at(LIFETIME + 1, other, at, 8, ask);
        assert_eq!(asked.get(), 5, "another moment");
    }

    #[test]
    fn neighbours_use_different_slots() {
        let mut slots: Vec<usize> = (0..16)
            .flat_map(|x| (0..16).map(move |z| slot_of(Pos::new(x, 64, z))))
            .collect();
        slots.sort_unstable();
        slots.dedup();
        assert!(slots.len() > 230, "{}", slots.len());
        assert!(size_of::<Slot>() <= 32);
    }
}
