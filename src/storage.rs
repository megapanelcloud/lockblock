//! What the plugin saves: the data on protection signs and each player's count of protections.
//! There is no database; everything is kept by the server.

use soulshale_plugin::{Ctx, DataHolder, Error, Result, Uuid, raw};

use crate::logic::pos::Pos;
use crate::logic::sign::Sign;
use crate::state::State;
use crate::world::View;

/// The key of a player's count of protections, in the plugin's namespace.
const CREATED: &str = "created";

impl View<'_> {
    /// Writes a protection sign: its text and its saved data in one step.
    pub fn save_sign(&self, sign: &Sign) -> Result<()> {
        let tree = self
            .block_entity(sign.pos)
            .ok_or_else(|| Error::msg("the sign is gone"))?;
        let changes = sign.changes(&self.settings.values.tags, &tree);
        raw::blocks::merge_entity_nbt_bytes(
            self.ctx,
            self.world,
            sign.pos.into(),
            &changes.to_bytes(),
        )
    }

    /// Removes the saved data of a sign that protects nothing any more.
    pub fn forget_sign(&self, at: Pos) -> Result<()> {
        let Some(tree) = self.block_entity(at) else {
            return Ok(());
        };
        let changes = Sign::forget(&tree);
        raw::blocks::merge_entity_nbt_bytes(self.ctx, self.world, at.into(), &changes.to_bytes())
    }
}

impl State {
    /// Counts a protection a player created.
    pub fn count_created(&self, ctx: &Ctx<'_>, player: Uuid) -> Result<()> {
        let data = ctx.entity(player);
        let count = data
            .get_data::<i32>(CREATED)
            .ok()
            .flatten()
            .unwrap_or(0)
            .saturating_add(1);
        data.put_data(CREATED, count)?;
        self.players.set_created(player, count);
        Ok(())
    }

    /// Reads the count of a player who joined.
    pub fn load_created(&self, ctx: &Ctx<'_>, player: Uuid) {
        if let Ok(Some(count)) = ctx.entity(player).get_data::<i32>(CREATED) {
            self.players.set_created(player, count);
        }
    }
}
