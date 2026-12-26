//! The developer test shop, selling list 1000 (K55, K59; `docs/data/tables/npc_shop_item.md` §2d.4,
//! §2d.5; `docs/data/economy-client-evidence.md` E-6).
//!
//! The client's widget `ShopItem` shows list 1000 and asks for an item with
//! `Server_TestShopGiveRewardItem(ItemId, iRewardCount)`; `Server_GetFreeShop()` →
//! `Client_GetFreeShop(isAvailable)` lets the server report the shop open or closed. Our server keeps
//! it open by default (K55, `game.server_settings.test_shop_open`, read at boot and changed by the admin
//! command `setting`).
//!
//! A give is checked: the shop open, the item a row of list 1000, the count 1 ..= the row's pieces
//! (`sell_price`, 1 when it is 0). Anything else is refused and recorded (R-SEC-3); no item outside
//! list 1000 is ever given free. A valid give is then refused while the player is busy (one pending
//! give, or any exchange, at a time) and within [`GIVE_INTERVAL`] of its last one (final review
//! B m-6; the instance judges both at apply). Production keeps the shop closed unless
//! `[items] test_shop_open` is set (`ItemsConfig`).
//!
//! A granted give is an Exchange with the test shop
//! (`EGiveItemType::FreeShopReward`) whose item carries the marker `is_test_shop_item` and the flag
//! `ITEM_FLAG_NOT_TRADEMERCHANT` (K59): never sold, dropped or traded. The normal receive rules
//! apply (free slots, weight): a give that does not fit is refused with `InventoryFullError`.
//!
//! No reply of a refused give is known (the RPCs were never captured): a refusal answers nothing
//! but `InventoryFullError` for room and weight (registered, `guessed-values.md`). A granted give
//! is announced with `UpdateInventoryNativeGiveItem` (Task 19's receive notice, `guessed`).

use std::time::Duration;

use ro_content::{Content, TEST_SHOP};
use ro_protocol::enums::{EGiveItemType, ItemFlag};
use ro_protocol::rpcs::social_system_component_c as social;
use ro_util::ItemId;

use super::{ShopRefusal, buy::bought_item};
use crate::effect::Effect;
use crate::item::wire::inventory_full;
use crate::item::{
    Counterpart, EconomyReason, Exchange, ItemCall, ItemTxn, NewItem, Receive, TxnAction, TxnError,
    TxnId, TxnLimits, TxnNotice, TxnRequest, plan,
};
use crate::player::Player;
use crate::unit::PlayerId;
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};

/// The shortest time between two test-shop gives of one player (final review B m-6; ours,
/// `guessed`, registered): with the busy check (one pending give at a time) it bounds the writer
/// jobs and economy rows one client can make. The official test shop is not observed.
pub const GIVE_INTERVAL: Duration = Duration::from_secs(1);

/// The flag a test-shop item carries toward the client (K59, `npc_shop_item.md` §2d.5): shown as not
/// tradeable; the server's own rule is the marker `is_test_shop_item`.
const TEST_SHOP_FLAG: ItemFlag = ItemFlag::ItemFlagNotTrademerchant;

/// `Server_GetFreeShop()`: `Client_GetFreeShop(isAvailable)` with the server's setting.
pub fn free_shop(id: PlayerId, open: bool) -> Vec<Effect> {
    vec![Effect::SendItemRpc {
        player: id,
        call: ItemCall::FreeShop(social::ClientGetFreeShopParams { is_available: open }),
    }]
}

/// The test-shop give of `count` pieces of `item` to `player`, checked (module documentation).
///
/// # Errors
/// [`ShopRefusal::TestShopClosed`], [`ShopRefusal::NotInTestShop`], [`ShopRefusal::BadCount`], or
/// the item core's refusal ([`ShopRefusal::of_planner`]).
pub fn give(
    player: &Player,
    item: i32,
    count: i32,
    open: bool,
    content: &Content,
) -> Result<ItemTxn, ShopRefusal> {
    if !open {
        return Err(ShopRefusal::TestShopClosed);
    }
    let item = ItemId(item);
    let pieces = content
        .shops
        .list(TEST_SHOP)
        .and_then(|list| list.test_shop_pieces(item))
        .ok_or(ShopRefusal::NotInTestShop(item))?;
    let amount = u32::try_from(count)
        .ok()
        .filter(|amount| (1..=pieces).contains(amount))
        .ok_or(ShopRefusal::BadCount(count))?;
    let def = content
        .items
        .get(item)
        .ok_or(ShopRefusal::UnknownItem(item))?;
    let given = NewItem {
        flag: TEST_SHOP_FLAG,
        is_test_shop_item: true,
        ..bought_item(def, amount)
    };
    plan(
        &player.inventory,
        player.gold,
        &content.items,
        &TxnLimits::for_player(player, content.mechanics.gold_carry_cap()),
        TxnRequest {
            id: TxnId::DRAFT,
            character: player.character,
            action: TxnAction::Exchange(Exchange {
                receive: vec![Receive::New(given)],
                give: Vec::new(),
                gold_delta: 0,
                reason: EconomyReason::ItemGain(EGiveItemType::FreeShopReward),
                counterpart: Counterpart::TestShop,
            }),
        },
    )
    .map_err(|error| match error {
        // The receive rules' own refusals keep their item-core cause for the answer below.
        TxnError::NoRoom => ShopRefusal::NoFreeSlot,
        TxnError::Overweight => ShopRefusal::NoWeight,
        other => ShopRefusal::of_planner(other),
    })
}

/// `Server_TestShopGiveRewardItem(ItemId, iRewardCount)` of the player `id` (read-only).
pub fn give_request(
    player: &Player,
    id: PlayerId,
    item: i32,
    count: i32,
    open: bool,
    content: &Content,
) -> Vec<Effect> {
    match give(player, item, count, open, content) {
        Ok(txn) => {
            let amount = u32::try_from(count).unwrap_or(0);
            vec![Effect::ItemTxnNoticed {
                player: id,
                txn,
                notice: TxnNotice::Give {
                    item: ItemId(item),
                    amount,
                },
            }]
        }
        Err(refusal) => {
            let mut out = Vec::new();
            tracing::debug!(
                character_id = player.character.0,
                item_id = item,
                count,
                %refusal,
                "test-shop give refused"
            );
            if let Some((kind, severity)) = refusal.violation() {
                out.push(violation(player, kind, severity));
            }
            let full = match refusal {
                ShopRefusal::NoFreeSlot => inventory_full(TxnError::NoRoom),
                ShopRefusal::NoWeight => inventory_full(TxnError::Overweight),
                _ => None,
            };
            if let Some(params) = full {
                out.push(Effect::SendItemRpc {
                    player: id,
                    call: ItemCall::InventoryFull(params),
                });
            }
            out
        }
    }
}

fn violation(player: &Player, kind: ViolationKind, severity: Severity) -> Effect {
    Effect::Violation(Violation {
        kind,
        severity,
        context: ViolationContext {
            character: Some(player.character),
            opcode: None,
            detail: "test-shop give refused",
        },
    })
}
