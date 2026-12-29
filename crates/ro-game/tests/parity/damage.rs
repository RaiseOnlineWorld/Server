//! P-DMG (§8.3) and P-HIT (§8.4): the damage the observation priest deals and takes, in the
//! groups `support/recorded.rs` names (the unbuffed P-DMG group by the controller's ruling, §8.2
//! note). Acceptance only (`parity` category): both wait for their registered samples.

use ro_content::{Content, PlayerClass};
use ro_game::combat::CombatFields;
use ro_game::random_stream::FRandomStream;
use ro_game::regen::{self, RegenInputs, RegenSettings};
use ro_game::unit::Unit;
use ro_pcap::{Fixture, assert_non_vacuous};

use crate::dealt::{check_bookkeeping, check_mp_cost};
use crate::model::{self, KindNeeds, Lcg};
use crate::ports::{self, Kind};
use crate::profiles::{self, MOUNTAIN_HARPIE};
use crate::recorded::{self, DEALT, TAKEN, WAITS_FOR_SESSION_A};
use crate::registered::{ALPHA, DAMAGE_BINS, DAMAGE_FITTED, N1, N2, N3, TAKEN_BINS, TAKEN_FITTED};
use crate::samples::{self, Hit};
use crate::stats;

/// The resistances' index of poison (`m_sFireR` order; `Earthshaker`'s `PoisonDamage`).
const POISON: usize = 5;
/// The search box of Θ: defences 0 … 2000, resistances 0 … 5000; Θ must stay inside (`model::theta`).
const DEFENCE_BOUND: i32 = 2000;
/// See [`DEFENCE_BOUND`].
const RESISTANCE_BOUND: i32 = 5000;
/// The search box of P-HIT's attack term: 1 … 20000.
const ATTACK_BOUND: i32 = 20_000;

/// What one kind's hits need of the model's range.
fn needs(hits: &[Hit]) -> KindNeeds {
    let alive: Vec<i64> = hits
        .iter()
        .filter(|h| !h.is_lethal())
        .map(|h| h.value)
        .collect();
    KindNeeds {
        least: *alive.iter().min().expect("a landed non-lethal hit"),
        largest: *alive.iter().max().expect("a landed non-lethal hit"),
        lethal: hits.iter().filter(|h| h.is_lethal()).map(|h| h.value).max(),
    }
}

/// M1 with the defence `d` and the poison resistance `r`.
fn m1_at(content: &Content, d: i32, r: i32) -> CombatFields {
    let mut t = profiles::monster(content, MOUNTAIN_HARPIE);
    t.total_ac = d;
    t.resistances[POISON] = r;
    t
}

