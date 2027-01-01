//! A purchase from an NPC (plan Phase 3 Task 23): the port of the client's purchase check
//! `IsBuyingSucces` (body `0x145798D70`, K141; `docs/data/economy-client-evidence.md` E-5) and the
//! Exchange it leads to.
//!
//! The body, in its order (codes of `BuyingErrorCode`): a busy or dead buyer → 112; the owner
//! controller's flag → 111; fewer free inventory slots than lines → 7; then per line with an item:
//! no item row or not in the NPC's `SELLINGITEM` group, a count outside 1..=9999 or `BuyPrice` 0 →
//! 1; several pieces of an item that does not stack → 3; the weight → 4; the running sum of
//! `BuyPrice` × pieces above 2,100,000,000 → 5; more than the gold → 6; no slot for the line → 7.
//!
//! Where the port departs from the body, the body would let the client gain: each 32-bit product is
//! computed exactly and a line that does not fit `i32` is refused, never wrapped (R-RUST-3; E-5's
//! 1,400,000 × 3,068 → 232,704); a negative `BuyPrice` (which would pay the buyer) is refused like
//! a zero one; the gold and the weight count what pending exchanges hold back. **The server picks
//! the slot** (an existing stack of the item, else the first free slot): `BuyingPacket` carries
//! none, and HDKO's client-chosen slot is not taken.

use ro_content::{Content, ItemDef, ShopList};
use ro_protocol::enums::EGiveItemType;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::ue::ObjectRef;
use ro_util::Gold;

use super::{
    BuyLine, BuyRequest, MAX_PIECES, ShopNpc, ShopRefusal, ShopSide, owner_controller_blocked,
    player_busy_flag, price, refused,
};
use crate::effect::Effect;
use crate::instance::{InstancePlayer, InstanceView};
use crate::item::weight::weight_of;
use crate::item::{
    Container, Counterpart, EconomyReason, Exchange, ItemInstance, ItemTxn, NewItem, Receive,
    TxnAction, TxnId, TxnLimits, TxnNotice, TxnRequest, plan,
};
use crate::npc_interaction::{NpcActorRef, NpcFunction, gate};
use crate::player::Player;
use crate::unit::PlayerId;
use crate::world::ranking::kingdom::TaxRate;

/// The new item a purchase of `amount` pieces of `def` creates. The item table carries no flag
/// column (`item.md`), so a bought item starts without one, as every captured purchase (`bFlag` 0);
/// its duration is the row's (`content.item.duration`).
pub fn bought_item(def: &ItemDef, amount: u32) -> NewItem {
    NewItem::plain(def.item.item_id, amount, def.item.duration)
}

/// The item row of a line the client can reach and hold in a slot, or [`ShopRefusal::UnknownItem`].
fn row_of<'c>(line: &BuyLine, content: &'c Content) -> Result<&'c ItemDef, ShopRefusal> {
    content
        .items
        .get(line.item)
        .filter(|def| content.items.is_reachable(line.item) && !def.is_pseudo())
        .ok_or(ShopRefusal::UnknownItem(line.item))
}

/// Whether the inventory has a place for `pieces` pieces of `def` as the body asks it (`0x145785750`
/// for a stack: a stack of the item with room, else a free slot; any free slot for a single item):
/// a slot a pending exchange holds is no place.
fn has_place(player: &Player, def: &ItemDef, pieces: u32) -> bool {
    let inventory = &player.inventory;
    if inventory.first_free(Container::Inventory).is_some() {
        return true;
    }
    let Some(max) = def.stack_limit() else {
        return false;
    };
    let like: ItemInstance = bought_item(def, pieces).with_serial(ro_util::ItemSerial(0));
    inventory
        .entries(Container::Inventory)
        .filter(|entry| entry.is_stack && entry.item.stacks_with(&like))
        .filter(|entry| !inventory.is_locked(entry.at))
        .any(|entry| {
            entry
                .item
                .amount
                .checked_add(pieces)
                .is_some_and(|after| after <= max)
        })
}

/// The port of `IsBuyingSucces` (module documentation): the total price of `lines` bought from the
/// list `list` by `player`, or the first refusal in the body's order.
///
/// # Errors
/// [`ShopRefusal`], one variant per cause.
pub fn check(
    player: &Player,
    list: &ShopList,
    lines: &[BuyLine],
    content: &Content,
) -> Result<i64, ShopRefusal> {
    check_taxed(player, list, lines, content, TaxRate::default()).map(|(total, _)| total)
}

