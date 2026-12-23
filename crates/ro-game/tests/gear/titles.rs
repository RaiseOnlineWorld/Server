//! The external title bonuses: `ext(kind, value)` (`0x1457C84D0`) over the titles held.

use ro_content::{BonusClamp, BonusLimitTable, TitleBonus, TitleBonusTable};
use ro_game::combat::stats::ExternalBonuses;
use ro_game::player::stats::title_bonuses;
use ro_protocol::enums::{EExternalBonusTypes as Kind, EPlayerRankingGroups as Ranking};

use crate::Setup;
use crate::item_rows::{armour, instance};

fn table(bonuses: &[(Kind, i32, bool)]) -> TitleBonusTable {
    let clamp = BonusClamp {
        flat: (-1000, 1000),
        percent: (0, 100),
    };
    TitleBonusTable::new(
        bonuses.iter().map(|(kind, value, is_percent)| {
            let bonus = TitleBonus {
                kind: *kind,
                value: *value,
                is_percent: *is_percent,
            };
            (Ranking::PrimaryBpRanking, 1, bonus)
        }),
        bonuses.iter().map(|(kind, ..)| (*kind, clamp)),
    )
}

/// The external bonuses of the first place of the primary ranking with `bonuses`.
fn first_place(bonuses: &[(Kind, i32, bool)]) -> ExternalBonuses {
    title_bonuses(&table(bonuses), &[(Ranking::PrimaryBpRanking, 1)])
}

#[test]
fn a_title_raises_the_totals_its_kinds_name() {
    let mut setup = Setup::new();
    let bare = setup.derive(&[]);
    setup.external = first_place(&[
        (Kind::MaxHpBonus, 100, false),
        (Kind::PhysicalDef, 10, true),
    ]);
    let d = setup.derive(&[]);
    assert_eq!(d.max_health, bare.max_health + 100);
    // `ac + ext(9, ac)` with ac = the level 82: idiv(10 × 82, 100) = 8.
    assert_eq!(d.total_ac, bare.total_ac + 8);
    assert_eq!(d.max_mana, bare.max_mana);
    setup.terms.external_title_bonuses_on = false;
    assert_eq!(setup.derive(&[]), bare, "the switch 0x14BEEB692 off");
}

/// `AllStat` and `StrStat` both fill the strength member, which `ext` reads for either kind: the body
/// asks for both, so a title's strength counts twice; `AllStat` fills the other stats too.
#[test]
fn the_strength_of_a_title_counts_twice_as_in_the_body() {
    let sum = |kind: Kind, asked: [Kind; 2]| -> i32 {
        let external = first_place(&[(kind, 4, false)]);
        asked.iter().map(|k| external.ext(u8::from(*k), 100)).sum()
    };
    let strength = [Kind::AllStat, Kind::StrStat];
    assert_eq!(sum(Kind::AllStat, strength), 8);
    assert_eq!(sum(Kind::StrStat, strength), 8);
    assert_eq!(sum(Kind::DexStat, strength), 0);
    let dexterity = [Kind::AllStat, Kind::DexStat];
    assert_eq!(sum(Kind::AllStat, dexterity), 8);
    assert_eq!(sum(Kind::DexStat, dexterity), 4);
}

/// The kinds 11 … 16 raise the resistances fire, cold, lightning, magic, disease, poison, after the
/// limits.
#[test]
fn the_resistance_kinds_follow_the_fields_after_the_limit() {
    let mut cap = armour(1, 7, 0);
    cap.fire_resistance = 500;
    let mut setup = Setup::new();
    setup.limits = BonusLimitTable::new([(56, 300)]);
    let mut kinds = 0;
    for (kind, index) in [
        (Kind::FireResistance, 0),
        (Kind::IceResistance, 1),
        (Kind::LightResistance, 2),
        (Kind::MagicResistance, 3),
        (Kind::DiseaseResistance, 4),
        (Kind::PoisonResistance, 5),
    ] {
        setup.external = first_place(&[(kind, 10, false)]);
        let r = setup.derive(&[(1, &cap, instance(1, &cap, 1))]).resistances;
        let mut expected = [300, 0, 0, 0, 0, 0];
        expected[index] += 10;
        assert_eq!(
            [r.fire, r.cold, r.lightning, r.magic, r.disease, r.poison],
            expected,
            "{kind:?}"
        );
        kinds += 1;
    }
    assert_eq!(kinds, 6);
}

#[test]
fn a_place_without_a_title_gives_nothing() {
    let t = table(&[(Kind::MaxHpBonus, 100, false)]);
    let none = ExternalBonuses::default();
    assert_eq!(title_bonuses(&t, &[]), none);
    assert_eq!(title_bonuses(&t, &[(Ranking::PrimaryBpRanking, 2)]), none);
    assert_eq!(title_bonuses(&t, &[(Ranking::ClanRanking, 1)]), none);
}
