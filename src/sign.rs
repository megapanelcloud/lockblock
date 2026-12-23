//! Protection signs: what their lines mean and how they are saved.
//!
//! The format is BlockLocker's: the visible text plus the block entity's
//! `PublicBukkitValues` with the keys `blocklocker:header` and `blocklocker:profile_1` to
//! `profile_6`. A world can move between the two plugins in both directions.

use soulshale_plugin::nbt::{Compound, Nbt};

use crate::pos::Pos;

/// The block entity key of plugin data, as Bukkit servers save it.
const DATA: &str = "PublicBukkitValues";
const HEADER: &str = "blocklocker:header";
const PROFILES: [&str; 6] = [
    "blocklocker:profile_1",
    "blocklocker:profile_2",
    "blocklocker:profile_3",
    "blocklocker:profile_4",
    "blocklocker:profile_5",
    "blocklocker:profile_6",
];
const FRONT: &str = "front_text";
const BACK: &str = "back_text";

/// The longest name a line may hold when it is set with the command (Mojang's limit).
pub const MAX_NAME: usize = 16;

/// The words signs are recognised by. The first of each list is the one the plugin writes.
#[derive(Clone, Debug)]
pub struct Tags {
    /// Headers of the main sign, with their brackets.
    pub private: Vec<String>,
    /// Headers of further signs, with their brackets.
    pub more_users: Vec<String>,
    /// Names of the tag for everybody, without brackets like the ones below.
    pub everyone: Vec<String>,
    /// Names of the tag for hoppers and redstone.
    pub redstone: Vec<String>,
    /// Names of the tag for copper golems.
    pub golem: Vec<String>,
    /// Names of the tag that closes doors.
    pub timer: Vec<String>,
}

/// The kind of a protection sign.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `[Private]`: makes the protection; its first name is the owner.
    Private,
    /// `[More Users]`: adds names to a protection.
    MoreUsers,
}

impl Kind {
    const fn saved(self) -> &'static str {
        match self {
            Kind::Private => "PRIVATE",
            Kind::MoreUsers => "MORE_USERS",
        }
    }

    fn from_saved(name: &str) -> Option<Kind> {
        match name {
            "PRIVATE" => Some(Kind::Private),
            "MORE_USERS" => Some(Kind::MoreUsers),
            _ => None,
        }
    }

    fn headers(self, tags: &Tags) -> &[String] {
        match self {
            Kind::Private => &tags.private,
            Kind::MoreUsers => &tags.more_users,
        }
    }

    /// The header to write: the one that is there when it is a known one, else the first.
    pub fn header(self, tags: &Tags, current: &str) -> String {
        let headers = self.headers(tags);
        headers
            .iter()
            .find(|h| same_word(h, current.trim()))
            .or_else(|| headers.first())
            .cloned()
            .unwrap_or_default()
    }
}

