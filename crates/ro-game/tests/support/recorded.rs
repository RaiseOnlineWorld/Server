//! The recorded samples of the tested groups (§8.2, addendum A-1; K161), selected from the
//! fixtures `support/samples.rs` reads, and their counts for the §8.11 guard.
//!
//! **The tested groups.** P-DMG: the level-82 priest at attack 1332, defence 341, `Earthshaker
//! (+7)`, **no buff**, on Mountain Harpie (M1) without `Torture`: R and `Superior Impact` share θ.
//! The controller's ruling on Task 34 (§8.2 note of the protocol): the first `Superior Impact`
//! group to reach N2 on 2026-12-12 was the buffed one (displayed attack 2176), whose damage term is
//! open (mining §5), so it cannot share θ with an R group of the port; the tested group is the
//! unbuffed one, and Task 12a and any top-up are recorded without buffs. P-HIT: Mountain Harpie on
//! the same priest under `Shelter` (defence 641), the first group of hits taken to reach N3 (Task 35
//! §4). P-EXP: the Mountain Harpie kills. P-REG: the sit of 2026-12-12. P-DROP and P-GOLD: the
//! complete kills of the drop sample (Task 12b).

#![allow(dead_code, reason = "each parity binary uses its part of the samples")]

use ro_pcap::{Fixture, PLACEHOLDER_ACTOR_BASE, load_fixture_from};
use ro_protocol::{Dir, TcpMessage, decode_tcp};

use crate::ports::Kind;
use crate::registered::{HELD_OUT, K2};
use crate::samples::{self, DropKill, ExpChange, Hit, Vital};

/// The display name of M1 in the hit records.
pub const M1_NAME: &str = "Mountain Harpie";
/// The fixture of the tested P-DMG group (`official/manifest-m1.toml`).
pub const DEALT: (&str, &str) = ("official", "combat-m1");
/// The fixture of the tested P-HIT group (not written yet: `parity.md` §4).
pub const TAKEN: (&str, &str) = ("official", "combat-taken");
/// What the session-A fixtures wait for.
pub const WAITS_FOR_SESSION_A: &str = "the hits of the tested group, a session-A fixture";
/// What the fixtures of the official session of 2026-12-12 come from.
pub const WAITS_FOR_SESSION: &str = "the official session of 2026-12-12 (Tasks 27, 29)";
/// The equipment slots whose wear a hit taken pushes (mining §6: head, torso, legs, hands, feet).
pub const ARMOUR_SLOTS: [u8; 5] = [1, 4, 10, 12, 13];
/// The frame of the one Cunning Harpie kill of 2026-12-12 (`official-session-mining.md` §8): the
/// other 18 kills with experience are Mountain Harpie's (M1). The UDP experience records carry no
/// monster; the attribution is the mining's, from the kill records of each frame.
const CUNNING_HARPIE_KILL_FRAME: u64 = 109_321;

/// The hits of the tested P-DMG group: (R, S1), each in time order.
pub fn dealt(fx: &Fixture) -> (Vec<Hit>, Vec<Hit>) {
    let hits: Vec<Hit> = samples::hits(fx)
        .into_iter()
        .filter(|h| h.target == M1_NAME)
        .collect();
    let of = |kind| hits.iter().filter(|h| h.kind == kind).cloned().collect();
    (of(Kind::Basic), of(Kind::SuperiorImpact))
}

/// N1's and N2's counts today: the landed non-lethal hits of the tested group (for §8.11).
pub fn tested_group_counts() -> (usize, usize) {
    load_fixture_from(&samples::golden_root(), DEALT.0, DEALT.1).map_or((0, 0), |fx| {
        let (r, s) = dealt(&fx);
        let alive = |v: &[Hit]| v.iter().filter(|h| !h.is_lethal()).count();
        (alive(&r), alive(&s))
    })
}

/// One HP record of the recording priest in a hits-taken fixture: an s2c 0x15/0x02 about its
/// placeholder actor (a melee hit, a damage-over-time tick, a heal or a potion).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriestHp {
    /// The kill (fight) of the fixture.
    pub kill: String,
    /// The frame.
    pub frame: u64,
    /// `attached_value`: the signed HP change the record shows.
    pub change: i64,
    /// The priest's HP after it.
    pub hp_after: i64,
    /// The armour wear of a melee hit is pushed in the same frame (a damage-over-time tick wears
    /// nothing, mining §3).
    pub melee: bool,
}

/// The placeholder actor of the recording priest in a fight: the attacker of the fight's own
/// attack records (s2c 0x06, s2c 0x19), whose actor id the converter replaced by a placeholder
/// (`ro_pcap::PLACEHOLDER_ACTOR_BASE` and up, K125); a monster's actor id is kept, so an attack
/// record of a monster never names a placeholder.
pub fn placeholder(records: &[samples::Record]) -> Option<u64> {
    records.iter().find_map(|(dir, _, bytes)| {
        let attacker = match decode_tcp(*dir, bytes) {
            Ok(TcpMessage::PlayerAttackEvent(e)) if *dir == Dir::S2C => e.attacker_actor_id,
            Ok(TcpMessage::SkillCastPhaseBroadcast(c)) if *dir == Dir::S2C => c.caster_actor_id,
            _ => return None,
        };
        (attacker >= PLACEHOLDER_ACTOR_BASE).then_some(attacker)
    })
}

