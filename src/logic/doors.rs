//! The bookkeeping of closing doors and the sounds of doors.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::{Mutex, PoisonError};

use crate::logic::pos::Pos;

/// A door: its world's index and generation and its position.
pub type Place = (u32, u32, Pos);

/// The doors that will close. Only the last time a door was opened counts.
#[derive(Debug, Default)]
pub struct Timers(Mutex<(u64, HashMap<Place, u64>)>);

impl Timers {
    /// Part of the bookkeeping.
    pub fn start(&self, place: Place) -> u64 {
        let mut timers = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        timers.0 += 1;
        let ticket = timers.0;
        timers.1.insert(place, ticket);
        ticket
    }

    /// Whether no door will close.
    /// Part of the bookkeeping.
    pub fn is_empty(&self) -> bool {
        let timers = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        timers.1.is_empty()
    }

    /// Whether the timer with this ticket still counts; it is over then.
    /// Part of the bookkeeping.
    pub fn finish(&self, place: Place, ticket: u64) -> bool {
        let mut timers = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match timers.1.entry(place) {
            Entry::Occupied(e) if *e.get() == ticket => {
                e.remove();
                true
            }
            _ => false,
        }
    }
}

/// The sound of a door, trapdoor or gate.
pub fn sound_name(block: &str, open: bool) -> Option<String> {
    let block = block.strip_prefix("minecraft:").unwrap_or(block);
    let (material, shape) = ["_fence_gate", "_trapdoor", "_door"]
        .into_iter()
        .find_map(|shape| Some((block.strip_suffix(shape)?, shape)))?;
    let family = match material {
        "iron" => "iron",
        "crimson" | "warped" => "nether_wood",
        "bamboo" => "bamboo_wood",
        "cherry" => "cherry_wood",
        m if m.ends_with("copper") => "copper",
        _ if shape == "_fence_gate" => "",
        _ => "wooden",
    };
    let name = format!("{family}{shape}");
    let name = name.trim_start_matches('_');
    let action = if open { "open" } else { "close" };
    Some(format!("minecraft:block.{name}.{action}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_last_timer_counts() {
        let timers = Timers::default();
        let door = (0, 1, Pos::new(1, 2, 3));
        let first = timers.start(door);
        let second = timers.start(door);
        assert!(!timers.finish(door, first));
        assert!(timers.finish(door, second));
        assert!(!timers.finish(door, second));
        assert!(timers.is_empty());
    }

    #[test]
    fn blocks_sound_like_their_material() {
        for (block, sound) in [
            ("oak_door", "wooden_door.open"),
            ("pale_oak_trapdoor", "wooden_trapdoor.open"),
            ("spruce_fence_gate", "fence_gate.open"),
            ("warped_fence_gate", "nether_wood_fence_gate.open"),
            ("cherry_door", "cherry_wood_door.open"),
            ("bamboo_trapdoor", "bamboo_wood_trapdoor.open"),
            ("iron_door", "iron_door.open"),
            ("waxed_oxidized_copper_door", "copper_door.open"),
        ] {
            assert_eq!(
                sound_name(&format!("minecraft:{block}"), true).unwrap(),
                format!("minecraft:block.{sound}")
            );
        }
        assert!(sound_name("minecraft:lever", true).is_none());
    }
}
