//! A scenario's own piece of the flat world, with its players, and how a scenario thread
//! reaches the world: by tasks on the world's owner.

use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use soulshale_plugin::abi::BlockState as RawState;
use soulshale_plugin::nbt::{Compound, Nbt};
use soulshale_plugin::prelude::*;
use soulshale_plugin::{BlockState, Sender, SignSide, WorldHandle, WorldMut, scheduler};

use crate::actor::Actor;
use crate::report::Report;
use crate::{Shared, Step};

/// A place relative to the plot's origin: x to the east, y up from the ground, z to the south.
pub type P = (i32, i32, i32);

/// How long a task on the world may take before the scenario gives up.
const PATIENCE: Duration = Duration::from_secs(30);

/// Runs `f` on the owner of `world` after `delay` ticks and waits for its answer.
pub fn on_world<R: Send + 'static>(
    world: WorldHandle,
    delay: u64,
    f: impl FnOnce(&Ctx<'_>, &WorldMut<'_>) -> Result<R> + Send + 'static,
) -> Step<R> {
    let (answer, wait) = mpsc::sync_channel(1);
    scheduler::run_on(Owner::World(world), delay, move |ctx| {
        let _ = answer.send(f(ctx, &ctx.world(world)));
        Ok(())
    })
    .map_err(|e| format!("scheduling: {e}"))?;
    wait.recv_timeout(PATIENCE)
        .map_err(|_| "the world did not answer".to_owned())?
        .map_err(|e| e.to_string())
}

/// The visible text of a component given as [`Text`].
pub fn plain(text: &Text) -> String {
    fn of(value: &Nbt, out: &mut String) {
        match value {
            Nbt::String(s) => out.push_str(s),
            Nbt::List(parts) => parts.iter().for_each(|p| of(p, out)),
            Nbt::Compound(c) => {
                if let Some(text) = c.get("text") {
                    of(text, out);
                }
                if let Some(extra) = c.get("extra") {
                    of(extra, out);
                }
            }
            _ => {}
        }
    }
    if !text.is_json() {
        return text.as_str().to_owned();
    }
    let mut out = String::new();
    if let Ok(value) = Nbt::from_json(text.as_str()) {
        of(&value, &mut out);
    }
    out
}

/// What a line of a sign grants, as BlockLocker stores it.
#[derive(Clone, Debug)]
pub enum Entry {
    Nobody,
    /// A player with the UUID BlockLocker saved.
    Player(String, Uuid),
    Everyone,
    Redstone,
    Golem,
    Timer(i32),
    Group(String),
    Leader(String),
}

impl Entry {
    /// The line on the sign.
    pub fn line(&self) -> String {
        match self {
            Entry::Nobody => String::new(),
            Entry::Player(name, _) => name.clone(),
            Entry::Everyone => "[Everyone]".to_owned(),
            Entry::Redstone => "[Redstone]".to_owned(),
            Entry::Golem => "[Golem]".to_owned(),
            Entry::Timer(n) => format!("[Timer:{n}]"),
            Entry::Group(name) => format!("[{name}]"),
            Entry::Leader(name) => format!("+{name}+"),
        }
    }

    /// The compound BlockLocker keeps for the line.
    fn saved(&self) -> Compound {
        let c = Compound::new();
        match self {
            Entry::Nobody => c.with("blocklocker:n", ""),
            Entry::Player(name, id) => c.with("blocklocker:n", name.as_str()).with(
                "blocklocker:u",
                Nbt::LongArray(vec![id.hi.cast_signed(), id.lo.cast_signed()]),
            ),
            Entry::Everyone => c.with("blocklocker:e", Nbt::Byte(1)),
            Entry::Redstone => c.with("blocklocker:r", Nbt::Byte(1)),
            Entry::Golem => c.with("blocklocker:go", Nbt::Byte(1)),
            Entry::Timer(n) => c.with("blocklocker:t", Nbt::Int(*n)),
            Entry::Group(name) => c.with("blocklocker:g", name.as_str()),
            Entry::Leader(name) => c.with("blocklocker:l", name.as_str()),
        }
    }
}

/// One scenario's stage.
pub struct Stage {
    pub name: &'static str,
    pub world: WorldHandle,
    pub origin: BlockPos,
    pub report: Arc<Report>,
    pub shared: Arc<Shared>,
    /// Permissions to take back when the scenario ends.
    pub grants: Mutex<Vec<u64>>,
    /// Protects things in the scenarios.
    pub owner: Actor,
    /// A stranger.
    pub other: Actor,
    /// Gets permissions or a line on the sign.
    pub third: Actor,
}

