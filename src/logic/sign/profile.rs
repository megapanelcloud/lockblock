//! What a line of a protection sign means, and how it is saved.

use soulshale_plugin::nbt::{Compound, Nbt};

use super::Tags;
use super::text::{parse_uuid, same_word, wrapped};

/// Who a line of a sign lets in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Profile {
    /// A player; an empty line is a player without a name.
    Player {
        /// The name.
        name: String,
        /// The UUID, once the server saw the player.
        uuid: Option<u128>,
    },
    /// `[Everyone]`.
    Everyone,
    /// `[Redstone]`: hoppers and redstone.
    Redstone,
    /// `[Golem]`: copper golems.
    Golem,
    /// `[Timer:3]`: closes doors after so many seconds.
    Timer(u8),
    /// `[name]`: the members of a group.
    Group(String),
    /// `+name+`: the leaders of a group.
    Leader(String),
}

impl Profile {
    /// The profile of a player.
    pub fn player(name: impl Into<String>, uuid: Option<u128>) -> Profile {
        Profile::Player {
            name: name.into(),
            uuid,
        }
    }

    /// What a line written by a player means.
    pub fn parse(tags: &Tags, line: &str) -> Profile {
        let line = line.trim();
        let any = |words: &[String], inner: &str| words.iter().any(|w| same_word(w, inner));
        if let Some(inner) = wrapped(line, '[', ']') {
            if any(&tags.everyone, inner) {
                return Profile::Everyone;
            }
            if any(&tags.redstone, inner) {
                return Profile::Redstone;
            }
            if any(&tags.golem, inner) {
                return Profile::Golem;
            }
            if let Some((word, seconds)) = inner.split_once(':')
                && any(&tags.timer, word)
            {
                let digit = seconds.trim_start().chars().next();
                let seconds = digit.and_then(|c| c.to_digit(10)).unwrap_or(1);
                return Profile::Timer(clamp_timer(i64::from(seconds)));
            }
            return Profile::Group(inner.to_owned());
        }
        if let Some(inner) = wrapped(line, '+', '+') {
            return Profile::Leader(inner.to_owned());
        }
        // LockettePro wrote `Name#UUID`.
        if let Some((name, uuid)) = line.split_once('#')
            && !name.is_empty()
            && let Some(uuid) = parse_uuid(uuid)
        {
            return Profile::player(name, Some(uuid));
        }
        Profile::player(line, None)
    }

    /// The profile of saved data.
    pub(super) fn load(data: &Compound) -> Option<Profile> {
        let text = |key: &str| data.get(key).and_then(Nbt::as_str).map(str::to_owned);
        if let Some(name) = text("blocklocker:n") {
            let uuid = match data.get("blocklocker:u") {
                Some(Nbt::LongArray(v)) => match v[..] {
                    [high, low] => Some(
                        (u128::from(high.cast_unsigned()) << 64) | u128::from(low.cast_unsigned()),
                    ),
                    _ => None,
                },
                _ => None,
            };
            return Some(Profile::Player { name, uuid });
        }
        if data.get("blocklocker:e").is_some() {
            return Some(Profile::Everyone);
        }
        if data.get("blocklocker:r").is_some() {
            return Some(Profile::Redstone);
        }
        if data.get("blocklocker:go").is_some() {
            return Some(Profile::Golem);
        }
        if let Some(seconds) = data.get("blocklocker:t").and_then(Nbt::as_i64) {
            return Some(Profile::Timer(clamp_timer(seconds)));
        }
        text("blocklocker:g")
            .map(Profile::Group)
            .or_else(|| text("blocklocker:l").map(Profile::Leader))
    }

    /// The saved data of a profile.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "the two halves of the UUID, as Java's long array holds them"
    )]
    pub(super) fn save(&self) -> Compound {
        let data = Compound::new();
        match self {
            Profile::Player { name, uuid } => {
                let data = data.with("blocklocker:n", Nbt::String(name.clone()));
                match uuid {
                    Some(id) => data.with(
                        "blocklocker:u",
                        Nbt::LongArray(vec![
                            ((id >> 64) as u64).cast_signed(),
                            (*id as u64).cast_signed(),
                        ]),
                    ),
                    None => data,
                }
            }
            Profile::Everyone => data.with("blocklocker:e", Nbt::Byte(1)),
            Profile::Redstone => data.with("blocklocker:r", Nbt::Byte(1)),
            Profile::Golem => data.with("blocklocker:go", Nbt::Byte(1)),
            Profile::Timer(seconds) => data.with("blocklocker:t", Nbt::Int(i32::from(*seconds))),
            Profile::Group(name) => data.with("blocklocker:g", Nbt::String(name.clone())),
            Profile::Leader(name) => data.with("blocklocker:l", Nbt::String(name.clone())),
        }
    }

    /// Whether the line is empty.
    pub fn is_empty(&self) -> bool {
        matches!(self, Profile::Player { name, uuid: None } if name.is_empty())
    }

    /// The line of a sign that means this profile.
    pub fn line(&self, tags: &Tags) -> String {
        let tag = |words: &[String]| format!("[{}]", words.first().map_or("", String::as_str));
        match self {
            Profile::Player { name, .. } => name.clone(),
            Profile::Everyone => tag(&tags.everyone),
            Profile::Redstone => tag(&tags.redstone),
            Profile::Golem => tag(&tags.golem),
            Profile::Timer(seconds) => {
                let word = tags.timer.first().map_or("", String::as_str);
                format!("[{word}:{seconds}]")
            }
            Profile::Group(name) => format!("[{name}]"),
            Profile::Leader(name) => format!("+{name}+"),
        }
    }
}

fn clamp_timer(seconds: i64) -> u8 {
    u8::try_from(seconds.clamp(1, 9)).unwrap_or(1)
}
