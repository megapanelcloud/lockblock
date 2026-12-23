//! What the handlers share.
//!
//! The server calls the plugin from every world at once. No lock here is held while the
//! server is asked for something.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, PoisonError, RwLock};

use soulshale_plugin::services::{self, Action};
use soulshale_plugin::{Ctx, Error, Player, Result, Subscription, Uuid, World, WorldHandle, raw};

use crate::access::{Rules, Visitor};
use crate::config::{Attack, DEFAULTS, ServerConfig, Values};
use crate::logic::cache::{Cache, Machines};
use crate::logic::doors::Timers;
use crate::logic::finder::{Blocks, Finder, Protection, Search};
use crate::logic::pos::{Dir, Pos};
use crate::logic::sign::{Entry, Profile, format_uuid};
use crate::logic::states::{Class, Info};
use crate::permissions as node;
use crate::players::Players;
use crate::settings::Settings;
use crate::world::{self, View};

/// The state of the plugin.
#[derive(Debug)]
pub struct State {
    settings: RwLock<Option<Arc<Settings>>>,
    /// What machines may do, for a few seconds.
    pub cache: Cache,
    /// The players who are online.
    pub players: Players,
    /// Who may use what.
    pub rules: Rules,
    /// The doors that will close.
    pub timers: Timers,
    /// The kind of the event `lockblock:protect`.
    protect_event: u32,
    /// The handlers that only keep attacks out, with those attacks.
    guards: OnceLock<Vec<(Subscription, &'static [Attack])>>,
    /// Lets one reload run at a time.
    reloading: AtomicBool,
}

impl State {
    /// The state before the worlds exist.
    pub fn new(protect_event: u32) -> State {
        State {
            settings: RwLock::default(),
            cache: Cache::default(),
            players: Players::default(),
            rules: Rules::default(),
            timers: Timers::default(),
            protect_event,
            guards: OnceLock::new(),
            reloading: AtomicBool::default(),
        }
    }

