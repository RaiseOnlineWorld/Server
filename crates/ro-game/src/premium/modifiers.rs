//! What the active premium changes (`GetPremiumProperty` `0x14578CD20`): the values of its
//! `content.premium_type` row and its experience band, all zero without an active premium, and the
//! two operations the client's bodies apply them with.
//!
//! | Modifier | Where it applies | Order |
//! |---|---|---|
//! | experience | a kill's experience, after the share between damagers | percent of the share, added beside the worn gear's experience percent (guessed: the body is stripped; the crafting body shows the style) |
//! | drop | the chance of each drop slot | percent of the table's chance, added to the other bonuses (body `0x1457921B0`) |
//! | gold | the gold of a loot box, when it is picked up | percent of the entry, added beside the worn gear's coin percent (body `0x1457CAC60`) |
//! | battle points | the killer's loyalty for a rewarded kill of a player | added, as the worn gear's points (guessed) |
//! | sale to an NPC | the unit price, after the division by 5 | percent of the unit, added (body `0x1457CA9B0`) |
//! | repair | the price of a repair | percent taken off (body `0x1457CA7F0`, called by `ItemRepair`) |
//! | gate | the cost of a gate | percent taken off (body `0x14557F040`) |
//! | death | the experience lost at a death | percent taken off (K142, guessed) |
//! | weight | the maximum weight, before the items' flat bonus | percent added (body of the recalc, `0x1457C17AF`) |
//!
//! The accessors below the line in [`PremiumModifiers`] belong to systems that do not exist yet
//! (`docs/phase-1/gap-list.md` G-P4-51 names the task or phase that will read each).

use ro_content::{PremiumKind, PremiumRow, PremiumTable};

/// One whole, in percent.
const PERCENT: i128 = 100;

/// `base` raised by `percent`: `base × percent / 100 + base`, the division truncating, as the
/// client's bodies compute it; held at the ends of `i64`.
pub fn raised(base: i64, percent: u16) -> i64 {
    raised_by(base, [percent])
}

/// `base` raised by several bonuses: each is its own truncated percent of `base`, never of a raised
/// amount, and all are added (the pick-up's gold `0x1457CAC60`, the crafting experience `0x1457CA030`);
/// held at the ends of `i64`.
pub fn raised_by(base: i64, percents: impl IntoIterator<Item = u16>) -> i64 {
    let base = i128::from(base);
    held(percents.into_iter().fold(base, |sum, percent| {
        sum.saturating_add(base.saturating_mul(i128::from(percent)) / PERCENT)
    }))
}

/// `cost` lowered by `percent`: `cost − percent × cost / 100`, the division truncating, at least 0,
/// as the client's bodies compute it.
pub fn discounted(cost: i64, percent: u16) -> i64 {
    let cost = i128::from(cost);
    let off = cost.saturating_mul(i128::from(percent)) / PERCENT;
    held(cost.saturating_sub(off).max(0))
}

/// `value` held to the range of `i64`.
fn held(value: i128) -> i64 {
    i64::try_from(value).unwrap_or(if value < 0 { i64::MIN } else { i64::MAX })
}

/// What a player's active premium changes.
#[derive(Debug, Clone, Copy)]
pub struct PremiumModifiers<'c> {
    active: Option<(PremiumKind, &'c PremiumRow)>,
    table: &'c PremiumTable,
}