/// §8.3: check 1 (the profile, the MP cost, the HP bookkeeping), check 2 (Θ not empty, R and S1 sharing it,
/// the stored row inside it), check 3 (Pearson X² of the first N1 R and N2 S1 hits in k = 13 runs per
/// kind at the stored θ, 13 − 1 − 2 = 10 degrees of freedom, p ≥ 0.01).
///
/// The stored row is K267's (defence 377, poison resistance 147): the middle of Θ over all six
/// recorded groups on Mountain Harpie (`npc_spawn_real::the_middle_of_m1_theta_is_the_stored_row`),
/// which replaced K161's middle of this group alone (343, 233). This group's Θ holds the six groups'
/// Θ, so check 2 asks that it holds the stored row, not that its own middle is the row (P9-149).
///
/// Waits for N1 = 100 R and N2 = 30 S1 hits of the tested group (2026-12-12: 3 and 26): protocol
/// `#a2`/`#a3` with the level-82 priest on Mountain Harpie, no buff.
#[tokio::test]
async fn p_dmg_damage_dealt_passes_the_registered_test() {
    let content = profiles::content().await;
    let settings = profiles::settings(&content);
    let lcg = Lcg::read();
    let (_, a) = profiles::p82(&content);
    let fx = samples::fixture(DEALT.0, DEALT.1, WAITS_FOR_SESSION_A);
    let (r_hits, s_hits) = recorded::dealt(&fx);
    let mut all = r_hits.clone();
    all.extend(s_hits.iter().cloned());
    let book = check_bookkeeping(&content, &all);
    let casts = check_mp_cost(&content, &fx);
    assert_eq!(
        casts,
        s_hits.len(),
        "every cast of the group has its MP records"
    );
    // Check 2: Θ over (defence, poison resistance), every hit of the group, lethal ones as bounds.
    let needs = [needs(&r_hits), needs(&s_hits)];
    let theta = model::theta(0..=DEFENCE_BOUND, RESISTANCE_BOUND, &needs, |d, r| {
        let t = m1_at(&content, d, r);
        vec![
            ports::damage_range(&lcg, &content, &settings, Kind::Basic, &a, &t),
            ports::damage_range(&lcg, &content, &settings, Kind::SuperiorImpact, &a, &t),
        ]
    });
    let stored = profiles::monster(&content, MOUNTAIN_HARPIE);
    let stored_theta = (stored.total_ac, stored.resistances[POISON]);
    let middle = model::middle_of(&theta).expect("check 2: Θ is not empty");
    let defences = (theta.first().map(|p| p.0), theta.last().map(|p| p.0));
    println!(
        "P-DMG: R {} hits, S1 {} hits, MP costs {casts}, bookkeeping {book}; Θ {} pairs, defences {defences:?}, middle {middle:?}, stored ({}, {})",
        r_hits.len(),
        s_hits.len(),
        theta.len(),
        stored.total_ac,
        stored.resistances[POISON]
    );
    assert!(
        theta.contains(&stored_theta),
        "check 2: the stored θ {stored_theta:?} (K267) is inside this group's Θ"
    );
    let t = m1_at(&content, stored_theta.0, stored_theta.1);
    for kind in [Kind::Basic, Kind::SuperiorImpact] {
        let miss = ports::miss_share(&lcg, &content, &settings, kind, &a, &t);
        println!("P-DMG {kind:?}: the model's miss share {miss:.4} (§8.2: reported)");
    }
    let alive = |v: &[Hit], n: usize| -> Vec<i64> {
        v.iter()
            .filter(|h| !h.is_lethal())
            .take(n)
            .map(|h| h.value)
            .collect()
    };
    let (r, s) = (alive(&r_hits, N1), alive(&s_hits, N2));
    assert_non_vacuous(fx.records.len(), &fx);
    assert!(
        r.len() >= N1 && s.len() >= N2,
        "vacuum (§8.3): {} R hits < N1 = {N1} or {} S1 hits < N2 = {N2}",
        r.len(),
        s.len()
    );
    // Check 3.
    let mut observed = vec![0.0; DAMAGE_BINS];
    let mut expected = vec![0.0; DAMAGE_BINS];
    for (kind, values) in [(Kind::Basic, &r), (Kind::SuperiorImpact, &s)] {
        let pmf = ports::damage_pmf(&lcg, &content, &settings, kind, &a, &t);
        let starts = stats::equal_probability_runs(&pmf.probs, DAMAGE_BINS).expect("13 values");
        let probs = stats::run_probabilities(&pmf.probs, &starts);
        for (e, p) in expected.iter_mut().zip(&probs) {
            *e += p * values.len() as f64;
        }
        for v in values.iter() {
            let i = pmf.index_of(*v).expect("check 2 holds every hit");
            observed[stats::run_of(&starts, i)] += 1.0;
        }
    }
    let test = stats::ordered_test(&observed, &expected, DAMAGE_FITTED);
    println!("P-DMG check 3: {test:?}");
    assert!(test.p >= ALPHA, "P-DMG fails: p = {} < {ALPHA}", test.p);
}

/// §8.4's HP bookkeeping of the priest: within a fight, each HP record follows the one before by
/// its own change (a loss to 0 at the least; a heal at most by its amount, the maximum cutting it),
/// and the port gives a standing priest no HP regeneration between them (`HPTimeChange` standing:
/// HP 0 without `OturmadanDoldur`, `fpl` §4).
fn check_priest_bookkeeping(content: &Content, priest: &Unit, fx: &Fixture) -> usize {
    let settings = RegenSettings::new(&content.mechanics, false);
    let mut unit = priest.clone();
    unit.health = 1;
    let inputs = RegenInputs::standing(
        u8::try_from(profiles::P82.level).unwrap(),
        PlayerClass::Paladin,
    );
    let tick = regen::tick(
        &unit,
        &inputs,
        &mut FRandomStream::with_seed(1),
        0,
        &settings,
    )
    .unwrap()
    .expect("a living priest ticks");
    assert_eq!(tick.hp, 0, "the port regenerates no HP standing");
    let records = recorded::priest_hp(fx);
    let mut compared = 0;
    for pair in records.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        if a.kill != b.kill {
            continue;
        }
        if b.change < 0 {
            assert_eq!(
                b.hp_after,
                (a.hp_after + b.change).max(0),
                "frame {}",
                b.frame
            );
        } else {
            assert!(
                (a.hp_after..=a.hp_after + b.change).contains(&b.hp_after),
                "frame {}: a heal of {} from {} gives {}",
                b.frame,
                b.change,
                a.hp_after,
                b.hp_after
            );
        }
        compared += 1;
    }
    assert!(
        compared > 0,
        "vacuum (§8.4): no two HP records of the priest in a fight"
    );
    compared
}

