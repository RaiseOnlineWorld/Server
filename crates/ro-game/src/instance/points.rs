//! The point requests in the instance (plan Phase 3 Task 27, Phase 4 Task 21b / K184,
//! [`crate::progression::points`]): the client's `Server_SetDisableXPGain`, `PointChangeServer`,
//! `SkillPointChangeServer`, the presets and `Server_SocialCommand_ResetPoints`, applied through
//! [`Effect::Progression`] (apply phase, the inbound seam). A request the checks refuse changes
//! nothing; a value outside its enum is a client violation (R-PROTO-7, R-SEC-3).
//!
//! **The resets** (`fpl` §3.1–§3.3; the skill reset's codes read from `0x145777380`, K184): the
//! gates in the body's order with their codes, then the cost (0 below level 45 or with a premium
//! whose free redistribution flag is set, [`crate::premium::Premiums::free_stat_reset`]), paid by one
//! [`points::RESET_ITEM`] when the inventory holds one, else by gold through `item::txn` (a Consume;
//! the gold deduction itself is stripped from the client: that the server takes exactly the cost is
//! registered), then the class values and the formula's free points, the recalc, the reply and a
//! save. The client's `bIsFree` is never trusted. A death match or a snow war switches both resets
//! off (the bodies' `g_bDeathMatchModeActive` / `g_bSnowWarModeActive` gates).
//!
//! - The stat reset answers `AllPointChangeClinet(code, …)` on every path, 0 in every value of a
//!   refusal.
//! - The skill reset answers `AllSkillPointChangeClinet(code, free)` on every path
//!   ([`SkillResetCode`]): below level 10 it clears every entry (code 1, nothing paid); with no tree
//!   point and free points left it refuses (2); a refused payment is 3; done is 0, the trees cleared,
//!   the free points of the formula and the skill bar emptied. The body sends nothing else:
//!   `Client_ResetPointCallback` carries an `EPointResetType` of the battle and action points
//!   (phase 6), not this reset.

use ro_content::CountKey;
use ro_protocol::enums::SkillPointCategory;

use super::Instance;
use crate::effect::Effect;
use crate::player::{Player, PlayerError};
use crate::progression::points::{self, FREE_SKILL_POINTS, PointRefusal, ResetCode};
use crate::progression::{ProgressionCall, ProgressionRpc};
use crate::unit::PlayerId;
use crate::violation::{Severity, ViolationKind};

mod reset;

pub(super) use reset::worn_requires_stats;

/// Why a stat or skill reset was not done; nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ResetRefusal {
    /// A gate of the stat reset (`fpl` §3.1), with its code.
    Gate(ResetCode),
    /// The payment was refused.
    Payment,
    /// The skill reset has nothing to reset.
    NothingToReset,
    /// The level or class is outside the formula (logged).
    Formula,
}

/// Which of the player's own point values [`Instance::tell_points`] sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PointsShown {
    /// `SendMyInfo`.
    Stats,
    /// `SendSkillPoint`.
    Skills,
}

/// Who pays a stat or skill reset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ResetPayment {
    /// The player, at the reset's cost (`fpl` §3.3).
    Paid,
    /// Nobody: a GM's reset (Phase 3 Task 32).
    Free,
}

impl Instance {
    /// Apply phase: one progression request of player `id` (the inbound seam).
    pub(super) fn on_progression_rpc(&mut self, id: PlayerId, request: ProgressionRpc) {
        self.apply_effect(Effect::Progression {
            player: id,
            request,
        });
    }

