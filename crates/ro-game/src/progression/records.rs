//! The progression records the player writes (R-PROTO-6) and the RPCs the instance queues on a UDP
//! session ([`ProgressionCall`]).
//!
//! | Record | Values | Status |
//! |---|---|---|
//! | `UpdateExpClinet(iExp)` | the counter after the change, absolute | verified (body, `fpl` §1.4; 19 kills and one death of the official session) |
//! | `ChangeExpClinet(iExp)` | the signed change | verified (same) |
//! | `ChangePlayerLvlClinet(Level, AwakeLevel, newPoints, newSkillPointFree, exp, newExp)` | absolute totals; `newExp` the maximum of the new level | verified; `newExp` observed (9 of 9 level-ups, official recording 2026-12-22) |
//! | `ChangePlayerLvlMultiCast()` | none | verified (no parameter) |
//! | `ChangePlayerLevelMulticast(NewValue, NewAwakeValue)` | the new level and awake level | `NewValue` observed once (D6B-D2 frame 56309), `NewAwakeValue` guessed |
//! | `PointChangeClinet(NewPoint, TypeValue, newTypeValue)` | free stat points, the stat, its value | guessed (names only) |
//! | `AllPointChangeClinet(succes, newTotalPoint, byStr … byCha)` | the reset's code; done: the free points and the five stats, refused: all 0 | verified (body `0x145776F20`, `fpl` §3.1) |
//! | `SkillPointChangeClinet(succes, TypeValue, FreeSkillPoint, newTypeValue)` | 1 or 0, the category, the free points and the category's points after the request | verified (body `0x1457C24B0` → `0x145505640`, K184) |
//! | `AllSkillPointChangeClinet(succes, NewSkillPoint)` | the reset's code ([`SkillResetCode`]), free skill points | verified (body `0x145777380` → `0x1454EFCF0`, K184) |
//! | `Client_SkillPointPresetResult(bSuccess, UseablePoints, Cat1 … CatMaster)` | the result, free points, the four categories | guessed (names only) |
//! | `SendMyInfo(StatSta … StatInt, exp, MaxExp, StatPoint)` | the five stats, the counter and the level's maximum as decimal texts, the free stat points; sent after a stat preset or reset (K403 (2)), not after a single point or a level-up (measured: official recordings 2026-12-12 to -26, P11-059) | layout and handler verified (matrix-86 #54); the moment after a preset or reset and the decimal text `guessed` |
//! | `SendSkillPoint(SkillPoint[], Class)` | every `skill_point` column in order as one byte each, the class; sent after a skill preset or reset (K403 (2)), not after a single point or a level-up (measured: official recordings 2026-12-12 to -26, P11-042) | layout and handler verified (matrix-86 #55: `SetSkillPoint(index, value)` per element); the moment after a preset or reset and the column order `guessed` |

use ro_protocol::enums::{PlayerStatType, SkillPointCategory};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_util::Exp;

use super::points::{self, FREE_SKILL_POINTS, ResetCode, SkillResetCode};
use crate::player::{Player, PlayerError};
use crate::unit::PlayerId;

/// The pawn a multicast is written on: the connection's own, or another player's channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PawnTarget {
    /// The connection's own pawn.
    Own,
    /// Another player's pawn (its channel on this connection).
    Remote(PlayerId),
}

/// A progression RPC queued on a player's UDP session in apply, written in the replicate phase once
/// the join is written; each is reliable as its catalog record says.
#[derive(Debug, Clone, PartialEq)]
pub enum ProgressionCall {
    /// `UpdateExpClinet` on the own pawn.
    UpdateExp(pawn::UpdateExpClinetParams),
    /// `ChangeExpClinet` on the own pawn.
    ChangeExp(pawn::ChangeExpClinetParams),
    /// `ChangePlayerLvlClinet` on the own pawn.
    LevelChange(pawn::ChangePlayerLvlClinetParams),
    /// `ChangePlayerLvlMultiCast` on a pawn.
    LevelMultiCast(PawnTarget),
    /// `ChangePlayerLevelMulticast` on a pawn.
    LevelMulticast(PawnTarget, pawn::ChangePlayerLevelMulticastParams),
    /// `PointChangeClinet` on the own pawn.
    PointChange(pawn::PointChangeClinetParams),
    /// `AllPointChangeClinet` on the own pawn.
    AllPointChange(pawn::AllPointChangeClinetParams),
    /// `SkillPointChangeClinet` on the own pawn.
    SkillPointChange(pawn::SkillPointChangeClinetParams),
    /// `AllSkillPointChangeClinet` on the own pawn.
    AllSkillPointChange(pawn::AllSkillPointChangeClinetParams),
    /// `Client_SkillPointPresetResult` on the own pawn.
    SkillPresetResult(pawn::ClientSkillPointPresetResultParams),
    /// `SendMyInfo` on the own pawn.
    MyInfo(pawn::SendMyInfoParams),
    /// `SendSkillPoint` on the own pawn.
    SkillPoints(pawn::SendSkillPointParams),
}

