//! P-DROP (§8.7, amended by K167) and P-GOLD (§8.8): the drop sample of session C (K2 = 300
//! complete kills of M2, Mountain Harpie by addendum A-5 and Task 12a), read from Task 12b's
//! fixture. Acceptance only (`parity` category): both wait for the drop sample.

use ro_content::{Content, DropLevelLimit, Nation};
use ro_game::loot::LootSettings;
use ro_game::loot::group::LooterTraits;
use ro_game::loot::roll::{DropLooter, DropNpc};
use ro_util::ZoneId;

use crate::drop::{self, Cell};
use crate::model::Lcg;
use crate::ports;
use crate::profiles::{self, MOUNTAIN_HARPIE, P82};
use crate::recorded;
use crate::registered::{ALPHA, B, GOLD_FITTED, GOLD_MAX_BINS, GOLD_PER_BIN, HELD_OUT, K2, SEED_B};
use crate::samples::{self, DropKill};
use crate::stats;

/// M2's zone (Haddar Lighlands 1, `official-session-mining.md` §0).
const HADDAR: ZoneId = ZoneId(3000);
/// `CurrentRomType` of no room (`None`, 5): a field monster (`loot::roll`, gate 3).
const ROOM_TYPE_NONE: u8 = 5;
/// P82's gear score (offline §1.1, mining §1), which the group lottery's conditions read.
const P82_GEAR_SCORE: u32 = 1989;
/// The search box of `money` for check 2.
const MONEY_BOUND: i32 = 100_000;

/// M2 from its stored row, and the looter of the drop sample (the level-82 priest, no premium, no
/// party: Phase 3's neutral inputs, protocol addendum A-5).
fn drop_inputs(content: &Content) -> (DropNpc<'static>, DropLooter<'static>) {
    let row = profiles::stored_row(content, MOUNTAIN_HARPIE);
    let npc = DropNpc {
        npc: MOUNTAIN_HARPIE,
        level: u8::try_from(row.level.map_or(0, |l| l.value)).unwrap(),
        money: row.money_amount().unwrap_or(0),
        maximum_gold_drop_level: row
            .maximum_gold_drop_level
            .map_or(DropLevelLimit::Unlimited, |l| l.value),
        premium_limit: &[],
        room_type: ROOM_TYPE_NONE,
    };
    let looter = DropLooter {
        traits: LooterTraits {
            level: u8::try_from(P82.level).unwrap(),
            zone: HADDAR,
            nation: Nation::Karus,
            gear_score: P82_GEAR_SCORE,
            action_points: 0,
            party_size: 0,
        },
        premium: None,
        party: &[],
        increase_drop_rate: 0,
        rune_drop_bonus: 0,
        counter_gate_flag: 0,
        counter_gate_value: 0,
    };
    (npc, looter)
}

/// The cells of a recorded kill.
fn cells(kill: &DropKill) -> Vec<Cell> {
    drop::cells_of(&kill.items, kill.gold.is_some_and(|g| g > 0))
}

/// §8.7 as amended by K167: X² of the held-out half against the expected counts computed exactly
/// from the generator's structure with the approved chances (Task 36's stored table), the cells
/// with E < 5 pooled into "rare"; p by B = 10,000 replicates of seed B, each drawing its own
/// 150 + 150 kills from our server's generator, refitting its chances from its fit half with Task
/// 36's mapping (half up, K167) and recomputing E the same exact way; p ≥ 0.01.
///
/// Seed B drives SplitMix64 (`drop::SplitMix64`, review m-5), which seeds every replicate's monster
/// and looter streams. Before the statistic, the approved table must be Task 36's mapping of the
/// real fit half (K169 (1): the stored table and the replicates' refit share one mapping).
///
/// Waits for the drop sample (session C, K2 = 300 complete kills of Mountain Harpie, Task
/// 12a/12b) and M2's drop table with Task 36's approved chances in this binary's content.
#[tokio::test]
async fn p_drop_held_out_half_passes_the_simulated_test() {
    let content = profiles::content().await;
    let kills = samples::drop_sample();
    let test_half = recorded::held_out(&kills);
    assert!(
        test_half.len() >= HELD_OUT,
        "vacuum (§8.7): {} held-out kills < {HELD_OUT}",
        test_half.len()
    );
    let settings = LootSettings::from_mechanics(&content.mechanics);
    let (npc, looter) = drop_inputs(&content);
    let gold = if npc.money > 0 {
        let pmf = ports::gold_pmf(&Lcg::read(), &content, npc.money);
        pmf.values
            .iter()
            .zip(&pmf.probs)
            .filter(|(g, _)| **g > 0)
            .map(|(_, p)| p)
            .sum()
    } else {
        0.0
    };
    let approved = drop::model_of(
        &npc,
        &looter,
        &content.drops,
        &content.drop_limits,
        &settings,
        gold,
    );
    assert!(
        !approved.slots.is_empty(),
        "M2 ({}) has no drop table with chances in the content (Task 36's approved table)",
        MOUNTAIN_HARPIE.0
    );
    let fit: Vec<Vec<Cell>> = recorded::fit_half(&kills)
        .iter()
        .map(|k| cells(k))
        .collect();
    assert_eq!(fit.len(), HELD_OUT, "the fit half (§8.7)");
    assert_eq!(
        drop::refit(&approved, &fit, &looter.traits).slots,
        approved.slots,
        "the stored table is Task 36's mapping of the real fit half (K167, K169 (1))"
    );
    let held: Vec<Vec<Cell>> = test_half.iter().map(|k| cells(k)).collect();
    let mut rng = drop::SplitMix64::new(SEED_B);
    let test = drop::simulated_test(
        &content, &npc, &looter, &settings, &approved, &held, HELD_OUT, B, &mut rng,
    );
    println!(
        "P-DROP: {} held-out kills, X² {}, p {} over {} replicates",
        held.len(),
        test.x2,
        test.p,
        test.replicates
    );
    assert_eq!(test.replicates, B, "B replicates (§8.1)");
    assert_eq!(2 * HELD_OUT, K2, "each replicate draws 150 + 150 kills");
    assert!(test.p >= ALPHA, "P-DROP fails: p = {} < {ALPHA}", test.p);
}

