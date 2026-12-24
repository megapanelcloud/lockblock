//! `/lockblock help`: the commands the sender may use; a click types one into the chat.

use soulshale_plugin::{
    ClickEvent, Component, HoverEvent, Invocation, Player, Result, Sender, Text,
};

use crate::messages::{ACCENT, Msg, prefixed};
use crate::permissions as node;
use crate::state::State;

/// A command, what is typed on a click, its description and its permission.
const COMMANDS: [(&str, &str, Msg, &str); 3] = [
    (
        "/lockblock info",
        "/lockblock info",
        Msg::HelpInfo,
        node::INFO,
    ),
    (
        "/lockblock set <2-4> <text>",
        "/lockblock set ",
        Msg::HelpSet,
        node::EDIT,
    ),
    (
        "/lockblock reload",
        "/lockblock reload",
        Msg::HelpReload,
        node::RELOAD,
    ),
];

impl State {
    pub(super) fn help(&self, inv: &Invocation<'_>) -> Result<i32> {
        let version = env!("CARGO_PKG_VERSION");
        let Sender::Player(uuid) = inv.sender() else {
            let mut lines = vec![format!("LockBlock {version}")];
            for (usage, _, about, _) in COMMANDS {
                lines.push(format!("{usage}: {}", about.english(&[])));
            }
            inv.reply(&Text::plain(lines.join("\n")))?;
            return Ok(1);
        };
        let player = Player::new(uuid);
        let may = |node| player.has_permission(node).unwrap_or(false);
        let title = Msg::HelpTitle.component([Component::text(version)]);
        inv.reply(&prefixed(title).into())?;
        if may(node::PROTECT) {
            let line = Component::text("  ").append(Msg::HelpProtect.component([]));
            inv.reply(&line.into())?;
        }
        for (usage, typed, about, _) in COMMANDS.into_iter().filter(|c| may(c.3)) {
            let line = Component::text("  ")
                .append(Component::text(usage).color(ACCENT))
                .append(Component::text("  "))
                .append(about.component([]))
                .click(ClickEvent::SuggestCommand(typed.to_owned()))
                .hover(HoverEvent::text(Msg::HelpClick.component([])));
            inv.reply(&line.into())?;
        }
        Ok(1)
    }
}
