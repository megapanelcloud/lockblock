//! Live tests for LockBlock. Players without a client join the server and send the packets a
//! real client sends, so every check takes the way a player takes. Only for test servers.
//!
//! - `lbtest run [filter]` runs the scenarios whose name contains `filter`.
//! - `lbtest list` names them.
//! - `lbtest bench [seconds]` measures ticks under load, with and without protections.
//!
//! Scenarios are plain functions on threads of this plugin. Each touches the world only through
//! short tasks on the world's owner and waits in between, so nothing here holds up a tick.

#![forbid(unsafe_code)]

mod actor;
mod bench;
mod packets;
mod report;
mod runner;
mod scenarios;
mod stage;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use soulshale_plugin::prelude::*;

/// What a step of a scenario answers: the error ends the scenario and is reported.
pub type Step<T = ()> = std::result::Result<T, String>;

/// A menu the server opened for a player.
#[derive(Clone, Debug)]
pub struct Opened {
    pub menu: String,
    pub container: u32,
}

/// A `lockblock:protect` event as it arrived.
#[derive(Clone, Debug)]
pub struct Vetoable {
    pub payload: String,
}

/// What the event handlers and the scenario threads share.
#[derive(Debug, Default)]
pub struct Shared {
    /// The last menu opened per player, until the scenario takes it.
    opened: Mutex<HashMap<u128, Opened>>,
    /// The players whose sign editor opened.
    editors: Mutex<HashMap<u128, BlockPos>>,
    /// The players whose new protections this plugin vetoes.
    vetoes: Mutex<Vec<u128>>,
    /// The `lockblock:protect` events seen.
    protects: Mutex<Vec<Vetoable>>,
    /// What the `probe.*` scenarios share with their handlers.
    probe: scenarios::probe::Probe,
    /// The animals of a measurement.
    animals: Mutex<Vec<Uuid>>,
    /// Repeating tasks of a measurement, cancelled after it.
    tasks: Mutex<Vec<soulshale_plugin::scheduler::TaskId>>,
    /// The kind of `lockblock:check`.
    check_kind: std::sync::OnceLock<u32>,
    /// Whether a run or a measurement is going on.
    busy: AtomicBool,
}

/// Locks, whatever happened to an earlier holder.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

type Cmd = Command<TestKit, soulshale_plugin::Concurrent>;

struct TestKit {
    shared: Arc<Shared>,
}

impl TestKit {
    /// Starts `work` on a thread of its own, one at a time.
    fn start(
        &self,
        name: &str,
        work: impl FnOnce(Arc<Shared>) + Send + 'static,
    ) -> Result<&'static str> {
        if self.shared.busy.swap(true, Ordering::AcqRel) {
            return Ok("LBTEST a run is going on already");
        }
        let shared = Arc::clone(&self.shared);
        let spawned = std::thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || {
                work(Arc::clone(&shared));
                shared.busy.store(false, Ordering::Release);
            });
        if let Err(e) = spawned {
            self.shared.busy.store(false, Ordering::Release);
            soulshale_plugin::error!("cannot start a thread: {e}");
            return Ok("LBTEST cannot start");
        }
        Ok("LBTEST started")
    }
}

impl ConcurrentPlugin for TestKit {
    fn load(load: &mut Load<Self, soulshale_plugin::Concurrent>) -> Result<Self> {
        let shared = Arc::new(Shared::default());
        let _ = shared.check_kind.set(load.event_kind("lockblock:check")?);

        load.on::<event::InventoryOpen>()
            .priority(Priority::MONITOR)
            .ignore_cancelled()
            .handle(|this, _ctx, e| {
                let opened = Opened {
                    menu: e.menu_type().to_owned(),
                    container: e.container(),
                };
                lock(&this.shared.opened).insert(e.player().to_u128(), opened);
                Ok(())
            })?;
        load.on::<event::action::OpenSign>()
            .priority(Priority::MONITOR)
            .ignore_cancelled()
            .handle(|this, _ctx, e| {
                lock(&this.shared.editors).insert(e.entity().to_u128(), e.pos());
                Ok(())
            })?;
        load.on_custom("lockblock:protect")?
            .handle(|this, _ctx, e| {
                let payload = String::from_utf8_lossy(e.data()).into_owned();
                let vetoed = lock(&this.shared.vetoes)
                    .iter()
                    .any(|id| payload.starts_with(&actor::hyphenated(Uuid::from_u128(*id))));
                lock(&this.shared.protects).push(Vetoable { payload });
                if vetoed {
                    e.cancel();
                }
                Ok(())
            })?;

        scenarios::probe::register(load, &shared)?;

        load.command(
            Cmd::literal("lbtest")
                .requires_level(4)
                .then(
                    Cmd::literal("run")
                        .executes(|this, _ctx, inv| {
                            let answer = this.start("lbtest", |shared| runner::run(&shared, ""))?;
                            inv.reply(&Text::plain(answer))?;
                            Ok(1)
                        })
                        .then(Cmd::argument("filter", ArgType::GreedyString).executes(
                            |this, _ctx, inv| {
                                let filter = inv.string("filter").unwrap_or_default().to_owned();
                                let answer = this
                                    .start("lbtest", move |shared| runner::run(&shared, &filter))?;
                                inv.reply(&Text::plain(answer))?;
                                Ok(1)
                            },
                        )),
                )
                .then(Cmd::literal("list").executes(|_this, _ctx, inv| {
                    let names: Vec<&str> = scenarios::ALL.iter().map(|s| s.name).collect();
                    inv.reply(&Text::plain(names.join(" ")))?;
                    Ok(1)
                }))
                .then(
                    Cmd::literal("bench")
                        .executes(|this, _ctx, inv| {
                            let answer = this.start("lbbench", |shared| bench::run(&shared, 10))?;
                            inv.reply(&Text::plain(answer))?;
                            Ok(1)
                        })
                        .then(
                            Cmd::argument(
                                "seconds",
                                ArgType::Integer {
                                    min: Some(2),
                                    max: Some(120),
                                },
                            )
                            .executes(|this, _ctx, inv| {
                                let seconds =
                                    inv.int("seconds").and_then(|s| u32::try_from(s).ok());
                                let answer = this.start("lbbench", move |shared| {
                                    bench::run(&shared, seconds.unwrap_or(10));
                                })?;
                                inv.reply(&Text::plain(answer))?;
                                Ok(1)
                            }),
                        ),
                ),
        )?;
        Ok(TestKit { shared })
    }
}

soulshale_plugin::export_plugin!(concurrent TestKit);
