//! The settings of `config.toml`.

use std::collections::BTreeMap;

use soulshale_plugin::raw;

use crate::logic::sign::Tags;
use crate::messages::Msg;

/// The `config.toml` a new server gets.
pub const DEFAULTS: &str = include_str!("../config.toml");

/// The newest `config-version` this build knows.
const VERSION: u32 = 1;

/// What can get at a protected block besides players.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Attack {
    /// Beds and respawn anchors.
    BlockExplosion,
    /// Creepers.
    Creeper,
    /// Primed TNT and minecarts with TNT.
    Tnt,
    /// Fireballs.
    Ghast,
    /// Endermen.
    Enderman,
    /// Burning blocks.
    Fire,
    /// Pistons.
    Piston,
    /// Zombies that break doors.
    Zombie,
    /// Villagers and other mobs that open doors.
    Villager,
    /// Copper golems.
    Golem,
    /// Hoppers and hopper minecarts.
    Hopper,
    /// Redstone at doors, trapdoors and fence gates.
    Redstone,
    /// Saplings: BlockLocker knows them. Trees of this Minecraft version replace neither signs
    /// nor protectable blocks, so there is nothing to keep out.
    Sapling,
    /// Everything else.
    Unknown,
}

impl Attack {
    const ALL: [Attack; 14] = [
        Attack::BlockExplosion,
        Attack::Creeper,
        Attack::Tnt,
        Attack::Ghast,
        Attack::Enderman,
        Attack::Fire,
        Attack::Piston,
        Attack::Zombie,
        Attack::Villager,
        Attack::Golem,
        Attack::Hopper,
        Attack::Redstone,
        Attack::Sapling,
        Attack::Unknown,
    ];

    const fn name(self) -> &'static str {
        match self {
            Attack::BlockExplosion => "block_explosion",
            Attack::Creeper => "creeper",
            Attack::Tnt => "tnt",
            Attack::Ghast => "ghast",
            Attack::Enderman => "enderman",
            Attack::Fire => "fire",
            Attack::Piston => "piston",
            Attack::Zombie => "zombie",
            Attack::Villager => "villager",
            Attack::Golem => "golem",
            Attack::Hopper => "hopper",
            Attack::Redstone => "redstone",
            Attack::Sapling => "sapling",
            Attack::Unknown => "unknown",
        }
    }
}

/// The attacks that are let through, one bit each.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Attacks(u32);

impl Attacks {
    /// Whether an attack gets past protections.
    pub const fn allows(self, attack: Attack) -> bool {
        self.0 & (1 << attack as u32) != 0
    }

    /// Whether nothing gets past protections.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The set with one more attack.
    #[must_use]
    pub const fn with(self, attack: Attack) -> Attacks {
        Attacks(self.0 | (1 << attack as u32))
    }
}

/// The values of `config.toml`.
#[derive(Clone, Debug)]
pub struct Values {
    /// Protectable containers: ids and `#tags`.
    pub containers: Vec<String>,
    /// Protectable doors.
    pub doors: Vec<String>,
    /// Protectable attachables.
    pub attachables: Vec<String>,
    /// Whether containers next to each other share a sign.
    pub connect: bool,
    /// Whether to tell players how to protect a chest.
    pub chest_hint: bool,
    /// The seconds after which doors close; 0 for never.
    pub close_after: u32,
    /// The days after which protections expire; 0 for never.
    pub expiry_days: u32,
    /// What gets past protections.
    pub allow: Attacks,
    /// The words on signs.
    pub tags: Tags,
    /// Messages that replace the translated ones.
    pub messages: BTreeMap<Msg, String>,
    /// Whether protecting and refusals make a sound.
    pub sounds: bool,
    /// Whether a new protection sparkles.
    pub particles: bool,
    /// Whether refusals and other notices show above the hotbar instead of in chat.
    pub action_bar: bool,
    /// Whether new signs of dark wood get light writing.
    pub light_text: bool,
}

/// Where values come from: the server's view of `config.toml`, or a table in tests.
pub trait Source {
    /// A value as TOML text; `None` without one.
    fn toml(&self, key: &str) -> Option<String>;
}

/// The server's view of `config.toml`; empty when the file could not be read.
#[derive(Debug)]
pub struct ServerConfig;

impl Source for ServerConfig {
    fn toml(&self, key: &str) -> Option<String> {
        raw::data::config_toml(key).ok()
    }
}

