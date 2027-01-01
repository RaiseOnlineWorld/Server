//! The loot owner, a port of the owner selection `0x145787800` `(npc, last_attacker)` (`fpl` §5.1,
//! K141; D-4 as rewritten by F15): one function with every mode of the body's table, over the
//! monster's damage list in the order of the first hits.
//!
//! The mode is the monster's box drop type ([`super::box_type`]), forced to 0 unless the runtime
//! flag `0x14C48DF4C` (`LootBoxDropTypeOn`, compiled 0) and the monster byte `OPEN(+0xF88)` (an
//! input of value 0, porting rule 7) are both non-zero: Phase 3 runs mode 0, and the other modes
//! are tested and unreachable until the key changes.
//!
//! | Mode | Rule |
//! |---|---|
//! | 0 | the largest damage: a solo damager with its own damage and no range test, a party member within 50.0 m adding to its party's sum (a party's owner is its member with the largest own damage); `>=`, so a later equal entry wins |
//! | 1 | every damager within 50.0 m, grouped by party (or the solo key `base + 100 + id`); a uniform draw of the monster's stream A among all members |
//! | 2 | as 1, a solo damager and a group counting only with damage of at least `max(AIHpTurnMax, 1) × MaxHp × 5 / 100` |
//! | 4, 5 | by clan, damagers within 50.0 m: the clan with the largest sum, owner its member with the largest own damage; 5 also needs the last attacker's nation (no Phase 3 character has a clan: no owner) |
//! | 6 | the last attacker |
//! | 8 | a 10,000-cell lottery of the members of mode 1, cells `max(1, trunc(damage × (max(AIHpTurnMax, 1) × MaxHp) × 0.01f))`, at most 254 candidates; up to 5 draws of stream A; else the last attacker. It multiplies where a share would divide (`fpl` O12): copied as written, registered as guessed intent |
//! | 3, 7 | no owner |
//!
//! A time boss ([`select_random`], K411 (22)) always draws as mode 1; every other boss keeps the table (K140).

use crate::random_stream::{FRandomStream, fraction_of, truncate};
use crate::unit::PlayerId;
use ro_content::Nation;

/// The range of the owner rules, metres (`distance(npc, member) <= 50.0`).
pub const OWNER_RANGE_M: f32 = 50.0;
/// The offset of the solo group key (`255 + 100 + player id`).
const SOLO_KEY_OFFSET: i64 = 100;
/// Mode 2's damage threshold, percent of the monster's maximum HP per `AIHpTurnMax`.
const MODE2_THRESHOLD_PERCENT: i64 = 5;
/// The divisor of mode 2's threshold.
const PERCENT: i64 = 100;
/// Mode 8's cells.
const LOTTERY_CELLS: usize = 10_000;
/// Mode 8's most candidates.
const LOTTERY_CANDIDATES: usize = 254;
/// Mode 8's draws.
const LOTTERY_DRAWS: usize = 5;
/// Mode 8's scale (`0.01f`).
const LOTTERY_SCALE: f32 = 0.01;

/// The modes of the body's table.
pub mod mode {
    /// The largest damage.
    pub const LARGEST_DAMAGE: u8 = 0;
    /// A uniform draw among the damagers in range.
    pub const UNIFORM: u8 = 1;
    /// A uniform draw among the damagers above the damage threshold.
    pub const UNIFORM_THRESHOLD: u8 = 2;
    /// By clan.
    pub const CLAN: u8 = 4;
    /// By clan, of the last attacker's nation.
    pub const CLAN_SAME_NATION: u8 = 5;
    /// The last attacker.
    pub const LAST_ATTACKER: u8 = 6;
    /// The damage lottery.
    pub const LOTTERY: u8 = 8;
}

/// One entry of the damage list as the selection reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Damager {
    /// The player.
    pub player: PlayerId,
    /// Its id for the solo group key (`+0xDD0`; the character id).
    pub id: i64,
    /// Its damage sum.
    pub damage: i64,
    /// Its party (`PartID >= 0`); `None` alone.
    pub party: Option<i32>,
    /// Its clan (`ClanID >= 0`); `None` (Phase 3).
    pub clan: Option<i32>,
    /// Its nation.
    pub nation: Nation,
    /// Its distance to the monster, metres.
    pub distance_m: f32,
    /// Valid (still in the instance) and alive.
    pub valid: bool,
}

