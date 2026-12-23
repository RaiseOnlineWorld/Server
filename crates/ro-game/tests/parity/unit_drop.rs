//! P-DROP's model of K167 (`support/drop.rs`): Task 36's mapping on hand-computed cases, the exact
//! expected counts against the production generator (a fixed seed and the simulation's own
//! pre-registered sampling bound), the 12-entry cap, the refit and the pooled statistic.

use std::collections::BTreeMap;

use ro_content::test_support::ContentBuilder;
use ro_content::{
    Content, DropGroupId, DropLevelLimit, DropMember, DropRate, DropReward, DropSlotDef,
    Expiration, MonsterGroupMember, Nation, RuneLayout,
};
use ro_game::loot::LootSettings;
use ro_game::loot::group::LooterTraits;
use ro_game::loot::roll::{DropLooter, DropNpc};
use ro_util::{ItemId, NpcId, ZoneId};

use crate::drop::{self, Cell, DropModel, Outcome, SlotModel};
use crate::model::FRACTIONS;

/// The monster of the small tables (its own drop table number, K143).
const MONSTER: NpcId = NpcId(40_021);
/// The direct items of the small table.
const A: i32 = 380_001_000;
/// See [`A`].
const B: i32 = 380_002_000;
/// The members of its group.
const X: i32 = 380_003_000;
/// See [`X`].
const Y: i32 = 380_004_000;
/// The group of the small table.
const GROUP: DropGroupId = DropGroupId(77_001);
/// Kills of the simulation: the bound below is about 1 % of a share of 0.3 at this size.
const S: usize = 50_000;
/// The simulation's pre-registered bound: every cell's count lies within 5 standard deviations of
/// its exact expectation (a binomial count; a false alarm has a chance below 10⁻⁶ per cell).
const SIGMAS: f64 = 5.0;
/// The simulation's seed (fixed: the test is deterministic).
const SEED: u64 = 20_261_215;

fn slot(reward: DropReward, rate: Option<u16>) -> DropSlotDef {
    DropSlotDef {
        reward,
        rate: rate.map(DropRate),
        rune_layout: RuneLayout::None,
    }
}

fn member(n: u16, item: i32, weight: u32) -> MonsterGroupMember {
    MonsterGroupMember::unconditional(
        n,
        DropMember {
            item: ItemId(item),
            amount: 1,
            duration: 0,
            expiration: Expiration::Never,
            weight,
        },
    )
}

/// The small table: A at 3000, the group at 5000 (X 6000 cells, Y 2500, 1500 empty), B at 500 and a
/// slot without a chance.
fn small_content() -> Content {
    with_items(
        crate::common::content_builder(crate::common::dorion()),
        &[A, B, B + 1, X, Y],
    )
    .drop_link(MONSTER, MONSTER.0)
    .drop_slot(MONSTER.0, slot(DropReward::Item(ItemId(A)), Some(3000)))
    .drop_slot(MONSTER.0, slot(DropReward::Group(GROUP), Some(5000)))
    .drop_slot(MONSTER.0, slot(DropReward::Item(ItemId(B)), Some(500)))
    .drop_slot(MONSTER.0, slot(DropReward::Item(ItemId(B + 1)), None))
    .drop_group(GROUP, vec![member(1, X, 6000), member(2, Y, 2500)])
    .build()
    .unwrap()
}

/// `builder` with a plain item row for each of `items` (the content checks every item a drop table
/// names).
fn with_items(builder: ContentBuilder, items: &[i32]) -> ContentBuilder {
    items
        .iter()
        .fold(builder, |b, id| b.item(crate::item_rows::plain_item(*id)))
}

fn npc(money: i32) -> DropNpc<'static> {
    DropNpc {
        npc: MONSTER,
        level: 60,
        money,
        maximum_gold_drop_level: DropLevelLimit::Unlimited,
        premium_limit: &[],
        room_type: 5,
    }
}

fn looter() -> DropLooter<'static> {
    DropLooter {
        traits: LooterTraits {
            level: 82,
            zone: ZoneId(3000),
            nation: Nation::Karus,
            gear_score: 0,
            action_points: 0,
            party_size: 0,
        },
        premium: None,
        party: &[],
        increase_drop_rate: 0,
        rune_drop_bonus: 0,
        counter_gate_flag: 0,
        counter_gate_value: 0,
    }
}

fn model(content: &Content, npc: &DropNpc<'_>, gold: f64) -> DropModel {
    let settings = LootSettings::from_mechanics(&content.mechanics);
    drop::model_of(
        npc,
        &looter(),
        &content.drops,
        &content.drop_limits,
        &settings,
        gold,
    )
}

