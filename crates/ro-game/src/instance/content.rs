//! New content in a running instance (Phase 8 Task 22, spec section 10): an edit of a GM or a reload
//! stores another [`Content`] in the shared [`ContentHandle`], and the instance finds it here.
//!
//! **When.** [`Instance::take_content`] looks once, before a tick's first input: a pointer is compared, with
//! no lock and no wait (R-ARCH-1), and the whole tick works with what it found. What the players carry
//! as sums of the old rows is counted again at the start of the same tick's apply phase
//! ([`Instance::recount_after_content`], R-ARCH-2). Every instance does this by itself, so two channels may
//! be a tick apart.
//!
//! **What is under way** when it happens:
//!
//! | | Before | After |
//! |---|---|---|
//! | **a fight** | blows and skills that landed stay as they were | the next blow, the landing of an open cast and arrows in the air count with the new rows; a running buff keeps the amounts it added and takes off the same ones; a cooldown keeps its end; a monster that stands keeps its maximum HP until it respawns, and its other values are new |
//! | **an open shop window** | nothing is reserved by it | a purchase costs what the row says when the request arrives. The client goes on showing the price of its own data |
//! | **a queued item transaction** | the plan holds its gold, items and serial numbers in figures | it is committed and carried out exactly as planned, at the old price; nothing is planned again |
//! | **what is worn** | maxima, attack, defence, weight limit from the old rows | counted again for every player in that tick, and told to the client when something moved |
//!
//! The clients have tables of their own. They are told of an edited **skill** or trigger row, at once and when
//! they enter (`UdpSession::queue_client_row`), so they show and use what the server counts with; for an item,
//! a set or a drop a player's client has no such message and goes on showing its own values.
//!
//! What was read once at the start stays until a restart: the level's actors and its spawn points. The web
//! shop's products follow a reload like every other row (P9-527).

use super::Instance;
use crate::unit::PlayerId;
use ro_content::{Content, ContentHandle};
use std::sync::Arc;

impl Instance {
    /// From now on every tick begins with the current content of `source`. Without it the instance keeps
    /// the content it was made with.
    pub fn follow_content(&mut self, source: ContentHandle) {
        self.content_source = Some(source);
    }

    /// Before a tick: takes the content of a reload, if there was one.
    pub(super) fn take_content(&mut self) {
        let Some(new) = self
            .content_source
            .as_ref()
            .and_then(|source| source.newer_than(&self.session.content))
        else {
            return;
        };
        // The handle holds the old one too, so letting go of it here frees nothing.
        self.replaced_content = Some(std::mem::replace(&mut self.session.content, new));
    }

    /// Apply phase, before the first effect: what was computed from the old content is computed again. Does
    /// nothing in a tick without a reload.
    pub(super) fn recount_after_content(&mut self) {
        let Some(old) = self.replaced_content.take() else {
            return;
        };
        let content = Arc::clone(&self.session.content);
        let cap = content.mechanics.gold_carry_cap();
        if cap != old.mechanics.gold_carry_cap() {
            self.item_deps.gold_carry_cap = cap;
        }
        let players: Vec<PlayerId> = self.players.keys().collect();
        self.tell_new_client_rows(&old, &content);
        self.tell_reload_magic();
        let mut changed = 0usize;
        for player in players {
            let moved = self.recount_player(player, &content);
            if moved {
                // A mount or a set may have become slower under the player.
                self.excuse_moves(player);
            }
            changed = changed.saturating_add(usize::from(moved));
        }
        tracing::info!(
            players = self.players.len(),
            changed,
            "the instance works with new content"
        );
    }

    /// Tells every client of the skill and trigger rows that are others now than in `old`: an edit's new values,
    /// and the old ones when it was taken back.
    fn tell_new_client_rows(&mut self, old: &Content, new: &Content) {
        let told: Vec<_> = new
            .client_rows
            .iter()
            .filter(|now| !old.client_rows.contains(now))
            .cloned()
            .collect();
        if told.is_empty() {
            return;
        }
        for placed in self.players.values_mut() {
            if let Some(session) = placed.conn.as_mut().and_then(|c| c.udp.as_mut()) {
                for row in &told {
                    session.queue_client_row(row);
                }
            }
        }
    }

    /// `ReloadMagicClinet()` to every joined client (K371): the server read its skill tables again. What the
    /// client reloads on it is an open RE question; it is told after every reload, guessed.
    fn tell_reload_magic(&mut self) {
        for placed in self.players.values_mut() {
            if let Some(session) = placed.conn.as_mut().and_then(|c| c.udp.as_mut()) {
                session.reload_magic();
            }
        }
    }

    /// The carried weight and the stats of `player` from `content`, told to the client when one moved;
    /// whether one did.
    fn recount_player(&mut self, player: PlayerId, content: &Content) -> bool {
        let Some(placed) = self.players.get_mut(player) else {
            return false;
        };
        let before = (placed.player.weight.carried, placed.player.weight.maximum);
        match placed.player.inventory.total_weight(&content.items) {
            Ok(weight) => {
                placed.player.weight.carried = i32::try_from(weight).unwrap_or(i32::MAX);
            }
            Err(error) => tracing::error!(
                character_id = placed.player.character.0,
                %error,
                "carried weight not computed after new content; the old one stays"
            ),
        }
        let stats = self.refresh_player_stats(player);
        let weight_moved = self
            .players
            .get(player)
            .is_some_and(|p| (p.player.weight.carried, p.player.weight.maximum) != before);
        if weight_moved {
            self.push_weight(player);
        }
        let stats_moved = stats.filter(|change| change.any);
        if let Some(change) = stats_moved {
            self.push_stats(player, change);
        }
        weight_moved || stats_moved.is_some()
    }
}