impl Values {
    /// Reads the settings; what is wrong goes to `warn` and gets its default.
    pub fn read(source: &impl Source, warn: &mut impl FnMut(String)) -> Values {
        let mut read = Reader { source, warn };
        if read.number("config-version", u32::MAX) > VERSION {
            (read.warn)("config-version is newer than this LockBlock".to_owned());
        }
        let mut allow = Attacks::default();
        for name in read.list("attacks.allow", Vec::new) {
            let name = name.to_lowercase();
            match Attack::ALL.into_iter().find(|a| a.name() == name) {
                Some(attack) => allow = allow.with(attack),
                None => (read.warn)(format!("attacks.allow: unknown attack \"{name}\"")),
            }
        }
        let tags = Tags {
            private: read.words("signs.private"),
            more_users: read.words("signs.more-users"),
            everyone: read.words("signs.everyone"),
            redstone: read.words("signs.redstone"),
            golem: read.words("signs.golem"),
            timer: read.words("signs.timer"),
        };
        let mut messages = BTreeMap::new();
        for msg in Msg::ALL {
            if let Some(text) = read.string(&format!("messages.{}", msg.config_key())) {
                messages.insert(msg, text);
            }
        }
        Values {
            containers: read.blocks("protect.containers"),
            doors: read.blocks("protect.doors"),
            attachables: read.blocks("protect.attachables"),
            connect: read.bool("protect.connect-containers", false),
            chest_hint: read.bool("protect.chest-hint", true),
            close_after: read.number("doors.close-after-seconds", 3600),
            expiry_days: read.number("expiry.days", 36_500),
            allow,
            tags,
            messages,
            sounds: read.bool("feedback.sounds", true),
            particles: read.bool("feedback.particles", true),
            action_bar: read.bool("feedback.action-bar", true),
            light_text: read.bool("signs.light-text-on-dark-wood", true),
        }
    }
}

struct Reader<'a, S, W> {
    source: &'a S,
    warn: &'a mut W,
}

impl<S: Source, W: FnMut(String)> Reader<'_, S, W> {
    fn list(&mut self, key: &str, default: impl Fn() -> Vec<String>) -> Vec<String> {
        let Some(text) = self.source.toml(key) else {
            return default();
        };
        parse_strings(&text).unwrap_or_else(|| {
            (self.warn)(format!("{key} is no list of texts"));
            default()
        })
    }

    /// A list of blocks. Without one, the blocks of the shipped config stay protected.
    fn blocks(&mut self, key: &str) -> Vec<String> {
        self.list(key, || shipped(key))
    }

    /// A list that needs at least one word.
    fn words(&mut self, key: &str) -> Vec<String> {
        let mut words = self.list(key, || shipped(key));
        words.retain(|w| !w.trim().is_empty());
        if words.is_empty() {
            (self.warn)(format!("{key} needs at least one word"));
            words = shipped(key);
        }
        words
    }

    fn string(&mut self, key: &str) -> Option<String> {
        let text = self.source.toml(key)?;
        let parsed = parse_strings(&format!("[{text}]")).and_then(|mut list| list.pop());
        if parsed.is_none() {
            (self.warn)(format!("{key} is no text"));
        }
        parsed
    }

    fn bool(&mut self, key: &str, default: bool) -> bool {
        match self.source.toml(key).as_deref().map(str::trim) {
            None => default,
            Some("true") => true,
            Some("false") => false,
            Some(_) => {
                (self.warn)(format!("{key} is neither true nor false"));
                default
            }
        }
    }

    /// A whole number from 0 to `max`, 0 when it is missing. Negative numbers mean 0, as in
    /// BlockLocker.
    fn number(&mut self, key: &str, max: u32) -> u32 {
        let Some(text) = self.source.toml(key) else {
            return 0;
        };
        let Ok(value) = text.trim().replace('_', "").parse::<i64>() else {
            (self.warn)(format!("{key} is no whole number"));
            return 0;
        };
        u32::try_from(value.clamp(0, i64::from(max))).unwrap_or(0)
    }
}

/// The list a key of the shipped config holds: a missing or broken setting must not protect
/// less than a new server does.
fn shipped(key: &str) -> Vec<String> {
    let (section, name) = key.split_once('.').unwrap_or(("", key));
    let header = format!("[{section}]");
    let start = format!("{name} = [");
    let mut lines = DEFAULTS
        .lines()
        .skip_while(|line| *line != header)
        .skip_while(|line| !line.starts_with(&start));
    let Some(first) = lines.next() else {
        return Vec::new();
    };
    let mut array = first[start.len() - 1..].to_owned();
    if !array.ends_with(']') {
        for line in lines {
            array.push_str(line.trim());
            if line == "]" {
                break;
            }
        }
    }
    parse_strings(&array).unwrap_or_default()
}

/// The texts of a TOML array of strings.
fn parse_strings(toml: &str) -> Option<Vec<String>> {
    let mut rest = toml.trim().strip_prefix('[')?.strip_suffix(']')?.trim();
    let mut out = Vec::new();
    while !rest.is_empty() {
        let (text, after) = parse_string(rest)?;
        out.push(text);
        let after = after.trim_start();
        rest = match after.strip_prefix(',') {
            Some(more) => more.trim_start(),
            None if after.is_empty() => after,
            None => return None,
        };
    }
    Some(out)
}