/// Review m-5: seed B's generator is the published SplitMix64, fixed in the test support (the
/// reference `splitmix64.c` gives 0xE220A8397B1DCDAF, 0x6E789E6AA1B965F4, 0x06C45D188009454F from
/// seed 0); a `rand` release cannot change it.
#[test]
fn seed_b_generator_is_the_reference_splitmix64() {
    let mut g = drop::SplitMix64::new(0);
    assert_eq!(
        [g.next_u64(), g.next_u64(), g.next_u64()],
        [
            0xE220_A839_7B1D_CDAF,
            0x6E78_9E6A_A1B9_65F4,
            0x06C4_5D18_8009_454F
        ]
    );
    let mut g = drop::SplitMix64::new(1_234_567);
    assert_eq!(
        [g.next_u64(), g.next_u64()],
        [6_457_827_717_110_365_317, 3_203_168_211_198_807_973]
    );
    let mut g = drop::SplitMix64::new(1_234_567);
    assert_eq!(
        g.next_u32(),
        u32::try_from(6_457_827_717_110_365_317_u64 >> 32).unwrap()
    );
}

/// The simulated test is a function of its seed: the replicates run on several threads, each with
/// its own generator seeded in order from seed B's (review m-9), so two runs agree exactly.
#[test]
fn the_simulated_test_is_a_function_of_its_seed() {
    let content = small_content();
    let settings = LootSettings::from_mechanics(&content.mechanics);
    let approved = model(&content, &npc(0), 0.0);
    let run = || {
        let mut rng = drop::SplitMix64::new(SEED);
        let held = drop::server_kills(&content, &npc(0), &looter(), &settings, &mut rng, 30);
        drop::simulated_test(
            &content,
            &npc(0),
            &looter(),
            &settings,
            &approved,
            &held,
            30,
            40,
            &mut rng,
        )
    };
    let (a, b) = (run(), run());
    assert_eq!(a, b);
    assert_eq!(a.replicates, 40);
    assert!(a.x2.is_finite() && (0.0..=1.0).contains(&a.p), "{a:?}");
}

#[test]
fn task_36_mapping_rounds_half_up_and_keeps_zero() {
    // count / kills × 10000: 0 → 0; 66.67 → 67; 133.33 → 133; 200; all → 10000; 3333.33 → 3333;
    // 6666.67 → 6667; exactly 0.5 → 1 (half up).
    assert_eq!(drop::mapped_rate(0, 150), 0);
    assert_eq!(drop::mapped_rate(1, 150), 67);
    assert_eq!(drop::mapped_rate(2, 150), 133);
    assert_eq!(drop::mapped_rate(3, 150), 200);
    assert_eq!(drop::mapped_rate(150, 150), 10_000);
    assert_eq!(drop::mapped_rate(1, 3), 3333);
    assert_eq!(drop::mapped_rate(2, 3), 6667);
    assert_eq!(drop::mapped_rate(1, 20_000), 1);
    assert_eq!(drop::mapped_rate(3, 20_000), 2);
}

#[test]
fn the_model_reads_the_table_through_the_production_lottery() {
    let content = small_content();
    let m = model(&content, &npc(0), 0.0);
    assert!(!m.gold_entry, "money 0 gives no gold entry");
    assert_eq!(
        m.slots,
        vec![
            SlotModel {
                rate: 3000,
                outcome: Outcome::Item(i64::from(A))
            },
            SlotModel {
                rate: 5000,
                outcome: Outcome::Group(vec![(i64::from(X), 6000), (i64::from(Y), 2500)])
            },
            SlotModel {
                rate: 500,
                outcome: Outcome::Item(i64::from(B))
            },
        ]
    );
    // A chance of 3000 fires on the fractions below the boundary of 0.3: within one fraction of it.
    let settings = LootSettings::from_mechanics(&content.mechanics);
    let p = drop::fire_probability(&m, 3000, &settings);
    assert!(
        (p * f64::from(FRACTIONS) - 0.3 * f64::from(FRACTIONS)).abs() <= 1.0,
        "{p}"
    );
    assert_eq!(drop::fire_probability(&m, 10_000, &settings), 1.0);
    assert_eq!(drop::fire_probability(&m, 0, &settings), 0.0);
}

#[test]
fn exact_expectations_match_the_production_generator() {
    let content = small_content();
    let settings = LootSettings::from_mechanics(&content.mechanics);
    let m = model(&content, &npc(0), 0.0);
    let exact = drop::expected_per_kill(&m, &settings);
    let mut rng = drop::SplitMix64::new(SEED);
    let kills = drop::server_kills(&content, &npc(0), &looter(), &settings, &mut rng, S);
    let counts = drop::observed_counts(&kills);
    let n = S as f64;
    let mut compared = 0;
    for (cell, p) in &exact {
        let got = counts.get(cell).copied().unwrap_or(0.0);
        let bound = SIGMAS * (n * p * (1.0 - p)).sqrt();
        println!("{cell:?}: exact {p:.6}, simulated {:.6}", got / n);
        assert!(
            (got - n * p).abs() <= bound,
            "{cell:?}: {got} of {S} kills, exact {} ± {bound}",
            n * p
        );
        compared += 1;
    }
    // Every cell the generator gave is a cell of the model.
    assert!(counts.keys().all(|c| exact.contains_key(c)), "{counts:?}");
    assert_eq!(compared, 6, "A, X, Y, B, gold and nothing");
    // The hand-computed share of "nothing": each fire share is 0.3, 0.5 or 0.05 up to one fraction
    // (2⁻²³) of the roll's draw, so the product lies within three fractions of the hand value.
    let fraction = 1.0 / f64::from(FRACTIONS);
    assert!((exact[&Cell::Nothing] - 0.7 * 0.575 * 0.95).abs() <= 3.0 * fraction);
    assert_eq!(exact[&Cell::Gold], 0.0);
}