    /// Apply of [`Effect::Progression`].
    pub(super) fn apply_progression(&mut self, id: PlayerId, request: ProgressionRpc) {
        match request {
            ProgressionRpc::SetXpGainDisabled(disabled) => {
                if let Some(placed) = self.players.get_mut(id) {
                    placed.xp_gain_disabled = disabled;
                    tracing::debug!(
                        character_id = placed.player.character.0,
                        disabled,
                        "experience gain option"
                    );
                }
            }
            ProgressionRpc::SetSkillUsageDisabled { kind, disabled } => {
                if let Some(placed) = self.players.get_mut(id) {
                    placed.skill_usage_disabled.retain(|k| *k != kind);
                    if disabled {
                        placed.skill_usage_disabled.push(kind);
                    }
                    tracing::debug!(
                        character_id = placed.player.character.0,
                        kind = u8::from(kind),
                        disabled,
                        "skill usage option"
                    );
                }
            }
            ProgressionRpc::SpendStat(code) => self.spend_stat(id, code),
            ProgressionRpc::SpendSkill(code) => self.spend_skill(id, code),
            ProgressionRpc::StatPreset(preset) => self.stat_preset(id, preset),
            ProgressionRpc::SkillPreset(preset) => self.skill_preset(id, preset),
            ProgressionRpc::ResetPoints { stats, free } => {
                if let Some(placed) = self.players.get(id) {
                    tracing::debug!(
                        character_id = placed.player.character.0,
                        stats,
                        client_free = free,
                        "point reset requested"
                    );
                }
                if self.resets_too_fast(id, stats) {
                    return;
                }
                // A prepared character resets nothing (Death Valley's Deathmatch mode, F 20151; the client's reset
                // body answers "switched off" in a death match itself): a request is only logged.
                if self
                    .players
                    .get(id)
                    .is_some_and(|placed| placed.player.is_detached())
                {
                    tracing::debug!(stats, "point reset of a detached stay refused");
                    return;
                }
                // A player's refusal is told to its client by the reset itself.
                let _done = if stats {
                    self.reset_stats(id, ResetPayment::Paid)
                } else {
                    self.reset_skills(id, ResetPayment::Paid)
                };
            }
        }
    }

    /// `PointChangeServer`: one stat point, answered with `PointChangeClinet`; a refusal is not answered
    /// (official recording 2026-12-22: 97 of 114 requests were answered, the 17 others came when no
    /// point was free; that a stat at its maximum is refused the same way is guessed).
    fn spend_stat(&mut self, id: PlayerId, code: u8) {
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let stat = match points::spend_stat(&placed.player, code) {
            Ok(spend) => {
                placed.player.stats =
                    points::with_stat(placed.player.stats, spend.stat, spend.value);
                placed.player.stat_points = spend.free;
                spend.stat
            }
            Err(refusal @ PointRefusal::UnknownStat(_)) => {
                self.point_violation(id, refusal);
                return;
            }
            Err(refusal) => {
                tracing::debug!(
                    character_id = placed.player.character.0,
                    %refusal,
                    "stat point refused"
                );
                return;
            }
        };
        let changed = self.refresh_player_stats(id);
        self.reply(id, |p| {
            p.point_change(stat).map(ProgressionCall::PointChange)
        });
        if let Some(change) = changed {
            self.push_progression_stats(id, change);
        }
        // No `SendMyInfo` after a single point (P11-059: none of the 97 answered points of the official
        // recording of 2026-12-22 was followed by one).
    }

    /// `SkillPointChangeServer`: one skill point, answered with `SkillPointChangeClinet(succes,
    /// Type, free, category points)` with the values after the request, `succes` 1 for a spent
    /// point and 0 for a refusal (verified, `0x1457C24B0` → `0x145505640`, K184); a category
    /// outside 5 … 8 is a violation without an answer.
    fn spend_skill(&mut self, id: PlayerId, code: u8) {
        let cap = self.session.content.mechanics.count(CountKey::LevelCap);
        let special_mode = self.special_mode();
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let (success, category) = match points::spend_skill(&placed.player, code, cap, special_mode)
        {
            Ok(spend) => {
                let player = &mut placed.player;
                if let Some(slot) = player
                    .skill_points
                    .get_mut(usize::from(u8::from(spend.category)))
                {
                    *slot = spend.points;
                }
                if let Some(free) = player.skill_points.get_mut(FREE_SKILL_POINTS) {
                    *free = spend.free;
                }
                (true, spend.category)
            }
            Err(refusal @ PointRefusal::UnknownCategory(_)) => {
                self.point_violation(id, refusal);
                return;
            }
            Err(refusal) => {
                tracing::debug!(
                    character_id = placed.player.character.0,
                    %refusal,
                    "skill point refused"
                );
                match SkillPointCategory::try_from(code) {
                    Ok(category) => (false, category),
                    Err(_) => return,
                }
            }
        };
        self.reply(id, |p| {
            p.skill_point_change(success, category)
                .map(ProgressionCall::SkillPointChange)
        });
        if success && let Some(change) = self.refresh_player_stats(id) {
            self.push_progression_stats(id, change);
        }
        // No `SendSkillPoint` after a single point (P11-042: none of the 91 requests of the official
        // recording of 2026-12-22, 20 of them spent, was followed by one).
    }

