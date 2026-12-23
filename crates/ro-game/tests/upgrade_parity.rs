//! The pre-registered upgrade parity tests (`docs/phase-4/upgrade-parity.md` §8; K188). They wait for the
//! official sample the user records, so they form part of the `parity` category, as
//! `parity_acceptance` does: `ci.ps1 -Scope parity` runs them at the phase acceptance, never `all`,
//! `affected` or `full`. They are not ignored and never skip: **without a recorded outcome both fail with
//! "no official sample"**.
//!
//! The outcome goes into `tests/golden/2026-12-04/phase4/official/upgrade-parity.json`
//! (`support/upgrade_parity.rs` names its form). `RO_TEST_DB_URL` is mandatory.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

#[path = "support/upgrade_parity.rs"]
#[allow(dead_code, reason = "the rule's own tests are in the binary `upgrade`")]
mod upgrade_parity;

use std::path::PathBuf;

use ro_content::UpgradeRate;
use ro_db::test_support::TestDb;
use ro_game::upgrade::{Bonuses, CERTAIN, Chance};
use upgrade_parity::{CLASS, Recorded, SCROLL, TESTED_GRADE, judge_shown};

/// `item_type` of weapons and armour in `content.upgrade_rate`.
const ARMOUR: i32 = 1;

/// The outcome of the observation; neither path recorded fails here (§8 "Neither path").
fn outcome() -> Recorded {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden/2026-12-04/phase4/official/upgrade-parity.json");
    let recorded = if path.exists() {
        upgrade_parity::parse(&std::fs::read_to_string(&path).unwrap())
    } else {
        Recorded::default()
    };
    assert!(
        recorded.sample.is_some() || recorded.shown.is_some(),
        "no official sample: run docs/phase-4/upgrade-parity.md section 5 and record its outcome"
    );
    recorded
}

/// The chances `content.upgrade_rate` holds now for +1 to +6, and whether each is `observed`.
async fn stored() -> Vec<(i32, bool)> {
    let db = TestDb::pooled().await;
    let rows: Vec<(i32, i32, String)> = sqlx::query_as(
        "SELECT item_grade, rate_basis_points, row_status FROM content.upgrade_rate \
         WHERE item_type = $1 AND item_class = $2 AND required_item_id = $3 \
         AND item_sub_grade = 0 AND item_grade BETWEEN 1 AND $4 ORDER BY item_grade",
    )
    .bind(ARMOUR)
    .bind(CLASS)
    .bind(SCROLL)
    .bind(TESTED_GRADE)
    .fetch_all(db.pool())
    .await
    .unwrap();
    assert_eq!(
        rows.iter().map(|row| row.0).collect::<Vec<_>>(),
        (1..=TESTED_GRADE).collect::<Vec<_>>()
    );
    rows.into_iter()
        .map(|(_, rate, status)| (rate, status == "observed"))
        .collect()
}

/// §8 path A 4: the production roll gives the same chances, counted over the 10,001 rolls.
fn the_roll_gives(rates: &[(i32, bool)]) {
    for (rate, _) in rates {
        let chance = Chance::of(
            UpgradeRate {
                base: *rate,
                booster: 0,
            },
            &Bonuses::default(),
        );
        let good = (0..=CERTAIN).filter(|roll| chance.succeeds(*roll)).count();
        assert_eq!(good, usize::try_from(*rate).unwrap() + 1);
    }
}

/// §8 path A. Waits for the sample of the protocol's section 5, steps 5 to 7.
#[tokio::test]
async fn upgrade_parity_accepts_the_chances_of_the_table() {
    let rates = stored().await;
    the_roll_gives(&rates);
    let recorded = outcome();
    let Some(sample) = recorded.sample else {
        // Path B was taken (the window showed the chances): its own test judges it.
        assert!(recorded.shown.is_some());
        return;
    };
    let values: Vec<i32> = rates.iter().map(|row| row.0).collect();
    sample.judge(&values).unwrap();
}

/// §8 path B. Waits for the reading of the protocol's section 5, step 2.
#[tokio::test]
async fn upgrade_parity_equals_the_shown_chances() {
    let rates = stored().await;
    the_roll_gives(&rates);
    let recorded = outcome();
    let Some(shown) = recorded.shown else {
        // Path A was taken: its own test judges it.
        assert!(recorded.sample.is_some());
        return;
    };
    judge_shown(&shown, &rates).unwrap();
}
