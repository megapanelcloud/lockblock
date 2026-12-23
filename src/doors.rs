//! Opens and closes protected doors, trapdoors and fence gates.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::{Arc, Mutex, PoisonError};

use soulshale_plugin::abi::blocks::set_mode;
use soulshale_plugin::abi::players::{SoundSpec, sound_source};
use soulshale_plugin::abi::worlds::Broadcast;
use soulshale_plugin::abi::{self, Str};
use soulshale_plugin::{
    BlockState, Ctx, Owner, Result, Uuid, Vec3, World, WorldHandle, keep_awake, raw, record_size,
    scheduler,
};

use crate::finder::{Blocks, Protection, Search};
use crate::pos::{Dir, Pos};
use crate::state::State;
use crate::states::{Class, split_state};
use crate::world::View;

type Place = (u32, u32, Pos);

/// The doors that will close. Only the last time a door was opened counts.
#[derive(Debug, Default)]
pub struct Timers(Mutex<(u64, HashMap<Place, u64>)>);

impl Timers {
    fn start(&self, place: Place) -> u64 {
        let mut timers = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        timers.0 += 1;
        let ticket = timers.0;
        timers.1.insert(place, ticket);
        ticket
    }

    /// Whether no door will close.
    fn is_empty(&self) -> bool {
        let timers = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        timers.1.is_empty()
    }

    /// Whether the timer with this ticket still counts; it is over then.
    fn finish(&self, place: Place, ticket: u64) -> bool {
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

/// Who hears a door.
#[derive(Clone, Copy, Debug)]
pub enum Sound {
    /// Nobody.
    Silent,
    /// Everybody but the player whose client plays it itself, unless it is made of iron:
    /// clients leave iron doors to the server.
    ClickedBy(Uuid),
    /// Everybody.
    Everybody,
}

/// Whether a protection can be opened.
pub fn is_open(view: &View<'_>, protection: &Protection) -> Option<bool> {
    let info = view.info(*protection.blocks.first()?);
    (info.openable() && protection.class != Class::Container).then_some(info.open())
}

/// Opens or closes every part of a protection. `towards` is the direction the player who
/// opens it looks in: fence gates swing away from them.
pub fn set_open(
    view: &View<'_>,
    protection: &Protection,
    open: bool,
    towards: Option<Dir>,
    sound: Sound,
) -> Result<()> {
    let mut heard = false;
    let main = protection.blocks.iter().copied();
    // A trapdoor on a trapdoor moves with it, as in BlockLocker.
    let support = (protection.class == Class::Attachable)
        .then(|| protection.blocks.first())
        .flatten()
        .and_then(|&p| Some(p.step(view.info(p).support()?)));
    for pos in main.chain(support) {
        let info = view.info(pos);
        if !info.openable() || info.open() == open || info.class() == Class::Container {
            continue;
        }
        let Some(state) = view.state(pos).map(BlockState) else {
            continue;
        };
        let name = state.text()?;
        let (name, _) = split_state(&name);
        let mut state = state.with_property("open", if open { "true" } else { "false" })?;
        if let Some(towards) = towards.filter(|_| open && name.ends_with("_fence_gate"))
            && state.property("facing")?.as_deref() == Some(towards.opposite().name())
        {
            state = state.with_property("facing", towards.name())?;
        }
        raw::blocks::set(view.ctx, view.world, pos.into(), state.0, set_mode::UPDATE)?;
        if !heard {
            heard = true;
            play(view, pos, name, open, sound)?;
        }
    }
    Ok(())
}

/// The sound of a door, trapdoor or gate.
fn sound_name(block: &str, open: bool) -> Option<String> {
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

fn play(view: &View<'_>, pos: Pos, block: &str, open: bool, sound: Sound) -> Result<()> {
    let except = match sound {
        Sound::Silent => return Ok(()),
        Sound::ClickedBy(player) if !block.contains(":iron_") => player,
        Sound::ClickedBy(_) | Sound::Everybody => Uuid::NIL,
    };
    let Some(name) = sound_name(block, open) else {
        return Ok(());
    };
    let spec = SoundSpec {
        size: record_size::<SoundSpec>(),
        sound: Str::new(&name),
        source: sound_source::BLOCK,
        pos: Vec3 {
            x: f64::from(pos.x) + 0.5,
            y: f64::from(pos.y) + 0.5,
            z: f64::from(pos.z) + 0.5,
        },
        volume: 1.0,
        pitch: 1.0,
        seed: 0,
    };
    let to = Broadcast {
        size: abi::size_of::<Broadcast>(),
        range: 0.0,
        except,
    };
    raw::worlds::play_sound(view.world, &spec, &to)
}

impl State {
    /// Closes an opened protection after the seconds of its `[Timer:X]` line or the config.
    pub fn close_later(self: &Arc<State>, view: &View<'_>, protection: &Protection) -> Result<()> {
        let seconds = protection
            .timer()
            .map_or(view.settings.values.close_after, u32::from);
        let Some(&pos) = protection.blocks.first().filter(|_| seconds > 0) else {
            return Ok(());
        };
        let world = view.world;
        let place = (world.index, world.generation, pos);
        let ticket = self.timers.start(place);
        // A server that sleeps while nobody is online would forget the door.
        keep_awake(true)?;
        let state = Arc::clone(self);
        scheduler::run_on(
            Owner::of_block(world, pos.into()),
            u64::from(seconds) * 20,
            move |ctx| {
                if !state.timers.finish(place, ticket) {
                    return Ok(());
                }
                if state.timers.is_empty() {
                    keep_awake(false)?;
                }
                if raw::blocks::get(ctx, world, pos.into()).is_ok() {
                    return state.close(ctx, world, pos, Sound::Everybody);
                }
                // Nobody is near any more: the door still closes.
                let again = Arc::clone(&state);
                World(world).request_chunk(pos.x >> 4, pos.z >> 4, false, move |ctx| {
                    again.close(ctx, world, pos, Sound::Silent)
                })
            },
        )?;
        Ok(())
    }

    /// Closes the protected door, trapdoor or gate at a position, if there still is one.
    pub fn close(&self, ctx: &Ctx<'_>, world: WorldHandle, pos: Pos, sound: Sound) -> Result<()> {
        crate::view!(self, ctx, world => settings, view);
        match view.finder().find(pos, Search::Main) {
            Some(protection) if protection.class != Class::Container => {
                set_open(&view, &protection, false, None, sound)
            }
            _ => Ok(()),
        }
    }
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
