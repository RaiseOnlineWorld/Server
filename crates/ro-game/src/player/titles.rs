//! The titles a player holds (Phase 7 Task 26): what World tells its instance ([`HeldTitles`]), what the
//! others read above its head, and the bonus window (`ClientExternalBonusInfo`).
//!
//! A player never says which title it has: no request names one. World finds the ranks on its board and the
//! king's titles in its book, so a client cannot wear what it was not given. A title that is lost falls with
//! the next [`HeldTitles`]: the place above the head, the bonus in the recalc and the window together.
//!
//! **The bonus window** has one block for the king's title and one for achievements. The king's block carries
//! exactly what the last recalc took ([`Player::king_title_used`]). The ranks are in neither: the client
//! finds their bonus itself by the grade (`GetSpesificTitleRankingBonus`). The achievement block stays empty:
//! no source says which achievement gives what (G-P7-10).
//!
//! **A changed king's title** is told to its holder's client with `Client_KingTitleChange` ([`king_title_change`]).

use ro_content::{KingTitle, KingTitleId, TitleBonus};
use ro_protocol::enums::{EExternalBonusTypes, EExternalTitleTag, EPlayerRankingGroups};
use ro_protocol::rpcs::mmo_player_state_c as ps;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::structs::{ExternalTitleBonuses, ExtraBonusInfo};

use super::Player;

/// Every title of one character, as World knows it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HeldTitles {
    /// The ranks that give a bonus: ranking and grade (`content.specific_title_bonus`).
    pub ranks: Vec<(EPlayerRankingGroups, i32)>,
    /// The place in the ranking the player's rank comes from, 1 = first; `None` = no place.
    pub personal_place: Option<usize>,
    /// The place of its clan.
    pub clan_place: Option<usize>,
    /// The king's title.
    pub king: Option<KingTitleId>,
}

/// `nTitleID` of a player without a king's title: `EExternalTitleTag::None` (catalog `Client_KingTitleChange`,
/// verified by `docs/phase-9/re-g5-2-kingtitle-ntitleid-enum.md`).
const NO_KING_TITLE: u8 = 0;

/// `Client_KingTitleChange` on the own PlayerState after the king's title went from `before` to `after`: the slot
/// of the new title, its `EExternalTitleTag` value 1 to 16 as [`KingTitleId`] counts (King 1, Foolish 16;
/// `docs/phase-9/re-g5-2-kingtitle-ntitleid-enum.md`), or [`NO_KING_TITLE`] when it was lost. `None` when it stayed.
pub fn king_title_change(
    before: Option<KingTitleId>,
    after: Option<KingTitleId>,
) -> Option<ps::ClientKingTitleChangeParams> {
    (before != after).then(|| ps::ClientKingTitleChangeParams {
        n_title_id: Some(after.map_or(NO_KING_TITLE, KingTitleId::get)),
    })
}

/// A place as the byte above the head carries it: 0 = no place, also for one beyond 255.
fn place_byte(place: Option<usize>) -> u8 {
    place
        .and_then(|place| u8::try_from(place).ok())
        .unwrap_or(0)
}

impl Player {
    /// Takes the titles World names. Whether the bonuses may have changed: the caller then runs the recalc. A
    /// place that moved without another rank changes only what others read at the next spawn.
    pub fn set_titles(&mut self, held: &HeldTitles) -> bool {
        let mut ranks = self.ranks;
        ranks.personal = place_byte(held.personal_place);
        ranks.knights = place_byte(held.clan_place);
        // Foolish has no tag; its holder stands in the game state's list only.
        ranks.king_title = held.king.and_then(KingTitleId::tag).map_or(0, u8::from);
        let is_same = self.titles == held.ranks && self.king_title == held.king;
        self.titles.clone_from(&held.ranks);
        self.king_title = held.king;
        self.ranks = ranks;
        !is_same
    }

    /// `ClientExternalBonusInfo`, unreliable: the answer to `GetServerQuest` and the word after a change.
    pub fn external_bonus_info(&self) -> pawn::ClientExternalBonusInfoParams {
        let king = self
            .king_title
            .and_then(KingTitleId::tag)
            .zip(self.king_title_used.as_ref())
            .map_or_else(no_title_bonuses, |(tag, title)| title_block(tag, title));
        pawn::ClientExternalBonusInfoParams {
            new_king_bonus: Some(king),
            new_achievement_bonus: Some(no_title_bonuses()),
        }
    }
}

