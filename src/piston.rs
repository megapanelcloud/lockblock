//! The blocks a sticky piston pulls when it retracts.
//!
//! SoulShale 0.1.0-beta.37 names no blocks in the event of a retracting sticky piston: its own
//! head is still in the way when the server looks for them. This follows the same rules as
//! the game, from the block in front of the head.

use soulshale_plugin::abi::data::{block_type_flag, push_reaction};
use soulshale_plugin::raw;

use crate::pos::{Dir, Pos};
use crate::settings::Keys;
use crate::world::View;

/// The most blocks a piston moves.
const MAX_MOVED: usize = 12;

/// What a piston does with a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reaction {
    /// Air: nothing.
    Air,
    /// Moves it.
    Moves,
    /// Moves it with everything around it (slime and honey).
    Drags,
    /// Breaks it.
    Breaks,
    /// Pushes it, but never pulls it.
    PushOnly,
    /// Cannot move it.
    Stops,
}

/// The blocks a sticky piston at `piston` that faces `facing` moves or breaks when it
/// retracts; nothing when it cannot move them.
pub fn pulled(piston: Pos, facing: Dir, reaction: impl Fn(Pos) -> Reaction) -> Vec<Pos> {
    let head = piston.step(facing);
    let towards = facing.opposite();
    let first = head.step(facing);
    if !matches!(reaction(first), Reaction::Moves | Reaction::Drags) {
        return Vec::new();
    }
    let mut moved = vec![first];
    let mut broken = Vec::new();
    let mut next = 0;
    while let Some(&at) = moved.get(next) {
        next += 1;
        if moved.len() > MAX_MOVED {
            return Vec::new();
        }
        if reaction(at) == Reaction::Drags {
            for dir in Dir::ALL {
                let beside = at.step(dir);
                if matches!(reaction(beside), Reaction::Moves | Reaction::Drags)
                    && beside != head
                    && beside != piston
                    && !moved.contains(&beside)
                {
                    moved.push(beside);
                }
            }
        }
        // What stands in the way is pushed or breaks. The head goes.
        let ahead = at.step(towards);
        if ahead == head || moved.contains(&ahead) {
            continue;
        }
        match reaction(ahead) {
            Reaction::Air => {}
            Reaction::Moves | Reaction::Drags | Reaction::PushOnly => moved.push(ahead),
            Reaction::Breaks => broken.push(ahead),
            Reaction::Stops => return Vec::new(),
        }
    }
    moved.append(&mut broken);
    moved
}

/// What pistons do with the block at a position.
pub fn reaction(view: &View<'_>, keys: &Keys, pos: Pos) -> Reaction {
    let Some(state) = view.state(pos) else {
        return Reaction::Stops;
    };
    if keys.is_air(state) {
        return Reaction::Air;
    }
    if keys.draggers.contains(&state) {
        return Reaction::Drags;
    }
    let Ok(info) = raw::data::block_state_info(state) else {
        return Reaction::Stops;
    };
    let has_block_entity = raw::blocks::state_type(state)
        .and_then(raw::data::block_type)
        .is_ok_and(|t| t.flags & block_type_flag::BLOCK_ENTITY != 0);
    if info.destroy_speed < 0.0 || has_block_entity {
        return Reaction::Stops;
    }
    match info.push_reaction {
        push_reaction::NORMAL => Reaction::Moves,
        push_reaction::DESTROY => Reaction::Breaks,
        push_reaction::PUSH_ONLY => Reaction::PushOnly,
        _ => Reaction::Stops,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    /// The blocks a piston at x 0 that faces east moves in a row of blocks from x 2.
    fn row(blocks: &[((i32, i32, i32), Reaction)]) -> Vec<(i32, i32, i32)> {
        let world: HashMap<Pos, Reaction> = blocks
            .iter()
            .map(|&((x, y, z), r)| (Pos::new(x, y, z), r))
            .chain([
                (Pos::new(0, 0, 0), Reaction::Stops),
                (Pos::new(1, 0, 0), Reaction::Stops),
            ])
            .collect();
        pulled(Pos::new(0, 0, 0), Dir::East, |p| {
            world.get(&p).copied().unwrap_or(Reaction::Air)
        })
        .into_iter()
        .map(|p| (p.x, p.y, p.z))
        .collect()
    }

    #[test]
    fn one_block_is_pulled() {
        use Reaction::{Breaks, Drags, Moves, Stops};
        assert_eq!(row(&[((2, 0, 0), Moves), ((3, 0, 0), Moves)]), [(2, 0, 0)]);
        assert!(row(&[((2, 0, 0), Stops)]).is_empty());
        assert!(row(&[((2, 0, 0), Breaks)]).is_empty());
        assert!(row(&[]).is_empty());
        assert_eq!(
            row(&[
                ((2, 0, 0), Drags),
                ((3, 0, 0), Moves),
                ((2, 1, 0), Moves),
                ((1, 1, 0), Breaks),
                ((2, -1, 0), Stops),
            ]),
            [(2, 0, 0), (3, 0, 0), (2, 1, 0), (1, 1, 0)]
        );
    }

    #[test]
    fn what_cannot_give_way_stops_everything() {
        use Reaction::{Drags, Moves, Stops};
        let blocks = [((2, 0, 0), Drags), ((2, 1, 0), Moves), ((1, 1, 0), Stops)];
        assert!(row(&blocks).is_empty());
        let long: Vec<_> = (2..16).map(|x| ((x, 0, 0), Drags)).collect();
        assert!(row(&long).is_empty(), "more than twelve");
    }
}
