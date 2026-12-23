//! What one side offers ([`Offer`]) and which items may be offered ([`may_not_be_traded`]): the checks of
//! the client's own `ServerTradeItem_Impl` (`0x1457B9E70`, `docs/phase-4/re-player-trade.md`), with the
//! rulings of Phase 4 Task 10 on top.

use ro_content::ItemDef;
use ro_protocol::enums::ItemFlag;
use ro_protocol::facts;
use ro_util::ItemId;

use crate::item::protection::is_protected;
use crate::item::{ItemInstance, SlotRef};
use crate::zone::channel_info::{fact_i32, fact_u32};

/// The offer slots of a side (`udp.trade.offer_slots`, `ExchangeBegin` `0x145783700`).
pub const OFFER_SLOTS: usize = fact_u32(facts::UDP_TRADE_OFFER_SLOTS) as usize;

/// The items the official body refuses by number (`udp.trade.refused_item_a`, `_b`).
const REFUSED_ITEMS: [ItemId; 2] = [
    ItemId(fact_i32(facts::UDP_TRADE_REFUSED_ITEM_A)),
    ItemId(fact_i32(facts::UDP_TRADE_REFUSED_ITEM_B)),
];

/// The most pieces one stack holds on the client (`inventory.stack_maximum`): an offer of a stack the
/// partner could not hold beside its own pieces is refused.
const STACK_MAXIMUM: i64 = facts::INVENTORY_STACK_MAXIMUM;

/// Why an item may not be offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// A flag that forbids a trade: bound, soulbound, not for trade, locked, a duplicate, an item in
    /// another process, sealed or protected (every value from 100 on).
    Flag(ItemFlag),
    /// An item whose time runs out (`ExpirationTime` set).
    Timed,
    /// An item of the open test shop (K59).
    TestShop,
    /// One of the two items the client refuses by number.
    Item,
}

/// Why `item` may not be offered at all; `None` when it may (module documentation).
///
/// The official list (`ServerTradeItem_Impl`) refuses the flags 1, 2, 3, 5, 6, 10, 14, 16, 17, 18, 21, 22,
/// every value from 100 on, and 12 (soulbound) with a rental time. Phase 4 Task 10's ruling refuses 12 and
/// 13 (soulbound lock) always: a bound item never reaches another account (K195). K59 refuses the items of
/// the test shop.
pub fn may_not_be_traded(item: &ItemInstance) -> Option<Refusal> {
    use ItemFlag as F;
    let flag = item.flag;
    let forbidden = matches!(
        flag,
        F::ItemFlagRented
            | F::ItemFlagDuplicate
            | F::ItemFlagSealed
            | F::ItemFlagBound
            | F::ItemFlagNotTrade
            | F::ItemFlagNotTrademerchant
            | F::ItemFlagSoulbound
            | F::ItemFlagSoulboundlock
            | F::ItemFlagNft
            | F::ItemFlagNotUpgradetrademerchant
            | F::ItemFlagLockall
            | F::ItemFlagWaitingprocess
            | F::ItemFlagNotTrademerchantbank
            | F::ItemFlagNotTrademerchantButUpgradeable
    ) || is_protected(flag)
        || u8::from(flag) >= u8::from(F::ItemFlagSealedNone);
    if forbidden {
        return Some(Refusal::Flag(flag));
    }
    // `ExpirationTime` set: a timed item. A rental time alone refuses nothing (the official body refuses
    // flag 12 only with one, and the ruling refuses 12 always).
    if item.expires_at.is_some() {
        return Some(Refusal::Timed);
    }
    if item.is_test_shop_item {
        return Some(Refusal::TestShop);
    }
    REFUSED_ITEMS.contains(&item.item).then_some(Refusal::Item)
}

/// One offer slot: an item as the partner sees it, and the inventory slots its pieces come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferSlot {
    /// The item; its `amount` is the pieces offered.
    pub item: ItemInstance,
    /// The inventory slots and their pieces.
    pub sources: Vec<(SlotRef, u32)>,
}

/// What one side offers: up to [`OFFER_SLOTS`] slots and gold.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Offer {
    slots: Vec<OfferSlot>,
    gold: i64,
}

