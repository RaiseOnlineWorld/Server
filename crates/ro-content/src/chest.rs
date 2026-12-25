//! Chest lots (`content.exchange_reward`, `content.exchange_reward_group*`; `exchange_reward.md`):
//! what an openable item gives. Not part of the monster drop generator; the chances are the design of
//! `exchange_reward.md` (guessed).

use std::collections::{BTreeMap, BTreeSet};

use ro_protocol::enums::ItemFlag;
use ro_util::ItemId;

use crate::drop::{DropGroupId, DropMember, DropReward, Expiration};
use crate::{ItemDef, Nation};

/// The chance of a chest lot (`exchange_reward.weight` / `chance_basis_points`; both guessed,
/// exchange_reward.md 2). A lot has at most one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChestChance {
    /// One weighted lot is given per opening, chosen in proportion to the weights.
    Weight(u32),
    /// A chance in basis points (10000 = always), the K172 placeholder of the copied lots. Since K294 an
    /// opening gives exactly one lot, so it is drawn as one equal-weight outcome
    /// ([`ChestLot::opening_weight`]); 0 is never given.
    BasisPoints(u16),
}

/// The pieces and the duration a chest reward of `count` pieces of `def` with `duration` arrives with.
///
/// An item that counts its uses in its duration ([`ItemDef::counts_uses`]) is one piece with `count` uses:
/// a row of 1000 health potions gives one pack of 1000. The client proves where the uses stand; that the
/// server takes them from the count is `guessed` (`docs/phase-4/re-item-give-kind255.md`). A duration
/// above 1 is the uses of each piece (1 in every row of the build with a count above 1). A premium coupon
/// has the same kind: its count is its hours. A count of 0 or 1 stays as it is.
pub fn reward_pieces(def: &ItemDef, count: u32, duration: i32) -> (u32, i32) {
    if count <= 1 || !def.counts_uses() {
        return (count, duration);
    }
    let count = i32::try_from(count).unwrap_or(i32::MAX);
    (1, count.saturating_mul(duration.max(1)))
}

/// One lot of a chest (`content.exchange_reward`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChestLot {
    /// Position within the chest, from 1.
    pub slot_number: u16,
    /// What the lot gives.
    pub reward: DropReward,
    /// Pieces of an item lot; `None` on a group lot (the member's amount applies).
    pub count: Option<u32>,
    /// `Duration` of the created item (item lot only; unit unresolved).
    pub duration: Option<i32>,
    /// Expiry of the created item (item lot only).
    pub expiration: Option<Expiration>,
    /// Trade restriction of the created item.
    pub item_flag: ItemFlag,
    /// Nation the lot applies to (`Nation::All` = every nation).
    pub nation: Nation,
    /// Lowest character level.
    pub level_minimum: u16,
    /// Highest character level.
    pub level_maximum: u16,
    /// The chance; `None` = not entered: the lot is never given.
    pub chance: Option<ChestChance>,
    /// `false` = switched off by the operator.
    pub is_active: bool,
}

/// The weight of a lot that carries a chance in basis points instead of a weight (K294): one
/// equal-weight outcome, as each `RATE_INFO_EXCHANGE` row of a chest is one outcome of the client's
/// wheel (`docs/phase-4/re-fortune-teller-exchange.md`, verified for the rows; that the copied
/// placeholder lots stand for those rows one to one is the copy's rule).
pub const EQUAL_OUTCOME_WEIGHT: u32 = 1;

impl ChestLot {
    /// `true` if the lot can ever be given: active and with a chance.
    pub fn can_be_given(&self) -> bool {
        self.is_active && self.chance.is_some()
    }

    /// The weight the lot is drawn with (K294: an opening gives exactly one lot, chosen in proportion
    /// to these weights): its own weight; [`EQUAL_OUTCOME_WEIGHT`] for a chance in basis points above 0
    /// (the K172 placeholder of every copied lot, no longer an independent chance); `None` for a lot
    /// that is never given (no chance, a chance of 0, or switched off).
    pub fn opening_weight(&self) -> Option<u32> {
        if !self.is_active {
            return None;
        }
        match self.chance? {
            ChestChance::Weight(weight) => (weight > 0).then_some(weight),
            ChestChance::BasisPoints(points) => (points > 0).then_some(EQUAL_OUTCOME_WEIGHT),
        }
    }
}