impl Tags {
    /// The kind of sign a first line makes.
    pub fn kind(&self, header: &str) -> Option<Kind> {
        let header = header.trim();
        [Kind::Private, Kind::MoreUsers]
            .into_iter()
            .find(|k| k.headers(self).iter().any(|h| same_word(h, header)))
    }
}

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
    fn load(data: &Compound) -> Option<Profile> {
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
    fn save(&self) -> Compound {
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

/// A profile and the text its line shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Who it lets in.
    pub profile: Profile,
    /// The line.
    pub text: String,
}

impl Entry {
    /// An entry with the text the plugin writes for a profile.
    pub fn new(tags: &Tags, profile: Profile) -> Entry {
        let text = profile.line(tags);
        Entry { profile, text }
    }

    /// The entry of a line as a player wrote it.
    pub fn written(tags: &Tags, line: &str) -> Entry {
        let profile = Profile::parse(tags, line);
        let text = match &profile {
            Profile::Player { name, .. } => name.clone(),
            _ => line.trim().to_owned(),
        };
        Entry { profile, text }
    }
}

/// A protection sign of the world.
#[derive(Clone, Debug)]
pub struct Sign {
    /// Where it is.
    pub pos: Pos,
    /// Its kind.
    pub kind: Kind,
    /// Its lines without the header: three, or six when the back is used too.
    pub entries: Vec<Entry>,
    /// Whether its saved data does not match its text, so that it should be written again.
    pub stale: bool,
}

/// The visible lines of one side of a sign block entity, without formatting.
pub fn side_lines(tree: &Compound, front: bool) -> [String; 4] {
    let mut lines: [String; 4] = Default::default();
    for (line, message) in lines.iter_mut().zip(messages(tree, front)) {
        plain(message, line);
        if line.contains('§') {
            *line = strip_codes(line);
        }
    }
    lines
}

impl Sign {
    /// Reads a sign's block entity; `None` when it is no protection sign.
    pub fn parse(tags: &Tags, pos: Pos, tree: &Compound) -> Option<Sign> {
        let front = side_lines(tree, true);
        let data = tree.get(DATA).and_then(Nbt::as_compound);
        let saved_kind = data
            .and_then(|d| d.get(HEADER))
            .and_then(Nbt::as_str)
            .and_then(Kind::from_saved);
        let kind = saved_kind.or_else(|| tags.kind(&front[0]))?;
        let back = side_lines(tree, false);
        let use_back = tags.kind(&back[0]).is_some();
        let mut stale = saved_kind.is_none()
            || kind.header(tags, &front[0]) != front[0]
            || (use_back && Kind::MoreUsers.header(tags, &back[0]) != back[0]);
        let shown = front[1..]
            .iter()
            .chain(back[1..].iter().filter(|_| use_back));
        let entries = shown
            .zip(PROFILES)
            .map(|(line, key)| {
                let saved = data
                    .and_then(|d| d.get(key))
                    .and_then(Nbt::as_compound)
                    .map_or_else(|| Some(Profile::player("", None)), Profile::load);
                let written = Entry::written(tags, line);
                match saved {
                    // The data belongs to the text: it may know the UUID as well.
                    Some(Profile::Player { name, uuid }) if name == *line => Entry {
                        text: name.clone(),
                        profile: Profile::Player { name, uuid },
                    },
                    Some(saved) if saved == written.profile => written,
                    _ => {
                        stale = true;
                        written
                    }
                }
            })
            .collect();
        if !use_back && data.is_some_and(|d| d.get(PROFILES[3]).is_some()) {
            stale = true;
        }
        Some(Sign {
            pos,
            kind,
            entries,
            stale,
        })
    }

    /// The first name of a main sign.
    pub fn owner(&self) -> Option<&Entry> {
        (self.kind == Kind::Private)
            .then(|| self.entries.first())
            .flatten()
    }

    /// The changes that make a block entity a plain sign: the data of other plugins stays.
    pub fn forget(tree: &Compound) -> Compound {
        let mut data = tree
            .get(DATA)
            .and_then(Nbt::as_compound)
            .cloned()
            .unwrap_or_default();
        for key in PROFILES.into_iter().chain([HEADER]) {
            data.remove(key);
        }
        Compound::new().with(DATA, Nbt::Compound(data))
    }

    /// The changes to merge into the sign's block entity `tree` so that it shows and holds
    /// this sign. Lines that stay keep their formatting.
    pub fn changes(&self, tags: &Tags, tree: &Compound) -> Compound {
        let mut data = tree
            .get(DATA)
            .and_then(Nbt::as_compound)
            .cloned()
            .unwrap_or_default();
        data.insert(HEADER, Nbt::String(self.kind.saved().to_owned()));
        for (i, key) in PROFILES.into_iter().enumerate() {
            match self.entries.get(i) {
                Some(entry) => data.insert(key, Nbt::Compound(entry.profile.save())),
                None => drop(data.remove(key)),
            }
        }
        let mut changes = Compound::new();
        for (front, kind, entries) in [
            (true, self.kind, self.entries.get(..3)),
            (false, Kind::MoreUsers, self.entries.get(3..6)),
        ] {
            let Some(entries) = entries else { continue };
            let current = side_lines(tree, front);
            let header = kind.header(tags, &current[0]);
            let wanted = std::iter::once(&header).chain(entries.iter().map(|e| &e.text));
            let old = messages(tree, front);
            let lines = wanted
                .enumerate()
                .map(|(i, text)| match old.get(i) {
                    Some(line) if current[i] == *text => line.clone(),
                    _ => Nbt::String(text.clone()),
                })
                .collect();
            changes.insert(
                if front { FRONT } else { BACK },
                Nbt::Compound(Compound::new().with("messages", Nbt::List(lines))),
            );
        }
        changes.with(DATA, Nbt::Compound(data))
    }
}

/// A line's text without formatting codes.
pub fn strip_codes(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            chars.next();
        } else {
            out.push(c);
        }
    }
    out
}

