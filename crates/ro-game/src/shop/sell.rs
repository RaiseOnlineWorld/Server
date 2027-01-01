//! A sale to an NPC (plan Phase 3 Task 23): the port of the client's sale check `IsSellinSucces`
//! (thunk `0x1455466D0`, body `0x14579ADA0`, K141; `docs/phase-3/formulas-progression-loot.md`
//! §6.2) and the Exchange it leads to.
//!
//! The body, in its order (codes of `SellingErrorCode`): a busy or dead seller → 112; the owner
//! controller's flag → 111; then per line with an item: the slot holds another item → 11; an empty
//! slot, no row, a flag in {1, 2, 3, 5, 8, 10, 14, 17, 18, 21, 22} or above 99, a rented flag-12
//! item with time left, an expiration time, `BuyPrice` 0 or kind 255 → 5; a count outside 1..=9999
//! → 1; more pieces than the slot holds → 2; several pieces of an item that does not stack → 3; the
//! gold plus the line plus the running total above 2,100,000,000 (`GoldCarryCap`) → 4.
//!
//! Where the port departs from the body: `unit × count` is the body's 32-bit product, computed
//! exactly and refused (code 4's cause, recorded as an overflow) where the client would wrap
//! (R-RUST-3); a test-shop item (K59) and a slot a pending exchange holds are refused with causes of
//! their own; a negative `BuyPrice` is refused like a zero one (code 5), as the purchase refuses it;
//! the slot of `SellinPacket` must hold that `ItemId` (anti-spoof), and the client's
//! `ItemRuinSlot` is ignored in favour of the server's item. An equipment slot cannot be named:
//! `SellinPacket.slot` is an inventory index.

use ro_content::{Content, ItemTable};
use ro_protocol::enums::{EItemDeleteOperationType, ItemFlag};
use ro_protocol::facts;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::ue::ObjectRef;
use ro_util::Gold;

use super::{
    MAX_PIECES, SellLine, SellRequest, ShopNpc, ShopRefusal, ShopSide, owner_controller_blocked,
    player_busy_flag, price, refused,
};
use crate::effect::Effect;
use crate::instance::{InstancePlayer, InstanceView};
use crate::item::{
    Counterpart, EconomyReason, Exchange, Give, ItemInstance, ItemTxn, SlotRef, TxnAction, TxnId,
    TxnLimits, TxnNotice, TxnRequest, plan,
};
use crate::item_recovery;
use crate::npc_interaction::{NpcActorRef, NpcFunction, gate};
use crate::player::Player;
use crate::unit::PlayerId;
use crate::zone::channel_info::fact_i32;

/// The refusal of the sale check (one type for every shop refusal).
pub type SellRefusal = ShopRefusal;

/// `bFlag` values above this are sealed variants and never sell: the immediate 99 of the body
/// `0x14579ADA0` (`bFlag > 99`).
const SEALED_FLAG_FLOOR: u8 = 99;

/// The item kind that never sells (the body `0x14579ADA0`, `row.Kind == 255`): the one whose duration
/// counts uses, which no price would know.
const KIND_NOT_SELLABLE: i32 = fact_i32(facts::UDP_ITEM_USES_KIND);

/// Whether the body refuses the item for its flag: the bit masks `0x600500` (values below 23) and
/// `0x24026` (values below 18), 3 and 18, every value above 99, and a rented flag-12 item with time
/// left.
fn flag_refuses(item: &ItemInstance) -> bool {
    let listed = matches!(
        item.flag,
        ItemFlag::ItemFlagRented
            | ItemFlag::ItemFlagDuplicate
            | ItemFlag::ItemFlagSealed
            | ItemFlag::ItemFlagBound
            | ItemFlag::ItemFlagNotSelling
            | ItemFlag::ItemFlagNotTrademerchant
            | ItemFlag::ItemFlagNft
            | ItemFlag::ItemFlagLockall
            | ItemFlag::ItemFlagWaitingprocess
            | ItemFlag::ItemFlagNotTrademerchantbank
            | ItemFlag::ItemFlagNotTrademerchantButUpgradeable
    );
    let rented = item.flag == ItemFlag::ItemFlagSoulbound && item.remaining_rental_time > 0;
    listed || u8::from(item.flag) > SEALED_FLAG_FLOOR || rented
}

