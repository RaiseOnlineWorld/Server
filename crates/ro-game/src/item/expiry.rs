//! Items whose time has passed (K191): an item disappears when its `expires_at` comes, wherever it
//! lies. The official sweep's body was not located (`DeleteOperationExpirationItemTimeOut` has no code
//! reference, `docs/phase-4/re-bags.md` QB-2), so what is sent and how often it runs are `guessed`
//! (`docs/phase-3/guessed-values.md`).
//!
//! **The removal.** Everything that ended goes in one [`Exchange`] with no other side (after a refusal
//! each item in one of its own, so one that cannot go does not hold back the others): one economy
//! row per item with `EItemDeleteOperationType::DeleteOperationExpirationItemTimeOut`, applied when the
//! database committed it (spec 11.4). No flag protects an item: a sealed, bound, locked, rented or
//! test-shop item ends like any other. An item a pending exchange holds waits for that exchange. A
//! worn bag goes without the contents of its tab: they stay in the bag slots, can be taken out and
//! nothing can be put in ([`super::bag::tab_open`]), and each of them ends by its own time.
//!
//! **Memory only** (K171): finding the items reads what the player holds. What ended while its owner
//! was offline is found after the next entry. [`expired_items`] sweeps every container the player
//! holds, the account's bank among them (Task 8): an item in the bank of an account with nobody in the
//! game ends after the next entry of any of its characters. A store that the player does not hold calls
//! [`removal`] with what it holds.
//!
//! **Runes** are not ended here: a timed rune becomes `Reforgable` in its socket ([`super::rune_expiry`],
//! Phase 4 Task 27); the stat recalc does not count one (`player::stats::runes`).

use std::collections::BTreeSet;

use jiff::Timestamp;
use ro_content::ItemTable;
use ro_protocol::enums::{EItemDeleteOperationType, EquipmentType};
use ro_util::ItemSerial;

use super::request::{Exchange, Give, TxnAction, TxnLimits, TxnRequest};
use super::txn::{Counterpart, EconomyReason, TxnId};
use super::{Container, ItemInstance, SlotRef, TxnNotice, plan};
use crate::effect::Effect;
use crate::player::Player;
use crate::unit::PlayerId;

/// Why an expired item leaves.
pub const EXPIRED: EconomyReason =
    EconomyReason::ItemRemoval(EItemDeleteOperationType::DeleteOperationExpirationItemTimeOut);

/// The removal of everything in `held` whose time has passed at `now` (the second its end names
/// counts), whole stacks; a slot `is_locked` reports is left out. `None` when nothing ended. The
/// entry point for every store of items (module documentation).
pub fn removal<'a>(
    held: impl Iterator<Item = (SlotRef, &'a ItemInstance)>,
    is_locked: impl Fn(SlotRef) -> bool,
    now: Timestamp,
) -> Option<TxnAction> {
    let give: Vec<Give> = held
        .filter(|(at, item)| item.expires_at.is_some_and(|end| end <= now) && !is_locked(*at))
        .map(|(at, item)| Give {
            at,
            count: item.amount,
        })
        .collect();
    (!give.is_empty()).then(|| {
        TxnAction::Exchange(Exchange {
            receive: Vec::new(),
            give,
            gold_delta: 0,
            reason: EXPIRED,
            counterpart: Counterpart::None,
        })
    })
}

/// Compute: the removals of the items of `player` (arena id `id`) whose time has passed at `now`,
/// worn, in the inventory, in the bags and in the bank: all in one transaction, or with `apart` one for
/// each. The database refuses a transaction whole, and an item it holds otherwise than memory does (a
/// stack whose uses were lost, `docs/phase-3/anti-dupe.md` section 7) stays until the next entry: after a
/// refusal the instance asks for the items apart, and an item whose own removal was refused is in
/// `refused` and left out until then (P9-325).
pub fn expired_items(
    player: &Player,
    id: PlayerId,
    items: &ItemTable,
    limits: &TxnLimits,
    now: Timestamp,
    apart: bool,
    refused: &BTreeSet<ItemSerial>,
) -> Vec<Effect> {
    let inventory = &player.inventory;
    let locked = |at| {
        inventory.is_locked(at)
            || inventory
                .get(at)
                .is_some_and(|item| refused.contains(&item.serial))
    };
    let held = || inventory.all().map(|entry| (entry.at, entry.item));
    let actions: Vec<TxnAction> = if apart {
        held()
            .filter_map(|one| removal(std::iter::once(one), locked, now))
            .collect()
    } else {
        removal(held(), locked, now).into_iter().collect()
    };
    actions
        .into_iter()
        .filter_map(|action| planned(player, id, items, limits, action))
        .collect()
}

/// The effect of one removal.
fn planned(
    player: &Player,
    id: PlayerId,
    items: &ItemTable,
    limits: &TxnLimits,
    action: TxnAction,
) -> Option<Effect> {
    let request = TxnRequest {
        id: TxnId::DRAFT,
        character: player.character,
        action,
    };
    match plan(&player.inventory, player.gold, items, limits, request) {
        Ok(txn) => {
            let worn = txn
                .touched()
                .into_iter()
                .filter(|at| at.container() == Container::Equipment)
                .filter_map(|at| u8::try_from(at.index()).ok())
                .filter_map(|index| EquipmentType::try_from(index).ok())
                .collect();
            Some(Effect::ItemTxnNoticed {
                player: id,
                txn,
                notice: TxnNotice::Expired { worn },
            })
        }
        Err(error) => {
            tracing::error!(
                character_id = player.character.0,
                %error,
                "removal of expired items not planned"
            );
            None
        }
    }
}