    /// `AllStatPointPreset`: the five stats of a preset that only adds points, answered with
    /// `AllPointChangeClinet(0, …)` (it carries the free points and the five stats; guessed); a
    /// refused preset is not answered.
    fn stat_preset(&mut self, id: PlayerId, preset: [i32; 5]) {
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        match points::stat_preset(&placed.player, preset) {
            Ok((stats, free)) => {
                placed.player.stats = stats;
                placed.player.stat_points = free;
            }
            Err(refusal) => {
                tracing::debug!(
                    character_id = placed.player.character.0,
                    %refusal,
                    "stat preset refused"
                );
                return;
            }
        }
        let changed = self.refresh_player_stats(id);
        self.reply(id, |p| {
            p.all_point_change(ResetCode::Done)
                .map(ProgressionCall::AllPointChange)
        });
        if let Some(change) = changed {
            self.push_progression_stats(id, change);
        }
        self.tell_points(id, PointsShown::Stats);
    }

    /// `AllSkillPointPreset`: the four categories of a preset that only adds points, answered with
    /// `Client_SkillPointPresetResult` (success or not, with the values as they are now).
    fn skill_preset(&mut self, id: PlayerId, preset: [i32; 4]) {
        let cap = self.session.content.mechanics.count(CountKey::LevelCap);
        let special_mode = self.special_mode();
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let success = match points::skill_preset(&placed.player, preset, cap, special_mode) {
            Ok((categories, free)) => {
                let player = &mut placed.player;
                for (category, value) in points::CATEGORIES.iter().zip(categories) {
                    if let Some(slot) = player
                        .skill_points
                        .get_mut(usize::from(u8::from(*category)))
                    {
                        *slot = value;
                    }
                }
                if let Some(slot) = player.skill_points.get_mut(FREE_SKILL_POINTS) {
                    *slot = free;
                }
                true
            }
            Err(refusal) => {
                tracing::debug!(
                    character_id = placed.player.character.0,
                    %refusal,
                    "skill preset refused"
                );
                false
            }
        };
        self.reply(id, |p| {
            p.skill_preset_result(success)
                .map(ProgressionCall::SkillPresetResult)
        });
        if success && let Some(change) = self.refresh_player_stats(id) {
            self.push_progression_stats(id, change);
        }
        if success {
            self.tell_points(id, PointsShown::Skills);
        }
    }

    /// K403 (2): after a preset or a reset of the stats or the skill points, the player's own values as the
    /// client's `SendMyInfo` (stats, experience, free stat points) or `SendSkillPoint` (the skill point
    /// columns and the class) carry them (matrix-86 #54, #55). A single spent point and a level-up do not
    /// send them (measured, P11-042/P11-059: the official recordings of 2026-12-12, -22, -25 and -26 hold
    /// 97 stat points, 91 skill point requests and 41 level-ups and neither record); for a preset or a reset
    /// no recording shows them, so that moment stays `guessed`: after the answer of the change.
    pub(super) fn tell_points(&mut self, id: PlayerId, shown: PointsShown) {
        let content = std::sync::Arc::clone(&self.session.content);
        let cap = content.mechanics.count(CountKey::LevelCap);
        match shown {
            PointsShown::Stats => self.reply(id, |p| {
                // No row for the level: 0, as the client keeps it (`InitMaxExpValue`).
                let maximum = content
                    .levels
                    .maximum_experience(p.level, p.awake_level, cap)
                    .unwrap_or(ro_util::Exp(0));
                p.my_info(maximum).map(ProgressionCall::MyInfo)
            }),
            PointsShown::Skills => {
                self.reply(id, |p| {
                    p.skill_point_info().map(ProgressionCall::SkillPoints)
                });
            }
        }
    }

    /// Queues the reply `write` makes of player `id` (a write fault is logged).
    pub(super) fn reply(
        &mut self,
        id: PlayerId,
        write: impl FnOnce(&Player) -> Result<ProgressionCall, PlayerError>,
    ) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        match write(&placed.player) {
            Ok(call) => self.queue_progression_call(id, call),
            Err(error) => tracing::error!(
                character_id = placed.player.character.0,
                %error,
                "point reply not written"
            ),
        }
    }

    /// A refused request whose value is outside its enum: a client violation (R-SEC-3).
    fn point_violation(&mut self, id: PlayerId, refusal: PointRefusal) {
        if let Some(placed) = self.players.get(id) {
            tracing::debug!(
                character_id = placed.player.character.0,
                %refusal,
                "point request refused"
            );
        }
        self.record_client_violation(
            id,
            ViolationKind::MalformedPacket,
            Severity::Medium,
            "point request out of range",
        );
    }
}
