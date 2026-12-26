//! Typed database identifiers.

use serde::{Deserialize, Serialize};

/// Primary key of an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AccountId(pub i64);

/// Primary key of a character.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CharacterId(pub i64);

/// Primary key of a clan (`game.clan`, Phase 6 Task 3); the `ClanID` of the wire. 0 on the wire is "no
/// clan" and is never a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ClanId(pub i32);

/// Zone number (`content.zone_definition.zone_id`; 7000 = Dorion). Negative values are provisional ids
/// of zones whose number is not proven (zone_definition.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ZoneId(pub i32);

/// Event number (`content.event_definition.event_id`, the number `event_notify` carries). Negative
/// values are provisional numbers of events whose official number is not known (event_definition.md
/// decision 7); they never go on the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EventId(pub i32);

impl ZoneId {
    /// Whether the number is provisional (negative, K62 D5, K64 D7): a zone whose real number is not proven
    /// yet. Such a zone is prepared in the content but never served, and its number never goes on the wire
    /// (Phase 5 Task 5b, package 6).
    pub const fn is_provisional(self) -> bool {
        self.0 < 0
    }
}

/// NPC or monster id (`content.npc_template.npc_id`, the id sent on the wire as `SpawnSSid`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NpcId(pub i32);

/// Concrete item id (`content.item.item_id`, the id in inventories, shops, drops and on the wire).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ItemId(pub i32);

/// Our number of a quest (`content.quest_map.quest_id`): stored with the progress of a character,
/// never on the wire (there a quest is its asset path).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct QuestId(pub i32);

/// `QuestHash` of a quest (`content.quest.quest_hash`), a signed number on the wire. All quests of one
/// name share it, so it is no identity: 430 values for 727 quests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct QuestHash(pub i32);

/// Identity of one item or stack (`game.item_instance.item_serial`, Rise `SerialNum`): a number in
/// 1 ..= 2^63 - 1 that the server draws from a CSPRNG (K58). 0 means "no serial" on the wire and is
/// never the serial of a stored item; negative values are never drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ItemSerial(pub i64);

impl ItemSerial {
    /// Whether the value is one a stored item can carry (1 ..= 2^63 - 1,
    /// `item_instance_item_serial_check`).
    pub const fn is_valid(self) -> bool {
        self.0 > 0
    }
}

/// An amount of experience points, never negative. Arithmetic only through the checked methods
/// (R-RUST-3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Exp(pub i64);

impl Exp {
    /// `self + other`; `None` on overflow or if the sum is negative (experience is never below zero:
    /// `game.character` checks it, and a negative amount is a dupe/exploit vector, R-RUST-3).
    pub fn checked_add(self, other: Self) -> Option<Self> {
        self.0
            .checked_add(other.0)
            .filter(|sum| *sum >= 0)
            .map(Self)
    }

    /// `self - other`; `None` on overflow or if the result would be below zero (not enough experience).
    pub fn checked_sub(self, other: Self) -> Option<Self> {
        self.0
            .checked_sub(other.0)
            .filter(|rest| *rest >= 0)
            .map(Self)
    }
}

/// An amount of gold (money is `i64`, spec 11.3), never negative. Arithmetic only through the checked
/// methods (R-RUST-3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Gold(pub i64);

impl Gold {
    /// `self + other`; `None` on overflow or if the sum is negative (gold is never below zero:
    /// `game.character` checks it, and a negative amount is a dupe/exploit vector, R-RUST-3).
    pub fn checked_add(self, other: Self) -> Option<Self> {
        self.0
            .checked_add(other.0)
            .filter(|sum| *sum >= 0)
            .map(Self)
    }

    /// `self - other`; `None` on overflow or if the result would be below zero (not enough gold).
    pub fn checked_sub(self, other: Self) -> Option<Self> {
        self.0
            .checked_sub(other.0)
            .filter(|rest| *rest >= 0)
            .map(Self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_serialize_as_plain_numbers() {
        assert_eq!(serde_json::to_string(&AccountId(7)).unwrap(), "7");
        assert_eq!(
            serde_json::from_str::<CharacterId>("42").unwrap(),
            CharacterId(42)
        );
    }

    #[test]
    fn distinct_id_types_hash_by_value() {
        let set: std::collections::HashSet<AccountId> =
            [AccountId(1), AccountId(1), AccountId(2)].into();
        assert_eq!(set.len(), 2);
    }

    #[test]
    fn content_ids_serialize_as_plain_numbers() {
        assert_eq!(serde_json::to_string(&ZoneId(7000)).unwrap(), "7000");
        assert_eq!(serde_json::from_str::<NpcId>("8003").unwrap(), NpcId(8003));
        assert_eq!(
            serde_json::to_string(&ItemId(110_010_041)).unwrap(),
            "110010041"
        );
        assert_eq!(serde_json::to_string(&QuestId(1)).unwrap(), "1");
        assert_eq!(
            serde_json::from_str::<QuestHash>("-1406204906").unwrap(),
            QuestHash(-1_406_204_906)
        );
        assert_eq!(serde_json::to_string(&Gold(-5)).unwrap(), "-5");
        assert_eq!(serde_json::from_str::<Exp>("30").unwrap(), Exp(30));
    }

    #[test]
    fn exp_and_gold_arithmetic_is_checked() {
        assert_eq!(Exp(30).checked_add(Exp(12)), Some(Exp(42)));
        assert_eq!(Exp(i64::MAX).checked_add(Exp(1)), None);
        assert_eq!(Exp(30).checked_sub(Exp(30)), Some(Exp(0)));
        assert_eq!(Exp(30).checked_sub(Exp(31)), None);
        assert_eq!(Exp(i64::MIN).checked_sub(Exp(1)), None);
        assert_eq!(Gold(15).checked_sub(Gold(10)), Some(Gold(5)));
        assert_eq!(Gold(10).checked_sub(Gold(15)), None);
        assert_eq!(Gold(i64::MAX).checked_add(Gold(1)), None);
        assert_eq!(Gold(i64::MIN).checked_sub(Gold(1)), None);
    }

    #[test]
    fn only_a_negative_zone_number_is_provisional() {
        assert!(ZoneId(-5).is_provisional());
        assert!(ZoneId(-1).is_provisional());
        assert!(!ZoneId(0).is_provisional());
        assert!(!ZoneId(15_500).is_provisional());
    }

    #[test]
    fn a_sum_below_zero_is_refused() {
        assert_eq!(Gold(10).checked_add(Gold(-11)), None);
        assert_eq!(Gold(10).checked_add(Gold(-10)), Some(Gold(0)));
        assert_eq!(Exp(0).checked_add(Exp(-1)), None);
    }
}
