//! What players read: translated by the server for each player's client, or the texts of the
//! `[messages]` table.

use soulshale_plugin::{Color, Component, Player, Result, Text, Uuid, services};

use crate::config::Values;

macro_rules! messages {
    ($($(#[$doc:meta])* $name:ident = $key:literal, $kind:ident, $english:literal;)*) => {
        /// A message of the plugin.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
        pub enum Msg {
            $($(#[$doc])* $name,)*
        }

        impl Msg {
            /// Every message.
            pub const ALL: [Msg; [$($key),*].len()] = [$(Msg::$name),*];

            /// Its key in the language files, without the plugin's prefix.
            pub const fn key(self) -> &'static str {
                match self { $(Msg::$name => $key,)* }
            }

            const fn color(self) -> Color {
                match self { $(Msg::$name => $kind,)* }
            }

            /// Its English text, as in `lang/en_us.json`.
            const fn template(self) -> &'static str {
                match self { $(Msg::$name => $english,)* }
            }
        }
    };
}

const ERROR: Color = Color::rgb(0xff_55_55);
const INFO: Color = Color::rgb(0xff_aa_00);

messages! {
    /// Somebody else's block.
    NoAccess = "no_access", ERROR, "You cannot use this block, it is protected by %s.";
    /// Somebody else's sign.
    IsClaimedBy = "is_claimed_by", INFO, "This block has been claimed by %s.";
    /// An admin got past a protection.
    Bypassed = "bypassed", INFO, "You have just bypassed a protection of %s.";
    /// The owner was away for too long.
    Expired = "expired", INFO, "The protection of this block has expired due to inactivity of the owner.";
    /// Protected by a click with a sign.
    ClaimedContainer = "claimed_container", INFO, "Claimed this container. Nobody else can access it.";
    /// Protected by a sign written by hand.
    ClaimedManually = "claimed_manually", INFO, "Created a claim. Only the people listed on the sign can access it.";
    /// How to protect a chest.
    ChestHint = "chest_hint", INFO, "Place a sign on this chest to protect it.";
    /// A sign at somebody else's protection.
    CannotChangeSign = "cannot_change_sign", ERROR, "You cannot change a sign nearby a claimed container.";
    /// A second main sign.
    AddMoreUsersSignInstead = "add_more_users_sign_instead", ERROR, "There can only be one [Private] sign on a protection. Add a [More Users] sign instead.";
    /// The permission is missing.
    NoPermissionForClaim = "no_permission_for_claim", ERROR, "You don't have permission to claim a container, sorry.";
    /// The sign hangs on nothing protectable.
    NotNearby = "not_nearby", ERROR, "There is no protectable block nearby. (Shift-)right-click a container with a sign in your hand to protect it.";
    /// Another plugin protects this place.
    CannotClaimHere = "cannot_claim_here", ERROR, "You cannot create a protection here.";
    /// The first name of the main sign stays.
    CannotEditOwner = "cannot_edit_owner", ERROR, "You cannot change the owner of the protection. Destroy the sign instead.";
    /// Lines 2 to 4 only.
    LineNumberOutOfBounds = "line_number_out_of_bounds", ERROR, "Please enter a line number between 2 and 4, inclusive.";
    /// The command needs a sign.
    NoSignSelected = "no_sign_selected", ERROR, "You must select a sign on one of your protected blocks first by right-clicking it.";
    /// Longer than a name can be.
    PlayerNameTooLong = "player_name_too_long", ERROR, "The player name is over 16 characters, which doesn't fit on the sign. It is also longer than Mojang allows player names to be.";
    /// A line that does not fit a sign.
    LineTooLong = "line_too_long", ERROR, "This text is too long for a line of a sign.";
    /// The command changed a sign.
    UpdatedSign = "updated_sign", INFO, "Updated the sign!";
    /// The config was read again.
    PluginReloaded = "plugin_reloaded", INFO, "Reloaded the configuration files!";
    /// The config could not be read.
    ReloadFailed = "reload_failed", ERROR, "The configuration was not reloaded: %s";
    /// The command needs a player.
    CannotBeUsedByConsole = "cannot_be_used_by_console", ERROR, "This command cannot be used by the console. Sorry!";
    /// `info` on a free block.
    NoProtection = "no_protection", INFO, "This block is not protected.";
    /// `info` on a protectable block.
    InfoUnclaimed = "info_unclaimed", INFO, "This block can be protected with a sign.";
    /// `info`: owner and type.
    InfoTitle = "info_title", INFO, "Protected by %s (%s)";
    /// `info`: who may use it.
    InfoUsers = "info_users", INFO, "Access: %s";
    /// `info`: when it closes.
    InfoTimer = "info_timer", INFO, "Closes after %s seconds";
}

impl Msg {
    /// Its key in the `[messages]` table.
    pub fn config_key(self) -> String {
        self.key().replace('_', "-")
    }

    /// The text of this message for a player; `None` when the config turned it off. `args`
    /// are the values of the translation, the first one is also `{owner}`.
    pub fn text(self, values: &Values, player: Option<Uuid>, args: &[&str]) -> Option<Text> {
        match values.messages.get(&self) {
            Some(own) if own.is_empty() => None,
            Some(own) => Some(Text::mini(&fill(own, args.first().copied(), |token| {
                services::resolve_placeholders(player, token).ok()
            }))),
            None => Some(
                Component::translatable(format!("lockblock.{}", self.key()))
                    .args(args.iter().map(|&a| Component::text(a)))
                    .color(self.color())
                    .into(),
            ),
        }
    }

    /// The English text, for the console: it has no language of its own.
    pub fn english(self, args: &[&str]) -> String {
        let mut parts = self.template().split("%s");
        let mut out = parts.next().unwrap_or_default().to_owned();
        for (i, part) in parts.enumerate() {
            out.push_str(args.get(i).copied().unwrap_or_default());
            out.push_str(part);
        }
        out
    }

    /// Sends it to a player. One who just left gets nothing.
    pub fn send(self, values: &Values, player: Uuid, args: &[&str]) {
        if let Some(text) = self.text(values, Some(player), args) {
            let _: Result<()> = Player::new(player).send(text);
        }
    }
}

/// Puts the owner and the values of placeholders into a template. Each placeholder is resolved
/// on its own and its value escaped, so nobody's name or prefix can bring in markup.
fn fill(template: &str, owner: Option<&str>, resolve: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let token = rest[1..]
            .find('%')
            .map(|end| &rest[..end + 2])
            .filter(|t| t.len() > 2 && !t.contains(char::is_whitespace));
        let Some(token) = token else {
            out.push('%');
            rest = &rest[1..];
            continue;
        };
        match resolve(token) {
            Some(value) if value != token => out.push_str(&escape(&value)),
            _ => out.push_str(token),
        }
        rest = &rest[token.len()..];
    }
    out.push_str(rest);
    match owner {
        Some(owner) => out.replace("{owner}", &escape(owner)),
        None => out,
    }
}

/// Text that MiniMessage shows as it is.
fn escape(text: &str) -> String {
    crate::logic::sign::strip_codes(text)
        .replace('\\', "\\\\")
        .replace('<', "\\<")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_are_filled_safely() {
        let resolve = |token: &str| match token {
            "%player_name%" => Some("<b>Kim".to_owned()),
            other => Some(other.to_owned()),
        };
        assert_eq!(
            fill(
                "<red>{owner}: %player_name%, 100% %nope%",
                Some("A<i>"),
                resolve
            ),
            "<red>A\\<i>: \\<b>Kim, 100% %nope%"
        );
        assert_eq!(fill("50 % off %", None, resolve), "50 % off %");
        assert_eq!(fill("%%", None, resolve), "%%");
    }

    #[test]
    fn the_console_reads_english() {
        assert_eq!(
            Msg::InfoTitle.english(&["Alex", "door"]),
            "Protected by Alex (door)"
        );
    }

    #[test]
    fn every_language_file_fits_the_messages() {
        let english = std::fs::read_to_string("lang/en_us.json").unwrap();
        for msg in Msg::ALL {
            let key = format!("\"lockblock.{}\"", msg.key());
            assert!(english.contains(&key), "{key} is missing in English");
            let line = format!("{key}: {:?}", msg.template());
            assert!(
                english.contains(&line),
                "{line} differs from lang/en_us.json"
            );
        }
        assert_eq!(english.matches("\"lockblock.").count(), Msg::ALL.len());
        for file in std::fs::read_dir("lang").unwrap() {
            let path = file.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            for line in text.lines().filter(|l| l.contains("\"lockblock.")) {
                let key = line.trim().split('"').nth(1).unwrap();
                let base = english.lines().find(|l| l.contains(&format!("\"{key}\"")));
                let base = base.unwrap_or_else(|| panic!("{key} of {path:?} is unknown"));
                let count = |l: &str| l.matches("%s").count();
                assert!(count(line) <= count(base), "{key} of {path:?}");
            }
        }
    }
}