/// Accessors of plain percents of the active row, 0 without an active premium.
macro_rules! percents {
    ($($(#[$doc:meta])* $name:ident => $column:ident;)*) => {
        $(
            $(#[$doc])*
            pub fn $name(&self) -> u16 {
                self.active.map_or(0, |(_, row)| row.$column)
            }
        )*
    };
}

impl<'c> PremiumModifiers<'c> {
    /// The modifiers of the active premium `kind`; none for `None` or a kind without a row.
    pub(super) fn new(kind: Option<PremiumKind>, table: &'c PremiumTable) -> Self {
        Self {
            active: kind.and_then(|kind| table.row(kind).map(|row| (kind, row))),
            table,
        }
    }

    /// The experience bonus at `level` (`content.premium_exp`).
    pub fn experience_percent(&self, level: i32) -> u16 {
        self.active
            .map_or(0, |(kind, _)| self.table.experience_percent(kind, level))
    }

    /// The battle points added to each rewarded kill.
    pub fn kill_loyalty(&self) -> i64 {
        self.active.map_or(0, |(_, row)| row.bonus_loyalty)
    }

    percents! {
        /// The share of a death's experience loss that is not lost.
        experience_restore_percent => experience_restore_percent;
        /// The gold bonus of a loot box.
        gold_percent => noah_percent;
        /// The bonus of a drop slot's chance.
        drop_percent => drop_percent;
        /// The discount of a repair.
        repair_discount_percent => repair_discount_percent;
        /// The bonus of a sale to an NPC.
        item_sell_percent => item_sell_percent;
        /// The discount of a gate.
        teleport_discount_percent => teleport_cost_discount_percent;
        /// The bonus of the maximum weight.
        weight_percent => maximum_weight_bonus_percent;
    }

    // --- Systems that do not exist yet (G-P4-51) ------------------------------------------------

    percents! {
        /// Upgrade (Task 11): the discount of an upgrade's cost.
        upgrade_discount_percent => upgrade_cost_discount_percent;
        /// Runes (Task 12): the discount of a rune upgrade's cost.
        rune_discount_percent => rune_cost_discount_percent;
        /// Solace items (Phase 5): their bonus.
        solace_item_percent => solace_item_bonus_percent;
        /// Crafting (Phase 5): the discount of its cost.
        crafting_discount_percent => crafting_cost_discount_percent;
        /// Crafting (Phase 5): its speed bonus.
        crafting_speed_percent => crafting_mix_speed_bonus_percent;
        /// Crafting (Phase 5): its experience bonus.
        crafting_experience_percent => crafting_mix_experience_bonus_percent;
        /// Crafting (Phase 5): the share its cooldown is shortened by.
        crafting_cooldown_percent => crafting_cooldown_reduce_percent;
        /// Crafting (Phase 5): the chance of double experience.
        crafting_double_experience_percent => crafting_double_experience_rate_bonus_percent;
        /// Gathering (Phase 5): its speed bonus.
        gathering_speed_percent => gathering_turn_rate_bonus_percent;
        /// Gathering (Phase 5): its experience bonus.
        gathering_experience_percent => gathering_experience_percent_bonus;
        /// Gathering and fishing (Phase 5): the chance of a double drop.
        gathering_double_drop_percent => gathering_double_drop_rate_bonus_percent;
        /// Gathering and fishing (Phase 5): the chance of double experience.
        gathering_double_experience_percent => gathering_double_experience_rate_bonus_percent;
        /// Fishing (Phase 5): its speed bonus.
        fishing_speed_percent => fishing_speed_rate_bonus_percent;
        /// Fishing (Phase 5): its experience bonus.
        fishing_experience_percent => fishing_experience_bonus_percent;
        /// Fishing (Phase 5): its success bonus.
        fishing_success_percent => fishing_success_rate_bonus_percent;
    }

    /// Auction house (Phase 6): the listing slots; 0 without a premium (what 0 means for a player
    /// is open, G-P4-51).
    pub fn auction_listing_slots(&self) -> u32 {
        self.active
            .map_or(0, |(_, row)| row.auction_house_usage_limit)
    }

    /// Auction house (Phase 6): how long a listing lasts, hours; 0 in every row of the build.
    pub fn auction_listing_hours(&self) -> u32 {
        self.active
            .map_or(0, |(_, row)| row.auction_house_expiration_hours)
    }

    /// The daily ROW Assistant gift, hours: the free time of each daily period of the helper
    /// ([`crate::helper::free_time_s`], P9-573); 0 in every row of the build.
    pub fn daily_assistant_hours(&self) -> u32 {
        self.active
            .map_or(0, |(_, row)| row.daily_row_assistant_gift_hours)
    }

    /// Gathering (Phase 5): the seconds to wait before another kind of object, after a teleport skill
    /// and after a channel change. The body reads them from the row of kind 0 without an active
    /// premium (`GetPremiumProperty`, cases 22 to 24).
    pub fn gathering_waits_s(&self) -> [u32; 3] {
        /// The row of a player without a premium.
        const NONE: PremiumKind = PremiumKind(ro_protocol::enums::EPremiumType::None as u8);
        self.active
            .map(|(_, row)| row)
            .or_else(|| self.table.row(NONE))
            .map_or([0; 3], |row| {
                [
                    row.gathering_different_tick_rate_seconds,
                    row.gathering_teleport_skill_tick_rate_seconds,
                    row.gathering_channel_change_tick_rate_seconds,
                ]
            })
    }
}