/// §8.4: as P-DMG with M1's hits on the priest: the deterministic checks (the priest's defence under
/// `Shelter` from the production buff path and the recalc equals the recorded 0x13/0x02, 641; the
/// HP bookkeeping), then no client body (HDKO F7, `guessed`), M1's attack term fitted (the stored
/// row inside the fitting terms), k = 6 runs, 6 − 1 − 1 = 4 degrees of freedom. The stored term is no
/// longer Task 35's middle (1806): content migration 9001 (K238) solved it again from the recorded
/// hits (1812), so check 2 asks that it lies among the fitting terms (P9-149).
///
/// Waits for the 118 hits taken of the tested group (2026-12-12, defence 641) as a session-A
/// fixture: their attribution to M1 needs the montage record (s2c 0x26), which `ro-pcap
/// convert-combat` has no rule for.
#[tokio::test]
async fn p_hit_damage_taken_passes_the_registered_test() {
    let content = profiles::content().await;
    let settings = profiles::settings(&content);
    let lcg = Lcg::read();
    // Check 1: the defence (asserted inside against the recorded 641) and the bookkeeping.
    let (priest, p) = profiles::p82_shelter(&content);
    let fx = samples::fixture(TAKEN.0, TAKEN.1, WAITS_FOR_SESSION_A);
    let book = check_priest_bookkeeping(&content, &priest.unit, &fx);
    println!(
        "P-HIT: priest defence {} (recorded 641), bookkeeping {book}",
        p.total_ac
    );
    let hits = recorded::taken(&fx);
    let (least, largest) = (
        *hits.iter().min().expect("a hit taken"),
        *hits.iter().max().expect("a hit taken"),
    );
    // Check 2: the attack terms whose landed range holds every hit. Both ends of the range grow
    // with the attack term, so the set is an interval: "max reaches" holds from some term on,
    // "min covers" up to some term; two binary searches in 1 … ATTACK_BOUND, both ends checked.
    let range_at = |attack: i32| {
        let mut m = profiles::monster(&content, MOUNTAIN_HARPIE);
        m.total_hit = attack;
        ports::monster_hit_range(&lcg, &settings, &m, &p)
    };
    let reaches = |attack: i32| range_at(attack).1 >= largest;
    let covers = |attack: i32| range_at(attack).0 <= least;
    assert!(
        reaches(ATTACK_BOUND) && !reaches(1),
        "the box holds the reaching terms"
    );
    let (mut low, mut high) = (1, ATTACK_BOUND);
    while high - low > 1 {
        let mid = low + (high - low) / 2;
        if reaches(mid) { high = mid } else { low = mid }
    }
    let first = high;
    let (mut low, mut high) = (1, ATTACK_BOUND);
    assert!(
        covers(1) && !covers(ATTACK_BOUND),
        "the box holds the covering terms"
    );
    while high - low > 1 {
        let mid = low + (high - low) / 2;
        if covers(mid) { low = mid } else { high = mid }
    }
    let last = low;
    assert!(
        first <= last,
        "check 2: the fitted set is not empty ({first} > {last})"
    );
    let middle = first + (last - first) / 2;
    let stored = profiles::monster(&content, MOUNTAIN_HARPIE).total_hit;
    println!(
        "P-HIT: {} hits, attack terms {first} … {last}, middle {middle}, stored {stored}",
        hits.len()
    );
    assert!(
        (first..=last).contains(&stored),
        "check 2: the stored attack term {stored} lies among the fitting terms {first} … {last}"
    );
    assert_non_vacuous(fx.records.len(), &fx);
    assert!(
        hits.len() >= N3,
        "vacuum (§8.4): {} hits taken < N3 = {N3}",
        hits.len()
    );
    let mut m = profiles::monster(&content, MOUNTAIN_HARPIE);
    m.total_hit = stored;
    let pmf = ports::monster_hit_pmf(&lcg, &settings, &m, &p);
    let starts = stats::equal_probability_runs(&pmf.probs, TAKEN_BINS).expect("6 values");
    let probs = stats::run_probabilities(&pmf.probs, &starts);
    let first: Vec<i64> = hits.iter().take(N3).copied().collect();
    let expected: Vec<f64> = probs.iter().map(|p| p * first.len() as f64).collect();
    let mut observed = vec![0.0; TAKEN_BINS];
    for v in &first {
        observed[stats::run_of(&starts, pmf.index_of(*v).expect("check 2 holds every hit"))] += 1.0;
    }
    let test = stats::ordered_test(&observed, &expected, TAKEN_FITTED);
    println!("P-HIT check 3: {test:?}");
    assert!(test.p >= ALPHA, "P-HIT fails: p = {} < {ALPHA}", test.p);
}