/// The gold amounts of the drop sample's kills that gave gold (§8.8: every complete K2 kill).
fn gold_amounts(kills: &[DropKill]) -> Vec<i64> {
    kills
        .iter()
        .filter_map(|k| k.gold)
        .filter(|g| *g > 0)
        .collect()
}

/// §8.8: check 2 (the `money` values under which every amount lies in our range are not empty;
/// the stored `money` is their middle, the lower one of an even count: "as P-DMG", K169 (3), which
/// voids the plan's "fitted from the first half" for `money`) and Pearson X² in
/// k = min(20, ⌊n_gold / 10⌋) equal-probability bins of the gold model at the stored `money`,
/// k − 1 − 1 degrees of freedom, p ≥ 0.01.
///
/// Waits for the drop sample (session C, K2 = 300 complete kills of Mountain Harpie, Task
/// 12a/12b) and M2's `money` fitted from all its gold amounts (Task 36, K169 (3)).
#[tokio::test]
async fn p_gold_amounts_pass_the_registered_test() {
    let content = profiles::content().await;
    let lcg = Lcg::read();
    let kills = samples::drop_sample();
    assert!(
        kills.len() >= K2,
        "vacuum (§8.8): {} kills < K2 = {K2}",
        kills.len()
    );
    let amounts = gold_amounts(&kills);
    let (least, largest) = (
        *amounts.iter().min().expect("a gold amount"),
        *amounts.iter().max().expect("a gold amount"),
    );
    // Check 2: both ends of the range grow with money; the fitting money values are an interval.
    let range = |money: i32| {
        let pmf = ports::gold_pmf(&lcg, &content, money);
        (pmf.min(), pmf.max())
    };
    let reaches = |money: i32| range(money).1 >= largest;
    let covers = |money: i32| range(money).0 <= least;
    assert!(
        reaches(MONEY_BOUND) && !reaches(1),
        "the box holds the reaching money values"
    );
    assert!(
        covers(1) && !covers(MONEY_BOUND),
        "the box holds the covering money values"
    );
    let (mut low, mut high) = (1, MONEY_BOUND);
    while high - low > 1 {
        let mid = low + (high - low) / 2;
        if reaches(mid) {
            high = mid;
        } else {
            low = mid;
        }
    }
    let first = high;
    let (mut low, mut high) = (1, MONEY_BOUND);
    while high - low > 1 {
        let mid = low + (high - low) / 2;
        if covers(mid) {
            low = mid;
        } else {
            high = mid;
        }
    }
    let last = low;
    assert!(first <= last, "check 2: no money value holds every amount");
    let middle = first + (last - first) / 2;
    let money = profiles::stored_row(&content, MOUNTAIN_HARPIE)
        .money_amount()
        .expect("M2's stored money");
    println!(
        "P-GOLD: {} amounts, money {first} … {last}, middle {middle}, stored {money}",
        amounts.len()
    );
    assert_eq!(money, middle, "the stored money is the middle (K169 (3))");
    let pmf = ports::gold_pmf(&lcg, &content, money);
    let k = GOLD_MAX_BINS.min(amounts.len() / GOLD_PER_BIN);
    let starts = stats::equal_probability_runs(&pmf.probs, k).expect("k values");
    let probs = stats::run_probabilities(&pmf.probs, &starts);
    let expected: Vec<f64> = probs.iter().map(|p| p * amounts.len() as f64).collect();
    let mut observed = vec![0.0; k];
    for g in &amounts {
        let i = pmf.index_of(*g).expect("check 2 holds every amount");
        observed[stats::run_of(&starts, i)] += 1.0;
    }
    let test = stats::ordered_test(&observed, &expected, GOLD_FITTED);
    println!("P-GOLD: {test:?}");
    assert!(test.p >= ALPHA, "P-GOLD fails: p = {} < {ALPHA}", test.p);
}
