//! What the plugin remembers of the players who are online.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use soulshale_plugin::{Uuid, WorldHandle};

use crate::access::Access;
use crate::logic::pos::Pos;
use crate::logic::states::Class;

/// The time between two chest hints.
const HINT_PAUSE: Duration = Duration::from_secs(120);

/// The last protection a player used or tried to use.
#[derive(Clone, Debug)]
pub struct Last {
    /// The owner's name.
    pub owner: String,
    /// What is protected.
    pub class: Class,
    /// Whether the player got in.
    pub access: Access,
    /// The block clicked.
    pub pos: Pos,
}

/// The data of a player.
#[derive(Clone, Debug, Default)]
struct Entry {
    created: i32,
    last: Option<Last>,
    selected: Option<(WorldHandle, Pos)>,
    hinted: Option<Instant>,
}

/// The players who are online and did something.
#[derive(Debug, Default)]
pub struct Players(Mutex<HashMap<u128, Entry>>);

impl Players {
    fn lock(&self) -> MutexGuard<'_, HashMap<u128, Entry>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change<R>(&self, player: Uuid, f: impl FnOnce(&mut Entry) -> R) -> R {
        f(self.lock().entry(player.to_u128()).or_default())
    }

    fn read<R>(&self, player: Uuid, f: impl FnOnce(&Entry) -> Option<R>) -> Option<R> {
        f(self.lock().get(&player.to_u128())?)
    }

    /// Forgets a player who left.
    pub fn forget(&self, player: Uuid) {
        self.lock().remove(&player.to_u128());
    }

    /// Notes how many protections a player created.
    pub fn set_created(&self, player: Uuid, count: i32) {
        self.change(player, |e| e.created = count);
    }

    /// How many protections a player created.
    pub fn created(&self, player: Uuid) -> i32 {
        self.read(player, |e| Some(e.created)).unwrap_or(0)
    }

    /// Notes the protection a player used.
    pub fn set_last(&self, player: Uuid, last: Last) {
        self.change(player, |e| e.last = Some(last));
    }

    /// The protection a player used last.
    pub fn last<R>(&self, player: Uuid, f: impl FnOnce(&Last) -> R) -> Option<R> {
        self.read(player, |e| e.last.as_ref().map(f))
    }

    /// Selects a sign for the command.
    pub fn select(&self, player: Uuid, world: WorldHandle, sign: Pos) {
        self.change(player, |e| e.selected = Some((world, sign)));
    }

    /// The selected sign, when it is in `world`.
    pub fn selected(&self, player: Uuid, world: WorldHandle) -> Option<Pos> {
        self.read(player, |e| e.selected)
            .filter(|(w, _)| (w.index, w.generation) == (world.index, world.generation))
            .map(|(_, sign)| sign)
    }

    /// Whether to show a chest hint now.
    pub fn wants_hint(&self, player: Uuid) -> bool {
        let now = Instant::now();
        self.change(player, |e| {
            let due = e.hinted.is_none_or(|at| now - at >= HINT_PAUSE);
            if due {
                e.hinted = Some(now);
            }
            due
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn players_are_forgotten_when_they_leave() {
        let players = Players::default();
        let alex = Uuid::from_u128(1);
        assert_eq!(players.created(alex), 0);
        assert!(players.lock().is_empty(), "reading stores nothing");
        players.set_created(alex, 3);
        assert!(players.wants_hint(alex));
        assert!(!players.wants_hint(alex));
        assert_eq!(players.created(alex), 3);
        players.forget(alex);
        assert!(players.lock().is_empty());
    }

    #[test]
    fn a_selected_sign_counts_in_its_world() {
        let players = Players::default();
        let alex = Uuid::from_u128(1);
        let world = |index| WorldHandle {
            index,
            generation: 1,
        };
        players.select(alex, world(0), Pos::new(1, 2, 3));
        assert_eq!(players.selected(alex, world(0)), Some(Pos::new(1, 2, 3)));
        assert_eq!(players.selected(alex, world(1)), None);
    }
}
