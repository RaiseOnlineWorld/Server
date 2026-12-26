//! The titles in an instance (Phase 7 Task 26, [`crate::player::titles`]): World's word on one character,
//! the recalc and what its client is told.

use super::Instance;
use crate::options::OptionCall;
use crate::world::ranking::title::TitleUpdate;

impl Instance {
    /// Apply of [`crate::effect::Effect::Titles`]: the titles and the places above the head, and when a title
    /// changed the recalc and the bonus window; nothing for a character that left. Players that see the character
    /// already read the new places with its next spawn on their screen: the one record that names a change,
    /// `Client_KingTitleChange`, is not sent before its width is proven.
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
        if !placed.player.set_titles(&update.titles) {
            return;
        }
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
    }
}
