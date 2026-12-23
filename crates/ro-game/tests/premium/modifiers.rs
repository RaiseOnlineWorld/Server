//! What each premium kind changes: every value against a table written by hand from the official shop
//! text (`docs/phase-4/premium-research.md` §2: source A, with the fan site's column for what the
//! tooltip leaves out; Royal from the client's rows), the experience bands at every level, and the two
//! operations the bodies apply a percent with.

use ro_content::PremiumKind;
use ro_game::premium::{Premiums, discounted, raised};

use super::{BATTLE, CRAFT, ELITE, FARM, ROYAL, XP, active, content};

/// drop, gold, battle points, NPC sale, repair, death, weight, gate, upgrade, rune, crafting cost,
/// auction slots, crafting speed, crafting XP, gathering speed, gathering XP, free stat reset, free
/// skill reset.
type Values = [i64; 18];

/// The rows of §2 of the research, by kind.
const OFFICIAL: [(PremiumKind, Values); 6] = [
    (
        ELITE,
        [5, 20, 5, 10, 50, 50, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    ),
    (
        ROYAL,
        [
            0, 10, 5, 10, 30, 50, 20, 25, 15, 15, 20, 12, 20, 20, 20, 20, 1, 1,
        ],
    ),
    (
        FARM,
        [
            100, 100, 10, 15, 50, 50, 10, 25, 0, 0, 10, 16, 10, 10, 10, 10, 0, 0,
        ],
    ),
    (
        XP,
        [
            20, 80, 10, 10, 50, 80, 10, 25, 0, 0, 0, 16, 10, 10, 10, 10, 1, 1,
        ],
    ),
    (
        BATTLE,
        [
            20, 25, 20, 10, 50, 50, 20, 25, 15, 15, 20, 16, 0, 0, 0, 0, 1, 1,
        ],
    ),
    (
        CRAFT,
        // The auction limit is the shop's 20, not the client data's 16 (K189).
        [
            20, 20, 0, 10, 50, 90, 50, 30, 10, 10, 20, 20, 30, 30, 50, 30, 1, 1,
        ],
    ),
];

#[test]
fn every_kind_has_the_values_of_the_official_shop() {
    let content = content();
    let table = &content.premiums;
    let mut compared = 0;
    for (kind, expected) in OFFICIAL {
        let premiums = active(kind, 0);
        let m = premiums.modifiers(table);
        let got: Values = [
            i64::from(m.drop_percent()),
            i64::from(m.gold_percent()),
            m.kill_loyalty(),
            i64::from(m.item_sell_percent()),
            i64::from(m.repair_discount_percent()),
            i64::from(m.experience_restore_percent()),
            i64::from(m.weight_percent()),
            i64::from(m.teleport_discount_percent()),
            i64::from(m.upgrade_discount_percent()),
            i64::from(m.rune_discount_percent()),
            i64::from(m.crafting_discount_percent()),
            i64::from(m.auction_listing_slots()),
            i64::from(m.crafting_speed_percent()),
            i64::from(m.crafting_experience_percent()),
            i64::from(m.gathering_speed_percent()),
            i64::from(m.gathering_experience_percent()),
            i64::from(premiums.free_stat_reset(table)),
            i64::from(premiums.free_skill_reset(table)),
        ];
        assert_eq!(got, expected, "kind {}", kind.0);
        compared += got.len();
    }
    assert_eq!(compared, 108, "vacuum guard: 6 kinds of 18 values");
}

#[test]
fn the_craft_premium_alone_changes_fishing_and_the_gathering_waits() {
    let content = content();
    let table = &content.premiums;
    for (kind, _) in OFFICIAL {
        let premiums = active(kind, 0);
        let m = premiums.modifiers(table);
        let craft = kind == CRAFT;
        let only = |value: u16| if craft { value } else { 0 };
        assert_eq!(
            [
                m.fishing_speed_percent(),
                m.fishing_experience_percent(),
                m.fishing_success_percent(),
                m.crafting_cooldown_percent(),
                m.gathering_double_drop_percent(),
                m.gathering_double_experience_percent(),
                m.crafting_double_experience_percent(),
            ],
            [
                only(30),
                only(30),
                only(30),
                only(20),
                only(20),
                only(20),
                only(10)
            ],
            "kind {}",
            kind.0
        );
        assert_eq!(
            m.gathering_waits_s()[0],
            if craft { 30 } else { 120 },
            "kind {}",
            kind.0
        );
        let solace = if kind == ROYAL { 10 } else { 0 };
        assert_eq!(m.solace_item_percent(), solace);
        assert_eq!(
            (m.auction_listing_hours(), m.daily_assistant_hours()),
            (0, 0)
        );
    }
}

#[test]
fn without_an_active_premium_nothing_changes() {
    let content = content();
    let table = &content.premiums;
    let none = Premiums::default();
    let m = none.modifiers(table);
    assert_eq!(
        [
            m.drop_percent(),
            m.gold_percent(),
            m.item_sell_percent(),
            m.repair_discount_percent(),
            m.experience_restore_percent(),
            m.weight_percent(),
            m.teleport_discount_percent(),
            m.experience_percent(1),
            m.experience_percent(85),
        ],
        [0; 9]
    );
    assert_eq!(m.kill_loyalty(), 0);
    assert!(!none.free_stat_reset(table) && !none.free_skill_reset(table));
    // The waits come from the row of kind 0 (`GetPremiumProperty`, cases 22 to 24).
    assert_eq!(m.gathering_waits_s(), [120, 120, 120]);
}

/// The experience bonus of `kind` at `level`, from the research's bands (the Elite bands of the
/// official shop text, K189: the same as the old premiums' 200 and 201).
fn bonus(kind: u8, level: i32) -> u16 {
    let bands: &[(i32, u16)] = match kind {
        2 => &[(30, 300), (50, 250), (60, 200), (75, 150), (85, 70)],
        3 | 6 => &[(85, 50)],
        4 => &[
            (30, 500),
            (50, 400),
            (65, 300),
            (75, 200),
            (80, 150),
            (85, 100),
        ],
        5 => &[(85, 100)],
        1 | 200 | 201 => &[(30, 100), (50, 50), (60, 20), (75, 10), (85, 5)],
        _ => &[],
    };
    if level < 1 {
        return 0;
    }
    bands
        .iter()
        .find(|(last, _)| level <= *last)
        .map_or(0, |(_, percent)| *percent)
}

#[test]
fn the_experience_bonus_follows_the_bands_at_every_level() {
    let content = content();
    let table = &content.premiums;
    let mut compared = 0;
    let mut edges = 0;
    for kind in [0, 1, 2, 3, 4, 5, 6, 200, 201] {
        for level in 0..=100 {
            let got = table.experience_percent(PremiumKind(kind), level);
            assert_eq!(got, bonus(kind, level), "kind {kind} level {level}");
            compared += 1;
            edges += usize::from(got != bonus(kind, level + 1));
        }
    }
    assert_eq!(compared, 909, "vacuum guard");
    // Every band has a first and a last level: 29 bands (the client's sixth Elite row lies inside the
    // fifth, K189), the first of each kind also starts at 1.
    assert_eq!(edges, 29 + 8, "vacuum guard: the band edges");
    // The Elite edges the shop text moved.
    let elite = |level| table.experience_percent(ELITE, level);
    assert_eq!(
        [50, 51, 60, 61, 65, 66, 75, 76, 80, 81, 85].map(elite),
        [50, 20, 20, 10, 10, 10, 10, 5, 5, 5, 5]
    );
}

#[test]
fn a_percent_is_added_or_taken_off_truncated() {
    // The sale of fpl §6.5: 176 + (15 × 176) / 100 = 176 + 26.
    assert_eq!(raised(176, 15), 202);
    assert_eq!(raised(7680, 10), 8448);
    assert_eq!(raised(99, 1), 99, "a bonus below one is none");
    assert_eq!(raised(1000, 0), 1000);
    assert_eq!(raised(4692, 500), 28_152);
    // The repair of fpl §6.5: 1373 − (50 × 1373) / 100 = 1373 − 686.
    assert_eq!(discounted(1373, 50), 687);
    assert_eq!(discounted(1000, 25), 750);
    assert_eq!(discounted(99, 1), 99);
    // A discount above the whole price costs nothing, never pays.
    assert_eq!(discounted(1000, 100), 0);
    assert_eq!(discounted(1000, 250), 0);
    assert_eq!(discounted(0, 50), 0);
}

#[test]
fn a_percent_never_wraps() {
    assert_eq!(raised(i64::MAX, u16::MAX), i64::MAX);
    assert_eq!(raised(i64::MAX, 1), i64::MAX);
    assert_eq!(raised(i64::MIN, u16::MAX), i64::MIN);
    assert_eq!(discounted(i64::MAX, u16::MAX), 0);
    assert_eq!(discounted(i64::MAX, 0), i64::MAX);
    assert_eq!(discounted(i64::MIN, 50), 0);
}
