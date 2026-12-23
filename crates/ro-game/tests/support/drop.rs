//! P-DROP's model as amended by K167 (`observation-protocol.md` §8.7, note of 2026-12-15): the
//! expected counts E come **exactly from the generator's structure**, not from simulated kills, and
//! Task 36's mapping refits the chances of a replicate.
//!
//! **The structure** (`loot::roll::generate`, `fpl` §5.3; Task 30): the gold entry first (its gates
//! and its amount, production code); then every slot with a chance, one roll each, independent;
//! a slot fires when `slot_roll ≤ chance(rate)` (the production functions: the exact share of the
//! 2²³ fractions of the roll's draw); a direct slot gives its item, a group slot one lottery: a
//! member with the share `cells / 10000` of the cells (`loot::group::fill`, production code; K167's
//! idealised lottery: the generator's shuffle and pick differ from it by about 10⁻⁴ relative), an
//! empty cell nothing; at most 12 entries (`MAX_DROP_ENTRIES`, the gold entry included), which a
//! distribution over the number of entries so far takes into account exactly. A drop cap
//! (`content.item_drop_limit`) depends on server-wide counters and is not part of this model: an
//! item of the model with a cap stops it.
//!
//! **Task 36's mapping (K167, K169 (1)):** a slot's chance is `count / 150 × 10000` rounded to the
//! nearest integer, half up, where `count` is the fit half's kills that received the slot's item; an
//! item never received keeps chance 0. A group slot's chance maps the group's received members
//! together the same way, and its members' cells are their shares of the group's drops × 10000 by
//! the same rounding (K169 (1); Task 36's approval table uses the same mapping), filled by the
//! production rule.

#![allow(dead_code, reason = "each parity test uses its part of the module")]

use std::collections::BTreeMap;

use ro_content::{
    Content, DropMember, DropReward, DropTables, Expiration, ItemDropLimits, MonsterGroupMember,
};
use ro_game::loot::group::{self, LooterTraits};
use ro_game::loot::roll::{self, ChannelDrops, DropContent, DropLooter, DropNpc, LootStreams};
use ro_game::loot::{DropEntry, DropLimitView, GOLD_ITEM, LootSettings, MAX_DROP_ENTRIES};
use ro_game::random_stream::{FRandomStream, UnitStreams};
use ro_util::ItemId;

use crate::model::{FRACTIONS, Lcg};

/// The cells of a lottery and of the rate scale (`fpl` §5.3).
pub const SCALE: u64 = 10_000;

/// A cell of §8.7.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Cell {
    /// An item number received: one occurrence per box entry (a stack once).
    Item(i64),
    /// The kill gave gold.
    Gold,
    /// No box, or an empty box.
    Nothing,
}

/// The cells of one kill from its box: its item numbers and whether it gave gold.
pub fn cells_of(items: &[i64], gold: bool) -> Vec<Cell> {
    let mut out: Vec<Cell> = items.iter().map(|i| Cell::Item(*i)).collect();
    if gold {
        out.push(Cell::Gold);
    }
    if out.is_empty() {
        out.push(Cell::Nothing);
    }
    out
}

/// The cells of a kill from the generator's entries.
pub fn cells_of_entries(entries: &[DropEntry]) -> Vec<Cell> {
    let gold = entries.iter().any(|e| e.item == GOLD_ITEM && e.count > 0);
    let items: Vec<i64> = entries
        .iter()
        .filter(|e| e.item != GOLD_ITEM)
        .map(|e| i64::from(e.item.0))
        .collect();
    cells_of(&items, gold)
}

/// What a slot gives when it fires.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Its item.
    Item(i64),
    /// One lottery: each member's item with its cells (of 10,000; the rest give nothing).
    Group(Vec<(i64, u64)>),
}

/// One slot of the model: its table chance and what it gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotModel {
    /// The table chance (`sPercent`, 1 … 10000).
    pub rate: u16,
    /// What it gives.
    pub outcome: Outcome,
}

