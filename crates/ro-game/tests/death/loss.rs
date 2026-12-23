//! The death experience loss (K142, formula amendment F9): the observed death of the official
//! session 2026-12-12 (a Priest of level 82 without a premium lost 221,315,968 = 4 % of
//! 5,532,899,200), the one with a premium of 2026-12-22 (level 57, 425,424 of 53,177,947), the guessed
//! exceptions and bounds.

use ro_content::test_support::ContentBuilder;
use ro_content::{MechanicKey, MechanicSettings};
use ro_game::death::exp_loss::{LOSS_FROM_LEVEL, bounded, loss};
use ro_util::{ClientBuild, Exp};

use super::{AWAKE_1, EXP_BEFORE_DEATH, MAX_EXP_82, MAX_EXP_85, OBSERVED_LOSS};

/// The seeded mechanic settings (content 0031: `DeathExpLossPercent` 4).
fn seeded() -> MechanicSettings {
    super::common::content().mechanics
}

#[test]
fn death_loss_is_four_percent_of_the_level_maximum() {
    let lost = loss(82, Exp(MAX_EXP_82), 0, false, &seeded());
    assert_eq!(lost, Exp(OBSERVED_LOSS));
    // The counter of the observed death: 4,133,322,085 → 3,912,006,117 (`UpdateExpClinet`).
    assert_eq!(
        Exp(EXP_BEFORE_DEATH).checked_sub(bounded(lost, Exp(EXP_BEFORE_DEATH))),
        Some(Exp(3_912_006_117))
    );
    // The guessed order (`maximum × rate / 100`, truncated): level 57's 53,177,947 gives
    // 2,127,117.88 → 2,127,117 (dividing first would give 2,127,116).
    assert_eq!(
        loss(57, Exp(53_177_947), 0, false, &seeded()),
        Exp(2_127_117)
    );
}

#[test]
fn premium_restore_percent_lowers_the_loss() {
    // The official death of 2026-12-22: level 57 with an `experience_restore_percent` of 80,
    // `ChangeExpClinet` -425,424, the counter 281,778,766 → 281,353,342. 4 % is 2,127,117, of which
    // 1,701,693 come back.
    let lost = loss(57, Exp(53_177_947), 80, false, &seeded());
    assert_eq!(lost, Exp(425_424));
    assert_eq!(
        Exp(281_778_766).checked_sub(bounded(lost, Exp(281_778_766))),
        Some(Exp(281_353_342))
    );
    // A premium of 50 halves the loss.
    assert_eq!(
        loss(82, Exp(MAX_EXP_82), 50, false, &seeded()),
        Exp(110_657_984)
    );
    // 80 and 90 (the other premium kinds): what comes back is truncated toward zero.
    assert_eq!(
        loss(82, Exp(MAX_EXP_82), 80, false, &seeded()),
        Exp(44_263_194)
    );
    assert_eq!(
        loss(82, Exp(MAX_EXP_82), 90, false, &seeded()),
        Exp(22_131_597)
    );
    // A percent above 100 restores everything, never a negative loss.
    assert_eq!(loss(82, Exp(MAX_EXP_82), 250, false, &seeded()), Exp(0));
}

#[test]
fn death_loss_never_takes_a_level() {
    // A counter below the loss falls to 0 of its level, never below.
    assert_eq!(
        bounded(Exp(OBSERVED_LOSS), Exp(1_000)),
        Exp(1_000),
        "the loss is what the counter holds"
    );
    assert_eq!(bounded(Exp(OBSERVED_LOSS), Exp(0)), Exp(0));
    assert_eq!(
        bounded(Exp(OBSERVED_LOSS), Exp(EXP_BEFORE_DEATH)),
        Exp(OBSERVED_LOSS)
    );
    assert_eq!(bounded(Exp(-5), Exp(10)), Exp(0), "never a gain");
}

/// The rate is the key `DeathExpLossPercent`, not a literal: the same death under a rate of 5
/// (HDKO's) loses 5 %.
#[test]
fn death_loss_reads_the_rate_from_the_setting() {
    let five = super::common::content_builder(super::common::dorion())
        .mechanic_value(MechanicKey::DeathExpLossPercent, "5")
        .build()
        .unwrap()
        .mechanics;
    assert_eq!(loss(82, Exp(MAX_EXP_82), 0, false, &five), Exp(276_644_960));
    assert_eq!(
        loss(82, Exp(MAX_EXP_82), 0, false, &seeded()),
        Exp(OBSERVED_LOSS)
    );
}

/// HDKO F15's two exceptions (guessed): no loss below level 6, none for a kill by a player.
#[test]
fn death_loss_spares_low_levels_and_player_kills() {
    assert_eq!(LOSS_FROM_LEVEL, 6);
    assert_eq!(loss(5, Exp(1_200), 0, false, &seeded()), Exp(0));
    assert_eq!(loss(6, Exp(2_000), 0, false, &seeded()), Exp(80));
    assert_eq!(loss(82, Exp(MAX_EXP_82), 0, true, &seeded()), Exp(0));
}

/// The maximum the loss is taken from is `InitMaxExpValue`'s (`fpl` §1.4): the awake row at level
/// 85 with an awake level.
#[test]
fn death_loss_takes_the_awake_maximum_at_the_highest_level() {
    let content = ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
        .level(82, Exp(MAX_EXP_82))
        .level(85, Exp(MAX_EXP_85))
        .awake_level(1, 85, Exp(AWAKE_1))
        .build()
        .unwrap();
    let max = |level, awake| content.levels.maximum_experience(level, awake, 85);
    assert_eq!(max(82, 0), Some(Exp(MAX_EXP_82)));
    assert_eq!(max(85, 0), Some(Exp(MAX_EXP_85)));
    assert_eq!(max(85, 1), Some(Exp(AWAKE_1)));
    assert_eq!(max(85, 2), Some(Exp(MAX_EXP_85)), "no row: the level's");
    assert_eq!(max(82, 1), Some(Exp(MAX_EXP_82)), "below the cap");
    assert_eq!(
        loss(85, Exp(AWAKE_1), 0, false, &seeded()),
        Exp(354_632_169)
    );
}
