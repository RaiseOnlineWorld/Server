//! Effect type 7: taunt and sleep (plan Phase 3 Task 31; `magst` §3.7; K138, K141).
//!
//! **No client body** (K141): no `MagicType7` event and no taunt native; a monster's sleep reaches
//! the client as the replicated `NPC_C.IsNpcSleep` (`OnRep_IsNpcSleep`, peer pass 509d264f), whose
//! catalog meaning ("AI sleeping, no player nearby") differs from a skill's sleep, so it is not
//! written (R-PROTO-1, G-P3-133). Rise's rows (`tables/magic_type_7.md` §2) decide the arms:
//!
//! - **`target_change` 2, sleep** (`Sleep`, `Lullaby`, the potions): a lock entry of Task 28's buff
//!   model on the monster ([`crate::buff::BuffType::SLEEP`]: the action lock that also stops the
//!   AI), for the row's `duration_seconds`. The AI reads it at the top of its pass: decisions stop,
//!   effects tick, the think clock is not consumed. A hit ends it (Rise's rule; HDKO's faint does not
//!   end on a hit, `ME:6883`). Players are never affected. "Doesn't work on bosses" (the potions'
//!   text): a monster whose `npc_rank` is `EMonsterRankTypes::UnsleepMonster` or `BossMonster`
//!   resists (the rank to enum link is by value, guessed, `tables/npc_template.md`), and so does a boss of
//!   the official action point list (a dungeon's boss, Thalgor; the user's official play).
//! - **`target_change` 1, taunt** (`Taunt`, `Aggro`): the monster attacks the caster, a forced target
//!   through Task 21's target hook ([`crate::ai::AiMemory::forced`]) for `duration_seconds`; it
//!   "loses its attention when you're out of monster's range" (the description): the AI drops it at
//!   its give-up distance. Not HDKO's arm 1 (raw damage to a non-player, `magst` §7 item 8). The
//!   `damage` 10 of the taunt rows (an aggro amount or damage, open question 1) is not applied
//!   (registered).

use std::time::{Duration, Instant};

use ro_content::{MagicId, MagicType7};
use ro_protocol::enums::EMonsterRankTypes;

use super::landing::EffectRefusal;
use crate::buff::{AppliedAmounts, Buff, BuffType};
use crate::effect::Effect;
use crate::instance::InstanceView;
use crate::unit::UnitRef;

/// `target_change` 1: the monster attacks the caster.
pub const TARGET_CHANGE_TAUNT: i32 = 1;
/// `target_change` 2: the monster sleeps.
pub const TARGET_CHANGE_SLEEP: i32 = 2;
/// The neutral `Speed` of an entry that changes no speed (100 = unchanged).
const SPEED_NEUTRAL: i32 = 100;

/// Whether a type-7 row is built: taunt or sleep.
pub fn is_built(row: &MagicType7) -> bool {
    matches!(row.target_change, TARGET_CHANGE_TAUNT | TARGET_CHANGE_SLEEP)
}

/// The sleep entry of `magic` cast by `caster`, until `until` (module documentation).
pub fn sleep(magic: MagicId, caster: UnitRef, until: Instant) -> Buff {
    Buff {
        magic,
        kind: BuffType::SLEEP,
        ends_at: until,
        caster,
        applied: AppliedAmounts::default(),
        debuff: true,
        speed_percent: SPEED_NEUTRAL,
    }
}

/// Whether the monster's `npc_rank` resists a sleep: `UnsleepMonster` or `BossMonster`.
fn sleepless(rank: Option<i32>) -> bool {
    let rank = rank.and_then(|r| u8::try_from(r).ok());
    rank.is_some_and(|r| {
        r == EMonsterRankTypes::UnsleepMonster as u8 || r == EMonsterRankTypes::BossMonster as u8
    })
}

/// The effects of the type-7 row `row` of skill `magic` cast by `caster` at `now` on `targets` (the
/// single target or the area's). A single target refuses the effect when it does not fit.
///
/// # Errors
/// [`EffectRefusal`] for a single target that is no living monster, or a sleepless one.
pub fn effects(
    view: &InstanceView<'_>,
    caster: UnitRef,
    magic: MagicId,
    row: &MagicType7,
    targets: &[UnitRef],
    single: bool,
    now: Instant,
) -> Result<Vec<Effect>, EffectRefusal> {
    let until =
        crate::deadline::lock_until(now, Duration::from_secs(u64::from(row.duration_seconds)));
    let mut out = Vec::with_capacity(targets.len());
    for &to in targets {
        let verdict = match to {
            // Players are never affected.
            UnitRef::Npc(key) => match view.npc(key) {
                Some(npc) if npc.is_alive() => match row.target_change {
                    TARGET_CHANGE_SLEEP => {
                        let rank = view
                            .content()
                            .npc_stats
                            .get(npc.template)
                            .and_then(|s| s.rank)
                            .map(|r| r.value);
                        // A boss of the official action point list sleeps no more than a boss rank does
                        // (the user's official play, the potions' text).
                        let listed = crate::progression::action_points::ListedBoss::of(
                            npc.template,
                            npc.listed_boss,
                        )
                        .is_some();
                        if sleepless(rank) || listed {
                            Err(EffectRefusal::Immune)
                        } else {
                            Ok(Effect::ApplyBuff {
                                to,
                                buff: sleep(magic, caster, until),
                            })
                        }
                    }
                    TARGET_CHANGE_TAUNT => Ok(Effect::Taunt {
                        npc: key,
                        by: caster,
                        until,
                    }),
                    _ => Err(EffectRefusal::NotBuilt(
                        super::unbuilt::Unbuilt::ControlKind,
                    )),
                },
                Some(_) => Err(EffectRefusal::TargetDead),
                None => Err(EffectRefusal::TargetGone),
            },
            _ => Err(EffectRefusal::Immune),
        };
        match verdict {
            Ok(effect) => out.push(effect),
            Err(refusal) if single => return Err(refusal),
            Err(refusal) => {
                tracing::debug!(magic_id = magic.0, ?to, ?refusal, "type-7 victim skipped");
            }
        }
    }
    Ok(out)
}