/// [`check`] with the kingdom's tax `tax` paid on top of the price (WP-2.2, K412 (7); official F 18550): the price
/// and the tax. The tax is no term of the client's own check (`IsBuyingSucces` sums `BuyPrice` × pieces; RE
/// 1c69bafcb), so a buyer whose gold covers the price but not the tax passes the client and is refused here with the
/// same answer as any purchase it cannot pay ([`ShopRefusal::NoGold`], `BuyingErrorCode` 6), and the client shows the
/// price without the tax: a known difference of the display.
///
/// # Errors
/// [`ShopRefusal`], one variant per cause.
pub fn check_taxed(
    player: &Player,
    list: &ShopList,
    lines: &[BuyLine],
    content: &Content,
    tax: TaxRate,
) -> Result<(i64, i64), ShopRefusal> {
    if player.is_dead() {
        return Err(ShopRefusal::Dead);
    }
    if player.is_busy() || player_busy_flag(player) {
        return Err(ShopRefusal::Busy);
    }
    if owner_controller_blocked(player) {
        return Err(ShopRefusal::OwnerControllerBlocked);
    }
    let inventory = &player.inventory;
    let free = (0..Container::Inventory.slot_count())
        .filter_map(|index| crate::item::SlotRef::new(Container::Inventory, index))
        .filter(|at| inventory.get(*at).is_none() && !inventory.is_locked(*at))
        .count();
    // The body counts the lines whose ItemId is at least 1.
    let wanted = lines.iter().filter(|line| line.item.0 >= 1).count();
    if wanted > free {
        return Err(ShopRefusal::NoFreeSlot);
    }
    let reserve = inventory.reserve();
    let max_weight = u64::from(TxnLimits::max_weight_of(player));
    let mut weight = inventory
        .total_weight(&content.items)
        .ok()
        .and_then(|carried| u64::from(carried).checked_add(u64::from(reserve.weight_in)))
        .ok_or(ShopRefusal::NoWeight)?;
    let cap = content.mechanics.gold_carry_cap().0;
    let spendable = player.gold.0.saturating_sub(reserve.gold_out);
    let mut total: i64 = 0;
    for line in lines.iter().filter(|line| line.item.0 != 0) {
        let def = row_of(line, content)?;
        if !list.offers(line.item) {
            return Err(ShopRefusal::NotInList(line.item));
        }
        if !(1..=MAX_PIECES).contains(&line.count) {
            return Err(ShopRefusal::BadCount(line.count));
        }
        if def.buy_price.0 <= 0 {
            return Err(ShopRefusal::NoPrice(line.item));
        }
        if !def.is_stack() && line.count > 1 {
            return Err(ShopRefusal::NotCountable(line.item));
        }
        let pieces = u32::try_from(line.count).map_err(|_| ShopRefusal::BadCount(line.count))?;
        weight = weight_of(def, pieces)
            .and_then(|added| weight.checked_add(u64::from(added)))
            .filter(|after| *after <= max_weight)
            .ok_or(ShopRefusal::NoWeight)?;
        let price = price::buy_price(def.buy_price.0, line.count).ok_or(ShopRefusal::Overflow)?;
        total = total.checked_add(price).ok_or(ShopRefusal::Overflow)?;
        if total > cap {
            return Err(ShopRefusal::OverCap);
        }
        if spendable < total {
            return Err(ShopRefusal::NoGold);
        }
        if !has_place(player, def, pieces) {
            return Err(ShopRefusal::NoFreeSlot);
        }
    }
    let kingdom_tax = tax.of(Gold(total)).ok_or(ShopRefusal::Overflow)?.0;
    let paid = total
        .checked_add(kingdom_tax)
        .ok_or(ShopRefusal::Overflow)?;
    if paid > cap {
        return Err(ShopRefusal::OverCap);
    }
    if spendable < paid {
        return Err(ShopRefusal::NoGold);
    }
    Ok((total, kingdom_tax))
}

