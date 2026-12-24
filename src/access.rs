//! Who may use a protection.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use soulshale_plugin::abi::commands::permission_default;
use soulshale_plugin::scoreboard::Team;
use soulshale_plugin::services::Groups;
use soulshale_plugin::{OfflinePlayer, Player, Uuid, WorldHandle, raw, scheduler};

use crate::logic::finder::Protection;
use crate::logic::last_seen::LastSeen;
use crate::logic::sign::{Profile, same_word};
use crate::permissions as node;
use crate::world;

/// Names of groups come from signs: only so many get a permission node of their own.
const MAX_NODES: usize = 512;

/// What a player may do with a protection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// The owner: also changes signs.
    Owner,
    /// Named on a sign.
    Allowed,
    /// The owner was away for too long.
    Expired,
    /// Not named, but has the bypass permission.
    Bypassed,
    /// Kept out.
    Denied,
}

impl Access {
    /// Whether the block may be used.
    pub const fn is_allowed(self) -> bool {
        !matches!(self, Access::Denied)
    }

    /// Its name for placeholders.
    pub const fn name(self) -> &'static str {
        match self {
            Access::Owner => "owner",
            Access::Allowed => "allowed",
            Access::Expired => "expired",
            Access::Bypassed => "bypassed",
            Access::Denied => "denied",
        }
    }
}

/// A player in a world.
#[derive(Clone, Debug)]
pub struct Visitor {
    /// The UUID.
    pub uuid: Uuid,
    /// The name.
    pub name: String,
    /// The world.
    pub world: WorldHandle,
}

impl Visitor {
    /// An online player; `None` for one who just left.
    pub fn of(uuid: Uuid, world: WorldHandle) -> Option<Visitor> {
        let name = Player::new(uuid).name().ok()?;
        Some(Visitor { uuid, name, world })
    }

    /// Whether the player has a permission.
    pub fn can(&self, node: &str) -> bool {
        Player::new(self.uuid).has_permission(node).unwrap_or(false)
    }
}

/// The checks against groups.
#[derive(Debug, Default)]
pub struct Rules {
    /// Group nodes the server knows a default of.
    nodes: Mutex<HashSet<String>>,
    logins: Arc<Mutex<LastSeen>>,
}

impl Rules {
    /// Whether the player owns a protection. One without an owner belongs to everybody.
    pub fn is_owner(&self, protection: &Protection, who: &Visitor) -> bool {
        protection
            .owner()
            .is_none_or(|owner| self.names(&owner.profile, who))
    }

    /// What the player may do with a protection.
    pub fn access(&self, protection: &Protection, who: &Visitor, expiry_days: u32) -> Access {
        if self.is_owner(protection, who) {
            Access::Owner
        } else if protection.profiles().any(|p| self.names(p, who)) {
            Access::Allowed
        } else if self.is_expired(protection, expiry_days) {
            Access::Expired
        } else if who.can(node::BYPASS) {
            Access::Bypassed
        } else {
            Access::Denied
        }
    }

    /// Whether a player who is not on the server may use a protection. Only a UUID on a sign
    /// counts: a name alone cannot be told apart from somebody else's.
    pub fn lets_absent(&self, protection: &Protection, uuid: u128, expiry_days: u32) -> bool {
        protection.owner().is_none()
            || protection.profiles().any(|p| counts_absent(p, uuid))
            || self.is_expired(protection, expiry_days)
    }

    /// Whether the owner stayed away so long that the protection keeps nobody out. Until the
    /// owner's last login is read, it does not.
    pub fn is_expired(&self, protection: &Protection, days: u32) -> bool {
        if days == 0 {
            return false;
        }
        let Some(Profile::Player {
            uuid: Some(uuid), ..
        }) = protection.owner().map(|o| &o.profile)
        else {
            return false;
        };
        let Some(now) = now() else {
            return false;
        };
        self.last_seen(*uuid, now)
            .is_some_and(|seen| away_too_long(seen, now, days))
    }

    fn last_seen(&self, owner: u128, now: i64) -> Option<i64> {
        let lock = |logins: &Mutex<LastSeen>| {
            logins
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .look_up(owner, now)
        };
        let (seen, read) = lock(&self.logins);
        if read {
            let logins = Arc::clone(&self.logins);
            let task = scheduler::run_async(move || {
                let seen = OfflinePlayer::of(Uuid::from_u128(owner))
                    .play_times()
                    .inspect_err(|e| soulshale_plugin::warn!("cannot read a last login: {e}"))
                    .ok()
                    .flatten()
                    .map(|times| times.last_seen)
                    .filter(|&at| at > 0);
                logins
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .read(owner, seen, now);
            });
            if let Err(e) = task {
                soulshale_plugin::warn!("cannot read a last login: {e}");
            }
        }
        seen
    }