/// The port of `IsSellinSucces` (module documentation): the gold `player` is paid for `lines`, or
/// the first refusal in the body's order.
///
/// # Errors
/// [`SellRefusal`], one variant per cause.
pub fn check(player: &Player, lines: &[SellLine], content: &Content) -> Result<i64, SellRefusal> {
    check_lines(player, lines, content).map(|(total, _)| total)
}

/// One sold line as [`check_lines`] prices it: the slot, the pieces and the gold they pay.
type PricedLine = (SlotRef, u32, i64);

/// [`check`], with the price of every line it sells (K319: each line of a single item is kept for a buy-back).
fn check_lines(
    player: &Player,
    lines: &[SellLine],
    content: &Content,
) -> Result<(i64, Vec<PricedLine>), SellRefusal> {
    if player.is_dead() {
        return Err(ShopRefusal::Dead);
    }
    if player.is_busy() || player_busy_flag(player) {
        return Err(ShopRefusal::Busy);
    }
    if owner_controller_blocked(player) {
        return Err(ShopRefusal::OwnerControllerBlocked);
    }
    let cap = content.mechanics.gold_carry_cap().0;
    let percent = player
        .premiums
        .modifiers(&content.premiums)
        .item_sell_percent();
    let mut total: i64 = 0;
    let mut priced = Vec::with_capacity(lines.len());
    for line in lines.iter().filter(|line| line.item.0 != 0) {
        let held = player
            .inventory
            .get(line.at)
            .filter(|held| held.item == line.item)
            .ok_or(ShopRefusal::SlotHoldsAnotherItem(line.at))?;
        if player.inventory.is_locked(line.at) {
            return Err(ShopRefusal::Locked(line.at));
        }
        if held.is_test_shop_item {
            return Err(ShopRefusal::TestShopItem);
        }
        let def = content
            .items
            .get(line.item)
            .ok_or(ShopRefusal::NotSellable(line.item))?;
        // The body refuses only a `BuyPrice` of 0; a negative one (content bounds the listed items'
        // prices only) would make a sale that takes gold, so it is refused too, like the purchase
        // refuses it (Task 23 review M-2).
        if flag_refuses(held)
            || held.expires_at.is_some()
            || def.buy_price.0 <= 0
            || def.item.kind == KIND_NOT_SELLABLE
        {
            return Err(ShopRefusal::NotSellable(line.item));
        }
        if !(1..=MAX_PIECES).contains(&line.count) {
            return Err(ShopRefusal::BadCount(line.count));
        }
        let pieces = u32::try_from(line.count).map_err(|_| ShopRefusal::BadCount(line.count))?;
        if held.amount < pieces {
            return Err(ShopRefusal::NotEnoughPieces(line.at));
        }
        if !def.is_stack() && line.count > 1 {
            return Err(ShopRefusal::NotCountable(line.item));
        }
        let unit = price::sell_unit_of(def.buy_price.0, def.sells_at_full_price, percent)
            .ok_or(ShopRefusal::Overflow)?;
        let paid = price::line_price(unit, line.count).ok_or(ShopRefusal::Overflow)?;
        let after = player
            .gold
            .0
            .checked_add(paid)
            .and_then(|gold| gold.checked_add(total))
            .ok_or(ShopRefusal::Overflow)?;
        // The body compares the sum as an unsigned 64-bit number: a negative sum is above the cap.
        if after < 0 || after > cap {
            return Err(ShopRefusal::GoldCap);
        }
        total = total.checked_add(paid).ok_or(ShopRefusal::Overflow)?;
        priced.push((line.at, pieces, paid));
    }
    Ok((total, priced))
}