/// The TOML string at the start of `text` and what follows it.
fn parse_string(text: &str) -> Option<(String, &str)> {
    for quotes in ["'''", "\"\"\""] {
        if let Some(body) = text.strip_prefix(quotes) {
            let end = body.find(quotes)?;
            let inner = body[..end].strip_prefix('\n').unwrap_or(&body[..end]);
            let value = if quotes == "'''" {
                inner.to_owned()
            } else {
                unescape(inner)?
            };
            return Some((value, &body[end + 3..]));
        }
    }
    if let Some(body) = text.strip_prefix('\'') {
        let end = body.find('\'')?;
        return Some((body[..end].to_owned(), &body[end + 1..]));
    }
    let body = text.strip_prefix('"')?;
    let mut escaped = false;
    let end = body.find(|c| {
        let ends = c == '"' && !escaped;
        escaped = c == '\\' && !escaped;
        ends
    })?;
    Some((unescape(&body[..end])?, &body[end + 1..]))
}

fn unescape(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        out.push(match chars.next()? {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            c @ ('"' | '\\') => c,
            kind @ ('u' | 'U') => {
                let digits: String = chars
                    .by_ref()
                    .take(if kind == 'u' { 4 } else { 8 })
                    .collect();
                char::from_u32(u32::from_str_radix(&digits, 16).ok()?)?
            }
            _ => return None,
        });
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    struct Table(HashMap<&'static str, &'static str>);

    impl Source for Table {
        fn toml(&self, key: &str) -> Option<String> {
            self.0.get(key).map(|&s| s.to_owned())
        }
    }

    fn read(entries: &[(&'static str, &'static str)]) -> (Values, Vec<String>) {
        let mut warnings = Vec::new();
        let table = Table(entries.iter().copied().collect());
        let values = Values::read(&table, &mut |w| warnings.push(w));
        (values, warnings)
    }

    #[test]
    fn strings_of_every_kind_are_read() {
        assert_eq!(
            parse_strings(r##"["#a", 'b\n', "q\"\\", "\u00e9",]"##).unwrap(),
            ["#a", "b\\n", "q\"\\", "é"]
        );
        assert_eq!(parse_strings("[]").unwrap(), Vec::<String>::new());
        assert_eq!(
            parse_strings("[\"\"\"\nx\"y\"\"\", '''z''']").unwrap(),
            ["x\"y", "z"]
        );
        for wrong in ["[1]", "[\"a\" \"b\"]", "\"a\"", "[\"a]", r#"["\q"]"#] {
            assert!(parse_strings(wrong).is_none(), "{wrong}");
        }
    }

    #[test]
    fn an_empty_config_has_sane_defaults() {
        let (values, warnings) = read(&[]);
        assert!(warnings.is_empty());
        assert_eq!(values.tags.private[0], "[Private]");
        assert!(values.tags.private.contains(&"[Privat]".to_owned()));
        for block in [
            "minecraft:barrel",
            "minecraft:trapped_chest",
            "#minecraft:shulker_boxes",
        ] {
            assert!(values.containers.contains(&block.to_owned()), "{block}");
        }
        assert_eq!(values.doors, ["#minecraft:doors"]);
        assert_eq!(values.attachables.len(), 2);
        assert!(!values.connect && values.chest_hint);
        assert!(values.sounds && values.particles && values.action_bar && values.light_text);
        assert_eq!((values.close_after, values.expiry_days), (0, 0));
        assert_eq!(values.allow, Attacks::default());
    }

    #[test]
    fn values_are_read_and_mistakes_reported() {
        let (values, warnings) = read(&[
            ("attacks.allow", r#"["TNT", "creeper", "aliens"]"#),
            ("doors.close-after-seconds", "-1"),
            ("expiry.days", "30"),
            ("protect.connect-containers", "true"),
            ("protect.chest-hint", "\"yes\""),
            ("signs.golem", "[]"),
            ("messages.no-access", "\"<red>No, {owner}\""),
            ("messages.expired", "\"\""),
        ]);
        assert!(values.allow.allows(Attack::Tnt) && values.allow.allows(Attack::Creeper));
        assert!(!values.allow.allows(Attack::Ghast));
        assert_eq!((values.close_after, values.expiry_days), (0, 30));
        assert!(values.connect && values.chest_hint);
        assert_eq!(values.tags.golem[0], "Golem");
        assert_eq!(values.messages[&Msg::NoAccess], "<red>No, {owner}");
        assert_eq!(values.messages[&Msg::Expired], "");
        assert_eq!(warnings.len(), 3, "{warnings:?}");
    }

    #[test]
    fn the_default_config_names_every_attack() {
        for attack in Attack::ALL {
            assert!(
                attack == Attack::Sapling || DEFAULTS.contains(attack.name()),
                "{attack:?}"
            );
        }
    }
}
