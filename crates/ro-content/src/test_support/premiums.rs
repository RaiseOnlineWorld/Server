//! The nine premium kinds and 31 experience bands of the client build 2026-12-04, as
//! `content.premium_type` and `content.premium_exp` hold them after the import, and the same with the
//! values of K189 in place, as the server loads them: for tests that need real premium values without
//! a database. `ro-content::phase3_items_real` proves the server's equal to a loaded import.

use crate::premium::{PremiumExpBand, PremiumKind, PremiumRow};

/// SQL that empties the premium override tables of a migrated test database. A test that writes its own
/// rows instead of importing needs it: the migration's overrides name imported rows, and the loader
/// refuses one without its row.
pub const NO_PREMIUM_OVERRIDES: &str =
    "DELETE FROM content.premium_type_override; DELETE FROM content.premium_exp_override;";

/// SQL that empties every table of a migrated test database whose migration rows name imported rows: the premium
/// overrides above, and the lucky draws with their prices and prizes and the spin board's wheels with their prizes
/// (content/0543, K247), which name items (a draw without a price and a wheel without a prize are refused too). A
/// test that writes its own rows instead of importing needs it; the loader refuses an item that is not imported, a
/// test that imports needs `item` and `item_base`.
pub const NO_IMPORTED_NAMES: &str = "DELETE FROM content.premium_type_override; \
     DELETE FROM content.premium_exp_override; DELETE FROM content.lucky_draw_cost; \
     DELETE FROM content.lucky_draw_reward; DELETE FROM content.lucky_draw; \
     DELETE FROM content.spin_board_item; \
     DELETE FROM content.spin_board_group;";