impl ProgressionCall {
    /// The RPC's name, for logs.
    pub fn name(&self) -> &'static str {
        match self {
            Self::UpdateExp(_) => pawn::UpdateExpClinetParams::NAME,
            Self::ChangeExp(_) => pawn::ChangeExpClinetParams::NAME,
            Self::LevelChange(_) => pawn::ChangePlayerLvlClinetParams::NAME,
            Self::LevelMultiCast(_) => pawn::ChangePlayerLvlMultiCastParams::NAME,
            Self::LevelMulticast(..) => pawn::ChangePlayerLevelMulticastParams::NAME,
            Self::PointChange(_) => pawn::PointChangeClinetParams::NAME,
            Self::AllPointChange(_) => pawn::AllPointChangeClinetParams::NAME,
            Self::SkillPointChange(_) => pawn::SkillPointChangeClinetParams::NAME,
            Self::AllSkillPointChange(_) => pawn::AllSkillPointChangeClinetParams::NAME,
            Self::SkillPresetResult(_) => pawn::ClientSkillPointPresetResultParams::NAME,
            Self::MyInfo(_) => pawn::SendMyInfoParams::NAME,
            Self::SkillPoints(_) => pawn::SendSkillPointParams::NAME,
        }
    }
}

/// `value` as the `u8` of the field `field`.
fn byte(value: i32, field: &'static str) -> Result<u8, PlayerError> {
    u8::try_from(value).map_err(|_| PlayerError::OutOfRange(field))
}

/// `value` as the `u16` of the field `field`.
fn word(value: i32, field: &'static str) -> Result<u16, PlayerError> {
    u16::try_from(value).map_err(|_| PlayerError::OutOfRange(field))
}

impl Player {
    /// The free skill points (`skill_point0`).
    pub fn free_skill_points(&self) -> i32 {
        self.skill_points
            .get(FREE_SKILL_POINTS)
            .copied()
            .unwrap_or(0)
    }

    /// `SendMyInfo`: the five stats, the counter and `maximum` (the experience the level needs) as decimal
    /// texts, and the free stat points. The client writes them into its own stat fields and calls
    /// `SetExpValue` / `SetMaxExpValue` with the texts (matrix-86 #54; the decimal form is `guessed`).
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a stat does not fit its byte.
    pub fn my_info(&self, maximum: Exp) -> Result<pawn::SendMyInfoParams, PlayerError> {
        let stats = &self.stats;
        Ok(pawn::SendMyInfoParams {
            stat_sta: Some(byte(stats.stamina, "StatSta")?),
            stat_str: Some(byte(stats.strength, "StatStr")?),
            stat_cha: Some(byte(stats.charisma, "StatCha")?),
            stat_dex: Some(byte(stats.dexterity, "StatDex")?),
            stat_int: Some(byte(stats.intelligence, "StatInt")?),
            exp: Some(ro_protocol::FString::new(&self.exp.0.to_string())),
            max_exp: Some(ro_protocol::FString::new(&maximum.0.to_string())),
            stat_point: Some(self.stat_points),
        })
    }

    /// `SendSkillPoint(SkillPoint, Class)`: every `skill_point` column in order (the free points first, then one
    /// per tree), one byte each, and the class. The client sets its class, then calls `SetSkillPoint(index, value)`
    /// for each element (matrix-86 #55; that its indexes are the columns' order is `guessed`).
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a column does not fit its byte.
    pub fn skill_point_info(&self) -> Result<pawn::SendSkillPointParams, PlayerError> {
        let points = self
            .skill_points
            .iter()
            .map(|value| byte(*value, "SkillPoint"))
            .collect::<Result<Vec<u8>, _>>()?;
        Ok(pawn::SendSkillPointParams {
            skill_point: Some(points),
            class: Some(u8::from(self.class)),
        })
    }

    /// `UpdateExpClinet(iExp)`: the counter as it is now.
    pub fn update_exp(&self) -> pawn::UpdateExpClinetParams {
        pawn::UpdateExpClinetParams {
            i_exp: Some(self.exp.0),
        }
    }

    /// `ChangeExpClinet(iExp)`: the signed change `delta` (negative for a loss).
    pub fn change_exp(delta: i64) -> pawn::ChangeExpClinetParams {
        pawn::ChangeExpClinetParams { i_exp: Some(delta) }
    }

    /// `ChangePlayerLvlClinet`: the player's level, awake level, free stat and skill points and
    /// counter as they are now (absolute, `fpl` §1.4; the counter may lie above the maximum);
    /// `newExp` is `maximum`, the experience the level holds now needs (observed).
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn level_change(
        &self,
        maximum: Exp,
    ) -> Result<pawn::ChangePlayerLvlClinetParams, PlayerError> {
        Ok(pawn::ChangePlayerLvlClinetParams {
            level: Some(byte(self.level, "Level")?),
            awake_level: Some(byte(self.awake_level, "AwakeLevel")?),
            new_points: Some(self.stat_points),
            new_skill_point_free: Some(byte(self.free_skill_points(), "newSkillPointFree")?),
            exp: Some(u64::try_from(self.exp.0).map_err(|_| PlayerError::OutOfRange("exp"))?),
            new_exp: Some(maximum.0),
        })
    }