#[test]
fn the_twelve_entry_cap_drops_the_last_slot() {
    // Twelve slots that always fire, and a gold entry: the generator keeps 12 entries, so the
    // twelfth item never comes (MAX_DROP_ENTRIES counts the gold entry).
    let items: Vec<i32> = (1..=12).map(|i| 380_100_000 + i * 1000).collect();
    let mut b = with_items(
        crate::common::content_builder(crate::common::dorion()),
        &items,
    )
    .drop_link(MONSTER, MONSTER.0);
    for item in &items {
        b = b.drop_slot(
            MONSTER.0,
            slot(DropReward::Item(ItemId(*item)), Some(10_000)),
        );
    }
    let content = b.build().unwrap();
    let settings = LootSettings::from_mechanics(&content.mechanics);
    let m = model(&content, &npc(1000), 1.0);
    assert!(m.gold_entry);
    let exact = drop::expected_per_kill(&m, &settings);
    for item in &items[..11] {
        assert_eq!(exact[&Cell::Item(i64::from(*item))], 1.0, "{item}");
    }
    assert_eq!(exact[&Cell::Item(i64::from(items[11]))], 0.0);
    assert_eq!((exact[&Cell::Gold], exact[&Cell::Nothing]), (1.0, 0.0));
    let mut rng = drop::SplitMix64::new(SEED);
    for kill in drop::server_kills(&content, &npc(1000), &looter(), &settings, &mut rng, 3) {
        let mut want: Vec<Cell> = items[..11]
            .iter()
            .map(|i| Cell::Item(i64::from(*i)))
            .collect();
        want.push(Cell::Gold);
        assert_eq!(kill, want);
    }
}

#[test]
fn refit_maps_the_fit_half_counts() {
    let content = small_content();
    let m = model(&content, &npc(0), 0.0);
    // 150 kills: A in 30, X in 45, Y in 15, B in none.
    let mut fit: Vec<Vec<Cell>> = vec![Vec::new(); 150];
    for (k, kill) in fit.iter_mut().enumerate() {
        if k < 30 {
            kill.push(Cell::Item(i64::from(A)));
        }
        if k < 45 {
            kill.push(Cell::Item(i64::from(X)));
        } else if k < 60 {
            kill.push(Cell::Item(i64::from(Y)));
        }
    }
    let refit = drop::refit(&m, &fit, &looter().traits);
    assert_eq!(
        refit.slots,
        vec![
            // 30 / 150 → 2000.
            SlotModel {
                rate: 2000,
                outcome: Outcome::Item(i64::from(A))
            },
            // The group gave 60 of 150 → 4000; X 45 of 60 → 7500 cells, Y 15 of 60 → 2500.
            SlotModel {
                rate: 4000,
                outcome: Outcome::Group(vec![(i64::from(X), 7500), (i64::from(Y), 2500)])
            },
            // Never received: 0.
            SlotModel {
                rate: 0,
                outcome: Outcome::Item(i64::from(B))
            },
        ]
    );
}

#[test]
fn rare_cells_pool_and_an_impossible_observation_is_infinite() {
    let e: BTreeMap<Cell, f64> = [
        (Cell::Item(1), 10.0),
        (Cell::Item(2), 2.0),
        (Cell::Item(3), 1.0),
    ]
    .into_iter()
    .collect();
    let o: BTreeMap<Cell, f64> = [
        (Cell::Item(1), 12.0),
        (Cell::Item(3), 4.0),
        (Cell::Item(4), 1.0),
    ]
    .into_iter()
    .collect();
    // Item 1 alone (E 10, O 12); items 2, 3, 4 rare (E 3, O 5): 4/10 + 4/3.
    let x2 = drop::pooled_x2(&o, &e);
    assert!((x2 - (0.4 + 4.0 / 3.0)).abs() < 1e-12, "{x2}");
    let e: BTreeMap<Cell, f64> = [(Cell::Item(1), 10.0)].into_iter().collect();
    let o: BTreeMap<Cell, f64> = [(Cell::Item(1), 10.0), (Cell::Item(9), 1.0)]
        .into_iter()
        .collect();
    assert_eq!(drop::pooled_x2(&o, &e), f64::INFINITY);
}