/// Parses a UUID with hyphens.
pub fn parse_uuid(text: &str) -> Option<u128> {
    let bytes = text.as_bytes();
    let hyphens = [8, 13, 18, 23];
    if bytes.len() != 36 || hyphens.iter().any(|&i| bytes[i] != b'-') {
        return None;
    }
    let digits: String = text.chars().filter(|&c| c != '-').collect();
    if digits.len() != 32 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u128::from_str_radix(&digits, 16).ok()
}

/// A UUID with hyphens.
pub fn format_uuid(uuid: u128) -> String {
    let digits = format!("{uuid:032x}");
    let parts = [0..8, 8..12, 12..16, 16..20, 20..32].map(|part| &digits[part]);
    parts.join("-")
}

/// Whether two words are the same without regard to case.
pub fn same_word(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
        || (!(a.is_ascii() && b.is_ascii()) && a.to_lowercase() == b.to_lowercase())
}

/// The inside of `[...]` or `+...+`, if there is one.
fn wrapped(line: &str, open: char, close: char) -> Option<&str> {
    line.strip_prefix(open)?
        .strip_suffix(close)
        .filter(|inner| !inner.is_empty())
}

fn clamp_timer(seconds: i64) -> u8 {
    u8::try_from(seconds.clamp(1, 9)).unwrap_or(1)
}

fn messages(tree: &Compound, front: bool) -> &[Nbt] {
    tree.get(if front { FRONT } else { BACK })
        .and_then(Nbt::as_compound)
        .and_then(|side| side.get("messages"))
        .and_then(Nbt::as_list)
        .unwrap_or_default()
}

