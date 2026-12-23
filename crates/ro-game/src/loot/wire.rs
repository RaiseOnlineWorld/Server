//! What a loot box and a looting player write about themselves (R-PROTO-6; plan Phase 3 Task 30),
//! after the official session 2026-12-12 (`tests/golden/2026-12-04/phase3/official/udp-loot.jsonl`,
//! `udp-opens.jsonl`):
//!
//! - the box's actor `DropBox_C`: the roles, `Instigator` (the dead monster's actor), `OwnerID`
//!   (the owner's name) and `OwnerParty` (-1 without a party); `BoxType` is never sent (every
//!   captured open);
//! - `OpenLootContainer(Name, ItemsArray, Location, IsSpecial)`, the answer to `TryToLootBox`: the
//!   empty title (G-P3-35 ruling), one `InventorySlotInfo` per entry of the player's list (an entry to
//!   take with `SlotNumber` -1, no serial and no flag; a taken one as the empty record: all 14 such
//!   entries of the captured re-opens), the box's location, never special;
//! - the pick-up of an entry: `ClientReceiveLoot(NewItem, Picket = true)` with the inventory slot the
//!   item fills now (an item) or `ChangeGoldClinetSend(Type 3, amount, balance)` (the gold), then
//!   `DropItemSucces(slot)` with the box slot, in one frame (all 21 captured pick-ups).

use ro_content::Expiration;
use ro_protocol::FString;
use ro_protocol::enums::ENetRole;
use ro_protocol::facts;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::structs::InventorySlotInfo;
use ro_protocol::udp::DropBoxCRep;
use ro_protocol::ue::{ObjectRef, Vector};

use super::container::{EntryState, LootBox, LootEntry};
use crate::item::SlotRef;
use crate::item::wire::slot_info;
use crate::player::{ItemSlot, Player, PlayerError, RuneSlot};
use crate::server_zone::ServerZone;
use crate::unit::PlayerId;

/// The `SlotNumber` of a box entry the player may take (`udp.loot.offered_entry_slot_number`).
const OFFERED_SLOT_NUMBER: i32 = {
    let v = facts::UDP_LOOT_OFFERED_ENTRY_SLOT_NUMBER;
    assert!(
        v >= i32::MIN as i64 && v <= i32::MAX as i64,
        "fact out of i32 range"
    );
    #[expect(clippy::cast_possible_truncation, reason = "range checked above")]
    let v = v as i32;
    v
};

/// `ClientReceiveLoot.Picket` of an item picked up from a box (`udp.loot.picket_of_a_pick_up`).
const PICKET_OF_A_PICK_UP: bool = facts::UDP_LOOT_PICKET_OF_A_PICK_UP;

impl LootBox {
    /// Writes the box's replicated state into `rep` (R-ARCH-4): the roles of a simulated actor,
    /// the dead monster as `Instigator`, the owner's name and its party. `BoxType` is left at its
    /// default, as every captured box.
    pub fn replicate(&self, rep: &mut DropBoxCRep) {
        rep.remote_role.set(ENetRole::RoleSimulatedProxy);
        rep.role.set(ENetRole::RoleAuthority);
        rep.instigator.set(ObjectRef::new(self.instigator.0));
        rep.owner_id.set(FString::new(&self.owner_name));
        rep.owner_party.set(self.owner_party);
    }

    /// `OpenLootContainer` of the box for `player`: its entries in their order (see the module
    /// documentation), its location, the empty title, not special.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value of an entry does not fit its field.
    pub fn open_container(
        &self,
        player: PlayerId,
        zone: ServerZone,
    ) -> Result<pawn::OpenLootContainerParams, PlayerError> {
        let items = self
            .entries_for(player)
            .iter()
            .map(|entry| entry_info(entry, zone))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(pawn::OpenLootContainerParams {
            name: None,
            items_array: Some(items),
            location: Some(Vector {
                x: f64::from(self.position.x),
                y: f64::from(self.position.y),
                z: f64::from(self.position.z),
            }),
            is_special: false,
        })
    }
}

/// The `InventorySlotInfo` of one box entry: the entry while it can be taken, the empty record
/// once it is taken or held by a pick-up. An end (a Unix time) is told in the server's local time `zone`,
/// as the received item tells it; minutes after the pick-up are sent as they are.
fn entry_info(entry: &LootEntry, zone: ServerZone) -> Result<InventorySlotInfo, PlayerError> {
    if entry.state != EntryState::Available {
        return Ok(slot_info(&ItemSlot::default()));
    }
    let d = &entry.drop;
    let mut runes = [RuneSlot::default(); 4];
    for (slot, rune) in runes.iter_mut().zip(d.runes) {
        *slot = RuneSlot {
            is_empty: rune.is_empty,
            is_open: rune.is_open,
            kind: rune.kind,
            ..RuneSlot::default()
        };
    }
    Ok(slot_info(&ItemSlot {
        item_num: d.item.0,
        amount: d.count,
        slot_number: OFFERED_SLOT_NUMBER,
        duration: d.duration,
        remaining_rental_time: 0,
        expiration_time: match Expiration::from_stored(d.expiration) {
            Some(Expiration::UnixSeconds(end)) => zone.wire_end(i64::from(end)),
            _ => d.expiration,
        },
        runes,
        serial: 0,
        flag: u8::from(d.flag),
        ..ItemSlot::default()
    }))
}

impl Player {
    /// `DropItemSucces(slot)`: the box slot `slot` was taken.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] for a slot beyond `i32`.
    pub fn loot_taken(&self, slot: usize) -> Result<pawn::DropItemSuccesParams, PlayerError> {
        Ok(pawn::DropItemSuccesParams {
            slot: Some(i32::try_from(slot).map_err(|_| PlayerError::OutOfRange("slot"))?),
        })
    }

    /// `ClientReceiveLoot(NewItem, true)`: the inventory slot `at` as it is now, after a pick-up.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value of the item does not fit its field.
    pub fn picked_up(&self, at: SlotRef) -> Result<pawn::ClientReceiveLootParams, PlayerError> {
        Ok(pawn::ClientReceiveLootParams {
            new_item: Some(slot_info(&self.slot_record(at)?)),
            picket: PICKET_OF_A_PICK_UP,
        })
    }
}
