//! The titles in an instance (Phase 7 Task 26, [`crate::player::titles`]): World's word on one character,
//! the recalc and what its client is told.

use super::Instance;
use crate::options::OptionCall;
use crate::player::titles::king_title_change;
use crate::world::ranking::title::TitleUpdate;

impl Instance {
    /// Apply of [`crate::effect::Effect::Titles`]: the titles and the places above the head, and when a title
    /// changed the recalc and the bonus window; nothing for a character that left. Players that see the character
    /// already read the new places with its next spawn on their screen; its own client hears a changed king's title
    /// (`Client_KingTitleChange`).
    pub(super) fn set_titles(&mut self, update: &TitleUpdate) {
        let Some(id) = self.player_id(update.character) else {
            tracing::debug!(
                character_id = update.character.0,
                "titles of a character that left"
            );
            return;
        };
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let king_before = placed.player.king_title;
        if !placed.player.set_titles(&update.titles) {
            return;
        }
        let king_change = king_title_change(king_before, update.titles.king);
        tracing::info!(
            character_id = update.character.0,
            ranks = ?update.titles.ranks,
            king_title = update.titles.king.map(|title| title.get()),
            "titles changed"
        );
        if let Some(change) = self.refresh_player_stats(id) {
            self.push_progression_stats(id, change);
        }
        let window = self
            .players
            .get(id)
            .map(|placed| Box::new(placed.player.external_bonus_info()));
        if let (Some(window), Some(session)) = (window, self.udp_session_mut(id)) {
            session.queue_option_call(OptionCall::ExternalBonus(window));
        }
        if let (Some(change), Some(session)) = (king_change, self.udp_session_mut(id)) {
            session.queue_option_call(OptionCall::KingTitle(change));
        }
    }
}
