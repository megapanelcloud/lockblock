//! What is played. Every scenario has a plot of its own: the origin is the block of air above the
//! grass, the players stand three blocks south of it and look at it.

mod bypass;
mod containers;
mod data;
mod doors;
mod misc;
mod mobs;
pub mod probe;
mod signs;
mod vanilla;
mod world;

use crate::Step;
use crate::stage::Stage;

/// A named scenario.
pub struct Scenario {
    pub name: &'static str,
    pub run: fn(&Stage) -> Step,
}

const fn of(name: &'static str, run: fn(&Stage) -> Step) -> Scenario {
    Scenario { name, run }
}

/// Every scenario, the slow ones first so that they run beside the others.
pub const ALL: &[Scenario] = &[
    of("mob.golem_vanilla", mobs::golem_vanilla),
    of("mob.golem_source", mobs::golem_source),
    of("mob.golem_target", mobs::golem_target),
    of("mob.golem_allowed", mobs::golem_allowed),
    of("mob.villager_vanilla", mobs::villager_vanilla),
    of("mob.villager", mobs::villager),
    of("mob.zombie", mobs::zombie),
    of("mob.enderman", mobs::enderman),
    of("probe.villager", probe::villager),
    of("probe.golem", probe::golem),
    of("probe.physics", probe::physics),
    of("probe.sign_change", probe::sign_change),
    of("container.kinds", containers::kinds),
    of("vanilla.use", vanilla::use_blocks),
    of("vanilla.sneak", vanilla::sneak),
    of("vanilla.sign", vanilla::sign),
    of("vanilla.break", vanilla::breaking),
    of("vanilla.lectern", vanilla::lectern),
    of("container.auto_sign", containers::auto_sign),
    of("container.auto_sign_top", containers::auto_sign_top),
    of("container.auto_sign_water", containers::auto_sign_water),
    of("container.no_permission", containers::no_permission),
    of("container.access", containers::access),
    of("container.tags", containers::tags),
    of("container.double", containers::double),
    of("container.break", containers::breaking),
    of("container.place", containers::place),
    of("container.lectern", containers::lectern),
    of("sign.handwritten", signs::handwritten),
    of("sign.more_users", signs::more_users),
    of("sign.second_private", signs::second_private),
    of("sign.foreign", signs::foreign),
    of("sign.edit", signs::edit),
    of("data.blocklocker", data::blocklocker),
    of("data.lockette", data::lockette),
    of("data.renamed", data::renamed),
    of("data.back_side", data::back_side),
    of("door.double", doors::double),
    of("door.iron", doors::iron),
    of("door.timer", doors::timer),
    of("door.redstone", doors::redstone),
    of("door.place", doors::place),
    of("door.break", doors::breaking),
    of("attachable.gate", doors::gate),
    of("attachable.trapdoor", doors::trapdoor),
    of("world.hopper", world::hopper),
    of("world.hopper_cart", world::hopper_cart),
    of("world.explosion", world::explosion),
    of("world.piston", world::piston),
    of("world.dragon", world::dragon),
    of("bypass.floor", bypass::floor),
    of("bypass.attached", bypass::attached),
    of("bypass.hung_on", bypass::hung_on),
    of("bypass.machines", bypass::machines),
    of("bypass.honey", bypass::honey),
    of("bypass.nobody", bypass::nobody),
    of("bypass.shared_block", bypass::shared_block),
    of("bypass.copper", bypass::copper),
    of("bypass.copper_door", bypass::copper_door),
    of("bypass.shelf", bypass::shelf),
    of("bypass.dropper", bypass::dropper),
    of("bypass.wind", bypass::wind),
    of("command.set", misc::set),
    of("command.info_reload", misc::info_reload),
    of("placeholders", misc::placeholders),
    of("event.protect", misc::protect_event),
    of("event.check", misc::check_event),
];
