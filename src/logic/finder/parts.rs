//! The blocks that belong together and the signs that count for them.

use crate::logic::pos::{Dir, Pos};
use crate::logic::states::{Class, Info};

use super::{Blocks, Finder, MAX_ROW, Protection};

/// The parts of a protectable block.
pub(super) struct Parts {
    /// The blocks themselves.
    pub(super) blocks: Vec<Pos>,
    /// The blocks a sign can hang on.
    pub(super) hold_signs: Vec<Pos>,
}

impl<B: Blocks> Finder<'_, B> {
    pub(super) fn at_protectable(&self, pos: Pos, info: Info) -> Option<Protection> {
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
    pub(super) fn door(&self, pos: Pos, info: Info) -> Parts {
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