impl Stage {
    /// A place of the plot in the world.
    pub fn at(&self, p: P) -> BlockPos {
        BlockPos {
            x: self.origin.x + p.0,
            y: self.origin.y + p.1,
            z: self.origin.z + p.2,
        }
    }

    /// A point of the plot in the world.
    pub fn point(&self, x: f64, y: f64, z: f64) -> Vec3 {
        Vec3 {
            x: f64::from(self.origin.x) + x,
            y: f64::from(self.origin.y) + y,
            z: f64::from(self.origin.z) + z,
        }
    }

    /// Runs `f` on the world's owner.
    pub fn on<R: Send + 'static>(
        &self,
        f: impl FnOnce(&Ctx<'_>, &WorldMut<'_>) -> Result<R> + Send + 'static,
    ) -> Step<R> {
        on_world(self.world, 0, f)
    }

    /// Lets the world tick on.
    pub fn wait(&self, ticks: u64) -> Step {
        on_world(self.world, ticks, |_, _| Ok(()))
    }

    /// Waits until `f` holds, looking every other tick; whether it did within `ticks`.
    pub fn until(&self, ticks: u64, mut f: impl FnMut() -> Step<bool>) -> Step<bool> {
        let mut left = ticks;
        loop {
            if f()? {
                return Ok(true);
            }
            if left == 0 {
                return Ok(false);
            }
            let step = left.min(2);
            self.wait(step)?;
            left -= step;
        }
    }

    /// Asks `f` once per tick for `ticks` ticks.
    pub fn sample<R: Send + 'static>(
        &self,
        ticks: usize,
        f: impl Fn(&Ctx<'_>, &WorldMut<'_>) -> Result<R> + Send + Sync + 'static,
    ) -> Step<Vec<R>> {
        let world = self.world;
        let seen = Arc::new(Mutex::new(Vec::with_capacity(ticks)));
        let out = Arc::clone(&seen);
        let task = scheduler::every(Owner::World(world), 1, 1, move |ctx| {
            let value = f(ctx, &ctx.world(world))?;
            crate::lock(&out).push(value);
            Ok(())
        })
        .map_err(|e| e.to_string())?;
        self.wait(ticks as u64 + 1)?;
        task.cancel().map_err(|e| e.to_string())?;
        Ok(std::mem::take(&mut *crate::lock(&seen)))
    }

    /// Sets blocks with Vanilla's updates, in order.
    pub fn build(&self, blocks: &[(P, &str)]) -> Step {
        let blocks: Vec<(BlockPos, String)> = blocks
            .iter()
            .map(|(p, s)| (self.at(*p), (*s).to_owned()))
            .collect();
        self.on(move |_, w| {
            for (pos, state) in &blocks {
                w.set_block(*pos, BlockState::parse(state)?)?;
            }
            Ok(())
        })
    }

    /// Sets blocks without updates: doors and beds stand while their halves are placed.
    pub fn build_quietly(&self, blocks: &[(P, &str)]) -> Step {
        let blocks: Vec<(BlockPos, String)> = blocks
            .iter()
            .map(|(p, s)| (self.at(*p), (*s).to_owned()))
            .collect();
        self.on(move |_, w| {
            for (pos, state) in &blocks {
                w.set_block_quietly(*pos, BlockState::parse(state)?)?;
            }
            Ok(())
        })
    }

    /// Fills a box of the plot.
    pub fn fill(&self, from: P, to: P, state: &str) -> Step {
        let (a, b, state) = (self.at(from), self.at(to), state.to_owned());
        self.on(move |_, w| {
            let raw: RawState = BlockState::parse(&state)?.0;
            for y in a.y.min(b.y)..=a.y.max(b.y) {
                for z in a.z.min(b.z)..=a.z.max(b.z) {
                    for x in a.x.min(b.x)..=a.x.max(b.x) {
                        w.set_block_quietly(BlockPos { x, y, z }, BlockState(raw))?;
                    }
                }
            }
            Ok(())
        })
    }

    /// A door of two halves with its lower half at `p`.
    pub fn door(&self, p: P, kind: &str, facing: &str, hinge: &str) -> Step {
        let half =
            |half: &str| format!("minecraft:{kind}[facing={facing},hinge={hinge},half={half}]");
        let (lower, upper) = (half("lower"), half("upper"));
        self.build_quietly(&[(p, lower.as_str()), ((p.0, p.1 + 1, p.2), upper.as_str())])
    }

    /// The id of the block at `p`, without its namespace and properties.
    pub fn kind(&self, p: P) -> Step<String> {
        let state = self.state(p)?;
        let id = state.split('[').next().unwrap_or_default();
        Ok(id.strip_prefix("minecraft:").unwrap_or(id).to_owned())
    }

    /// The state at `p` as text.
    pub fn state(&self, p: P) -> Step<String> {
        let pos = self.at(p);
        self.on(move |_, w| w.block(pos)?.text())
    }

    /// A property of the state at `p`, empty when it has none of that name.
    pub fn prop(&self, p: P, name: &str) -> Step<String> {
        let (pos, name) = (self.at(p), name.to_owned());
        self.on(move |_, w| Ok(w.block(pos)?.property(&name)?.unwrap_or_default()))
    }

    /// Whether the door, gate or trapdoor at `p` is open.
    pub fn is_open(&self, p: P) -> Step<bool> {
        Ok(self.prop(p, "open")? == "true")
    }

    /// The data of the block entity at `p`.
    pub fn nbt(&self, p: P) -> Step<Compound> {
        let pos = self.at(p);
        self.on(move |ctx, w| {
            let bytes = soulshale_plugin::raw::blocks::entity_nbt_bytes(ctx, w.world().0, pos)?;
            Compound::from_bytes(&bytes)
        })
    }

    /// What BlockLocker's format says about the sign at `p`: its `blocklocker:` values.
    pub fn saved(&self, p: P) -> Step<Compound> {
        let data = self.nbt(p)?;
        Ok(data
            .get("PublicBukkitValues")
            .and_then(Nbt::as_compound)
            .cloned()
            .unwrap_or_default())
    }

    /// The saved header of the sign at `p`, `none` without one.
    pub fn header(&self, p: P) -> Step<String> {
        Ok(self
            .saved(p)?
            .get("blocklocker:header")
            .and_then(Nbt::as_str)
            .unwrap_or("none")
            .to_owned())
    }

    /// The four lines of a side of the sign at `p`.
    pub fn lines(&self, p: P, front: bool) -> Step<[String; 4]> {
        let pos = self.at(p);
        self.on(move |_, w| {
            let side = w.block_entity_at(pos).sign_side(front)?;
            Ok([0, 1, 2, 3].map(|i| plain(&side.lines[i])))
        })
    }

    /// Writes the text of a side of the sign at `p`, past every plugin.
    pub fn write(&self, p: P, front: bool, lines: [&str; 4]) -> Step {
        let (pos, lines) = (self.at(p), lines.map(str::to_owned));
        self.on(move |_, w| {
            let side = SignSide {
                lines: lines.map(Text::plain),
                ..SignSide::default()
            };
            w.block_entity_at(pos).set_sign_side(front, &side)
        })
    }

    /// Puts a sign at `p` that is saved as BlockLocker saves it: `header` is `PRIVATE` or
    /// `MORE_USERS`.
    pub fn sign(&self, p: P, state: &str, header: &str, entries: &[Entry]) -> Step {
        self.signs(&[p], state, header, entries)
    }

    /// The same sign at many places, all in one tick.
    pub fn signs(&self, places: &[P], state: &str, header: &str, entries: &[Entry]) -> Step {
        let title = if header == "PRIVATE" {
            "[Private]"
        } else {
            "[More Users]"
        };
        let mut saved = Compound::new().with("blocklocker:header", header);
        let mut lines = [
            title.to_owned(),
            String::new(),
            String::new(),
            String::new(),
        ];
        for i in 0..3 {
            let entry = entries.get(i).cloned().unwrap_or(Entry::Nobody);
            lines[i + 1] = entry.line();
            saved.insert(
                format!("blocklocker:profile_{}", i + 1),
                Nbt::Compound(entry.saved()),
            );
        }
        let blocks: Vec<(P, &str)> = places.iter().map(|p| (*p, state)).collect();
        self.build(&blocks)?;
        let places: Vec<BlockPos> = places.iter().map(|p| self.at(*p)).collect();
        let data = Compound::new().with("PublicBukkitValues", saved).to_bytes();
        self.on(move |ctx, w| {
            let side = SignSide {
                lines: lines.map(Text::plain),
                ..SignSide::default()
            };
            for pos in places {
                w.block_entity_at(pos).set_sign_side(true, &side)?;
                soulshale_plugin::raw::blocks::merge_entity_nbt_bytes(
                    ctx,
                    w.world().0,
                    pos,
                    &data,
                )?;
            }
            Ok(())
        })
    }

    /// A `[Private]` wall sign of the owner at `p`, on the block behind it, with up to two more
    /// entries.
    pub fn private(&self, p: P, facing: &str, more: &[Entry]) -> Step {
        let mut entries = vec![self.owner.entry()];
        entries.extend_from_slice(more);
        self.sign(
            p,
            &format!("minecraft:oak_wall_sign[facing={facing}]"),
            "PRIVATE",
            &entries,
        )
    }

    /// A chest that faces south at `p`, with the owner's sign on its front.
    pub fn private_chest(&self, p: P, more: &[Entry]) -> Step {
        self.build(&[(p, "minecraft:chest[facing=south]")])?;
        self.private((p.0, p.1, p.2 + 1), "south", more)
    }

    /// Puts items into slot 0 of the container at `p`.
    pub fn put(&self, p: P, item: &str, count: u32) -> Step {
        let (pos, item) = (self.at(p), item.to_owned());
        self.on(move |_, w| {
            w.block_entity_at(pos)
                .set_contents(0, &[ItemStack::of(&item, count)?])
        })
    }

    /// How many items the container at `p` holds.
    pub fn items(&self, p: P) -> Step<u32> {
        let pos = self.at(p);
        self.on(move |_, w| {
            let mut sum = 0;
            for stack in w.block_entity_at(pos).contents()? {
                if !stack.is_empty() {
                    sum += stack.count()?;
                }
            }
            Ok(sum)
        })
    }

    /// Spawns an entity.
    pub fn spawn(&self, kind: &str, at: Vec3, nbt: &str) -> Step<Uuid> {
        let (kind, nbt) = (kind.to_owned(), nbt.to_owned());
        self.on(move |_, w| w.spawn(Key::of(&kind)?, at, 0.0, 0.0, &nbt))
    }

    /// Runs a console command on the world; whether it parsed and succeeded.
    pub fn console(&self, line: &str) -> Step<bool> {
        let line = line.to_owned();
        self.on(move |_, w| {
            let result = w.run_command(Sender::Console, &line)?;
            Ok(result.parsed != 0 && result.successes > 0)
        })
    }

    /// Fires `lockblock:check`: whether `player` (nobody: anyone) is refused at `p`.
    pub fn check_event(&self, player: Option<Uuid>, p: P) -> Step<bool> {
        let kind = *self.shared.check_kind.get().ok_or("no event kind")?;
        let pos = self.at(p);
        let who = player.map_or_else(|| "-".to_owned(), crate::actor::hyphenated);
        // The plugin's own events tell how it names the world.
        let world = crate::lock(&self.shared.protects)
            .last()
            .and_then(|seen| seen.payload.splitn(5, ' ').nth(4).map(str::to_owned))
            .unwrap_or_else(|| "minecraft:overworld".to_owned());
        self.on(move |ctx, _| {
            let payload = format!("{who} {} {} {} {world}", pos.x, pos.y, pos.z);
            ctx.fire(kind, payload.as_bytes())
        })
    }

    /// Fires `lockblock:check` with any data: whether it is refused.
    pub fn ask(&self, data: &'static [u8]) -> Step<bool> {
        let kind = *self.shared.check_kind.get().ok_or("no event kind")?;
        self.on(move |ctx, _| ctx.fire(kind, data))
    }

    /// Reports whether `holds`, under `scenario/what`.
    pub fn check(&self, what: &str, holds: bool, expected: &str, got: &str) {
        let name = format!("{}/{what}", self.name);
        if holds {
            self.report.pass(&name);
        } else {
            self.report.fail(&name, expected, got);
        }
    }

    /// Reports whether `got` is `expected`.
    pub fn eq<T: PartialEq + std::fmt::Debug>(&self, what: &str, got: T, expected: T) {
        self.check(
            what,
            got == expected,
            &format!("{expected:?}"),
            &format!("{got:?}"),
        );
    }

    /// Reports whether `got` is true.
    pub fn yes(&self, what: &str, got: bool) {
        self.eq(what, got, true);
    }

    /// Reports whether `got` is false.
    pub fn no(&self, what: &str, got: bool) {
        self.eq(what, got, false);
    }

    /// Reports a check that could not be made.
    pub fn skip(&self, what: &str, why: &str) {
        self.report.skip(&format!("{}/{what}", self.name), why);
    }

    /// Writes down something a person should read.
    pub fn note(&self, what: &str, text: &str) {
        self.report.note(&format!("{}/{what}", self.name), text);
    }
}
