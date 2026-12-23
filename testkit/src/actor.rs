//! A player without a client, and what it can do.

use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering};

use soulshale_plugin::abi::commands::CommandResult;
use soulshale_plugin::abi::fakeplayers::FakePlayerSpec;
use soulshale_plugin::prelude::*;
use soulshale_plugin::raw::fakeplayers;
use soulshale_plugin::{Sender, WorldHandle, abi};

use crate::packets::{self, Dig, Face};
use crate::stage::{Entry, P, Stage, on_world};
use crate::{Opened, Shared, Step, lock};

/// Ticks from a packet to everything it causes: the packet is handled in the next tick, writes
/// of plugins and scheduled block ticks follow in the ones after.
const SETTLE: u64 = 3;

/// A UUID as text, as plugins write it.
pub fn hyphenated(id: Uuid) -> String {
    let hex = format!("{:032x}", id.to_u128());
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

/// A game mode.
#[derive(Clone, Copy, Debug)]
pub enum Mode {
    Survival = 0,
    Creative = 1,
}

/// One player.
#[derive(Clone, Debug)]
pub struct Actor {
    pub name: String,
    pub id: Uuid,
    world: WorldHandle,
    shared: Arc<Shared>,
    sequence: Arc<AtomicI32>,
}

impl Actor {
    /// Joins a player at `at`.
    pub fn join(name: String, number: u32, at: Location, shared: &Arc<Shared>) -> Step<Actor> {
        // Version 4 in form, fixed in value: a run is repeatable.
        let id = Uuid::from_u128(0x10cb_10c0_0000_4000_8000_0000_0000_0000 | u128::from(number));
        let actor = Actor {
            name: name.clone(),
            id,
            world: at.world,
            shared: Arc::clone(shared),
            sequence: Arc::new(AtomicI32::new(1)),
        };
        on_world(at.world, 0, move |ctx, _| {
            let spec = FakePlayerSpec {
                size: soulshale_plugin::record_size::<FakePlayerSpec>(),
                id,
                name: abi::Str::new(&name),
                properties: abi::Str::new(""),
                at,
                view_distance: 3,
            };
            fakeplayers::place(ctx, &spec)
        })?;
        packets::player_loaded(id)?;
        Ok(actor)
    }

    /// Lets the player quit.
    pub fn leave(&self) -> Step {
        let id = self.id;
        on_world(self.world, 0, move |ctx, _| fakeplayers::remove(ctx, id))
    }

    /// Its line on a sign, with its UUID.
    pub fn entry(&self) -> Entry {
        Entry::Player(self.name.clone(), self.id)
    }

    /// Runs `f` on the player.
    fn with<R: Send + 'static>(
        &self,
        f: impl FnOnce(&soulshale_plugin::PlayerMut<'_>) -> Result<R> + Send + 'static,
    ) -> Step<R> {
        let id = self.id;
        on_world(self.world, 0, move |ctx, _| f(&ctx.player(id)))
    }

    fn next(&self) -> i32 {
        self.sequence.fetch_add(1, Ordering::Relaxed)
    }

    /// Back to how a scenario starts: survival, nothing in the inventory, no menu, not sneaking.
    pub fn reset(&self) -> Step {
        packets::player_input(self.id, false)?;
        packets::set_carried_item(self.id, 0)?;
        self.with(|p| {
            p.close_menu()?;
            p.set_game_mode(Mode::Survival as i64)?;
            p.set_invulnerable(true)?;
            for slot in 0..9 {
                p.set_slot(
                    &format!("container.{slot}"),
                    &ItemStack::of("minecraft:air", 1)?,
                )?;
            }
            p.set_slot("weapon.offhand", &ItemStack::of("minecraft:air", 1)?)
        })?;
        lock(&self.shared.opened).remove(&self.id.to_u128());
        lock(&self.shared.editors).remove(&self.id.to_u128());
        Ok(())
    }

    /// Teleports to a point of the plot, looking at the middle of the block `at`.
    pub fn stand(&self, s: &Stage, (x, y, z): (f64, f64, f64), at: P) -> Step {
        let (dx, dy, dz) = (
            f64::from(at.0) + 0.5 - x,
            f64::from(at.1) + 0.5 - (y + 1.62),
            f64::from(at.2) + 0.5 - z,
        );
        let to = Location {
            world: s.world,
            pos: s.point(x, y, z),
            yaw: (-dx).atan2(dz).to_degrees() as f32,
            pitch: (-dy).atan2(dx.hypot(dz)).to_degrees() as f32,
        };
        self.with(move |p| p.teleport(&to))?;
        // The server ignores clicks until the teleport is confirmed.
        s.wait(2)?;
        packets::on_ground(self.id)
    }

    /// Whether mobs see it as prey.
    pub fn vulnerable(&self, on: bool) -> Step {
        self.with(move |p| p.set_invulnerable(!on))
    }

    pub fn mode(&self, mode: Mode) -> Step {
        self.with(move |p| p.set_game_mode(mode as i64))
    }

    /// Takes an item into the main hand (slot 0 of the hotbar).
    pub fn hold(&self, item: &str, count: u32) -> Step {
        let item = item.to_owned();
        self.with(move |p| p.set_slot("container.0", &ItemStack::of(&item, count)?))
    }

    /// Empties the main hand.
    pub fn empty_hand(&self) -> Step {
        self.hold("minecraft:air", 1)
    }

    /// How many items the main hand holds.
    pub fn held(&self) -> Step<u32> {
        self.with(|p| {
            let stack = p.slot("container.0")?;
            if stack.is_empty() {
                Ok(0)
            } else {
                stack.count()
            }
        })
    }

    pub fn sneak(&self, s: &Stage, on: bool) -> Step {
        packets::player_input(self.id, on)?;
        s.wait(2)
    }

    /// Right-clicks the middle of a side of a block with the main hand.
    pub fn click(&self, s: &Stage, p: P, face: Face) -> Step {
        packets::use_item_on(self.id, false, s.at(p), face, self.next())?;
        s.wait(SETTLE)
    }

    /// The menu a right click opens, closed again afterwards.
    pub fn opens(&self, s: &Stage, p: P, face: Face) -> Step<Option<String>> {
        let opened = self.open(s, p, face)?;
        if let Some(menu) = &opened {
            self.close(s, menu)?;
        }
        Ok(opened.map(|o| o.menu))
    }

    /// Right-clicks and leaves the menu open.
    pub fn open(&self, s: &Stage, p: P, face: Face) -> Step<Option<Opened>> {
        lock(&self.shared.opened).remove(&self.id.to_u128());
        self.click(s, p, face)?;
        Ok(lock(&self.shared.opened).remove(&self.id.to_u128()))
    }

    /// Whether a right click opens a menu.
    pub fn can_open(&self, s: &Stage, p: P) -> Step<bool> {
        Ok(self.opens(s, p, Face::South)?.is_some())
    }

    pub fn close(&self, s: &Stage, menu: &Opened) -> Step {
        packets::container_close(self.id, menu.container.cast_signed())?;
        s.wait(1)
    }

    /// Presses a button of the open menu.
    pub fn press(&self, s: &Stage, menu: &Opened, button: i32) -> Step {
        packets::container_button_click(self.id, menu.container.cast_signed(), button)?;
        s.wait(SETTLE)
    }

    /// Breaks a block at once, as creative players do.
    pub fn smash(&self, s: &Stage, p: P) -> Step {
        self.mode(Mode::Creative)?;
        packets::player_action(self.id, Dig::Start, s.at(p), Face::Up, self.next())?;
        s.wait(SETTLE)?;
        self.mode(Mode::Survival)
    }

    /// Digs a block in survival for `ticks` ticks.
    pub fn dig(&self, s: &Stage, p: P, ticks: u64) -> Step {
        packets::player_action(self.id, Dig::Start, s.at(p), Face::South, self.next())?;
        s.wait(ticks)?;
        packets::player_action(self.id, Dig::Stop, s.at(p), Face::South, self.next())?;
        s.wait(SETTLE)
    }

    /// Fills in the editor of a sign.
    pub fn edit(&self, s: &Stage, p: P, front: bool, lines: [&str; 4]) -> Step {
        packets::sign_update(self.id, s.at(p), lines, front)?;
        // The text passes the server's text filter before it lands.
        s.wait(SETTLE + 2)
    }

    /// Whether a sign editor opened since the last look.
    pub fn took_editor(&self) -> bool {
        lock(&self.shared.editors)
            .remove(&self.id.to_u128())
            .is_some()
    }

    /// Places a sign by hand (sneaking, so the block behind is not used) and writes it.
    pub fn write_sign(&self, s: &Stage, on: P, face: Face, lines: [&str; 4]) -> Step<P> {
        self.hold("minecraft:oak_sign", 1)?;
        self.sneak(s, true)?;
        self.click(s, on, face)?;
        self.sneak(s, false)?;
        self.empty_hand()?;
        let step = face.step();
        let at = (on.0 + step.0, on.1 + step.1, on.2 + step.2);
        self.edit(s, at, true, lines)?;
        Ok(at)
    }

    /// Gives or denies a permission until the scenario ends.
    pub fn grant(&self, s: &Stage, node: &str, value: bool) -> Step {
        let grant = soulshale_plugin::raw::commands::grant(self.id, node, value, 0)
            .map_err(|e| format!("grant {node}: {e}"))?;
        lock(&s.grants).push(grant);
        Ok(())
    }

    /// Runs a command as the player and tells how it ended.
    pub fn command(&self, line: &str) -> Step<CommandResult> {
        let (id, line) = (self.id, line.to_owned());
        on_world(self.world, 0, move |_, w| {
            w.run_command(Sender::Player(id), &line)
        })
    }

    /// Runs a command as the player; whether it was allowed, parsed and succeeded.
    pub fn runs(&self, line: &str) -> Step<bool> {
        let result = self.command(line)?;
        Ok(result.parsed != 0 && result.successes > 0)
    }

    /// Types a command in chat, as a client does.
    pub fn types(&self, s: &Stage, line: &str) -> Step {
        packets::chat_command(self.id, line)?;
        s.wait(SETTLE)
    }

    /// A text with this player's placeholders filled in.
    pub fn resolve(&self, text: &str) -> Step<String> {
        soulshale_plugin::services::resolve_placeholders(Some(self.id), text)
            .map_err(|e| e.to_string())
    }
}