/// The sale `request` to `shop` by `player`, who passed the interaction gate: the ported check, then
/// one Exchange with the NPC that removes the pieces and pays their price
/// (`EItemDeleteOperationType::DeleteOperationNpcSelling` and `EGoldLossType::NpcSell` rows).
///
/// # Errors
/// [`SellRefusal`], one variant per cause.
pub fn sell(
    player: &Player,
    shop: &ShopNpc,
    request: &SellRequest,
    content: &Content,
) -> Result<ItemTxn, SellRefusal> {
    let (total, priced) = check_lines(player, request.lines(), content)?;
    let mut give = Vec::with_capacity(request.lines().len());
    for line in request.lines() {
        let count = u32::try_from(line.count).map_err(|_| ShopRefusal::BadCount(line.count))?;
        give.push(Give { at: line.at, count });
    }
    plan(
        &player.inventory,
        player.gold,
        &content.items,
        &TxnLimits::for_player(player, content.mechanics.gold_carry_cap()),
        TxnRequest {
            id: TxnId::DRAFT,
            character: player.character,
            action: TxnAction::Exchange(Exchange {
                receive: Vec::new(),
                give,
                gold_delta: total,
                reason: EconomyReason::ItemRemoval(
                    EItemDeleteOperationType::DeleteOperationNpcSelling,
                ),
                counterpart: Counterpart::Npc(shop.npc),
            }),
        },
    )
    .map_err(ShopRefusal::of_planner)
    .map(|txn| keep_sold(txn, player, &content.items, &priced))
}

/// The sale `txn`, which also keeps every line of `priced` for a buy-back (K319, [`item_recovery::sold`]); a
/// stackable item is never kept (official forum F 31073).
fn keep_sold(txn: ItemTxn, player: &Player, items: &ItemTable, priced: &[PricedLine]) -> ItemTxn {
    let kept: Vec<_> = priced
        .iter()
        .filter_map(|(at, pieces, paid)| {
            let held = player.inventory.get(*at)?;
            let def = items.get(held.item)?;
            item_recovery::sold(held, def, *pieces, *paid)
        })
        .collect();
    if kept.is_empty() {
        txn
    } else {
        txn.with_recovery(ro_db::RecoveryWrite::Keep(kept))
    }
}

/// The sale a `SendServerShopSelling` asks for: shape, interaction gate, [`sell`].
fn plan_sale(
    who: &InstancePlayer,
    params: &pawn::SendServerShopSellingParams,
    view: &InstanceView<'_>,
) -> Result<ItemTxn, ShopRefusal> {
    let content = view.content();
    let request = SellRequest::from_wire(params.selling_packet.as_deref().unwrap_or_default())?;
    let npc = NpcActorRef(params.shop_npc.clone().unwrap_or_else(|| ObjectRef::new(0)));
    let placed = gate(who, &npc, NpcFunction::Shop, view, &content.mechanics)?;
    sell(&who.player, &ShopNpc::from(&placed), &request, content)
}

/// `SendServerShopSelling` of the player `id` (read-only): the noticed Exchange of the sale, or the
/// refusal's answer.
pub fn sell_request(
    who: &InstancePlayer,
    id: PlayerId,
    params: &pawn::SendServerShopSellingParams,
    view: &InstanceView<'_>,
) -> Vec<Effect> {
    let player = &who.player;
    match plan_sale(who, params, view) {
        Ok(txn) => {
            let gain = Gold(txn.gold_delta());
            tracing::debug!(
                character_id = player.character.0,
                gain = gain.0,
                "shop sale planned"
            );
            vec![Effect::ItemTxnNoticed {
                player: id,
                txn,
                notice: TxnNotice::Sold {
                    gain,
                    cap: view.content().mechanics.gold_carry_cap(),
                },
            }]
        }
        Err(refusal) => refused(player, id, ShopSide::Sell, refusal),
    }
}
