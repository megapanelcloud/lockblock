//! When owners were last on the server. Reading it opens the player's file, so it is read in
//! the background and remembered for a while.

use std::collections::HashMap;

/// The milliseconds a value is used before it is read again.
const FRESH: i64 = 10 * 60 * 1000;
/// The most owners remembered.
const MAX_OWNERS: usize = 4096;

#[derive(Clone, Copy, Debug)]
struct Entry {
    seen: Option<i64>,
    read_at: i64,
}

/// The last logins that were read, by UUID.
#[derive(Debug, Default)]
pub struct LastSeen(HashMap<u128, Entry>);

impl LastSeen {
    /// The known last login of `owner`, and whether it has to be read now. The caller that is
    /// told so reads it and calls [`LastSeen::read`]; others wait with what is known.
    pub fn look_up(&mut self, owner: u128, now: i64) -> (Option<i64>, bool) {
        if let Some(entry) = self.0.get_mut(&owner) {
            let stale = now.saturating_sub(entry.read_at) >= FRESH;
            if stale {
                entry.read_at = now;
            }
            return (entry.seen, stale);
        }
        if self.0.len() >= MAX_OWNERS {
            self.0.clear();
        }
        let unknown = Entry {
            seen: None,
            read_at: now,
        };
        self.0.insert(owner, unknown);
        (None, true)
    }

    /// Keeps what was read.
    pub fn read(&mut self, owner: u128, seen: Option<i64>, now: i64) {
        self.0.insert(owner, Entry { seen, read_at: now });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_login_is_read_once_and_again_when_old() {
        let mut logins = LastSeen::default();
        assert_eq!(logins.look_up(1, 0), (None, true));
        assert_eq!(logins.look_up(1, 1), (None, false), "it is being read");
        logins.read(1, Some(5), 2);
        assert_eq!(logins.look_up(1, FRESH), (Some(5), false));
        assert_eq!(logins.look_up(1, FRESH + 2), (Some(5), true));
        assert_eq!(logins.look_up(1, FRESH + 3), (Some(5), false));
    }
}