/// The drop model of a monster for a looter.
#[derive(Debug, Clone, PartialEq)]
pub struct DropModel {
    /// The slots with a chance, in table order.
    pub slots: Vec<SlotModel>,
    /// The gold entry is pushed (its gates pass).
    pub gold_entry: bool,
    /// The share of kills whose gold entry is above 0.
    pub gold_received: f64,
    /// The looter's drop percent and bonuses the chances add (`roll::chance`).
    pub drop_pct: u16,
    /// `m_IncreaseDropRateItem`.
    pub increase_drop_rate: i32,
    /// The rune drop bonus.
    pub rune_drop_bonus: i32,
}

/// The members of `group` that take part for `looter` with their cells (production fill).
fn lottery(members: &[MonsterGroupMember], looter: &LooterTraits) -> Vec<(i64, u64)> {
    group::fill(members, looter)
        .filter_map(|(i, cells)| {
            let item = members.get(i)?.member.item;
            (item.0 > 0).then_some((i64::from(item.0), u64::try_from(cells).unwrap_or(0)))
        })
        .collect()
}

/// The model of `npc`'s table in `tables` for `looter`; `gold_received` is the share of kills whose
/// gold entry is above 0 (P-GOLD's model, `ports::gold_pmf`). Every item of the model must have no
/// drop cap in `limits`.
pub fn model_of(
    npc: &DropNpc<'_>,
    looter: &DropLooter<'_>,
    tables: &DropTables,
    limits: &ItemDropLimits,
    settings: &LootSettings,
    gold_received_if_entry: f64,
) -> DropModel {
    let mut slots = Vec::new();
    // The generator's switches: no item part when every drop or the items are stopped.
    let items_on = !settings.stops_all() && !settings.stops_items();
    if let Some(table) = tables.table_for(npc.npc).filter(|_| items_on) {
        for slot in &table.slots {
            let Some(rate) = slot.rate.filter(|r| r.0 > 0) else {
                continue;
            };
            let outcome = match slot.reward {
                DropReward::Item(item) => Outcome::Item(i64::from(item.0)),
                DropReward::Group(id) => Outcome::Group(
                    tables
                        .group(id)
                        .map_or_else(Vec::new, |m| lottery(m, &looter.traits)),
                ),
            };
            let items: Vec<i64> = match &outcome {
                Outcome::Item(i) => vec![*i],
                Outcome::Group(m) => m.iter().map(|(i, _)| *i).collect(),
            };
            for item in items {
                let id = ItemId(i32::try_from(item).expect("an item number"));
                assert!(
                    limits.get(id).is_none(),
                    "item {item} has a drop cap: the analytic model of K167 does not hold it"
                );
            }
            slots.push(SlotModel {
                rate: rate.0,
                outcome,
            });
        }
    }
    let gold_entry = gold_gate(npc, looter, limits, settings);
    DropModel {
        slots,
        gold_entry,
        gold_received: if gold_entry {
            gold_received_if_entry
        } else {
            0.0
        },
        drop_pct: looter.premium.map_or(0, |p| p.drop_percent),
        increase_drop_rate: looter.increase_drop_rate,
        rune_drop_bonus: looter.rune_drop_bonus,
    }
}

/// Whether the generator pushes a gold entry for `npc` and `looter` (its gates, production code: the
/// generator with no drop table).
fn gold_gate(
    npc: &DropNpc<'_>,
    looter: &DropLooter<'_>,
    limits: &ItemDropLimits,
    settings: &LootSettings,
) -> bool {
    let empty = DropTables::default();
    let mut streams = UnitStreams::seeded(1);
    let mut looter_a = FRandomStream::with_seed(1);
    let mut loot = LootStreams {
        npc: &mut streams,
        looter_a: &mut looter_a,
        reseed: 1,
    };
    roll::generate(
        npc,
        looter,
        DropContent {
            tables: &empty,
            limits,
        },
        &mut DropLimitView::default(),
        &mut loot,
        settings,
        ChannelDrops::default(),
        0,
    )
    .is_ok_and(|entries| entries.iter().any(|e| e.item == GOLD_ITEM))
}

