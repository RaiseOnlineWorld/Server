//! The premium kinds and what each one changes (`content.premium_type`, Rise `PREMIUM_ITEM`;
//! `content.premium_exp`, Rise `PREMIUM_ITEM_EXP`; `docs/data/tables/premium_type.md`,
//! `premium_exp.md`; plan Phase 4 Task 14), with the values the user decided against the client data
//! (`premium_type_override`, `premium_exp_override`; K52, K189) already in place. The client reads every value through
//! `GetPremiumProperty` (`0x14578CD20`); the lookup rule of the experience bonus is ported from it.

use std::collections::BTreeMap;

/// A premium kind (`premium_type.premium_type`; on the wire a plain byte): `EPremiumType` 1 to 6,
/// and 200 and 201, the old premiums the enum lacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PremiumKind(pub u8);

/// What a premium kind changes: one `content.premium_type` row. A percent is a whole percent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PremiumRow {
    /// `experience_restore_percent`: the share of a death's experience loss that is not lost.
    pub experience_restore_percent: u16,
    /// `noah_percent`: more gold from a loot box.
    pub noah_percent: u16,
    /// `drop_percent`: a higher chance of every drop slot.
    pub drop_percent: u16,
    /// `bonus_loyalty`: battle points (loyalty) added to each rewarded kill.
    pub bonus_loyalty: i64,
    /// `repair_discount_percent`: a cheaper repair.
    pub repair_discount_percent: u16,
    /// `item_sell_percent`: more gold from a sale to an NPC.
    pub item_sell_percent: u16,
    /// `upgrade_cost_discount_percent`: a cheaper upgrade.
    pub upgrade_cost_discount_percent: u16,
    /// `teleport_cost_discount_percent`: a cheaper gate.
    pub teleport_cost_discount_percent: u16,
    /// `rune_cost_discount_percent`: a cheaper rune upgrade.
    pub rune_cost_discount_percent: u16,
    /// `crafting_cost_discount_percent`: cheaper crafting.
    pub crafting_cost_discount_percent: u16,
    /// `free_stat_redistribution` is 1: the stat reset is free (the bodies compare with 1).
    pub free_stat_redistribution: bool,
    /// `free_skill_redistribution` is 1: the skill reset is free.
    pub free_skill_redistribution: bool,
    /// `maximum_weight_bonus_percent`: a higher maximum weight.
    pub maximum_weight_bonus_percent: u16,
    /// `auction_house_usage_limit`: auction listing slots.
    pub auction_house_usage_limit: u32,
    /// `auction_house_expiration_hours`: how long an auction listing lasts.
    pub auction_house_expiration_hours: u32,
    /// `daily_row_assistant_gift_hours`: hours of the daily assistant gift.
    pub daily_row_assistant_gift_hours: u32,
    /// `solace_item_bonus_percent`.
    pub solace_item_bonus_percent: u16,
    /// `crafting_mix_speed_bonus_percent`.
    pub crafting_mix_speed_bonus_percent: u16,
    /// `crafting_mix_experience_bonus_percent`.
    pub crafting_mix_experience_bonus_percent: u16,
    /// `gathering_turn_rate_bonus_percent`: a higher gathering speed.
    pub gathering_turn_rate_bonus_percent: u16,
    /// `gathering_experience_percent_bonus`.
    pub gathering_experience_percent_bonus: u16,
    /// `gathering_different_tick_rate_seconds`: the wait before another kind of gathering object.
    pub gathering_different_tick_rate_seconds: u32,
    /// `gathering_teleport_skill_tick_rate_seconds`: the wait after a teleport skill.
    pub gathering_teleport_skill_tick_rate_seconds: u32,
    /// `gathering_channel_change_tick_rate_seconds`: the wait after a channel change.
    pub gathering_channel_change_tick_rate_seconds: u32,
    /// `crafting_cooldown_reduce_percent`.
    pub crafting_cooldown_reduce_percent: u16,
    /// `fishing_speed_rate_bonus_percent`.
    pub fishing_speed_rate_bonus_percent: u16,
    /// `fishing_experience_bonus_percent`.
    pub fishing_experience_bonus_percent: u16,
    /// `fishing_success_rate_bonus_percent`.
    pub fishing_success_rate_bonus_percent: u16,
    /// `gathering_double_drop_rate_bonus_percent`.
    pub gathering_double_drop_rate_bonus_percent: u16,
    /// `gathering_double_experience_rate_bonus_percent`.
    pub gathering_double_experience_rate_bonus_percent: u16,
    /// `crafting_double_experience_rate_bonus_percent`.
    pub crafting_double_experience_rate_bonus_percent: u16,
}

/// The experience bonus of a premium kind in a band of levels: one `content.premium_exp` row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PremiumExpBand {
    /// `premium_type`.
    pub kind: PremiumKind,
    /// `minimum_level`: the first level of the band.
    pub minimum_level: i32,
    /// `maximum_level`: the last level of the band.
    pub maximum_level: i32,
    /// `percent`: the bonus, a whole percent.
    pub percent: u16,
}

/// The premium kinds and their experience bands.
#[derive(Debug, Clone, Default)]
pub struct PremiumTable {
    rows: BTreeMap<PremiumKind, PremiumRow>,
    /// In the order of `premium_exp_id`.
    bands: Vec<PremiumExpBand>,
}

impl PremiumTable {
    pub(crate) fn new(
        rows: impl IntoIterator<Item = (PremiumKind, PremiumRow)>,
        bands: Vec<PremiumExpBand>,
    ) -> Self {
        Self {
            rows: rows.into_iter().collect(),
            bands,
        }
    }

    /// The row of `kind`, if the content has it.
    pub fn row(&self, kind: PremiumKind) -> Option<&PremiumRow> {
        self.rows.get(&kind)
    }

    /// Every kind with its row, by number.
    pub fn rows(&self) -> impl Iterator<Item = (PremiumKind, &PremiumRow)> {
        self.rows.iter().map(|(kind, row)| (*kind, row))
    }

    /// Every experience band, in the order of the table.
    pub fn bands(&self) -> &[PremiumExpBand] {
        &self.bands
    }

    /// The experience bonus of `kind` at `level` (`GetPremiumProperty`, case 6): the percent of the
    /// first band of the kind whose levels hold `level`, both ends included; 0 without one.
    pub fn experience_percent(&self, kind: PremiumKind, level: i32) -> u16 {
        self.bands
            .iter()
            .find(|b| b.kind == kind && b.minimum_level <= level && level <= b.maximum_level)
            .map_or(0, |b| b.percent)
    }

    /// The highest `item_sell_percent` of any kind (0 with none): what the boot check of the shops'
    /// sell-back rule assumes (npc_shop_item.md 2d.1).
    pub fn highest_sell_percent(&self) -> i32 {
        self.rows
            .values()
            .map(|row| i32::from(row.item_sell_percent))
            .max()
            .unwrap_or(0)
    }
}