/// The block of the king's title `title`. Each member holds the bonus of the kind of its name; `AllStat`
/// fills the five stats (`0x145742A60`). A kind the block has no member for is left out.
fn title_block(tag: EExternalTitleTag, title: &KingTitle) -> ExternalTitleBonuses {
    use EExternalBonusTypes as Kind;
    let mut block = no_title_bonuses();
    block.title_tag = tag;
    block.free_ah_tax = title.grants(Kind::FreeAhTax);
    block.free_merchant_tax = title.grants(Kind::FreeMerchantTax);
    block.free_all_tax = title.grants(Kind::FreeAllTax);
    for bonus in &title.bonuses {
        for member in members(&mut block, bonus.kind) {
            *member = info(bonus);
        }
    }
    block
}

fn info(bonus: &TitleBonus) -> ExtraBonusInfo {
    ExtraBonusInfo {
        tag: bonus.kind,
        value: bonus.value,
        is_percent: bonus.is_percent,
    }
}

/// The members of `block` that hold the bonus `kind`.
fn members(
    block: &mut ExternalTitleBonuses,
    kind: EExternalBonusTypes,
) -> Vec<&mut ExtraBonusInfo> {
    use EExternalBonusTypes as Kind;
    let member = match kind {
        Kind::AllStat => {
            return vec![
                &mut block.stat_str,
                &mut block.stat_dex,
                &mut block.stat_hp,
                &mut block.stat_int,
                &mut block.stat_mp,
            ];
        }
        Kind::StrStat => &mut block.stat_str,
        Kind::HpStat => &mut block.stat_hp,
        Kind::DexStat => &mut block.stat_dex,
        Kind::IntStat => &mut block.stat_int,
        Kind::MpStat => &mut block.stat_mp,
        Kind::MaxHpBonus => &mut block.max_hp,
        Kind::MaxMpBonus => &mut block.max_mp,
        Kind::PhysicalDef => &mut block.physical_defense,
        Kind::PhysicalAttack => &mut block.physical_ap,
        Kind::FireResistance => &mut block.fire_resistance,
        Kind::IceResistance => &mut block.cold_resistance,
        Kind::LightResistance => &mut block.light_resistance,
        Kind::MagicResistance => &mut block.magic_resistance,
        Kind::DiseaseResistance => &mut block.disease_resistance,
        Kind::PoisonResistance => &mut block.poison_resistance,
        Kind::FireDamage => &mut block.fire_damage,
        Kind::IceDamage => &mut block.ice_damage,
        Kind::LightDamage => &mut block.lightning_damage,
        Kind::HealBooster => &mut block.healing_booster,
        Kind::BattlePoint => &mut block.battle_point_bonus,
        Kind::EarnedDropGold => &mut block.gold_bonus,
        Kind::MonsterXp => &mut block.xp_bonus,
        Kind::GatheringXp => &mut block.gathering_xp_bonus,
        Kind::CraftingXp => &mut block.crafting_xp_bonus,
        Kind::PhysicalAttackAgainstWarrior => &mut block.against_warrior_phy_ap,
        Kind::PhysicalAttackAgainstRogue => &mut block.against_rogue_phy_ap,
        Kind::PhysicalAttackAgainstMage => &mut block.against_mage_phy_ap,
        Kind::PhysicalAttackAgainstPriest => &mut block.against_priest_phy_ap,
        Kind::PhysicalAttackAgainstMonster => &mut block.against_all_monsters_phy_ap,
        Kind::PhysicalDefenseAgainstWarrior => &mut block.against_warrior_phy_def,
        Kind::PhysicalDefenseAgainstRogue => &mut block.against_rogue_phy_def,
        Kind::PhysicalDefenseAgainstMage => &mut block.against_mage_phy_def,
        Kind::PhysicalDefenseAgainstPriest => &mut block.against_priest_phy_def,
        Kind::PhysicalDefenseAgainstMonster => &mut block.against_all_monsters_phy_def,
        Kind::CraftingCooldownReduce => &mut block.crafting_cooldown_reduce,
        Kind::CraftingCostpriceReduce => &mut block.crafting_cost_price_reduce,
        Kind::GatheringTurnSpeedBonus => &mut block.gathering_turn_speed_bonus,
        Kind::CraftingProcessTime => &mut block.crafting_process_time_bonus,
        Kind::DifferentGatheringReduce => &mut block.different_gathering_reduce_bonus,
        Kind::GatheringDoubleDropRateBonus => &mut block.gathering_double_drop_rate_bonus,
        Kind::GatheringDoubleXpRateBonus => &mut block.gathering_double_xp_rate_bonus,
        Kind::CraftingDoubleXpRateBonus => &mut block.crafting_double_xp_rate_bonus,
        // No member of the block, or no number.
        Kind::None
        | Kind::AllResistance
        | Kind::DiscountMarketplace
        | Kind::LuckyTicketBonus
        | Kind::ClanBuildingItemSlot
        | Kind::FreeAhTax
        | Kind::FreeMerchantTax
        | Kind::FreeAllTax
        | Kind::ExternalBonusTypeMax => return Vec::new(),
    };
    vec![member]
}