/// The probability that a slot of table chance `rate` fires: the share of the roll draw's fractions
/// whose `slot_roll` is at most the chance with the looter's bonuses (`roll::chance`; both
/// production functions; `slot_roll` does not decrease with the fraction).
pub fn fire_probability(model: &DropModel, rate: u16, settings: &LootSettings) -> f64 {
    let chance = roll::chance(
        rate,
        model.drop_pct,
        model.increase_drop_rate,
        model.rune_drop_bonus,
        settings,
    );
    let fires = |j: u32| i64::from(roll::slot_roll(Lcg::state_of(j, 0))) <= chance;
    if !fires(0) {
        return 0.0;
    }
    if fires(FRACTIONS - 1) {
        return 1.0;
    }
    let (mut low, mut high) = (0u32, FRACTIONS - 1);
    while high - low > 1 {
        let mid = low + (high - low) / 2;
        if fires(mid) {
            low = mid;
        } else {
            high = mid;
        }
    }
    f64::from(high) / f64::from(FRACTIONS)
}

/// The expected occurrences per kill of every cell (K167): the gold cell, each item over the slots
/// with the 12-entry cap, and "nothing".
pub fn expected_per_kill(model: &DropModel, settings: &LootSettings) -> BTreeMap<Cell, f64> {
    let mut out: BTreeMap<Cell, f64> = BTreeMap::new();
    // entries[n]: the probability of n entries so far (the gold entry first).
    let mut entries = vec![0.0; MAX_DROP_ENTRIES + 1];
    entries[usize::from(model.gold_entry)] = 1.0;
    let mut none_pushed = 1.0;
    for slot in &model.slots {
        let fire = fire_probability(model, slot.rate, settings);
        let gives: Vec<(i64, f64)> = match &slot.outcome {
            Outcome::Item(i) => vec![(*i, 1.0)],
            Outcome::Group(members) => members
                .iter()
                .map(|(i, cells)| (*i, *cells as f64 / SCALE as f64))
                .collect(),
        };
        let yields: f64 = fire * gives.iter().map(|(_, p)| p).sum::<f64>();
        let room: f64 = entries[..MAX_DROP_ENTRIES].iter().sum();
        for (item, p) in gives {
            *out.entry(Cell::Item(item)).or_default() += fire * p * room;
        }
        let mut next = vec![0.0; MAX_DROP_ENTRIES + 1];
        for (n, q) in entries.iter().enumerate() {
            if n < MAX_DROP_ENTRIES {
                next[n] += q * (1.0 - yields);
                next[n + 1] += q * yields;
            } else {
                next[n] += q;
            }
        }
        entries = next;
        none_pushed *= 1.0 - yields;
    }
    out.insert(Cell::Gold, model.gold_received);
    out.insert(Cell::Nothing, (1.0 - model.gold_received) * none_pushed);
    out
}

/// The expected counts of `kills` kills.
pub fn expected_counts(
    model: &DropModel,
    settings: &LootSettings,
    kills: usize,
) -> BTreeMap<Cell, f64> {
    expected_per_kill(model, settings)
        .into_iter()
        .map(|(c, p)| (c, p * kills as f64))
        .collect()
}

/// Task 36's mapping (K167): `count / kills × 10000` rounded to the nearest integer, half up (an
/// exact integer computation); 0 for an item never received.
pub fn mapped_rate(count: u64, kills: u64) -> u16 {
    assert!(kills > 0 && count <= kills, "a count of the fit half");
    let rounded = (2 * count * SCALE + kills) / (2 * kills);
    u16::try_from(rounded).expect("at most 10000")
}

/// The share `part / whole × 10000` rounded half up (a group member's cells).
fn mapped_cells(part: u64, whole: u64) -> u64 {
    (2 * part * SCALE + whole) / (2 * whole)
}