/// The lots of every openable item, and the groups they name.
#[derive(Debug, Default)]
pub struct ChestTable {
    pub(crate) chests: BTreeMap<ItemId, Vec<ChestLot>>,
    pub(crate) groups: BTreeMap<DropGroupId, Vec<DropMember>>,
    /// The items of the client's wheel list (`content.exchange_reward_info`, the client's
    /// `RATE_INFO_EXCHANGE` by `ExchangeID`): what the Fortune Teller's window opens (K313).
    pub(crate) wheel: BTreeSet<ItemId>,
}

impl ChestTable {
    /// `lots`: `(chest item, lot)` in `(chest, slot_number)` order.
    pub(crate) fn new(
        lots: impl IntoIterator<Item = (ItemId, ChestLot)>,
        groups: BTreeMap<DropGroupId, Vec<DropMember>>,
    ) -> Self {
        let mut chests: BTreeMap<ItemId, Vec<ChestLot>> = BTreeMap::new();
        for (chest, lot) in lots {
            chests.entry(chest).or_default().push(lot);
        }
        Self {
            chests,
            groups,
            wheel: BTreeSet::new(),
        }
    }

    /// The table with `items` as the items of the client's wheel list (K313).
    #[must_use]
    pub fn with_wheel(mut self, items: impl IntoIterator<Item = ItemId>) -> Self {
        self.wheel.extend(items);
        self
    }

    /// Whether `item` stands in the client's wheel list (`RATE_INFO_EXCHANGE`): the Fortune Teller's
    /// window opens it (K313).
    pub fn is_wheel(&self, item: ItemId) -> bool {
        self.wheel.contains(&item)
    }

    /// The lots of `chest`; `None` if none was entered: the chest gives nothing.
    pub fn lots(&self, chest: ItemId) -> Option<&[ChestLot]> {
        self.chests.get(&chest).map(Vec::as_slice)
    }

    /// The members of a chest group, in member order.
    pub fn group(&self, group: DropGroupId) -> Option<&[DropMember]> {
        self.groups.get(&group).map(Vec::as_slice)
    }

    /// Number of chests with at least one lot.
    pub fn chest_count(&self) -> usize {
        self.chests.len()
    }

    /// Number of lots.
    pub fn lot_count(&self) -> usize {
        self.chests.values().map(Vec::len).sum()
    }

    /// Number of groups.
    pub fn group_count(&self) -> usize {
        self.groups.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Item;

    /// K313: a chest of the client's wheel list is marked, another chest is not.
    #[test]
    fn a_chest_of_the_wheel_list_is_marked() {
        let wheel = ItemId(385_152_000);
        let other = ItemId(810_021_000);
        let table = ChestTable::new(Vec::new(), BTreeMap::new()).with_wheel([wheel]);
        assert!(table.is_wheel(wheel));
        assert!(!table.is_wheel(other));
    }

    fn def(kind: i32, countable: i32) -> ItemDef {
        ItemDef::from_item(Item {
            item_id: ItemId(810_410_700),
            extension_number: 0,
            name: String::new(),
            kind,
            slot: 0,
            race_code: 0,
            class_code: 0,
            required_level: 0,
            weight: 1,
            defense: 0,
            strength_bonus: 0,
            stamina_bonus: 0,
            dexterity_bonus: 0,
            intelligence_bonus: 0,
            charisma_bonus: 0,
            maximum_health_bonus: 0,
            maximum_mana_bonus: 0,
            duration: 1000,
            countable,
        })
    }

    #[test]
    fn the_count_of_an_item_with_uses_is_its_uses() {
        let pack = def(255, 0);
        for (count, duration, gives) in [
            (1000, 1, (1, 1000)),
            (25, 0, (1, 25)),
            (3, 20, (1, 60)),
            // One piece keeps its duration; 0 is the item row's, filled in by the giver.
            (1, 30, (1, 30)),
            (1, 0, (1, 0)),
            (0, 1, (0, 1)),
            (u32::MAX, 2, (1, i32::MAX)),
        ] {
            assert_eq!(
                reward_pieces(&pack, count, duration),
                gives,
                "{count} x {duration}"
            );
        }
        // Everything else keeps its pieces: a stack, a stack of the same kind, a single item.
        for other in [def(0, 1), def(255, 1), def(210, 0)] {
            assert_eq!(reward_pieces(&other, 30, 1), (30, 1));
        }
    }
}
