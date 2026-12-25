//! What the finished quests of a player still owe it at the entry (Phase 5 Task 8, [`crate::quest::log`]).
//!
//! The turn-in stored the experience and battle points as owed, and the server or the answer was lost
//! before a save held them. The entry adds them before the login burst is written, so the client starts
//! with the right values and needs no record. The marks stay in the log until a save cleared them; a player
//! whose entry fails here has no save, so the next entry adds them again.

use ro_content::{Content, CountKey};
use ro_util::Exp;

use super::derived::BEFORE_ANY_EXPIRY;
use super::{Player, PlayerError, Shape, derive, recalc_terms};
use crate::combat::stats::ExternalBonuses;
use crate::progression::level;
use crate::progression::points::FREE_SKILL_POINTS;

impl Player {
    /// Adds the owed points of the quest log once, at the entry only, before
    /// [`Player::recalc_at_entry`].
    ///
    /// # Errors
    /// As [`Player::refresh_stats`], when the new level has no values.
    pub(crate) fn add_owed_quest_points(&mut self, content: &Content) -> Result<(), PlayerError> {
        let owed = self.quests.owed_points();
        if owed.is_empty() {
            return Ok(());
        }
        let before = self.level;
        // A turn-in gives both the total and the monthly battle points.
        // The save that names the mark pays them out of the quest's row: they are no difference of ours.
        self.credit_battle_points(owed.battle_points, owed.battle_points);
        let gained = level::apply(
            self,
            Exp(owed.experience),
            &content.levels,
            content.mechanics.count(CountKey::LevelCap),
        );
        self.level = gained.level;
        self.exp = gained.exp;
        self.stat_points = gained.stat_points;
        if let Some(free) = self.skill_points.get_mut(FREE_SKILL_POINTS) {
            *free = gained.skill_points;
        }
        if self.level != before {
            // The burst's first MP record carries the maximum without items.
            let shape = Shape {
                class: self.class,
                race: self.race,
                level: self.level,
                stats: self.stats,
                posture: self.activity.posture,
                awake_level: self.awake_level,
            };
            let mut terms = recalc_terms(content);
            terms.full_gm = self.authority == super::Authority::AuthorityGameMaster;
            let bare = derive(
                &shape,
                None,
                &ExternalBonuses::default(),
                content,
                &terms,
                BEFORE_ANY_EXPIRY,
            )?;
            self.base_max_mana = bare.max_mana;
        }
        tracing::info!(
            character_id = self.character.0,
            experience = gained.credited.0,
            battle_points = owed.battle_points,
            level = self.level,
            "points a finished quest still owed were given"
        );
        Ok(())
    }
}