/// Every `content.premium_type` row of the build, by kind.
pub fn client_premiums() -> Vec<(PremiumKind, PremiumRow)> {
    vec![
        (
            PremiumKind(0),
            PremiumRow {
                gathering_different_tick_rate_seconds: 120,
                gathering_teleport_skill_tick_rate_seconds: 120,
                gathering_channel_change_tick_rate_seconds: 120,
                ..PremiumRow::default()
            },
        ),
        (
            PremiumKind(1),
            PremiumRow {
                experience_restore_percent: 50,
                noah_percent: 20,
                drop_percent: 5,
                bonus_loyalty: 5,
                repair_discount_percent: 50,
                item_sell_percent: 10,
                gathering_different_tick_rate_seconds: 120,
                gathering_teleport_skill_tick_rate_seconds: 120,
                gathering_channel_change_tick_rate_seconds: 120,
                ..PremiumRow::default()
            },
        ),
        (
            PremiumKind(2),
            PremiumRow {
                experience_restore_percent: 50,
                noah_percent: 10,
                bonus_loyalty: 5,
                repair_discount_percent: 30,
                item_sell_percent: 10,
                upgrade_cost_discount_percent: 15,
                teleport_cost_discount_percent: 25,
                rune_cost_discount_percent: 15,
                crafting_cost_discount_percent: 20,
                free_stat_redistribution: true,
                free_skill_redistribution: true,
                maximum_weight_bonus_percent: 20,
                auction_house_usage_limit: 12,
                solace_item_bonus_percent: 10,
                crafting_mix_speed_bonus_percent: 20,
                crafting_mix_experience_bonus_percent: 20,
                gathering_turn_rate_bonus_percent: 20,
                gathering_experience_percent_bonus: 20,
                gathering_different_tick_rate_seconds: 120,
                gathering_teleport_skill_tick_rate_seconds: 120,
                gathering_channel_change_tick_rate_seconds: 120,
                ..PremiumRow::default()
            },
        ),
        (
            PremiumKind(3),
            PremiumRow {
                experience_restore_percent: 50,
                noah_percent: 100,
                drop_percent: 100,
                bonus_loyalty: 10,
                repair_discount_percent: 50,
                item_sell_percent: 15,
                teleport_cost_discount_percent: 25,
                crafting_cost_discount_percent: 10,
                maximum_weight_bonus_percent: 10,
                auction_house_usage_limit: 16,
                crafting_mix_speed_bonus_percent: 10,
                crafting_mix_experience_bonus_percent: 10,
                gathering_turn_rate_bonus_percent: 10,
                gathering_experience_percent_bonus: 10,
                gathering_different_tick_rate_seconds: 120,
                gathering_teleport_skill_tick_rate_seconds: 120,
                gathering_channel_change_tick_rate_seconds: 120,
                ..PremiumRow::default()
            },
        ),
        (
            PremiumKind(4),
            PremiumRow {
                experience_restore_percent: 80,
                noah_percent: 80,
                drop_percent: 20,
                bonus_loyalty: 10,
                repair_discount_percent: 50,
                item_sell_percent: 10,
                teleport_cost_discount_percent: 25,
                free_stat_redistribution: true,
                free_skill_redistribution: true,
                maximum_weight_bonus_percent: 10,
                auction_house_usage_limit: 16,
                crafting_mix_speed_bonus_percent: 10,
                crafting_mix_experience_bonus_percent: 10,
                gathering_turn_rate_bonus_percent: 10,
                gathering_experience_percent_bonus: 10,
                gathering_different_tick_rate_seconds: 120,
                gathering_teleport_skill_tick_rate_seconds: 120,
                gathering_channel_change_tick_rate_seconds: 120,
                ..PremiumRow::default()
            },
        ),
        (
            PremiumKind(5),
            PremiumRow {
                experience_restore_percent: 50,
                noah_percent: 25,
                drop_percent: 20,
                bonus_loyalty: 20,
                repair_discount_percent: 50,
                item_sell_percent: 10,
                upgrade_cost_discount_percent: 15,
                teleport_cost_discount_percent: 25,
                rune_cost_discount_percent: 15,
                crafting_cost_discount_percent: 20,
                free_stat_redistribution: true,
                free_skill_redistribution: true,
                maximum_weight_bonus_percent: 20,
                auction_house_usage_limit: 16,
                gathering_different_tick_rate_seconds: 120,
                gathering_teleport_skill_tick_rate_seconds: 120,
                gathering_channel_change_tick_rate_seconds: 120,
                ..PremiumRow::default()
            },
        ),
        (
            PremiumKind(6),
            PremiumRow {
                experience_restore_percent: 90,
                noah_percent: 20,
                drop_percent: 20,
                repair_discount_percent: 50,
                item_sell_percent: 10,
                upgrade_cost_discount_percent: 10,
                teleport_cost_discount_percent: 30,
                rune_cost_discount_percent: 10,
                crafting_cost_discount_percent: 20,
                free_stat_redistribution: true,
                free_skill_redistribution: true,
                maximum_weight_bonus_percent: 50,
                auction_house_usage_limit: 16,
                crafting_mix_speed_bonus_percent: 30,
                crafting_mix_experience_bonus_percent: 30,
                gathering_turn_rate_bonus_percent: 50,
                gathering_experience_percent_bonus: 30,
                gathering_different_tick_rate_seconds: 30,
                gathering_teleport_skill_tick_rate_seconds: 30,
                gathering_channel_change_tick_rate_seconds: 30,
                crafting_cooldown_reduce_percent: 20,
                fishing_speed_rate_bonus_percent: 30,
                fishing_experience_bonus_percent: 30,
                fishing_success_rate_bonus_percent: 30,
                gathering_double_drop_rate_bonus_percent: 20,
                gathering_double_experience_rate_bonus_percent: 20,
                crafting_double_experience_rate_bonus_percent: 10,
                ..PremiumRow::default()
            },
        ),
        (
            PremiumKind(200),
            PremiumRow {
                experience_restore_percent: 50,
                noah_percent: 5,
                repair_discount_percent: 10,
                upgrade_cost_discount_percent: 10,
                teleport_cost_discount_percent: 10,
                rune_cost_discount_percent: 10,
                crafting_cost_discount_percent: 10,
                free_stat_redistribution: true,
                free_skill_redistribution: true,
                maximum_weight_bonus_percent: 10,
                auction_house_usage_limit: 8,
                crafting_mix_speed_bonus_percent: 20,
                crafting_mix_experience_bonus_percent: 20,
                gathering_different_tick_rate_seconds: 120,
                gathering_teleport_skill_tick_rate_seconds: 120,
                gathering_channel_change_tick_rate_seconds: 120,
                ..PremiumRow::default()
            },
        ),
        (
            PremiumKind(201),
            PremiumRow {
                experience_restore_percent: 50,
                noah_percent: 5,
                repair_discount_percent: 10,
                upgrade_cost_discount_percent: 10,
                teleport_cost_discount_percent: 10,
                rune_cost_discount_percent: 10,
                crafting_cost_discount_percent: 10,
                free_stat_redistribution: true,
                free_skill_redistribution: true,
                maximum_weight_bonus_percent: 10,
                auction_house_usage_limit: 8,
                solace_item_bonus_percent: 5,
                crafting_mix_speed_bonus_percent: 10,
                crafting_mix_experience_bonus_percent: 10,
                gathering_turn_rate_bonus_percent: 20,
                gathering_experience_percent_bonus: 20,
                gathering_different_tick_rate_seconds: 120,
                gathering_teleport_skill_tick_rate_seconds: 120,
                gathering_channel_change_tick_rate_seconds: 120,
                ..PremiumRow::default()
            },
        ),
    ]
}