/// The monster as the selection reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwnerNpc {
    /// `m_BoxDropType` (`+0xF0C`).
    pub box_drop_type: u8,
    /// `OPEN(+0xF88)`: with the runtime flag it lets the mode differ from 0; 0 (no writer read).
    pub mode_switch: u8,
    /// `AIHpTurnMax` (`+0x1042`).
    pub ai_hp_turn_max: i32,
    /// `MaxHp`.
    pub max_health: i32,
}

/// The mode the selection runs: the box drop type, or 0 unless both switches are on.
pub fn effective_mode(npc: &OwnerNpc, flag_on: bool) -> u8 {
    if flag_on && npc.mode_switch != 0 {
        npc.box_drop_type
    } else {
        mode::LARGEST_DAMAGE
    }
}

/// The loot owner of a monster whose damage list is `list` (first-hit order): the port of
/// `0x145787800` (module table). `solo_key_base` is `LootSoloGroupKeyBase`; `stream_a` is the
/// monster's stream A.
pub fn select(
    list: &[Damager],
    npc: &OwnerNpc,
    flag_on: bool,
    solo_key_base: i64,
    last_attacker: Option<PlayerId>,
    stream_a: &mut FRandomStream,
) -> Option<PlayerId> {
    match effective_mode(npc, flag_on) {
        mode::LARGEST_DAMAGE => largest_damage(list),
        mode::UNIFORM => uniform(&groups(list, solo_key_base, None), stream_a),
        mode::UNIFORM_THRESHOLD => {
            let threshold = mode2_threshold(npc);
            uniform(&groups(list, solo_key_base, Some(threshold)), stream_a)
        }
        mode::CLAN => by_clan(list, None),
        mode::CLAN_SAME_NATION => {
            let nation = last_attacker.and_then(|p| list.iter().find(|d| d.player == p));
            by_clan(list, Some(nation.map(|d| d.nation)))
        }
        mode::LAST_ATTACKER => last_attacker,
        mode::LOTTERY => lottery(list, npc, solo_key_base, last_attacker, stream_a),
        _ => None,
    }
}

/// The owner of a time boss (K411 (22); official guide F 16931, 2023-02-21: Thunderbreath's loot unlocks to a random
/// attacker or a random party): the draw of mode 1 over every valid damager within [`OWNER_RANGE_M`], whatever the
/// monster's box drop type. Each member counts once, so a party draws with all its members (ours, guessed).
pub fn select_random(
    list: &[Damager],
    solo_key_base: i64,
    stream_a: &mut FRandomStream,
) -> Option<PlayerId> {
    uniform(&groups(list, solo_key_base, None), stream_a)
}

/// Mode 0.
fn largest_damage(list: &[Damager]) -> Option<PlayerId> {
    // (owner, value): a solo damager's own damage, a party's sum with its best member.
    let mut parties: Vec<(i32, i64, PlayerId, i64)> = Vec::new();
    let mut best: Option<(PlayerId, i64)> = None;
    for d in list {
        match d.party {
            None => {
                if best.is_none_or(|(_, v)| d.damage >= v) {
                    best = Some((d.player, d.damage));
                }
            }
            Some(party) => {
                if d.distance_m > OWNER_RANGE_M {
                    continue;
                }
                match parties.iter_mut().find(|(p, ..)| *p == party) {
                    Some((_, sum, owner, own)) => {
                        *sum = sum.saturating_add(d.damage);
                        if d.damage >= *own {
                            *owner = d.player;
                            *own = d.damage;
                        }
                    }
                    None => parties.push((party, d.damage, d.player, d.damage)),
                }
                if let Some((_, sum, owner, _)) = parties.iter().find(|(p, ..)| *p == party)
                    && best.is_none_or(|(_, v)| *sum >= v)
                {
                    best = Some((*owner, *sum));
                }
            }
        }
    }
    best.map(|(player, _)| player)
}

/// The groups of modes 1, 2 and 8: every valid damager within range, keyed by its party or its
/// solo key, with the group's damage; `threshold` drops a solo damager and a group below it.
fn groups(list: &[Damager], solo_key_base: i64, threshold: Option<i64>) -> Vec<Vec<Damager>> {
    let mut keyed: Vec<(i64, i64, Vec<Damager>)> = Vec::new();
    for d in list {
        if !d.valid || d.distance_m > OWNER_RANGE_M {
            continue;
        }
        let key = match d.party {
            Some(party) => i64::from(party),
            None => solo_key_base
                .saturating_add(SOLO_KEY_OFFSET)
                .saturating_add(d.id),
        };
        match keyed.iter_mut().find(|(k, ..)| *k == key) {
            Some((_, sum, members)) => {
                *sum = sum.saturating_add(d.damage);
                members.push(*d);
            }
            None => keyed.push((key, d.damage, vec![*d])),
        }
    }
    keyed
        .into_iter()
        .filter(|(_, sum, _)| threshold.is_none_or(|t| *sum >= t))
        .map(|(_, _, members)| members)
        .collect()
}

