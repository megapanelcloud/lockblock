//! The few serverbound packets the scenarios send, written as a client writes them.

use soulshale_plugin::abi::network::packet_state;
use soulshale_plugin::prelude::*;
use soulshale_plugin::{BlockPos, network};

use crate::Step;

/// A side of a block, numbered as in the protocol.
#[allow(dead_code, reason = "all six sides, used or not")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Down = 0,
    Up = 1,
    North = 2,
    South = 3,
    West = 4,
    East = 5,
}

impl Face {
    /// The step from a block to its neighbour on this side.
    pub fn step(self) -> (i32, i32, i32) {
        match self {
            Face::Down => (0, -1, 0),
            Face::Up => (0, 1, 0),
            Face::North => (0, 0, -1),
            Face::South => (0, 0, 1),
            Face::West => (-1, 0, 0),
            Face::East => (1, 0, 0),
        }
    }
}

/// `ServerboundPlayerActionPacket.Action`.
#[derive(Clone, Copy, Debug)]
pub enum Dig {
    Start = 0,
    Stop = 3,
}

/// The fields of a packet in wire order.
struct Body(Vec<u8>);

impl Body {
    fn varint(mut self, value: i32) -> Self {
        let mut rest = value.cast_unsigned();
        loop {
            let byte = (rest & 0x7f) as u8;
            rest >>= 7;
            if rest == 0 {
                self.0.push(byte);
                return self;
            }
            self.0.push(byte | 0x80);
        }
    }

    fn pos(mut self, p: BlockPos) -> Self {
        let packed = ((i64::from(p.x) & 0x3ff_ffff) << 38)
            | ((i64::from(p.z) & 0x3ff_ffff) << 12)
            | (i64::from(p.y) & 0xfff);
        self.0.extend_from_slice(&packed.to_be_bytes());
        self
    }

    fn float(mut self, value: f32) -> Self {
        self.0.extend_from_slice(&value.to_be_bytes());
        self
    }

    fn byte(mut self, value: u8) -> Self {
        self.0.push(value);
        self
    }

    fn short(mut self, value: i16) -> Self {
        self.0.extend_from_slice(&value.to_be_bytes());
        self
    }

    fn string(self, value: &str) -> Self {
        let mut out = self.varint(i32::try_from(value.len()).unwrap_or(0));
        out.0.extend_from_slice(value.as_bytes());
        out
    }
}

/// Sends `fields` as the packet `name` of `player`.
fn feed(player: Uuid, name: &str, fields: impl FnOnce(Body) -> Body) -> Step {
    let id = network::packet_id(packet_state::PLAY, false, name)
        .map_err(|e| format!("packet {name}: {e}"))?;
    let body = fields(Body(Vec::with_capacity(48)).varint(id));
    network::receive(player, &body.0, 0).map_err(|e| format!("feeding {name}: {e}"))
}

/// The client finished loading the world: before it the server ignores what the player does.
pub fn player_loaded(player: Uuid) -> Step {
    feed(player, "player_loaded", |b| b)
}

/// A right click on the middle of a side of a block.
pub fn use_item_on(player: Uuid, off_hand: bool, pos: BlockPos, face: Face, sequence: i32) -> Step {
    let (dx, dy, dz) = face.step();
    // 0.5 plus half a step: the middle of the clicked side.
    let at = |d: i32| 0.5 + 0.5 * d as f32;
    feed(player, "use_item_on", |b| {
        b.varint(i32::from(off_hand))
            .pos(pos)
            .varint(face as i32)
            .float(at(dx))
            .float(at(dy))
            .float(at(dz))
            .byte(0)
            .byte(0)
            .varint(sequence)
    })
}

/// Starts or finishes digging a block.
pub fn player_action(player: Uuid, dig: Dig, pos: BlockPos, face: Face, sequence: i32) -> Step {
    feed(player, "player_action", |b| {
        b.varint(dig as i32)
            .pos(pos)
            .byte(face as u8)
            .varint(sequence)
    })
}

/// The four lines of a sign, from its editor.
pub fn sign_update(player: Uuid, pos: BlockPos, lines: [&str; 4], front: bool) -> Step {
    feed(player, "sign_update", |b| {
        lines
            .iter()
            .fold(b.pos(pos), |b, line| b.string(line))
            .varint(i32::from(front))
    })
}

/// Stands on the ground: in the air a player digs five times slower.
pub fn on_ground(player: Uuid) -> Step {
    feed(player, "move_player_status_only", |b| b.byte(1))
}

/// The pressed keys: only the sneak key matters here.
pub fn player_input(player: Uuid, sneak: bool) -> Step {
    feed(player, "player_input", |b| {
        b.byte(if sneak { 32 } else { 0 })
    })
}

/// Selects a hotbar slot.
pub fn set_carried_item(player: Uuid, slot: i16) -> Step {
    feed(player, "set_carried_item", |b| b.short(slot))
}

/// Closes a menu.
pub fn container_close(player: Uuid, container: i32) -> Step {
    feed(player, "container_close", |b| b.varint(container))
}

/// Presses a button of a menu (3 takes the book of a lectern).
pub fn container_button_click(player: Uuid, container: i32, button: i32) -> Step {
    feed(player, "container_button_click", |b| {
        b.varint(container).varint(button)
    })
}

/// Runs a command as typed in chat.
pub fn chat_command(player: Uuid, line: &str) -> Step {
    feed(player, "chat_command", |b| b.string(line))
}
