//! Effect type 5: cure and resurrection (plan Phase 3 Task 31; `magst` §3.5; K138, K141).
//!
//! **No client body** (K141, F14): `ExecType5Buff` (`0x145784A30`) ends in the stripped stub
//! `0x1412B4150`; the client removes what the server's cure record names (`OnClearMagicTrigger`) and
//! decides nothing itself (peer pass 509d264f). Rise's rows decide which kinds exist
//! (`tables/magic_type_5.md`): **3** resurrects another player (`Resurrect`: recovery 75, `Revive`: 50;
//! `Moral` 25, the corpse of a friend), **4** revives the caster itself (`Resurrection Scroll`,
//! recovery 99), **7** removes negative effects (`Dispel`, `Dispelling Aura`, `Concentration`,
//! `Miracle`; its scope is open, question 2). KO's kinds 1, 2 and 6 do not exist; kind 5 stands only on
//! a row without a skill ([`super::unbuilt::Unbuilt::CureKind`]).
//!
//! **Taken from HDKO** (`ME:6396-6643`, `guessed (HDKO)`, each with a register line):
//! - the dead/alive filter (`ME:6422-6424`): a cure skips a corpse, a resurrection skips the living;
//! - a cure removes debuffs and over-time damage only, never a normal buff ([`is_negative`]: the
//!   classification Task 28 settled on, the skill's moral or a monster caster, not `is_debuff`'s
//!   2369 default for a Rise-own `BuffType`, Task 28 review N-1);
//! - the refund ([`refund`]): the recorded loss (Task 26's death record, K154) ×
//!   `experience_recovery_percent` / 100, only after a monster's kill, credited through Task 27's
//!   experience path; the death record is cleared, so a second revive refunds nothing.
//!
//! **The revive's HP and MP** are the offer's recovery percent (controller ruling, fix round 2; not
//! HDKO's full HP and 0 MP). **The stones:** the caster's landing pays one `UseItem` (379006000) by
//! `FlySkillConsume` (K141, Task 25), and the dead player's accept pays `NeedStone`
//! (`required_stone_count`, 30 or 4) of it from its own bag, as the client's
//! `RegeneWaitAcceptSkill` does (RE follow-up 1; both registered).
//!
//! **Kind 3 lands as an offer** (fix round 2; peer RE `docs/phase-3/task-31-skill-revive.md`,
//! [`crate::death::skill_revive`]): `ClinetRegenePlayerWait` to the dead player, whose accept
//! (`ServerRegeneSkillIsOkey`) revives it in place. **Kind 4 stays refused at gate 0**
//! ([`super::unbuilt::Unbuilt::SelfRevive`], G-P3-134): the dead dialog's scroll path calls a
//! stripped native `Regene`, no net function, so no request of it reaches the server.
//!
//! **A skill revive is not the town revive** (HDKO's revival-point trap,
//! `hdko/docs/server/DeathSystem.md` "The revival-point trap"): it revives in place, with Task 26's
//! `RespawnClient` but no teleport, and only when the dead player accepts the offer; the town
//! button still answers with the town revive and drops the offer (`crate::death::skill_revive`).

use ro_content::{MagicId, MagicTable, MagicType5};
use ro_util::{Exp, ItemId};

use super::cast::is_offensive;
use super::landing::EffectRefusal;
use crate::buff::Buff;
use crate::effect::Effect;
use crate::instance::InstanceView;
use crate::unit::{Life, UnitRef};

/// `recover_type` 3: resurrect another player.
pub const KIND_RESURRECT: i32 = 3;
/// `recover_type` 4: the self revive of a scroll.
pub const KIND_SELF_REVIVE: i32 = 4;
/// `recover_type` 7: remove negative effects.
pub const KIND_CURE: i32 = 7;

/// The percent base of the refund.
const PERCENT: i128 = 100;

/// A kind of type-5 row this server executes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// 3: resurrect a dead friend.
    Resurrect,
    /// 4: revive the dead caster itself.
    SelfRevive,
    /// 7: remove the negative effects of a living friend.
    Cure,
}

impl Kind {
    /// The kind of `row`; `None` for a kind outside 3, 4 and 7.
    pub fn of(row: &MagicType5) -> Option<Self> {
        match row.recover_type {
            KIND_RESURRECT => Some(Self::Resurrect),
            KIND_SELF_REVIVE => Some(Self::SelfRevive),
            KIND_CURE => Some(Self::Cure),
            _ => None,
        }
    }
}