/// The model refitted from a fit half (Task 36's mapping, K167): every slot keeps its place and
/// what it gives; its chance and a group's cells come from the fit half's counts. An item must sit
/// in one slot or one group only (else the fit half cannot tell which slot gave it).
pub fn refit(model: &DropModel, fit_half: &[Vec<Cell>], looter: &LooterTraits) -> DropModel {
    let kills = u64::try_from(fit_half.len()).expect("a count");
    let mut counts: BTreeMap<i64, u64> = BTreeMap::new();
    for kill in fit_half {
        for cell in kill {
            if let Cell::Item(i) = cell {
                *counts.entry(*i).or_default() += 1;
            }
        }
    }
    let mut seen: Vec<i64> = Vec::new();
    let mut slots = Vec::new();
    for slot in &model.slots {
        let items: Vec<i64> = match &slot.outcome {
            Outcome::Item(i) => vec![*i],
            Outcome::Group(m) => m.iter().map(|(i, _)| *i).collect(),
        };
        for i in &items {
            assert!(
                !seen.contains(i),
                "item {i} sits in two places of the table"
            );
            seen.push(*i);
        }
        let count = |i: &i64| counts.get(i).copied().unwrap_or(0);
        slots.push(match &slot.outcome {
            Outcome::Item(i) => SlotModel {
                rate: mapped_rate(count(i), kills),
                outcome: slot.outcome.clone(),
            },
            Outcome::Group(m) => {
                let total: u64 = m.iter().map(|(i, _)| count(i)).sum();
                let rate = if total == 0 {
                    0
                } else {
                    mapped_rate(total.min(kills), kills)
                };
                // The refitted weights, filled by the production rule.
                let members: Vec<MonsterGroupMember> = m
                    .iter()
                    .zip(0u16..)
                    .map(|((i, _), n)| {
                        let weight = if total == 0 {
                            0
                        } else {
                            mapped_cells(count(i), total)
                        };
                        MonsterGroupMember::unconditional(
                            n,
                            DropMember {
                                item: ItemId(i32::try_from(*i).expect("an item number")),
                                amount: 1,
                                duration: 0,
                                expiration: Expiration::Never,
                                weight: u32::try_from(weight).expect("at most 10000"),
                            },
                        )
                    })
                    .collect();
                SlotModel {
                    rate,
                    outcome: Outcome::Group(lottery(&members, looter)),
                }
            }
        });
    }
    DropModel {
        slots,
        ..model.clone()
    }
}

/// §8.7's statistic over the cells after pooling every cell with E < 5 into one "rare" cell; a
/// pooled cell with E = 0 and an observation is an infinitely bad fit (X² = ∞), one with neither
/// adds nothing.
pub fn pooled_x2(observed: &BTreeMap<Cell, f64>, expected: &BTreeMap<Cell, f64>) -> f64 {
    let mut cells: Vec<Cell> = expected.keys().copied().collect();
    cells.extend(
        observed
            .keys()
            .copied()
            .filter(|c| !expected.contains_key(c)),
    );
    let e: Vec<f64> = cells
        .iter()
        .map(|c| expected.get(c).copied().unwrap_or(0.0))
        .collect();
    let o: Vec<f64> = cells
        .iter()
        .map(|c| observed.get(c).copied().unwrap_or(0.0))
        .collect();
    let (groups, _) = crate::stats::pool_rare(&e);
    let n = groups.iter().max().map_or(0, |g| g + 1);
    let (o, e) = (
        crate::stats::sum_into(&o, &groups, n),
        crate::stats::sum_into(&e, &groups, n),
    );
    o.iter()
        .zip(&e)
        .map(|(o, e)| {
            if *e > 0.0 {
                (o - e) * (o - e) / e
            } else if *o > 0.0 {
                f64::INFINITY
            } else {
                0.0
            }
        })
        .sum()
}

/// The observed counts of a set of kills.
pub fn observed_counts(kills: &[Vec<Cell>]) -> BTreeMap<Cell, f64> {
    let mut out = BTreeMap::new();
    for kill in kills {
        for cell in kill {
            *out.entry(*cell).or_default() += 1.0;
        }
    }
    out
}

/// SplitMix64 (Steele, Lea and Flood 2014; the reference `splitmix64.c`): the named generator of
/// seed B and of the replicates' seeds (review m-5: `StdRng`'s algorithm may change with a `rand`
/// release, this one is fixed here). Its outputs seed the monsters' streams and the looters'
/// reseeds, as the instance's injected generator does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// The golden-ratio increment.
    const GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;
    /// The first mixing multiplier.
    const MIX1: u64 = 0xBF58_476D_1CE4_E5B9;
    /// The second mixing multiplier.
    const MIX2: u64 = 0x94D0_49BB_1331_11EB;

    /// The generator of `seed`.
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// The next 64-bit output.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(Self::GAMMA);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(Self::MIX1);
        z = (z ^ (z >> 27)).wrapping_mul(Self::MIX2);
        z ^ (z >> 31)
    }

    /// The upper 32 bits of the next output.
    pub fn next_u32(&mut self) -> u32 {
        u32::try_from(self.next_u64() >> 32).unwrap_or(u32::MAX)
    }
}

