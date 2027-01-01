//! Experience, levels and points (plan Phase 3 Task 27; K33, K139, K141, K142).
//!
//! **What the client keeps** (`formulas-progression-loot.md` = `fpl`, ported one to one, K141):
//!
//! - the free stat and skill point totals of a level and the stat reset's class values, gates and
//!   cost ([`points`], `fpl` §3);
//! - the level's experience maximum `InitMaxExpValue` (`fpl` §1.4,
//!   [`ro_content::LevelTable::maximum_experience`]) and the two experience records: `UpdateExpClinet`
//!   carries the absolute counter, `ChangeExpClinet` the signed change ([`records`]);
//! - the gates of `RecvUserExpServer` (`fpl` §1.2, [`exp::eligible`]).
//!
//! **What has no body and stays observed or guessed** (`docs/phase-3/guessed-values.md`): the
//! experience of a kill (the monster's `experience` truncated, constant per monster as the official
//! session shows: 4692 per Mountain Harpie, 11956 per Cunning Harpie), the share of several
//! damagers (D-4 point 1: proportional), the level-up step ([`level::apply`], observed; `LevelChangeJump` is a
//! stub), what happens at the level cap (K139: the counter stops at the cap's maximum), the MP
//! refill at a level-up (`fpl` O3; the HP refill is observed), the point requests' checks and replies beyond the reset body.
//!
//! **The records' order** (official session 2026-12-12, frames 39706, 109321, 128117 … 185019, the
//! zone walk `tmp/t22/walk-zone-official.txt`): at a kill the monster's `DeathNotify`, then
//! `UpdateExpClinet` with the new total, then `ChangeExpClinet` with the gain; at the player's death
//! `UpdateExpClinet`, then `ChangeExpClinet` with the negative loss. A level-up sends no
//! `UpdateExpClinet` (official recording 2026-12-22, 9 of 9) but `ChangePlayerLvlMultiCast`,
//! `ChangePlayerLvlClinet` (absolute totals), `ChangeExpClinet`, `ChangePlayerLevelMulticast` (the two
//! multicasts on the pawn go to every observer too); its HP and MP records first carry the old maxima,
//! filled, then come the stat pushes of Task 22's recalc (0x08/0x00 and 0x08/0x01
//! when a maximum moved, 0x13/0x02, 0x12 when the maximum weight moved), in the same tick, and the
//! player's snapshot is queued for saving.

pub mod action_points;
pub mod exp;
pub mod level;
pub mod points;
pub mod records;
pub mod repair;
pub mod skill_bar_profile;

pub use records::{PawnTarget, ProgressionCall};

use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;

/// A progression request of a player's client (the inbound seam, [`crate::instance::InboundRpc`]),
/// decoded once where it arrives (`zone::udp_join`). Every value is the client's and is checked by
/// the instance before anything changes (R-PROTO-7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgressionRpc {
    /// `Server_SetDisableXPGain(nValue)`: the client's "disable XP gain" option (`m_bDisableExpGain`,
    /// `fpl` §1.3), sent at every entry (`false` in the official session).
    SetXpGainDisabled(bool),
    /// `Server_SetDisabledSkillUsage(skillType, bValue)`: the client's option that disables a kind
    /// of skill on the player (`EDisabledSkillTypes`: a mage's teleport, a mage's group teleport,
    /// any teleport; captured twice, D6A). Stored on the player; no skill Phase 3 builds reads it
    /// (registered).
    SetSkillUsageDisabled {
        /// `skillType` (absent: 0, `None`).
        kind: ro_protocol::enums::EDisabledSkillTypes,
        /// `bValue`.
        disabled: bool,
    },
    /// `PointChangeServer(TypeValue)`: one free stat point into the stat `TypeValue`
    /// (`PlayerStatType`, catalog `guessed`).
    SpendStat(u8),
    /// `SkillPointChangeServer(TypeValue)`: one free skill point into the category `TypeValue`
    /// (`SkillPointCategory`, catalog `guessed`).
    SpendSkill(u8),
    /// `AllStatPointPreset(byStr, bySta, byDex, byInt, byCha)`: the five stats of a preset.
    StatPreset([i32; 5]),
    /// `AllSkillPointPreset(PointPage1 … PointPage4)`: the points of the four categories of a
    /// preset.
    SkillPreset([i32; 4]),
    /// `Server_SocialCommand_ResetPoints(bIsStat, bIsFree)` on the controller's
    /// `SocialSystemComponent`: a stat (`stats`) or skill point reset. `free` is the client's and is
    /// never trusted: the server computes the cost.
    ResetPoints {
        /// `bIsStat`.
        stats: bool,
        /// `bIsFree` (logged only).
        free: bool,
    },
}

/// The client RPCs of [`ProgressionRpc`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgressionRpcName {
    /// `ModularPlayerCharacter_C.Server_SetDisableXPGain`.
    SetDisableXpGain,
    /// `ModularPlayerCharacter_C.Server_SetDisabledSkillUsage`.
    SetDisabledSkillUsage,
    /// `ModularPlayerCharacter_C.PointChangeServer`.
    PointChange,
    /// `ModularPlayerCharacter_C.SkillPointChangeServer`.
    SkillPointChange,
    /// `ModularPlayerCharacter_C.AllStatPointPreset`.
    StatPreset,
    /// `ModularPlayerCharacter_C.AllSkillPointPreset`.
    SkillPreset,
    /// `SocialSystemComponent_C.Server_SocialCommand_ResetPoints`.
    ResetPoints,
}

/// The progression request named by `class` and `name`, if it is one.
pub(crate) fn rpc_name(class: &str, name: &str) -> Option<ProgressionRpcName> {
    Some(match (class, name) {
        (pawn::ServerSetDisableXpGainParams::CLASS, pawn::ServerSetDisableXpGainParams::NAME) => {
            ProgressionRpcName::SetDisableXpGain
        }
        (
            pawn::ServerSetDisabledSkillUsageParams::CLASS,
            pawn::ServerSetDisabledSkillUsageParams::NAME,
        ) => ProgressionRpcName::SetDisabledSkillUsage,
        (pawn::PointChangeServerParams::CLASS, pawn::PointChangeServerParams::NAME) => {
            ProgressionRpcName::PointChange
        }
        (pawn::SkillPointChangeServerParams::CLASS, pawn::SkillPointChangeServerParams::NAME) => {
            ProgressionRpcName::SkillPointChange
        }
        (pawn::AllStatPointPresetParams::CLASS, pawn::AllStatPointPresetParams::NAME) => {
            ProgressionRpcName::StatPreset
        }
        (pawn::AllSkillPointPresetParams::CLASS, pawn::AllSkillPointPresetParams::NAME) => {
            ProgressionRpcName::SkillPreset
        }
        (
            social::ServerSocialCommandResetPointsParams::CLASS,
            social::ServerSocialCommandResetPointsParams::NAME,
        ) => ProgressionRpcName::ResetPoints,
        _ => return None,
    })
}
