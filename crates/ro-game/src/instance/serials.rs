//! The serial registry in the instance (Phase 4 Task 9, G-P3-31, [`crate::item::registry`]): what happens
//! when a second player would hold an item. Nothing of it is a client's doing, and it never happens while
//! the server is right: it is logged at `error` and recorded as a violation (R-SEC-3).

use ro_util::{CharacterId, ItemSerial};

use super::Instance;
use crate::item::registry::{HeldElsewhere, SerialRegistry};
use crate::item::{Inventory, ItemTxn, ItemTxnFailure};
use crate::unit::PlayerId;
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};

/// How often a transaction draws again for a new item whose serial a player holds: once more than the
/// database allows (K58). Two in a row point to a broken generator.
const REDRAWS: usize = 2;

impl Instance {
    /// Who holds which item here.
    pub fn serials(&self) -> &SerialRegistry {
        &self.serials
    }

    /// Reports that `character` would be the second holder of an item.
    pub(super) fn report_second_holder(&mut self, character: CharacterId, held: HeldElsewhere) {
        let holder = self.players.get(held.holder);
        tracing::error!(
            character_id = character.0,
            holder_character_id = holder.map(|placed| placed.player.character.0),
            item_serial = held.serial.0,
            "dupe signal: a player of the instance holds this item already; the second holder is refused"
        );
        self.record_violation(&Violation {
            kind: ViolationKind::DuplicateItem,
            severity: Severity::High,
            context: ViolationContext {
                character: Some(character),
                opcode: None,
                detail: "an item another player of the instance holds",
            },
        });
    }

    /// Whether a player of `character` with `inventory` may enter: none of its items is held here.
    pub(super) fn may_hold(&mut self, character: CharacterId, inventory: &Inventory) -> bool {
        match self.serials.held_by_another(inventory) {
            Some(held) => {
                self.report_second_holder(character, held);
                false
            }
            None => true,
        }
    }

    /// Gives `txn` of `player` its serials and checks that nobody else holds one of the items it brings.
    /// A new item draws again ([`REDRAWS`]); an item that exists already keeps its serial and is refused.
    ///
    /// # Errors
    /// [`ItemTxnFailure::Unavailable`] without a serial source, [`ItemTxnFailure::SerialTaken`] for an item
    /// another player holds.
    pub(super) fn assign_serials(
        &mut self,
        player: PlayerId,
        txn: &mut ItemTxn,
    ) -> Result<(), ItemTxnFailure> {
        for _ in 0..=REDRAWS {
            if txn.creates() {
                let source = self.item_deps.serials.as_deref_mut();
                txn.redraw_serials(source.ok_or(ItemTxnFailure::Unavailable)?);
            }
            let Some(held) = self.serials.taken_by_another(player, txn) else {
                return Ok(());
            };
            if txn.reinserts(held.serial) {
                return Err(self.refuse_second_holder(txn.character(), held));
            }
        }
        tracing::error!(
            character_id = txn.character().0,
            "the serial source draws serials that are held; the item transaction is refused"
        );
        Err(ItemTxnFailure::Unavailable)
    }

    fn refuse_second_holder(
        &mut self,
        character: CharacterId,
        held: HeldElsewhere,
    ) -> ItemTxnFailure {
        self.report_second_holder(character, held);
        ItemTxnFailure::SerialTaken(ItemSerial(held.serial.0))
    }

    /// `txn` was carried out on the inventory of `player`.
    pub(super) fn note_holders(&mut self, player: PlayerId, txn: &ItemTxn) {
        if let Some(placed) = self.players.get(player) {
            self.serials.release(player, txn, &placed.player.inventory);
            self.serials.insert(player, txn);
        }
    }
}