/// Why an offer is not taken (the official body answers every one with `ServerTradeItemFailedClinet`,
/// except a full window, which it does not answer).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfferRefusal {
    /// The item may not be offered ([`may_not_be_traded`]).
    Item(Refusal),
    /// More pieces than the slot holds beside those it offers already, or none.
    Pieces,
    /// The partner would hold more pieces of the item than one stack takes.
    StackFull,
    /// Every offer slot is taken.
    Full,
    /// The gold is more than the player carries beside the gold it offers already, or above the cap.
    Gold,
}

impl Offer {
    /// The offer slots, in their order.
    pub fn slots(&self) -> &[OfferSlot] {
        &self.slots
    }

    /// The gold offered.
    pub fn gold(&self) -> i64 {
        self.gold
    }

    /// Whether nothing is offered.
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty() && self.gold == 0
    }

    /// The pieces the inventory slot `at` gives.
    pub fn pieces_from(&self, at: SlotRef) -> u32 {
        self.sources()
            .filter(|(from, _)| *from == at)
            .fold(0u32, |sum, (_, n)| sum.saturating_add(n))
    }

    /// Every inventory slot and the pieces it gives.
    pub fn sources(&self) -> impl Iterator<Item = (SlotRef, u32)> + '_ {
        self.slots
            .iter()
            .flat_map(|slot| slot.sources.iter().copied())
    }

    /// The offer with `count` more pieces of `held`, which lies in `at`; `partner_pieces` is what the
    /// partner holds of the item. A single item takes the first empty offer slot; a stack joins an offer
    /// slot of the same kind or takes the first empty one. Returns the index of the slot it went to.
    ///
    /// # Errors
    /// [`OfferRefusal`]; nothing changed.
    pub fn add_item(
        &mut self,
        at: SlotRef,
        held: &ItemInstance,
        def: &ItemDef,
        count: u32,
        partner_pieces: u64,
    ) -> Result<usize, OfferRefusal> {
        if let Some(refusal) = may_not_be_traded(held) {
            return Err(OfferRefusal::Item(refusal));
        }
        let left = held.amount.saturating_sub(self.pieces_from(at));
        if count == 0 || count > left {
            return Err(OfferRefusal::Pieces);
        }
        if !def.is_stack() {
            return self.take_empty(OfferSlot {
                item: *held,
                sources: vec![(at, count)],
            });
        }
        let offered: u64 = self
            .slots
            .iter()
            .filter(|slot| slot.item.item == held.item)
            .map(|slot| u64::from(slot.item.amount))
            .sum();
        let total = partner_pieces
            .saturating_add(offered)
            .saturating_add(u64::from(count));
        if i64::try_from(total).map_or(true, |total| total > STACK_MAXIMUM) {
            return Err(OfferRefusal::StackFull);
        }
        if let Some(index) = self
            .slots
            .iter()
            .position(|slot| slot.item.stacks_with(held))
        {
            if let Some(slot) = self.slots.get_mut(index) {
                slot.item.amount = slot.item.amount.saturating_add(count);
                match slot.sources.iter_mut().find(|(from, _)| *from == at) {
                    Some((_, n)) => *n = n.saturating_add(count),
                    None => slot.sources.push((at, count)),
                }
            }
            return Ok(index);
        }
        self.take_empty(OfferSlot {
            item: ItemInstance {
                amount: count,
                ..*held
            },
            sources: vec![(at, count)],
        })
    }

    fn take_empty(&mut self, slot: OfferSlot) -> Result<usize, OfferRefusal> {
        if self.slots.len() >= OFFER_SLOTS {
            return Err(OfferRefusal::Full);
        }
        self.slots.push(slot);
        Ok(self.slots.len().saturating_sub(1))
    }

    /// The offer with `amount` more gold, for a player that carries `carried` and may hold `cap`.
    ///
    /// # Errors
    /// [`OfferRefusal::Gold`]; nothing changed.
    pub fn add_gold(&mut self, amount: u64, carried: i64, cap: i64) -> Result<(), OfferRefusal> {
        let total = i64::try_from(amount)
            .ok()
            .filter(|amount| *amount > 0)
            .and_then(|amount| self.gold.checked_add(amount))
            .filter(|total| *total <= carried && *total <= cap)
            .ok_or(OfferRefusal::Gold)?;
        self.gold = total;
        Ok(())
    }
}