/// Every HP record of the recording priest in a hits-taken fixture, in capture order per fight.
pub fn priest_hp(fx: &Fixture) -> Vec<PriestHp> {
    let mut out = Vec::new();
    for (kill, records) in samples::combat_kills(fx) {
        let Some(priest) = placeholder(&records) else {
            continue;
        };
        for (dir, frame, bytes) in &records {
            let Ok(TcpMessage::NameMessageHp2(m)) = decode_tcp(*dir, bytes) else {
                continue;
            };
            if m.actor_id != priest {
                continue;
            }
            let melee = records.iter().any(|(d, f, b)| {
                *d == Dir::S2C
                    && f == frame
                    && matches!(decode_tcp(Dir::S2C, b),
                        Ok(TcpMessage::ItemDurabilityUpdateSelf(w)) if ARMOUR_SLOTS.contains(&w.slot_index))
            });
            out.push(PriestHp {
                kill: kill.clone(),
                frame: *frame,
                change: i64::from(m.attached_value),
                hp_after: i64::from(m.hp),
                melee,
            });
        }
    }
    out
}

/// The HP losses of the hits taken of the tested P-HIT group, in time order: the priest's HP
/// records that take HP with a melee hit's armour wear.
pub fn taken(fx: &Fixture) -> Vec<i64> {
    priest_hp(fx)
        .into_iter()
        .filter(|r| r.melee && r.change < 0)
        .map(|r| -r.change)
        .collect()
}

/// N3's count today (for §8.11).
pub fn hits_taken_count() -> usize {
    load_fixture_from(&samples::golden_root(), TAKEN.0, TAKEN.1).map_or(0, |fx| taken(&fx).len())
}

/// The attacker of each kill of the existing captures (`observation-offline.md` §1.2): P82 made
/// K3 (R) and K12 (`Superior Impact`), P57 the ten others.
pub fn p82_made(kill: &str) -> bool {
    matches!(kill, "K3" | "K12")
}

/// The 12 lethal hits of the existing captures.
pub fn existing_lethal() -> Vec<(Fixture, Vec<Hit>)> {
    ["combat-d6b", "combat-s3"]
        .iter()
        .map(|name| {
            let fx = samples::fixture("existing", name, "Task 15a");
            let lethal = samples::hits(&fx)
                .into_iter()
                .filter(Hit::is_lethal)
                .collect();
            (fx, lethal)
        })
        .collect()
}

/// The count of the existing lower bounds (for §8.11).
pub fn existing_bound_count() -> usize {
    existing_lethal().iter().map(|(_, h)| h.len()).sum()
}

/// The experience changes of 2026-12-12.
pub fn official_changes() -> (Fixture, Vec<ExpChange>) {
    let fx = samples::fixture("official", "udp-progression", WAITS_FOR_SESSION);
    let changes = samples::exp_changes(&fx);
    (fx, changes)
}

/// The kills of M1 with experience, in order.
pub fn m1_kills(changes: &[ExpChange]) -> Vec<ExpChange> {
    changes
        .iter()
        .filter(|c| c.change > 0 && c.frame != CUNNING_HARPIE_KILL_FRAME)
        .copied()
        .collect()
}

/// K1's count today (for §8.11).
pub fn m1_kill_count() -> usize {
    load_fixture_from(&samples::golden_root(), "official", "udp-progression")
        .map_or(0, |fx| m1_kills(&samples::exp_changes(&fx)).len())
}

/// The counted ticks of the recorded sits: each record after the first of its sit, whose value is
/// below its maximum (§8.6: a tick that reaches the maximum is not counted). The first record's
/// previous value is not in the fixture.
pub fn counted(values: &[Vital]) -> Vec<(Vital, Vital)> {
    values
        .windows(2)
        .filter(|pair| pair[1].value < pair[1].maximum)
        .map(|pair| (pair[0], pair[1]))
        .collect()
}

/// R1's counts today (for §8.11): counted HP and MP ticks.
pub fn sitting_tick_counts() -> (usize, usize) {
    load_fixture_from(&samples::golden_root(), "official", "combat-sit").map_or((0, 0), |fx| {
        samples::sits(&fx).iter().fold((0, 0), |(h, m), sit| {
            (h + counted(&sit.hp).len(), m + counted(&sit.mp).len())
        })
    })
}

/// The fit half (§8.7: kills 1 … 150).
pub fn fit_half(kills: &[DropKill]) -> Vec<&DropKill> {
    kills
        .iter()
        .filter(|k| usize::try_from(k.kill).is_ok_and(|n| (1..=HELD_OUT).contains(&n)))
        .collect()
}

/// The held-out half (§8.7: kills 151 … 300).
pub fn held_out(kills: &[DropKill]) -> Vec<&DropKill> {
    kills
        .iter()
        .filter(|k| usize::try_from(k.kill).is_ok_and(|n| (HELD_OUT + 1..=K2).contains(&n)))
        .collect()
}

/// The held-out kills today (for §8.11): 0 without the drop sample.
pub fn held_out_count() -> usize {
    load_fixture_from(&samples::golden_root(), "drop-sample", "drop-sample")
        .map_or(0, |_| held_out(&samples::drop_sample()).len())
}