/// Mode 2's threshold: `(max(AIHpTurnMax, 1) × MaxHp × 5) / 100`.
fn mode2_threshold(npc: &OwnerNpc) -> i64 {
    i64::from(npc.ai_hp_turn_max.max(1))
        .saturating_mul(i64::from(npc.max_health))
        .saturating_mul(MODE2_THRESHOLD_PERCENT)
        / PERCENT
}

/// Modes 1 and 2: index = `trunc(frac(stream_a) × count)` over every member of every group.
fn uniform(groups: &[Vec<Damager>], stream_a: &mut FRandomStream) -> Option<PlayerId> {
    let members: Vec<&Damager> = groups.iter().flatten().collect();
    if members.is_empty() {
        return None;
    }
    #[expect(clippy::cast_precision_loss, reason = "cvtsi2ss of the body")]
    let count = members.len() as f32;
    let index = usize::try_from(truncate(fraction_of(stream_a.step()) * count)).ok()?;
    members.get(index).map(|d| d.player)
}

/// Modes 4 and 5: the clan with the largest damage sum among the damagers in range; `nation`
/// (mode 5) keeps a damager only when the last attacker is unknown (`Some(None)`) or of its nation.
fn by_clan(list: &[Damager], nation: Option<Option<Nation>>) -> Option<PlayerId> {
    let mut clans: Vec<(i32, i64, PlayerId, i64)> = Vec::new();
    for d in list {
        let Some(clan) = d.clan.filter(|c| *c >= 0) else {
            continue;
        };
        if d.distance_m > OWNER_RANGE_M {
            continue;
        }
        if let Some(Some(n)) = nation
            && d.nation != n
        {
            continue;
        }
        match clans.iter_mut().find(|(c, ..)| *c == clan) {
            Some((_, sum, owner, own)) => {
                *sum = sum.saturating_add(d.damage);
                if d.damage >= *own {
                    *owner = d.player;
                    *own = d.damage;
                }
            }
            None => clans.push((clan, d.damage, d.player, d.damage)),
        }
    }
    let mut best: Option<(PlayerId, i64)> = None;
    for (_, sum, owner, _) in clans {
        if best.is_none_or(|(_, v)| sum >= v) {
            best = Some((owner, sum));
        }
    }
    best.map(|(player, _)| player)
}

/// Mode 8, copied as written (`fpl` O12).
fn lottery(
    list: &[Damager],
    npc: &OwnerNpc,
    solo_key_base: i64,
    last_attacker: Option<PlayerId>,
    stream_a: &mut FRandomStream,
) -> Option<PlayerId> {
    let product = i64::from(npc.ai_hp_turn_max.max(1)).saturating_mul(i64::from(npc.max_health));
    #[expect(clippy::cast_precision_loss, reason = "cvtsi2ss of the body")]
    let product = product as f32;
    let mut cells: Vec<usize> = Vec::with_capacity(LOTTERY_CELLS);
    let mut candidates: Vec<Damager> = Vec::new();
    'fill: for group in groups(list, solo_key_base, None) {
        for d in group {
            if cells.len() >= LOTTERY_CELLS || candidates.len() >= LOTTERY_CANDIDATES {
                break 'fill;
            }
            #[expect(clippy::cast_precision_loss, reason = "cvtsi2ss of the body")]
            let raw = truncate(d.damage as f32 * product * LOTTERY_SCALE);
            let n = usize::try_from(raw.max(1)).unwrap_or(1);
            let n = n.min(LOTTERY_CELLS - cells.len());
            let index = candidates.len();
            candidates.push(d);
            cells.extend(std::iter::repeat_n(index, n));
        }
    }
    if !cells.is_empty() {
        #[expect(clippy::cast_precision_loss, reason = "cvtsi2ss of the body")]
        let filled = cells.len() as f32;
        for _ in 0..LOTTERY_DRAWS {
            let at = usize::try_from(truncate(fraction_of(stream_a.step()) * filled)).ok();
            let winner = at
                .and_then(|at| cells.get(at))
                .and_then(|i| candidates.get(*i));
            if let Some(d) = winner
                && d.valid
                && d.distance_m <= OWNER_RANGE_M
            {
                return Some(d.player);
            }
        }
    }
    last_attacker
}