    /// The settings; `None` before the plugin is enabled.
    pub fn settings(&self) -> Option<Arc<Settings>> {
        self.settings
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Looks into the settings without keeping them. `f` must not ask the server.
    pub fn peek<R>(&self, f: impl FnOnce(&Settings) -> R) -> Option<R> {
        self.settings
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .as_deref()
            .map(f)
    }

    /// Notes the handlers that can rest while the config lets their attacks through.
    pub fn set_guards(&self, guards: Vec<(Subscription, &'static [Attack])>) {
        // `load` runs once.
        let _ = self.guards.set(guards);
    }

    /// Looks everything up again for the values of the config the server has read.
    pub fn apply(&self) -> Result<()> {
        let mut warn = |text: String| soulshale_plugin::warn!("config.toml: {text}");
        let values = Values::read(&ServerConfig, &mut warn);
        let settings = Arc::new(Settings::build(values, &mut warn)?);
        let allow = settings.values.allow;
        soulshale_plugin::info!(
            "{} block types can be protected ({} KiB of block states)",
            settings.protectable,
            settings.states.bytes() / 1024
        );
        *self
            .settings
            .write()
            .unwrap_or_else(PoisonError::into_inner) = Some(settings);
        self.cache.clear();
        for (handler, attacks) in self.guards.get().into_iter().flatten() {
            let needed = attacks.iter().any(|&a| !allow.allows(a));
            raw::events::set_armed(handler.0, needed)?;
        }
        Ok(())
    }

    /// Reads `config.toml` again. The settings stay as they are when it is broken.
    pub fn reload(&self) -> Result<()> {
        if self.reloading.swap(true, Ordering::Acquire) {
            return Err(Error::msg("a reload is already running"));
        }
        let result = raw::data::config_load(DEFAULTS).and_then(|()| self.apply());
        self.reloading.store(false, Ordering::Release);
        result
    }

    /// What machines may do with a block.
    pub fn machines(&self, view: &View<'_>, pos: Pos) -> Machines {
        self.cache
            .get(view.world, pos, 0, || answer(&view.finder(), pos))
    }

    /// What machines may do with a door or attachable now. Only the other half of the door,
    /// asked in the same tick, gets the answer from memory.
    pub fn machines_at_door(&self, view: &View<'_>, pos: Pos, info: Info) -> Machines {
        let pos = if info.upper() {
            pos.step(Dir::Down)
        } else {
            pos
        };
        let tick = raw::worlds::game_time(view.ctx, view.world).unwrap_or(0);
        // The low bits are enough: an answer lives for one tick.
        #[allow(clippy::cast_possible_truncation, reason = "see above")]
        let moment = (tick as u32).wrapping_add(1);
        self.cache
            .get(view.world, pos, moment, || answer(&view.finder(), pos))
    }

    /// Writes the current names of players, their UUIDs once the server knows them, and
    /// outdated saved data to the signs of a protection.
    pub fn update_signs(&self, view: &View<'_>, protection: &mut Protection) {
        let tags = &view.settings.values.tags;
        for sign in &mut protection.signs {
            let mut changed = sign.stale;
            for entry in &mut sign.entries {
                let Profile::Player { name, uuid } = &entry.profile else {
                    continue;
                };
                let current = match uuid {
                    Some(uuid) => {
                        let id = Uuid::from_u128(*uuid);
                        Player::new(id).name().ok().map(|name| (name, id))
                    }
                    None if name.is_empty() => None,
                    None => Player::find(name)
                        .ok()
                        .and_then(|p| Some((p.name().ok()?, p.uuid()))),
                };
                if let Some((current, id)) = current
                    && (uuid.is_none() || current != *name)
                {
                    *entry = Entry::new(tags, Profile::player(current, Some(id.to_u128())));
                    changed = true;
                }
            }
            if changed {
                match view.save_sign(sign) {
                    Ok(()) => sign.stale = false,
                    Err(e) => {
                        soulshale_plugin::warn!("cannot write the sign at {:?}: {e}", sign.pos)
                    }
                }
                self.cache.clear();
            }
        }
    }

    /// Whether a player may create a protection of a class.
    pub fn may_protect(who: &Visitor, class: Class) -> bool {
        who.can(node::PROTECT)
            && match class {
                Class::Container => who.can(node::PROTECT_CONTAINER),
                Class::Door => who.can(node::PROTECT_DOOR),
                Class::Attachable => who.can(node::PROTECT_ATTACHABLE),
                Class::None | Class::Sign => false,
            }
    }

    /// Whether other plugins let a player build at a position (regions, claims).
    pub fn may_build(who: &Visitor, pos: Pos) -> bool {
        // Without an answer nobody may be kept from building.
        services::may(Some(who.uuid), Action::Place, World(who.world), pos.into()).unwrap_or(true)
    }

    /// Tells other plugins that a player is about to protect a block; `false` when one of
    /// them refuses.
    pub fn announce(&self, ctx: &Ctx<'_>, who: &Visitor, block: Pos) -> Result<bool> {
        let world = world::names(who.world).ok_or_else(|| Error::msg("the world is gone"))?;
        let data = format!(
            "{} {} {} {} {}",
            format_uuid(who.uuid.to_u128()),
            block.x,
            block.y,
            block.z,
            world.dimension
        );
        Ok(!ctx.fire(self.protect_event, data.as_bytes())?)
    }
}

/// The blocks of a world for a handler; `None` before the plugin is enabled.
#[macro_export]
#[doc(hidden)]
macro_rules! view {
    ($state:expr, $ctx:expr, $world:expr => $settings:ident, $view:ident) => {
        let Some($settings) = $state.settings() else {
            return Ok(());
        };
        let $view = $crate::world::View::new($ctx, $world, &$settings);
    };
}

/// The world of an online player.
pub fn world_of(player: Uuid) -> Result<WorldHandle> {
    Player::new(player).info().map(|info| info.world)
}

/// Searches the protection of a block for what it lets machines do.
fn answer<B: Blocks>(finder: &Finder<'_, B>, pos: Pos) -> Machines {
    match finder.find(pos, Search::Main) {
        None => Machines::FREE,
        Some(p) => Machines {
            protected: true,
            redstone: p.lets_redstone(),
            golems: p.lets_golems(),
            everyone: p.lets_everyone(),
        },
    }
}
