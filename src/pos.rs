//! Block positions and directions.

use soulshale_plugin::{BlockPos, Vec3};

/// A block position that can be compared and hashed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Pos {
    /// X.
    pub x: i32,
    /// Y.
    pub y: i32,
    /// Z.
    pub z: i32,
}

impl Pos {
    /// A position.
    pub const fn new(x: i32, y: i32, z: i32) -> Pos {
        Pos { x, y, z }
    }

    /// The block next to it.
    pub const fn step(self, dir: Dir) -> Pos {
        let (x, y, z) = dir.normal();
        Pos::new(self.x + x, self.y + y, self.z + z)
    }

    /// The block a point is in.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "world coordinates fit an i32"
    )]
    pub fn containing(at: Vec3) -> Pos {
        Pos::new(
            at.x.floor() as i32,
            at.y.floor() as i32,
            at.z.floor() as i32,
        )
    }
}

impl From<BlockPos> for Pos {
    fn from(p: BlockPos) -> Pos {
        Pos::new(p.x, p.y, p.z)
    }
}

impl From<Pos> for BlockPos {
    fn from(p: Pos) -> BlockPos {
        BlockPos {
            x: p.x,
            y: p.y,
            z: p.z,
        }
    }
}

/// A direction, numbered as the server numbers block faces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Dir {
    /// -Y.
    Down = 0,
    /// +Y.
    Up = 1,
    /// -Z.
    North = 2,
    /// +Z.
    South = 3,
    /// -X.
    West = 4,
    /// +X.
    East = 5,
}

impl Dir {
    /// The four horizontal directions.
    pub const HORIZONTAL: [Dir; 4] = [Dir::North, Dir::East, Dir::South, Dir::West];
    /// All six directions.
    pub const ALL: [Dir; 6] = [
        Dir::North,
        Dir::East,
        Dir::South,
        Dir::West,
        Dir::Up,
        Dir::Down,
    ];
    /// Where a sign can be attached to a block: its sides and its top.
    pub const SIGN_FACES: [Dir; 5] = [Dir::North, Dir::East, Dir::South, Dir::West, Dir::Up];

    /// The direction of a face number of the server.
    pub const fn from_face(face: u32) -> Option<Dir> {
        match face {
            0 => Some(Dir::Down),
            1 => Some(Dir::Up),
            2 => Some(Dir::North),
            3 => Some(Dir::South),
            4 => Some(Dir::West),
            5 => Some(Dir::East),
            _ => None,
        }
    }

    /// The direction of a `facing` value of a block state.
    pub fn from_name(name: &str) -> Option<Dir> {
        Some(match name {
            "down" => Dir::Down,
            "up" => Dir::Up,
            "north" => Dir::North,
            "south" => Dir::South,
            "west" => Dir::West,
            "east" => Dir::East,
            _ => return None,
        })
    }

    /// The `facing` value of a block state.
    pub const fn name(self) -> &'static str {
        match self {
            Dir::Down => "down",
            Dir::Up => "up",
            Dir::North => "north",
            Dir::South => "south",
            Dir::West => "west",
            Dir::East => "east",
        }
    }

    /// The horizontal direction somebody with this yaw looks to.
    pub fn from_yaw(yaw: f32) -> Dir {
        match (yaw.rem_euclid(360.0) / 90.0).round() {
            1.0 => Dir::West,
            2.0 => Dir::North,
            3.0 => Dir::East,
            _ => Dir::South,
        }
    }

    /// The other way.
    pub const fn opposite(self) -> Dir {
        match self {
            Dir::Down => Dir::Up,
            Dir::Up => Dir::Down,
            Dir::North => Dir::South,
            Dir::South => Dir::North,
            Dir::West => Dir::East,
            Dir::East => Dir::West,
        }
    }

    /// Turned by 90 degrees seen from above; vertical directions stay.
    pub const fn clockwise(self) -> Dir {
        match self {
            Dir::North => Dir::East,
            Dir::East => Dir::South,
            Dir::South => Dir::West,
            Dir::West => Dir::North,
            vertical => vertical,
        }
    }

    const fn normal(self) -> (i32, i32, i32) {
        match self {
            Dir::Down => (0, -1, 0),
            Dir::Up => (0, 1, 0),
            Dir::North => (0, 0, -1),
            Dir::South => (0, 0, 1),
            Dir::West => (-1, 0, 0),
            Dir::East => (1, 0, 0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directions_turn_and_step() {
        for dir in Dir::ALL {
            let there = Pos::new(1, 2, 3).step(dir);
            assert_eq!(there.step(dir.opposite()), Pos::new(1, 2, 3));
            assert_eq!(Dir::from_name(dir.name()), Some(dir));
            assert_eq!(Dir::from_face(dir as u32), Some(dir));
        }
        for dir in Dir::HORIZONTAL {
            assert_eq!(dir.clockwise().clockwise(), dir.opposite());
        }
    }

    #[test]
    fn yaw_names_the_looked_at_side() {
        assert_eq!(Dir::from_yaw(0.0), Dir::South);
        assert_eq!(Dir::from_yaw(90.0), Dir::West);
        assert_eq!(Dir::from_yaw(-90.0), Dir::East);
        assert_eq!(Dir::from_yaw(179.0), Dir::North);
        assert_eq!(Dir::from_yaw(-721.0), Dir::South);
    }

    #[test]
    fn points_belong_to_blocks() {
        let at = Vec3 {
            x: -0.5,
            y: 64.5,
            z: 10.5,
        };
        assert_eq!(Pos::containing(at), Pos::new(-1, 64, 10));
    }
}