/// Every `content.premium_exp` row of the build, by `premium_exp_id`: kind, first level, last level,
/// percent.
const BANDS: [(u8, i32, i32, u16); 31] = [
    (0, 0, 0, 0),
    (1, 1, 30, 100),
    (1, 31, 50, 50),
    (1, 51, 65, 20),
    (1, 66, 75, 15),
    (1, 76, 80, 10),
    (1, 81, 85, 5),
    (2, 1, 30, 300),
    (2, 31, 50, 250),
    (2, 51, 60, 200),
    (2, 61, 75, 150),
    (2, 76, 85, 70),
    (3, 1, 85, 50),
    (4, 1, 30, 500),
    (4, 31, 50, 400),
    (4, 51, 65, 300),
    (4, 66, 75, 200),
    (4, 76, 80, 150),
    (4, 81, 85, 100),
    (5, 1, 85, 100),
    (200, 51, 60, 20),
    (200, 31, 50, 50),
    (200, 1, 30, 100),
    (200, 61, 75, 10),
    (200, 76, 85, 5),
    (201, 51, 60, 20),
    (201, 31, 50, 50),
    (201, 1, 30, 100),
    (201, 61, 75, 10),
    (201, 76, 85, 5),
    (6, 1, 85, 50),
];

/// [`BANDS`] as the loaded type.
pub fn client_premium_bands() -> Vec<PremiumExpBand> {
    BANDS
        .iter()
        .map(
            |&(kind, minimum_level, maximum_level, percent)| PremiumExpBand {
                kind: PremiumKind(kind),
                minimum_level,
                maximum_level,
                percent,
            },
        )
        .collect()
}

/// [`client_premiums`] with the user's decision K189: 20 auction listing slots for a Craft premium.
pub fn server_premiums() -> Vec<(PremiumKind, PremiumRow)> {
    let mut rows = client_premiums();
    for (kind, row) in &mut rows {
        if *kind == PremiumKind(6) {
            row.auction_house_usage_limit = 20;
        }
    }
    rows
}

/// [`client_premium_bands`] with the user's decision K189: the Elite bands of the official shop text,
/// 51 to 60 20 %, 61 to 75 10 %, 76 to 85 5 %.
pub fn server_premium_bands() -> Vec<PremiumExpBand> {
    let mut bands = client_premium_bands();
    for (id, levels, percent) in [(3, (51, 60), 20), (4, (61, 75), 10), (5, (76, 85), 5)] {
        if let Some(band) = bands.get_mut(id) {
            (band.minimum_level, band.maximum_level) = levels;
            band.percent = percent;
        }
    }
    bands
}
