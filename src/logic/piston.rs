//! The blocks a sticky piston pulls when it retracts.
//!
//! SoulShale 0.1.0-beta.37 names no blocks in the event of a retracting sticky piston: its own
//! head is still in the way when the server looks for them. This follows the same rules as
//! the game, from the block in front of the head.

use crate::logic::pos::{Dir, Pos};

/// The most blocks a piston moves.
const MAX_MOVED: usize = 12;

/// The blocks that stick to their neighbours, but not to each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glue {
    /// Slime blocks.
    Slime,
    /// Honey blocks.
    Honey,
}

/// What a piston does with a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reaction {
    /// Air: nothing.
    Air,
    /// Moves it.
    Moves,
    /// Moves it with everything that sticks to it.
    Sticks(Glue),
    /// Breaks it.
    Breaks,
    /// Pushes it, but never pulls it.
    PushOnly,
    /// Cannot move it.
    Stops,
}

/// The blocks a sticky piston at `piston` that faces `facing` moves or breaks when it
/// retracts. When something keeps it from moving them all, the blocks found until then: a
/// protected one among them must not depend on these rules matching the game's to the last.
pub fn pulled(piston: Pos, facing: Dir, reaction: impl Fn(Pos) -> Reaction) -> Vec<Pos> {
    let head = piston.step(facing);
    let towards = facing.opposite();
    let first = head.step(facing);
    if !matches!(reaction(first), Reaction::Moves | Reaction::Sticks(_)) {
        return Vec::new();
    }
    let mut moved = vec![first];
    let mut broken = Vec::new();
    let mut next = 0;
    while let Some(&at) = moved.get(next) {
        next += 1;
        if moved.len() > MAX_MOVED {
            break;
        }
        if let Reaction::Sticks(glue) = reaction(at) {
            for dir in Dir::ALL {
                let beside = at.step(dir);
                let sticks = match reaction(beside) {
                    Reaction::Moves => true,
                    Reaction::Sticks(other) => other == glue,
                    _ => false,
                };
                if sticks && beside != head && beside != piston && !moved.contains(&beside) {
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
            Reaction::Moves | Reaction::Sticks(_) | Reaction::PushOnly => moved.push(ahead),
            Reaction::Breaks => broken.push(ahead),
            Reaction::Stops => break,
        }
    }
    moved.append(&mut broken);
    moved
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
        use Reaction::{Breaks, Moves, Stops};
        const SLIME: Reaction = Reaction::Sticks(Glue::Slime);
        assert_eq!(row(&[((2, 0, 0), Moves), ((3, 0, 0), Moves)]), [(2, 0, 0)]);
        assert!(row(&[((2, 0, 0), Stops)]).is_empty());
        assert!(row(&[((2, 0, 0), Breaks)]).is_empty());
        assert!(row(&[]).is_empty());
        assert_eq!(
            row(&[
                ((2, 0, 0), SLIME),
                ((3, 0, 0), Moves),
                ((2, 1, 0), Moves),
                ((1, 1, 0), Breaks),
                ((2, -1, 0), Stops),
            ]),
            [(2, 0, 0), (3, 0, 0), (2, 1, 0), (1, 1, 0)]
        );
    }

    #[test]
    fn a_stuck_structure_still_names_its_blocks() {
        use Reaction::{Moves, Stops};
        const SLIME: Reaction = Reaction::Sticks(Glue::Slime);
        let blocks = [((2, 0, 0), SLIME), ((2, 1, 0), Moves), ((1, 1, 0), Stops)];
        assert_eq!(row(&blocks), [(2, 0, 0), (2, 1, 0)]);
        let long: Vec<_> = (2..16).map(|x| ((x, 0, 0), SLIME)).collect();
        assert_eq!(row(&long).len(), MAX_MOVED + 1, "more than twelve");
    }

    #[test]
    fn honey_does_not_stick_to_slime() {
        let blocks = [
            ((2, 0, 0), Reaction::Sticks(Glue::Slime)),
            ((2, 1, 0), Reaction::Sticks(Glue::Honey)),
            ((2, -1, 0), Reaction::Moves),
        ];
        assert_eq!(row(&blocks), [(2, 0, 0), (2, -1, 0)]);
    }
}
