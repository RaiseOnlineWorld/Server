//! The skill revive of a dead player (plan Phase 3 Task 31 fix round 2; peer RE
//! `docs/phase-3/task-31-skill-revive.md`, 9b1f4de0, and its follow-up 731e5821).
//!
//! **The flow the client runs** (RE §1–§3):
//! 1. **Offer.** A `Resurrect` or `Revive` (type-5 kind 3, `Moral` 25) lands on a dead friend: the
//!    server sends the dead player s2c `ClinetRegenePlayerWait(PlayerName, SkillId)`
//!    ([`Player::revive_offer_call`], the caster's name and the skill; no percent travels, the
//!    dialog reads it from `MAGIC_TYPE5`). The dialog shows "*{PlayerName} is reviving you*" and
//!    enables its accept button.
//! 2. **Answer.** Accept sends c2s `ServerRegeneSkillIsOkey(succes = true)`; decline (or the town
//!    button) sends `RegeneServer()`, Task 26's town revive. The client's `RegeneWaitAcceptSkill`
//!    then calls `Regene(regene_type, MagicId)`, but that is a stripped native (its body is
//!    `return 1`) and no net function: it is absent from the class net cache
//!    (`class-net-field-tables.json` lists `ClinetRegenePlayerWait`, `RegeneServer` and
//!    `ServerRegeneSkillIsOkey` only), so the accept that reaches the server is
//!    `ServerRegeneSkillIsOkey`, matched to the pending offer. Its `regene_type` byte is unknown and
//!    never read (registered).
//! 3. **Revive.** In place, through Task 26's path: s2c `RespawnClient`, HP and MP at the offer's
//!    recovery percent (controller ruling, guessed), the experience refund of [`crate::magic::type5`]
//!    (a monster's kill only, once, from Task 26's record, through Task 27), observers get the HP
//!    record; the offer clears.
//!
//! **One offer per dead player** (RE follow-up 4: the client keeps one caster and one skill): a new
//! offer replaces the pending one. **It has no timeout** (K164; the client has no timer either, RE
//! follow-up 5): it stays until the dead player accepts, declines or returns to town, and a death
//! drops it. An accept after its caster left still revives: the offer's percent and stones are
//! known (fix round 3, registered). An accept without any offer, or of a living player, is a
//! violation (R-SEC-3).
//!
//! **The stones** (RE follow-up 1): the dead client's `RegeneWaitAcceptSkill` reads the offered
//! skill's `NeedStone` and `UseItem` and robs the stones from its own bag (`RobItemItemID`,
//! `LocalUseItemCount`). So the accept consumes `NeedStone` pieces of the skill's `UseItem` from the
//! **dead player's** inventory, in the same apply as the revive; without them the accept is
//! refused and the offer stays. The caster's landing pays its own `UseItem` × 1 by
//! `FlySkillConsume` (K141, Task 25). Both registered.
//!
//! **The self revive** (`Resurrection Scroll`, kind 4) has no request that reaches the server: the
//! dead dialog's item path calls the same stripped `Regene` and no net function (RE §4). It stays
//! refused at gate 0 (`Unbuilt::SelfRevive`, G-P3-134) until a live trace of
//! `RecoveryIsInitItemRecovery` on our local client shows its carrier (K164).

use ro_content::MagicId;
use ro_protocol::FString;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_util::ItemId;

use crate::player::Player;
use crate::unit::PlayerId;

/// The percent base of the recovery.
const PERCENT: i64 = 100;

/// A revive offer a dead player holds (module documentation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReviveOffer {
    /// The caster (it may have left by the accept, which still revives).
    pub caster: PlayerId,
    /// The revive skill.
    pub magic: MagicId,
    /// `experience_recovery_percent` of its type-5 row: the refund, and the HP and MP of the revive.
    pub recovery_percent: i32,
    /// The stones the accept consumes from the dead player: the skill's `UseItem` × `NeedStone`.
    pub stones: Option<(ItemId, u32)>,
}

/// `maximum` × `percent` / 100, truncated, the percent clamped to `0 ..= 100`; at least 1 for a
/// positive maximum when `at_least_one` (a revived player has HP).
pub fn recovered(maximum: i32, percent: i32, at_least_one: bool) -> i32 {
    let percent = i64::from(percent).clamp(0, PERCENT);
    let amount = i64::from(maximum.max(0)).saturating_mul(percent) / PERCENT;
    // At most `maximum`, an i32.
    let amount = i32::try_from(amount).unwrap_or(maximum);
    if at_least_one && maximum > 0 {
        amount.max(1)
    } else {
        amount
    }
}

impl Player {
    /// s2c `ClinetRegenePlayerWait(PlayerName, SkillId)` of this player's offer of `magic` (R-PROTO-6:
    /// the caster writes its own name; catalog `ModularPlayerCharacter_C.ClinetRegenePlayerWait`).
    pub fn revive_offer_call(&self, magic: MagicId) -> pawn::ClinetRegenePlayerWaitParams {
        pawn::ClinetRegenePlayerWaitParams {
            player_name: Some(FString::new(&self.name)),
            skill_id: Some(magic.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_recovery_is_a_truncated_share_of_the_maximum() {
        assert_eq!(recovered(4154, 75, true), 3115);
        assert_eq!(recovered(3336, 50, false), 1668);
        assert_eq!(recovered(3336, 99, false), 3302);
        assert_eq!(recovered(1, 50, true), 1, "a revived player has HP");
        assert_eq!(recovered(1, 50, false), 0);
        assert_eq!(recovered(100, 250, true), 100, "clamped");
        assert_eq!(recovered(i32::MAX, 99, false), 2_126_008_810);
    }
}
