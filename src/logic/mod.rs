//! The rules, without calls into the server: all of it runs in unit tests. Nothing here uses
//! another part of the plugin.

pub mod cache;
pub mod doors;
pub mod finder;
pub mod last_seen;
pub mod piston;
pub mod pos;
pub mod sign;
pub mod states;
