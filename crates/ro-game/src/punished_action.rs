//! What the punishments of `EPunishmentTypes` stop that Phase 6 Task 19 does not check (Phase 8 Task 19).
//!
//! The rows, their reader and the question "does a punishment of this kind hold now" belong to Phase 6
//! (`moderation::punishment`, `Punishments::active(kind, now)`, which also knows that kind 24 contains
//! every other but the login). A system here asks it with [`PunishedAction::kind`]. The client blocks
//! nothing by itself (RE8-18), so each system asks before it changes anything.
//!
//! What a stopped action does is guessed from its name: the client only shows a line of text.

use ro_protocol::enums::EPunishmentTypes as Kind;

/// An action that a punishment can stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PunishedAction {
    /// A basic attack or a skill (asked by the basic attack and by the cast's gate 3; a mount's, a pet's
    /// and a harmless item's skill pass, K364 (1); which item is harmless is `guessed`).
    AttackOrSkill,
    /// A gate, a town return, a warp skill or scroll of the player, a member's summon or recall (asked at
    /// compute and again at apply; a GM's move passes). A channel change is not asked (K364 (2)).
    Teleport,
    /// Gathering.
    Gather,
    /// Fishing.
    Fish,
    /// To get items from a monster's box.
    TakeDrop,
    /// The craft exchange.
    Craft,
    /// An upgrade at the anvil, of any kind.
    Upgrade,
    /// To sell to an NPC.
    SellToNpc,
    /// To buy from an NPC.
    BuyFromNpc,
    /// The item exchange.
    ExchangeItem,
    /// Experience from any source.
    EarnExperience,
    /// Battle points.
    EarnBattlePoints,
    /// The gifts of an event.
    EarnEventGift,
    /// To dismantle an item.
    Dismantle,
    /// The spin board.
    Spin,
    /// To enter a solo dungeon.
    EnterSoloDungeon,
    /// To enter a group dungeon.
    EnterGroupDungeon,
    /// To enter the Castle Defence War.
    EnterCastleWar,
    /// To enter the Titan War.
    EnterTitanWar,
    /// To enter Sevenfold.
    EnterSevenfold,
    /// The account's warehouse, both ways.
    UseWarehouse,
}

impl PunishedAction {
    /// Every action.
    pub const ALL: [Self; 21] = [
        Self::AttackOrSkill,
        Self::Teleport,
        Self::Gather,
        Self::Fish,
        Self::TakeDrop,
        Self::Craft,
        Self::Upgrade,
        Self::SellToNpc,
        Self::BuyFromNpc,
        Self::ExchangeItem,
        Self::EarnExperience,
        Self::EarnBattlePoints,
        Self::EarnEventGift,
        Self::Dismantle,
        Self::Spin,
        Self::EnterSoloDungeon,
        Self::EnterGroupDungeon,
        Self::EnterCastleWar,
        Self::EnterTitanWar,
        Self::EnterSevenfold,
        Self::UseWarehouse,
    ];

    /// The punishment that stops it.
    pub const fn kind(self) -> Kind {
        match self {
            Self::AttackOrSkill => Kind::AttackAndSkillPunishment,
            Self::Teleport => Kind::TeleportPunishment,
            Self::Gather => Kind::GatheringPunishment,
            Self::Fish => Kind::FishingPunishment,
            Self::TakeDrop => Kind::DropPunishment,
            Self::Craft => Kind::CraftingExchangePunishment,
            Self::Upgrade => Kind::UpgradePunishment,
            Self::SellToNpc => Kind::NpcItemSellPunishment,
            Self::BuyFromNpc => Kind::NpcItemBuyPunishment,
            Self::ExchangeItem => Kind::ItemExchangePunishment,
            Self::EarnExperience => Kind::EarnXpPunishment,
            Self::EarnBattlePoints => Kind::EarnBpPunishment,
            Self::EarnEventGift => Kind::EarnEventGiftPunishment,
            Self::Dismantle => Kind::DismantlePunishment,
            Self::Spin => Kind::SpinPunishment,
            Self::EnterSoloDungeon => Kind::PunishmentSoloDungeon,
            Self::EnterGroupDungeon => Kind::PunishmentGroupDungeon,
            Self::EnterCastleWar => Kind::PunishmentCastleDefenseWar,
            Self::EnterTitanWar => Kind::PunishmentTitanWar,
            Self::EnterSevenfold => Kind::PunishmentSevenFold,
            Self::UseWarehouse => Kind::PunishmentWarehouseBlock,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// Phase 6 checks 1 to 4, 6 to 8 and 21, and 24 contains the others: with the actions here no kind
    /// of the enum is left without a system, and none has two.
    #[test]
    fn every_punishment_type_has_its_system() {
        const PHASE_6: [u8; 8] = [1, 2, 3, 4, 6, 7, 8, 21];
        const ALL_OF_THEM: u8 = 24;
        let mut covered: BTreeSet<u8> = PHASE_6.into_iter().collect();
        covered.insert(ALL_OF_THEM);
        for action in PunishedAction::ALL {
            assert!(covered.insert(action.kind() as u8), "{action:?} twice");
        }
        let every: BTreeSet<u8> = (Kind::None as u8 + 1..Kind::PunishmentMax as u8).collect();
        assert_eq!(every.len(), 30);
        assert_eq!(covered, every);
    }
}
