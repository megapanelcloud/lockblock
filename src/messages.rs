//! What players read: translated by the server for each player's client, or the texts of the
//! `[messages]` table. The translated ones share one look.

use soulshale_plugin::{Color, Component, Text, TextColor, Uuid, services};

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
const SUCCESS: Color = Color::rgb(0x55_ff_55);
const WARNING: Color = Color::rgb(0xff_aa_00);
const INFO: Color = Color::rgb(0xaa_aa_aa);
/// Names and other values inside a line.
const VALUE: Color = Color::rgb(0xff_ff_ff);
/// The plugin's name and its commands.
pub const ACCENT: Color = Color::rgb(0xff_aa_00);

messages! {
    /// Somebody else's block.
    NoAccess = "no_access", ERROR, "Locked: this belongs to %s. Ask them to add you to the sign.";
    /// Somebody else's sign.
    IsClaimedBy = "is_claimed_by", ERROR, "This block has been claimed by %s.";
    /// An admin got past a protection.
    Bypassed = "bypassed", WARNING, "You have just bypassed a protection of %s.";
    /// The owner was away for too long.
    Expired = "expired", WARNING, "The protection of this block has expired due to inactivity of the owner.";
    /// Protected by a click with a sign.
    ClaimedContainer = "claimed_container", SUCCESS, "Protected. Only you can use it. Right-click the sign to let others in.";
    /// Protected by a sign written by hand.
    ClaimedManually = "claimed_manually", SUCCESS, "Created a claim. Only the people listed on the sign can access it.";
    /// How to protect a chest.
    ChestHint = "chest_hint", INFO, "Place a sign on this chest to protect it.";
    /// A sign at somebody else's protection.
    CannotChangeSign = "cannot_change_sign", ERROR, "You cannot change a sign nearby a claimed container.";
    /// A second main sign.
    AddMoreUsersSignInstead = "add_more_users_sign_instead", ERROR, "There can only be one [Private] sign on a protection. Add a [More Users] sign instead.";
    /// The permission is missing.
    NoPermissionForClaim = "no_permission_for_claim", ERROR, "You don't have permission to protect this block.";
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
    UpdatedSign = "updated_sign", SUCCESS, "Updated the sign!";
    /// The config was read again.
    PluginReloaded = "plugin_reloaded", SUCCESS, "Reloaded the configuration files!";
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
    /// A container, in `info`.
    KindContainer = "kind_container", INFO, "container";
    /// A door, in `info`.
    KindDoor = "kind_door", INFO, "door";
    /// A trapdoor or gate, in `info`.
    KindAttachable = "kind_attachable", INFO, "trapdoor or gate";
    /// The first line of the help.
    HelpTitle = "help_title", INFO, "Version %s. Click a command to type it.";
    /// The help: how to protect.
    HelpProtect = "help_protect", INFO, "Protect a chest or door: click it with a sign.";
    /// The help of `info`.
    HelpInfo = "help_info", INFO, "who owns the block you look at";
    /// The help of `set`.
    HelpSet = "help_set", INFO, "changes a line of your sign";
    /// The help of `reload`.
    HelpReload = "help_reload", INFO, "reads config.toml again";
    /// Shown over a command of the help.
    HelpClick = "help_click", INFO, "Click to type this command";
    /// `set` without a line or a text.
    SetUsage = "set_usage", INFO, "Look at your sign and type /lockblock set <2-4> <text>.";
}

/// A chat line behind the plugin's name.
pub fn prefixed(line: Component) -> Component {
    Component::empty()
        .append(Component::text("LockBlock").color(ACCENT))
        .append(Component::text(" \u{bb} ").color(TextColor::DARK_GRAY))
        .append(line)
}

impl Msg {
    /// Its key in the `[messages]` table.
    pub fn config_key(self) -> String {
        self.key().replace('_', "-")
    }

    /// The text the config set for this message, `{owner}` filled in; `Some(None)` when it
    /// turned the message off, `None` when the translation is used.
    pub fn own(
        self,
        values: &Values,
        player: Option<Uuid>,
        owner: Option<&str>,
    ) -> Option<Option<Text>> {
        let own = values.messages.get(&self)?;
        Some((!own.is_empty()).then(|| {
            Text::mini(&fill(own, owner, |token| {
                services::resolve_placeholders(player, token).ok()
            }))
        }))
    }

    /// The translated line; its values stand out.
    pub fn component(self, args: impl IntoIterator<Item = Component>) -> Component {
        Component::translatable(format!("lockblock.{}", self.key()))
            .args(args.into_iter().map(|a| a.color(VALUE)))
            .color(self.color())
    }

    /// The text of this message for a player; `None` when the config turned it off. `args`
    /// are the values of the translation, the first one is also `{owner}`. A chat line gets
    /// the plugin's name in front; a text of the config stays as it is.
    pub fn text(
        self,
        values: &Values,
        player: Option<Uuid>,
        args: &[&str],
        chat: bool,
    ) -> Option<Text> {
        if let Some(own) = self.own(values, player, args.first().copied()) {
            return own;
        }
        let line = self.component(args.iter().map(|&a| Component::text(a)));
        Some(if chat { prefixed(line) } else { line }.into())
    }

    /// Whether this answers something players repeat, a click for example: it shows above the
    /// hotbar, and not again right away.
    pub const fn is_notice(self) -> bool {
        matches!(
            self,
            Msg::NoAccess | Msg::IsClaimedBy | Msg::Bypassed | Msg::Expired | Msg::CannotChangeSign
        )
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