    /// `ChangePlayerLevelMulticast(NewValue, NewAwakeValue)`: the level and awake level now.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn level_multicast(&self) -> Result<pawn::ChangePlayerLevelMulticastParams, PlayerError> {
        Ok(pawn::ChangePlayerLevelMulticastParams {
            new_value: Some(byte(self.level, "NewValue")?),
            new_awake_value: Some(byte(self.awake_level, "NewAwakeValue")?),
        })
    }

    /// `PointChangeClinet(NewPoint, TypeValue, newTypeValue)`: the free stat points, the stat and
    /// its value now.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn point_change(
        &self,
        stat: PlayerStatType,
    ) -> Result<pawn::PointChangeClinetParams, PlayerError> {
        let value =
            points::stat_of(&self.stats, stat).ok_or(PlayerError::OutOfRange("TypeValue"))?;
        Ok(pawn::PointChangeClinetParams {
            new_point: Some(self.stat_points),
            type_value: Some(u8::from(stat)),
            new_type_value: Some(byte(value, "newTypeValue")?),
        })
    }

    /// `AllPointChangeClinet(succes, newTotalPoint, byStr … byCha)`: the reset's `code`, the free
    /// stat points and the five stats now; a refusal carries 0 in every value, as the body's
    /// refusal paths do (`0x145776F20`: `esi` 0 into every argument).
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn all_point_change(
        &self,
        code: ResetCode,
    ) -> Result<pawn::AllPointChangeClinetParams, PlayerError> {
        if code != ResetCode::Done {
            return Ok(pawn::AllPointChangeClinetParams {
                succes: Some(code.code()),
                new_total_point: Some(0),
                by_str: Some(0),
                by_sta: Some(0),
                by_dex: Some(0),
                by_int: Some(0),
                by_cha: Some(0),
            });
        }
        let s = &self.stats;
        Ok(pawn::AllPointChangeClinetParams {
            succes: Some(code.code()),
            new_total_point: Some(self.stat_points),
            by_str: Some(word(s.strength, "byStr")?),
            by_sta: Some(word(s.stamina, "bySta")?),
            by_dex: Some(word(s.dexterity, "byDex")?),
            by_int: Some(word(s.intelligence, "byInt")?),
            by_cha: Some(word(s.charisma, "byCha")?),
        })
    }

    /// `SkillPointChangeClinet(succes, TypeValue, FreeSkillPoint, newTypeValue)`: whether the point
    /// was spent, the category, the free skill points and the category's points now.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn skill_point_change(
        &self,
        success: bool,
        category: SkillPointCategory,
    ) -> Result<pawn::SkillPointChangeClinetParams, PlayerError> {
        let points = self
            .skill_points
            .get(usize::from(u8::from(category)))
            .copied()
            .ok_or(PlayerError::OutOfRange("TypeValue"))?;
        Ok(pawn::SkillPointChangeClinetParams {
            succes: success,
            type_value: Some(u8::from(category)),
            free_skill_point: Some(byte(self.free_skill_points(), "FreeSkillPoint")?),
            new_type_value: Some(byte(points, "newTypeValue")?),
        })
    }

    /// `AllSkillPointChangeClinet(succes, NewSkillPoint)`: the reset's code and the free skill
    /// points now.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn all_skill_point_change(
        &self,
        code: SkillResetCode,
    ) -> Result<pawn::AllSkillPointChangeClinetParams, PlayerError> {
        Ok(pawn::AllSkillPointChangeClinetParams {
            succes: Some(code.code()),
            new_skill_point: Some(byte(self.free_skill_points(), "NewSkillPoint")?),
        })
    }

    /// `Client_SkillPointPresetResult(bSuccess, UseablePoints, Cat1Points … CatMasterPoints)`.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn skill_preset_result(
        &self,
        success: bool,
    ) -> Result<pawn::ClientSkillPointPresetResultParams, PlayerError> {
        let at = |category: SkillPointCategory, field: &'static str| {
            self.skill_points
                .get(usize::from(u8::from(category)))
                .copied()
                .ok_or(PlayerError::OutOfRange(field))
                .and_then(|v| byte(v, field))
        };
        Ok(pawn::ClientSkillPointPresetResultParams {
            b_success: success,
            useable_points: Some(byte(self.free_skill_points(), "UseablePoints")?),
            cat1_points: Some(at(SkillPointCategory::SkillPointCat1, "Cat1Points")?),
            cat2_points: Some(at(SkillPointCategory::SkillPointCat2, "Cat2Points")?),
            cat3_points: Some(at(SkillPointCategory::SkillPointCat3, "Cat3Points")?),
            cat_master_points: Some(at(SkillPointCategory::SkillPointMaster, "CatMasterPoints")?),
        })
    }
}