/// Whether the cure classes `buff` as negative: its skill has an enemy moral (it was cast at an
/// enemy), or a monster cast it (the classification of Task 28's fix N-1). A buff a friend or the
/// unit itself cast, of whatever `BuffType` (a Rise-own one included), is never negative.
pub fn is_negative(buff: &Buff, magic: &MagicTable) -> bool {
    matches!(buff.caster, UnitRef::Npc(_))
        || magic
            .get(buff.magic)
            .is_some_and(|def| is_offensive(def.base.target))
}

/// The experience a skill revive gives back (module documentation): `lost` × `percent` / 100,
/// truncated, only after a monster's kill (`killer`); a percent outside `0 ..= 100` is clamped.
pub fn refund(lost: Exp, percent: i32, killer: Option<UnitRef>) -> Exp {
    if !matches!(killer, Some(UnitRef::Npc(_))) {
        return Exp(0);
    }
    let percent = i128::from(percent).clamp(0, PERCENT);
    let amount = i128::from(lost.0.max(0)).saturating_mul(percent) / PERCENT;
    // At most `lost`, an i64.
    Exp(i64::try_from(amount).unwrap_or(0))
}

/// Whether `unit` is dead (a player's life or HP 0).
fn is_dead(view: &InstanceView<'_>, unit: UnitRef) -> Option<bool> {
    view.unit(unit)
        .map(|u| matches!(u.life, Life::Dead { .. }) || u.health <= 0)
}

/// The effects of the type-5 row `row` of skill `magic` cast by `caster` on `targets` (the single
/// target, or the caster for a party moral: parties are Phase 6): a cure, a revive offer of kind 3
/// (with `stones`, the skill's `UseItem` × `NeedStone`, Task 31 fix round 2), or kind 4's revive. A
/// single target refuses the effect when it does not fit the kind.
///
/// # Errors
/// [`EffectRefusal`] when a single target does not fit: a living one of a revive, a corpse of a
/// cure, a target that is no player of a revive, or a kind this server does not execute.
pub fn effects(
    view: &InstanceView<'_>,
    caster: UnitRef,
    magic: MagicId,
    row: &MagicType5,
    stones: Option<(ItemId, u32)>,
    targets: &[UnitRef],
    single: bool,
) -> Result<Vec<Effect>, EffectRefusal> {
    let Some(kind) = Kind::of(row) else {
        return Err(EffectRefusal::NotBuilt(super::unbuilt::Unbuilt::CureKind));
    };
    let mut out = Vec::with_capacity(targets.len());
    for &to in targets {
        let to = if kind == Kind::SelfRevive { caster } else { to };
        let verdict = match (kind, is_dead(view, to)) {
            (_, None) => Err(EffectRefusal::TargetGone),
            (Kind::Cure, Some(true)) => Err(EffectRefusal::TargetDead),
            (Kind::Cure, Some(false)) => Ok(Effect::Cure {
                from: caster,
                to,
                magic,
            }),
            (Kind::Resurrect | Kind::SelfRevive, Some(false)) => Err(EffectRefusal::TargetAlive),
            (Kind::Resurrect, Some(true)) => match to {
                UnitRef::Player(player) => Ok(Effect::OfferRevive {
                    by: caster,
                    player,
                    magic,
                    experience_recovery_percent: row.experience_recovery_percent,
                    stones,
                }),
                _ => Err(EffectRefusal::TargetGone),
            },
            (Kind::SelfRevive, Some(true)) => match to {
                UnitRef::Player(player) => Ok(Effect::SkillRevive {
                    by: caster,
                    player,
                    magic,
                    experience_recovery_percent: row.experience_recovery_percent,
                }),
                _ => Err(EffectRefusal::TargetGone),
            },
        };
        match verdict {
            Ok(effect) => out.push(effect),
            Err(refusal) if single => return Err(refusal),
            Err(refusal) => {
                tracing::debug!(magic_id = magic.0, ?to, ?refusal, "type-5 victim skipped");
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_refund_is_a_share_of_the_loss_after_a_monster_only() {
        let npc = Some(UnitRef::Npc(crate::npc::NpcKey::default()));
        let player = Some(UnitRef::Player(crate::unit::PlayerId::default()));
        assert_eq!(refund(Exp(1000), 75, npc), Exp(750));
        assert_eq!(refund(Exp(1001), 50, npc), Exp(500), "truncated");
        assert_eq!(refund(Exp(1000), 99, npc), Exp(990));
        assert_eq!(refund(Exp(1000), 75, player), Exp(0), "a player's kill");
        assert_eq!(refund(Exp(1000), 75, None), Exp(0), "no killer");
        assert_eq!(refund(Exp(1000), 250, npc), Exp(1000), "clamped");
        assert_eq!(
            refund(Exp(i64::MAX), 99, npc),
            Exp(9_131_138_316_486_228_048)
        );
    }
}