/// An `ExtraBonusInfo` without bonus.
fn no_bonus() -> ExtraBonusInfo {
    ExtraBonusInfo {
        tag: EExternalBonusTypes::None,
        value: 0,
        is_percent: false,
    }
}

/// `ExternalTitleBonuses` without title: every bonus empty.
fn no_title_bonuses() -> ExternalTitleBonuses {
    ExternalTitleBonuses {
        title_tag: EExternalTitleTag::None,
        stat_str: no_bonus(),
        stat_dex: no_bonus(),
        stat_hp: no_bonus(),
        stat_int: no_bonus(),
        stat_mp: no_bonus(),
        max_hp: no_bonus(),
        max_mp: no_bonus(),
        weight_bonus: no_bonus(),
        physical_ap: no_bonus(),
        physical_defense: no_bonus(),
        against_warrior_phy_ap: no_bonus(),
        against_rogue_phy_ap: no_bonus(),
        against_mage_phy_ap: no_bonus(),
        against_priest_phy_ap: no_bonus(),
        against_all_monsters_phy_ap: no_bonus(),
        against_warrior_phy_def: no_bonus(),
        against_rogue_phy_def: no_bonus(),
        against_mage_phy_def: no_bonus(),
        against_priest_phy_def: no_bonus(),
        against_all_monsters_phy_def: no_bonus(),
        fire_resistance: no_bonus(),
        cold_resistance: no_bonus(),
        light_resistance: no_bonus(),
        magic_resistance: no_bonus(),
        disease_resistance: no_bonus(),
        poison_resistance: no_bonus(),
        fire_damage: no_bonus(),
        ice_damage: no_bonus(),
        lightning_damage: no_bonus(),
        poison_damage: no_bonus(),
        healing_booster: no_bonus(),
        battle_point_bonus: no_bonus(),
        gathering_xp_bonus: no_bonus(),
        crafting_xp_bonus: no_bonus(),
        xp_bonus: no_bonus(),
        gold_bonus: no_bonus(),
        free_ah_tax: false,
        free_merchant_tax: false,
        free_all_tax: false,
        crafting_cooldown_reduce: no_bonus(),
        crafting_cost_price_reduce: no_bonus(),
        gathering_turn_speed_bonus: no_bonus(),
        crafting_process_time_bonus: no_bonus(),
        different_gathering_reduce_bonus: no_bonus(),
        gathering_double_drop_rate_bonus: no_bonus(),
        gathering_double_xp_rate_bonus: no_bonus(),
        crafting_double_xp_rate_bonus: no_bonus(),
    }
}

#[cfg(test)]
mod king_change_tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use ro_bitstream::{BitReader, BitWriter};

    use super::*;

    fn title(number: u8) -> Option<KingTitleId> {
        Some(KingTitleId::new(number).unwrap())
    }

    // covers: rpc:MMOPlayerState_C.Client_KingTitleChange
    #[test]
    fn a_changed_king_title_names_its_slot_and_a_lost_one_zero() {
        assert_eq!(
            king_title_change(title(2), title(2)),
            None,
            "no change, no call"
        );
        assert_eq!(king_title_change(None, None), None);
        let given = king_title_change(None, title(2)).unwrap();
        assert_eq!(given.n_title_id, Some(2), "Queen");
        assert_eq!(
            king_title_change(title(1), title(16)).unwrap().n_title_id,
            Some(16),
            "Foolish, which has no tag, still has its slot"
        );
        assert_eq!(
            king_title_change(title(2), None).unwrap().n_title_id,
            Some(NO_KING_TITLE)
        );
        // Round trip, and a cut message is an error, not a panic.
        let mut w = BitWriter::new();
        given.encode(&mut w).unwrap();
        let bits = w.num_bits();
        let bytes = w.finish(false);
        let read =
            ps::ClientKingTitleChangeParams::decode(&mut BitReader::new(&bytes, bits)).unwrap();
        assert_eq!(read, given);
        assert!(
            ps::ClientKingTitleChangeParams::decode(&mut BitReader::new(
                &bytes,
                bits.saturating_sub(1)
            ))
            .is_err()
        );
    }
}