/// The purchase `request` from `shop` by `player`, who passed the interaction gate: the NPC's list,
/// the ported check, then one Exchange with the NPC that receives the items (the server picks the
/// slots) and pays their price (`EGiveItemType::NpcShop` and `EGoldLossType::NpcBuy` rows).
///
/// # Errors
/// [`ShopRefusal`], one variant per cause.
pub fn buy(
    player: &Player,
    shop: &ShopNpc,
    request: &BuyRequest,
    content: &Content,
) -> Result<ItemTxn, ShopRefusal> {
    buy_taxed(player, shop, request, content, TaxRate::default()).map(|(txn, _)| txn)
}

/// [`buy`] with the kingdom's tax `tax` (WP-2.2): the Exchange pays the price and the tax, its gold rows name both
/// apart ([`EconomyReason::NpcPurchase`]); the tax it pays.
///
/// # Errors
/// [`ShopRefusal`], one variant per cause.
pub fn buy_taxed(
    player: &Player,
    shop: &ShopNpc,
    request: &BuyRequest,
    content: &Content,
    tax: TaxRate,
) -> Result<(ItemTxn, Gold), ShopRefusal> {
    let list = content
        .shops
        .list(shop.selling_group)
        .filter(|_| !content.shops.is_test_shop(shop.selling_group))
        .ok_or(ShopRefusal::WrongList(shop.selling_group))?;
    let (total, kingdom_tax) = check_taxed(player, list, request.lines(), content, tax)?;
    let total = total
        .checked_add(kingdom_tax)
        .ok_or(ShopRefusal::Overflow)?;
    let reason = if kingdom_tax > 0 {
        EconomyReason::NpcPurchase { tax: kingdom_tax }
    } else {
        EconomyReason::ItemGain(EGiveItemType::NpcShop)
    };
    let mut receive = Vec::with_capacity(request.lines().len());
    for line in request.lines() {
        let def = row_of(line, content)?;
        let pieces = u32::try_from(line.count).map_err(|_| ShopRefusal::BadCount(line.count))?;
        receive.push(Receive::New(bought_item(def, pieces)));
    }
    let gold_delta = total.checked_neg().ok_or(ShopRefusal::Overflow)?;
    plan(
        &player.inventory,
        player.gold,
        &content.items,
        &TxnLimits::for_player(player, content.mechanics.gold_carry_cap()),
        TxnRequest {
            id: TxnId::DRAFT,
            character: player.character,
            action: TxnAction::Exchange(Exchange {
                receive,
                give: Vec::new(),
                gold_delta,
                reason,
                counterpart: Counterpart::Npc(shop.npc),
            }),
        },
    )
    .map(|txn| (txn, Gold(kingdom_tax)))
    .map_err(ShopRefusal::of_planner)
}

/// The purchase a `SendServerShopBuying` asks for: shape, interaction gate, [`buy`].
fn plan_purchase(
    who: &InstancePlayer,
    params: &pawn::SendServerShopBuyingParams,
    view: &InstanceView<'_>,
) -> Result<(ItemTxn, Gold), ShopRefusal> {
    let content = view.content();
    let request = BuyRequest::from_wire(params.buying_packet.as_deref().unwrap_or_default())?;
    let npc = NpcActorRef(params.shop_npc.clone().unwrap_or_else(|| ObjectRef::new(0)));
    let placed = gate(who, &npc, NpcFunction::Shop, view, &content.mechanics)?;
    let tax = view.kingdom_tax(who.player.nation);
    buy_taxed(&who.player, &ShopNpc::from(&placed), &request, content, tax)
}

/// `SendServerShopBuying` of the player `id` (read-only): the noticed Exchange of the purchase, or
/// the refusal's answer.
pub fn buy_request(
    who: &InstancePlayer,
    id: PlayerId,
    params: &pawn::SendServerShopBuyingParams,
    view: &InstanceView<'_>,
) -> Vec<Effect> {
    let player = &who.player;
    match plan_purchase(who, params, view) {
        Ok((txn, tax)) => {
            let cost = Gold(txn.gold_delta().saturating_neg());
            tracing::debug!(
                character_id = player.character.0,
                cost = cost.0,
                "shop purchase planned"
            );
            vec![Effect::ItemTxnNoticed {
                player: id,
                txn,
                notice: TxnNotice::Bought {
                    cost,
                    cap: view.content().mechanics.gold_carry_cap(),
                    kingdom_tax: (tax.0 > 0).then_some((player.nation, tax)),
                },
            }]
        }
        Err(refusal) => refused(player, id, ShopSide::Buy, refusal),
    }
}
