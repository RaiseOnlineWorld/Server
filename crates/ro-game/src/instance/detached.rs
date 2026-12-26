//! Players whose stay leaves their stored character alone ([`crate::player::Player::is_detached`], Phase 7
//! Task 17): their item changes, and the change into a prepared character.

use ro_content::deathmatch::PreparedCharacter;

use super::Instance;
use super::items::settle::outcome_of;
use crate::effect::Effect;
use crate::event::free_for_all::character_swap::{Sex, SwapError, room_player};
use crate::item::{ItemTxn, ItemTxnFailure, TxnClass};
use crate::unit::PlayerId;

const MILLIS_PER_SECOND: i64 = 1000;

/// Whether `txn` only changes places inside the player's own bag and equipment. Everything else has another
/// side or gives something away for good: gold, a shop, the bank, the ground, a service, a reward.
fn stays_with_the_player(txn: &ItemTxn) -> bool {
    txn.class() == TxnClass::Rearrange
        && txn.gold_delta() == 0
        && txn.bank_gold_delta() == 0
        && txn.animal().is_none()
        && txn.helper().is_none()
        && txn.awake().is_none()
        && txn.service().is_none()
        && txn.seal_password().is_none()
        && txn.shop_order().is_none()
        && txn.skill_unlock().is_none()
        && txn.sign_in().is_none()
        && txn.reward().is_none()
        && txn.touched().iter().all(|at| !at.container().is_account())
}

impl Instance {
    /// An item transaction of a detached player: carried out in memory and never queued, or refused.
    pub(super) fn carry_out_detached(
        &mut self,
        player: PlayerId,
        mut txn: ItemTxn,
    ) -> Result<Option<Effect>, ItemTxnFailure> {
        if !stays_with_the_player(&txn) {
            tracing::debug!(
                character_id = txn.character().0,
                reason = ?txn.reason(),
                "item transaction refused: nothing of this stay is written"
            );
            return Err(ItemTxnFailure::Unavailable);
        }
        self.assign_serials(player, &mut txn)?;
        let items = &self.session.content.items;
        let Some(placed) = self.players.get_mut(player) else {
            return Err(ItemTxnFailure::Stale);
        };
        let inventory = &placed.player.inventory;
        if inventory.blocked_by_lock(&txn).is_some() || inventory.check(&txn, items).is_err() {
            return Err(ItemTxnFailure::Stale);
        }
        let outcome = outcome_of(&placed.player, &txn, items)?;
        let effect = outcome.carry_out(&mut placed.player, player);
        self.note_holders(player, &txn);
        Ok(Some(effect))
    }

    /// Makes the detached player `id` play `character`: a whole new one with full health, whatever it played
    /// before (apply phase). The caller tells the clients.
    ///
    /// # Errors
    /// [`SwapError`]; the player then stays as it is.
    pub fn play_prepared(
        &mut self,
        id: PlayerId,
        character: &PreparedCharacter,
        sex: Sex,
    ) -> Result<(), SwapError> {
        let content = self.session.content.clone();
        let placed = self.players.get(id).ok_or(SwapError::NotHere)?;
        if !placed.player.is_detached() {
            return Err(SwapError::NotDetached);
        }
        let source = self
            .item_deps
            .serials
            .as_deref_mut()
            .ok_or(SwapError::NoSerials)?;
        let mut next = room_player(&placed.player, character, sex, source, &content)?;
        next.refresh_stats(
            &content,
            self.clock.unix_millis().div_euclid(MILLIS_PER_SECOND),
        )?;
        next.unit.health = next.unit.max_health;
        next.unit.mana = next.unit.max_mana;
        if !self.may_hold(next.character, &next.inventory) {
            return Err(SwapError::SerialTaken);
        }
        let Some(placed) = self.players.get_mut(id) else {
            return Err(SwapError::NotHere);
        };
        self.serials.leave(id, &placed.player.inventory);
        self.serials.enter(id, &next.inventory);
        placed.player = next;
        placed.death = None;
        placed.revive_offer = None;
        placed.kill_streak = None;
        Ok(())
    }
}
