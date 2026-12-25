//! The rune bonuses of the real snapshot (Phase 5 Task 3): how many each table gives, that every stone
//! has a pool, the weights, and the rows of temporary runes.

use ro_content::rune::{RUNE_STONES, RuneStoneUse, RuneTier, timed_rune_key, weight_sum};
use ro_content::{Content, RuneBonusTable as Table};
use ro_protocol::enums::{ERuinFlagType, ERuinLimitedSlotType, ERuinType};

pub fn check(c: &Content) {
    // Counted in the DataTables: 2,555 weighted rows, one of them (Max Weight on helmets) excluded.
    assert_eq!(c.runes.len(), 2_554);
    assert_eq!(c.counts().rune_bonuses, 2_554);

    let pool = |table, stone| c.runes.pool(table, stone);
    for (table, sums) in [
        (Table::Boot, [6_600; 4]),
        (Table::Glove, [6_600; 4]),
        // The epic stone's 7,800 less the 750 of the excluded Max Weight.
        (Table::Helmet, [7_050; 4]),
        (Table::Pad, [6_600, 6_600, 6_300, 6_300]),
        (Table::Pauldron, [7_050; 4]),
        (Table::OneHand, [7_800, 7_800, 8_000, 8_000]),
        (Table::TwoHand, [7_800, 7_800, 8_000, 8_000]),
        (Table::Shield, [8_200; 4]),
    ] {
        let stones = RUNE_STONES
            .iter()
            .filter(|stone| matches!(stone.usage, RuneStoneUse::WritePermanent(_)));
        let found: Vec<i32> = stones
            .map(|stone| weight_sum(pool(table, stone.item.0)).unwrap())
            .collect();
        assert_eq!(found, sums, "{table:?}");
        for removed in [
            ERuinType::Maxweightbonus,
            ERuinType::Intstat,
            ERuinType::Curseresistance,
            ERuinType::Mpbonus,
        ] {
            assert!(!c.runes.kinds_of(table).contains(&u8::from(removed)));
        }
    }
    for table in Table::SHOULDER {
        for stone in [508_161_000, 508_163_000] {
            let rows = pool(table, stone);
            assert_eq!((rows.len(), weight_sum(rows)), (20, Some(10_000)));
            assert!(rows.iter().all(|r| r.flag == ERuinFlagType::Reforgable));
        }
    }

    // "HPBONUS_Epic_+1": 20 HP for 30, 60 or 90 days in the left hand.
    let key = timed_rune_key(RuneTier::Epic, 3_001).unwrap();
    let rows = pool(Table::OneHandTimed, key);
    let found: Vec<_> = rows
        .iter()
        .map(|r| (r.kind, r.minimum, r.maximum, r.weight, r.lifetime_minutes))
        .collect();
    let hp = ERuinType::Hpbonus;
    assert_eq!(
        found,
        [
            (hp, 20, 20, 5_000, 43_200),
            (hp, 20, 20, 3_000, 86_400),
            (hp, 20, 20, 2_000, 129_600)
        ]
    );
    assert!(
        rows.iter()
            .all(|r| r.flag == ERuinFlagType::Expirated
                && r.limited == ERuinLimitedSlotType::LeftHand)
    );
    // An epic shield has rows for the Magic Bonus alone.
    assert!(pool(Table::ShieldTimed, key).is_empty());
    let magic = timed_rune_key(RuneTier::Epic, 9_001).unwrap();
    assert_eq!(pool(Table::ShieldTimed, magic).len(), 3);
}