    fn names(&self, profile: &Profile, who: &Visitor) -> bool {
        match profile {
            Profile::Player { name, uuid } => is_player(name, *uuid, who.uuid, &who.name),
            Profile::Everyone => true,
            Profile::Group(group) => {
                in_team(&who.name, group)
                    || in_group(who, group)
                    || self.has_group_node(who, node::GROUP, group)
            }
            Profile::Leader(group) => self.has_group_node(who, node::LEADER, group),
            Profile::Redstone | Profile::Golem | Profile::Timer(_) => false,
        }
    }

    /// `lockblock.group.<name>` and `lockblock.leader.<name>`. Operators have every permission
    /// nobody registered, and would be in every group: the node is registered for them first.
    fn has_group_node(&self, who: &Visitor, prefix: &str, group: &str) -> bool {
        let group = group.to_lowercase();
        if !group
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
        {
            return false;
        }
        let node = format!("{prefix}{group}");
        let player = Player::new(who.uuid);
        if player.info().map_or(true, |info| info.op_level > 0) && !self.is_known(&node) {
            return false;
        }
        player.has_permission(&node).unwrap_or(false)
    }

    /// Registers a node; `false` when there are too many.
    fn is_known(&self, node: &str) -> bool {
        {
            let nodes = self.nodes.lock().unwrap_or_else(PoisonError::into_inner);
            if nodes.contains(node) {
                return true;
            }
            if nodes.len() >= MAX_NODES {
                return false;
            }
        }
        let denied = permission_default::FALSE;
        if raw::commands::register_permission(node, denied).is_err() {
            return false;
        }
        self.nodes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(node.to_owned());
        true
    }
}

/// Whether a line of a sign means a player who is not on the server.
pub fn counts_absent(profile: &Profile, player: u128) -> bool {
    match profile {
        Profile::Player { uuid, .. } => *uuid == Some(player),
        Profile::Everyone => true,
        _ => false,
    }
}

/// Whether a line with a name (and, once known, a UUID) means a player.
fn is_player(name: &str, uuid: Option<u128>, player: Uuid, player_name: &str) -> bool {
    match uuid {
        Some(uuid) => uuid == player.to_u128(),
        None => !name.is_empty() && name.eq_ignore_ascii_case(player_name),
    }
}

fn in_team(player: &str, group: &str) -> bool {
    Team::of_holder(player)
        .ok()
        .flatten()
        .is_some_and(|team| same_word(team.name(), group))
}

fn in_group(who: &Visitor, group: &str) -> bool {
    let folder = world::names(who.world)
        .map(|n| n.folder)
        .unwrap_or_default();
    Groups::of(who.uuid, &folder)
        .unwrap_or_default()
        .iter()
        .any(|g| same_word(g, group))
}

/// The time in milliseconds, as the server counts logins.
fn now() -> Option<i64> {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    i64::try_from(since.as_millis()).ok()
}

const fn away_too_long(seen: i64, now: i64, days: u32) -> bool {
    now.saturating_sub(seen) > days as i64 * 86_400_000
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_count_until_the_uuid_is_known() {
        let alex = Uuid::from_u128(7);
        assert!(is_player("alex", None, alex, "Alex"));
        assert!(!is_player("", None, alex, ""));
        assert!(is_player("OldName", Some(7), alex, "Alex"));
        assert!(!is_player("Alex", Some(8), alex, "Alex"));
    }

    #[test]
    fn only_a_uuid_counts_for_somebody_away() {
        assert!(counts_absent(&Profile::player("Alex", Some(7)), 7));
        assert!(!counts_absent(&Profile::player("Alex", Some(8)), 7));
        assert!(!counts_absent(&Profile::player("Alex", None), 7));
        assert!(counts_absent(&Profile::Everyone, 7));
        assert!(!counts_absent(&Profile::Group("builders".to_owned()), 7));
        assert!(!counts_absent(&Profile::Redstone, 7));
    }

    #[test]
    fn owners_expire_after_whole_days() {
        const DAY: i64 = 86_400_000;
        assert!(!away_too_long(0, 3 * DAY, 3));
        assert!(away_too_long(0, 3 * DAY + 1, 3));
        assert!(!away_too_long(5 * DAY, 0, 3));
    }
}
