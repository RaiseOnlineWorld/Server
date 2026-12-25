//! The shop and gold records the player writes about itself (R-PROTO-6; plan Phase 3 Task 23):
//! `ChangeGoldClinetSend`, `ClientReceiveLoot`, `BuyingError`, `SellingError` and
//! `Client_GateTeleportCostError`. Which record answers which request is in
//! [`crate::item::notice`] and [`super`].
//!
//! **Gold on the wire (pre-flight m8).** `ChangeGoldClinetSend` carries `newGold` and `CurrentGold`
//! as `u64` (R3-03); [`Gold`] is `i64`. Both are narrowed with `try_from`, and a value below 0 or
//! above the carry cap is never sent: the writer refuses ([`PlayerError::OutOfRange`]) instead.

use ro_protocol::enums::{BuyingErrorCode, SellingErrorCode};
use ro_protocol::facts;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_util::Gold;

use crate::item::SlotRef;
use crate::item::wire::slot_info;
use crate::player::{Player, PlayerError};

/// A non-negative `i64` fact as `u8`; out of range fails the build.
const fn fact_u8(value: i64) -> u8 {
    assert!(
        value >= 0 && value <= u8::MAX as i64,
        "fact out of u8 range"
    );
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "range checked by the assert above"
    )]
    let v = value as u8;
    v
}

/// `ChangeGoldClinetSend.Type` of gold spent (`udp.gold_change.type_spent`, observed).
const TYPE_SPENT: u8 = fact_u8(facts::UDP_GOLD_CHANGE_TYPE_SPENT);
/// `ChangeGoldClinetSend.Type` of a sale (`udp.gold_change.type_sale`, observed).
const TYPE_SALE: u8 = fact_u8(facts::UDP_GOLD_CHANGE_TYPE_SALE);
/// `ChangeGoldClinetSend.Type` of gold picked up from a box (`udp.gold_change.type_loot`, observed).
const TYPE_LOOT: u8 = fact_u8(facts::UDP_GOLD_CHANGE_TYPE_LOOT);

/// The `Picket` flag of `ClientReceiveLoot`: false in every captured call (three loot and two shop
/// deliveries of the official session 2026-12-12); its meaning is not resolved (K69, guessed).
const PICKET: bool = false;

/// What a gold change was, as `ChangeGoldClinetSend.Type` tells the client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoldChangeKind {
    /// Gold spent: a purchase or a gate cost (Type 1).
    Spent,
    /// Gold paid for a sale, and the gold of a finished quest (Type 2; both observed).
    Sale,
    /// Gold picked up from a loot box (Type 3, Task 30).
    Loot,
}

impl GoldChangeKind {
    /// The `Type` byte.
    pub const fn code(self) -> u8 {
        match self {
            Self::Spent => TYPE_SPENT,
            Self::Sale => TYPE_SALE,
            Self::Loot => TYPE_LOOT,
        }
    }
}

/// `gold` as the wire's `u64`, inside 0 ..= `cap`.
fn wire_gold(gold: Gold, cap: Gold, field: &'static str) -> Result<u64, PlayerError> {
    if gold.0 > cap.0 {
        return Err(PlayerError::OutOfRange(field));
    }
    u64::try_from(gold.0).map_err(|_| PlayerError::OutOfRange(field))
}

impl Player {
    /// `ChangeGoldClinetSend(Type, newGold, CurrentGold)`: a change of `amount` gold of `kind`, and
    /// the balance the player holds now. A zero amount is not sent (the engine's send rule), as the
    /// official sales worth nothing show.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when the amount or the balance is below 0 or above `cap`.
    pub fn gold_change(
        &self,
        kind: GoldChangeKind,
        amount: Gold,
        cap: Gold,
    ) -> Result<pawn::ChangeGoldClinetSendParams, PlayerError> {
        Ok(pawn::ChangeGoldClinetSendParams {
            type_value: Some(kind.code()),
            new_gold: Some(wire_gold(amount, cap, "newGold")?),
            current_gold: Some(wire_gold(self.gold, cap, "CurrentGold")?),
        })
    }

    /// `ClientReceiveLoot(NewItem, Picket)`: the inventory slot `at` as it is now, after it received
    /// an item (the catalog's reading: the slot the item now fills).
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value of the item does not fit its field.
    pub fn received_loot(&self, at: SlotRef) -> Result<pawn::ClientReceiveLootParams, PlayerError> {
        Ok(pawn::ClientReceiveLootParams {
            new_item: Some(slot_info(&self.slot_record(at)?)),
            picket: PICKET,
        })
    }

    /// `BuyingError(ErrorLog)` with the client's purchase code.
    pub fn buying_error(&self, code: BuyingErrorCode) -> pawn::BuyingErrorParams {
        pawn::BuyingErrorParams {
            error_log: Some(code),
        }
    }

    /// `SellingError(ErrorLog)` with the client's sale code.
    pub fn selling_error(&self, code: SellingErrorCode) -> pawn::SellingErrorParams {
        pawn::SellingErrorParams {
            error_log: Some(code),
        }
    }

    /// `Client_GateTeleportCostError(finalCost)`: the gate's cost the player lacks (`teleport_gate`'s
    /// `TeleportCost`, K122 G5).
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when the cost does not fit the `int32` field.
    pub fn gate_cost_error(
        &self,
        cost: Gold,
    ) -> Result<pawn::ClientGateTeleportCostErrorParams, PlayerError> {
        Ok(pawn::ClientGateTeleportCostErrorParams {
            final_cost: Some(
                i32::try_from(cost.0).map_err(|_| PlayerError::OutOfRange("finalCost"))?,
            ),
        })
    }
}