/// Appends the words of a text component.
fn plain(text: &Nbt, out: &mut String) {
    match text {
        Nbt::String(s) => out.push_str(s),
        Nbt::List(parts) => parts.iter().for_each(|p| plain(p, out)),
        Nbt::Compound(c) => {
            // An element of a mixed list is wrapped in a compound with an empty key.
            for key in ["", "text", "extra"] {
                if let Some(part) = c.get(key) {
                    plain(part, out);
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn tags() -> Tags {
        let words = |w: &[&str]| w.iter().map(|&w| w.to_owned()).collect();
        Tags {
            private: words(&["[Private]", "[Privé]"]),
            more_users: words(&["[More Users]"]),
            everyone: words(&["Everyone", "Jeder"]),
            redstone: words(&["Redstone"]),
            golem: words(&["Golem", "Golems"]),
            timer: words(&["Timer"]),
        }
    }

    /// The block entity of a sign with plain text only.
    pub(crate) fn plain_sign(front: [&str; 4], back: [&str; 4]) -> Compound {
        let side = |lines: [&str; 4]| {
            let lines = lines.map(|l| Nbt::String(l.to_owned())).to_vec();
            Nbt::Compound(Compound::new().with("messages", Nbt::List(lines)))
        };
        Compound::new()
            .with(FRONT, side(front))
            .with(BACK, side(back))
    }

    /// The block entity after the sign was saved.
    fn saved(sign: &Sign, tags: &Tags, tree: &Compound) -> Compound {
        let mut tree = tree.clone();
        for (key, value) in sign.changes(tags, &tree.clone()).iter() {
            tree.insert(key, value.clone());
        }
        tree
    }

    const AT: Pos = Pos::new(0, 0, 0);
    const EMPTY: [&str; 4] = ["", "", "", ""];

    #[test]
    fn lines_mean_profiles() {
        let t = tags();
        let parse = |s: &str| Profile::parse(&t, s);
        assert_eq!(parse(" Alex "), Profile::player("Alex", None));
        assert_eq!(parse("[everyone]"), Profile::Everyone);
        assert_eq!(parse("[JEDER]"), Profile::Everyone);
        assert_eq!(parse("[Redstone]"), Profile::Redstone);
        assert_eq!(parse("[golems]"), Profile::Golem);
        assert_eq!(parse("[Timer:3]"), Profile::Timer(3));
        assert_eq!(parse("[timer: 7]"), Profile::Timer(7));
        assert_eq!(parse("[Timer:0]"), Profile::Timer(1));
        assert_eq!(parse("[Timer:]"), Profile::Timer(1));
        assert_eq!(parse("[Builders]"), Profile::Group("Builders".into()));
        assert_eq!(parse("+Builders+"), Profile::Leader("Builders".into()));
        assert_eq!(parse("[]"), Profile::player("[]", None));
        assert_eq!(parse("+"), Profile::player("+", None));
        assert!(parse("").is_empty());
        let id = 0x069a_79f4_44e9_4726_a5be_fca9_0e38_aaf5;
        assert_eq!(
            parse("Notch#069a79f4-44e9-4726-a5be-fca90e38aaf5"),
            Profile::player("Notch", Some(id))
        );
        assert_eq!(parse("a#b"), Profile::player("a#b", None));
    }

    #[test]
    fn headers_ignore_case_and_know_other_languages() {
        let t = tags();
        assert_eq!(t.kind(" [private] "), Some(Kind::Private));
        assert_eq!(t.kind("[PRIVÉ]"), Some(Kind::Private));
        assert_eq!(t.kind("[more users]"), Some(Kind::MoreUsers));
        assert_eq!(t.kind("Private"), None);
        assert_eq!(Kind::Private.header(&t, "[privé]"), "[Privé]");
        assert_eq!(Kind::Private.header(&t, "?"), "[Private]");
    }

    #[test]
    fn a_plain_sign_is_read_and_saved() {
        let t = tags();
        let tree = plain_sign(["[private]", "Alex", "[Everyone]", ""], EMPTY);
        let mut sign = Sign::parse(&t, AT, &tree).unwrap();
        assert!(sign.stale);
        assert_eq!(sign.entries.len(), 3);
        sign.entries[0].profile = Profile::player("Alex", Some(5));
        let tree = saved(&sign, &t, &tree);
        let again = Sign::parse(&t, AT, &tree).unwrap();
        assert!(!again.stale);
        assert_eq!(
            again.owner().unwrap().profile,
            Profile::player("Alex", Some(5))
        );
        assert_eq!(side_lines(&tree, true)[0], "[Private]");
    }

    #[test]
    fn changed_text_wins_over_saved_data() {
        let t = tags();
        let tree = plain_sign(["[Private]", "Alex", "Steve", ""], EMPTY);
        let sign = Sign::parse(&t, AT, &tree).unwrap();
        let tree = saved(&sign, &t, &tree);
        let edited = plain_sign(["[Private]", "Alex", "Kim", ""], EMPTY)
            .with(DATA, tree.get(DATA).unwrap().clone());
        let sign = Sign::parse(&t, AT, &edited).unwrap();
        assert!(sign.stale);
        assert_eq!(sign.entries[1].profile, Profile::player("Kim", None));
    }

    #[test]
    fn a_tag_in_another_language_stays_as_written() {
        let t = tags();
        let tree = plain_sign(["[Private]", "Alex", "[Jeder]", ""], EMPTY);
        let sign = Sign::parse(&t, AT, &tree).unwrap();
        let tree = saved(&sign, &t, &tree);
        assert_eq!(side_lines(&tree, true)[2], "[Jeder]");
        let sign = Sign::parse(&t, AT, &tree).unwrap();
        assert!(!sign.stale, "it is not saved again on every click");
        assert_eq!(sign.entries[1].profile, Profile::Everyone);
    }

    #[test]
    fn the_back_adds_three_more_lines() {
        let t = tags();
        let tree = plain_sign(
            ["[Private]", "Alex", "", ""],
            ["[More Users]", "Kim", "[Timer:4]", ""],
        );
        let sign = Sign::parse(&t, AT, &tree).unwrap();
        assert_eq!(sign.entries.len(), 6);
        let after = saved(&sign, &t, &tree);
        assert!(!Sign::parse(&t, AT, &after).unwrap().stale);
        // The back is wiped: its saved names go as well.
        let wiped = after.with(BACK, plain_sign(EMPTY, EMPTY).get(BACK).unwrap().clone());
        let sign = Sign::parse(&t, AT, &wiped).unwrap();
        assert!(sign.stale && sign.entries.len() == 3);
        let after = saved(&sign, &t, &wiped);
        assert!(!Sign::parse(&t, AT, &after).unwrap().stale);
    }

    #[test]
    fn data_of_other_plugins_and_formatting_stay() {
        let t = tags();
        let styled = Nbt::Compound(
            Compound::new()
                .with("text", Nbt::String("§1[Pri".into()))
                .with("extra", Nbt::List(vec![Nbt::String("vate]".into())])),
        );
        let side = Compound::new().with(
            "messages",
            Nbt::List(vec![
                styled.clone(),
                Nbt::Compound(Compound::new().with("", Nbt::String("Alex".into()))),
                Nbt::Compound(Compound::new().with("", Nbt::String(String::new()))),
                Nbt::Compound(Compound::new().with("", Nbt::String(String::new()))),
            ]),
        );
        let tree = Compound::new().with(FRONT, Nbt::Compound(side)).with(
            DATA,
            Nbt::Compound(Compound::new().with("other:key", Nbt::Int(4))),
        );
        let sign = Sign::parse(&t, AT, &tree).unwrap();
        assert_eq!(sign.owner().unwrap().text, "Alex");
        let changes = sign.changes(&t, &tree);
        assert_eq!(messages(&changes, true)[0], styled);
        let data = changes.get(DATA).and_then(Nbt::as_compound).unwrap();
        assert_eq!(data.get("other:key"), Some(&Nbt::Int(4)));
    }

    #[test]
    fn saved_data_is_blocklockers() {
        let id = 0x069a_79f4_44e9_4726_a5be_fca9_0e38_aaf5;
        let data = Profile::player("Notch", Some(id)).save();
        assert_eq!(
            data.get("blocklocker:u"),
            Some(&Nbt::LongArray(vec![
                0x069a_79f4_44e9_4726,
                0xa5be_fca9_0e38_aaf5_u64.cast_signed()
            ]))
        );
        for profile in [
            Profile::player("Notch", Some(id)),
            Profile::player("Notch", None),
            Profile::Everyone,
            Profile::Redstone,
            Profile::Golem,
            Profile::Timer(4),
            Profile::Group("a".into()),
            Profile::Leader("b".into()),
        ] {
            assert_eq!(Profile::load(&profile.save()), Some(profile));
        }
    }
}