/// The kills our server gives: `n` calls of the production generator for `npc` and `looter` over
/// `content`'s tables, the monster's streams kept from kill to kill and the looter's reseed drawn
/// from `rng`, as the instance does.
pub fn server_kills(
    content: &Content,
    npc: &DropNpc<'_>,
    looter: &DropLooter<'_>,
    settings: &LootSettings,
    rng: &mut SplitMix64,
    n: usize,
) -> Vec<Vec<Cell>> {
    let mut npc_streams = UnitStreams::seeded(rng.next_u32());
    let mut looter_a = UnitStreams::seeded(rng.next_u32()).a;
    let mut limits = DropLimitView::default();
    (0..n)
        .map(|_| {
            let mut streams = LootStreams {
                npc: &mut npc_streams,
                looter_a: &mut looter_a,
                reseed: rng.next_u32(),
            };
            let entries = roll::generate(
                npc,
                looter,
                DropContent {
                    tables: &content.drops,
                    limits: &content.drop_limits,
                },
                &mut limits,
                &mut streams,
                settings,
                ChannelDrops::default(),
                0,
            )
            .unwrap_or_default();
            cells_of_entries(&entries)
        })
        .collect()
}

/// What the §8.7 test computes (K167).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DropTest {
    /// X² of the held-out half against the approved model.
    pub x2: f64,
    /// The simulation p-value.
    pub p: f64,
    /// The replicates drawn.
    pub replicates: usize,
}

/// §8.7 as amended by K167: X² of `held` (the held-out half's cells) against the exact expected
/// counts of `approved` (`half` kills), then `replicates` replicates, each drawing `2 × half` kills
/// from our server, refitting `approved` from its first `half` kills with Task 36's mapping (K167,
/// K169 (1)) and recomputing the exact expected counts of its second half.
///
/// Replicate `b` has its own generator, `SplitMix64` seeded with the `b`-th output of `rng` (seed
/// B's generator): the replicates are independent, so they run on every core (review m-9: one core
/// of a debug build needs 1 to 3 hours for B = 10,000) and the result does not depend on the
/// number of threads.
#[allow(
    clippy::too_many_arguments,
    reason = "the test's inputs, each its own source"
)]
pub fn simulated_test(
    content: &Content,
    npc: &DropNpc<'_>,
    looter: &DropLooter<'_>,
    settings: &LootSettings,
    approved: &DropModel,
    held: &[Vec<Cell>],
    half: usize,
    replicates: usize,
    rng: &mut SplitMix64,
) -> DropTest {
    let expected = expected_counts(approved, settings, half);
    let x2 = pooled_x2(&observed_counts(held), &expected);
    let seeds: Vec<u64> = (0..replicates).map(|_| rng.next_u64()).collect();
    let replicate = |seed: u64| {
        let mut own = SplitMix64::new(seed);
        let kills = server_kills(content, npc, looter, settings, &mut own, 2 * half);
        let (fit, test) = kills.split_at(half);
        let refit = refit(approved, fit, &looter.traits);
        let e = expected_counts(&refit, settings, half);
        pooled_x2(&observed_counts(test), &e)
    };
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    let per_thread = seeds.len().div_ceil(threads).max(1);
    let draws: Vec<f64> = std::thread::scope(|scope| {
        let workers: Vec<_> = seeds
            .chunks(per_thread)
            .map(|part| scope.spawn(move || part.iter().map(|s| replicate(*s)).collect::<Vec<_>>()))
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().expect("a replicate thread"))
            .collect()
    });
    let (p, replicates) = crate::stats::simulated_p_value(x2, draws);
    DropTest { x2, p, replicates }
}
