//! The friends and the party board seen from an instance (Phase 6 Tasks 8 and 14,
//! [`crate::social::companions`]): the cards of the players here, the mark of who has an entry on the
//! board, the question to a leader, the away mark.

use std::time::{Duration, Instant};

use ro_protocol::TcpMessage;
use ro_util::CharacterId;

use super::Instance;
use crate::moderation::punishment::Forbidden;
use crate::social::companions::{CompanionCall, CompanionRpc};
use crate::social::finder::{FinderRefusal, SeekState, Word};
use crate::social::roster::Card;
use crate::social::{Asker, ClanCommand};
use crate::unit::{PlayerId, UnitRef};

/// The least time between two questions of a player to leaders: 1 second (`guessed`). A faster client is
/// not answered.
const ASK_INTERVAL: Duration = Duration::from_secs(1);

/// The least time between two windows of a whisper: half a second (`guessed`).
const WHISPER_INTERVAL: Duration = Duration::from_millis(500);

/// What the friends and the party board know of a player in this stay.
#[derive(Debug, Default)]
pub(in crate::instance) struct Companion {
    /// The card they have; `None` until they took one.
    card: Option<Card>,
    last_asked_at: Option<Instant>,
    last_whisper_at: Option<Instant>,
    is_away: bool,
}

impl Instance {
    /// Apply phase, end: shows the cards that are new or changed; one that was not taken is shown again on
    /// the next tick.
    pub(super) fn report_cards(&mut self) {
        let Some(companions) = self.session.transfers.companions() else {
            return;
        };
        for placed in self.players.values_mut() {
            let clan = placed.social.clan();
            let shown = placed.social.companion.card.as_ref();
            if shown.is_some_and(|card| card.shows(&placed.player, clan)) {
                continue;
            }
            let card = Card::of(&placed.player, clan);
            // The window of the clan's members shows the same; both are told again when one did not take it.
            let clans = clan.and(self.session.transfers.social());
            let is_seen = clans.is_none_or(|ports| {
                let by = Asker {
                    character: placed.player.character,
                    admission: placed.admission,
                };
                let seen = ClanCommand::Seen {
                    class: i32::from(card.class),
                    level: card.level,
                    awake_level: card.awake_level,
                };
                ports.clan.send(by, seen)
            });
            if companions.card(&card) && is_seen {
                placed.social.companion.card = Some(card);
            }
        }
    }

    /// A word of the party board for the player `id`.
    pub(super) fn on_board_word(&mut self, id: PlayerId, word: Word) {
        match word {
            Word::State(state) => self.set_seeking(id, state),
            Word::Asks(card) => match CompanionCall::asks(&card) {
                Some(call) => self.queue_companion_call(id, call),
                None => tracing::warn!(
                    character_id = card.character.0,
                    "a player no client can show asked a leader"
                ),
            },
            Word::Refused(reason) => self.service_line(id, reason.text(), false),
            Word::Whisper { card, to } => {
                let call = CompanionCall::whisper(card.as_deref(), &to.name, &to.text);
                self.queue_companion_call(id, call);
            }
        }
    }

    /// The mark over the player's head, for itself and whoever sees it.
    fn set_seeking(&mut self, id: PlayerId, state: SeekState) {
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        if placed.player.seeking == state {
            return;
        }
        placed.player.seeking = state;
        let record = TcpMessage::PartySeekingSet(placed.player.party_seeking());
        self.queue_tcp(id, record.clone());
        for viewer in self.observers_of(UnitRef::Player(id)) {
            if viewer != id {
                self.queue_tcp(viewer, record.clone());
            }
        }
    }

    /// Apply phase: a request of the player's client.
    pub(super) fn on_companion_rpc(&mut self, id: PlayerId, request: CompanionRpc) {
        if matches!(request, CompanionRpc::AskLeader(_)) && self.is_refused(id, Forbidden::Party) {
            return;
        }
        let now = self.tick_at;
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let by = Asker {
            character: placed.player.character,
            admission: placed.admission,
        };
        let state = &mut placed.social.companion;
        match request {
            CompanionRpc::AskLeader(leader) => {
                let is_early = state
                    .last_asked_at
                    .is_some_and(|at| now.saturating_duration_since(at) < ASK_INTERVAL);
                if is_early {
                    tracing::debug!(character_id = by.character.0, "leader asked too fast");
                    return;
                }
                state.last_asked_at = Some(now);
                let leader = CharacterId(i64::from(leader));
                let is_sent = self
                    .session
                    .transfers
                    .companions()
                    .is_some_and(|companions| companions.finder.ask_leader(by, leader));
                if !is_sent {
                    self.service_line(id, FinderRefusal::Busy.text(), false);
                }
            }
            // The board knows better: only the end of an entry is taken from here.
            CompanionRpc::Seeking(state) => {
                let is_end = state == u8::from(SeekState::None);
                if is_end
                    && placed.player.seeking != SeekState::None
                    && let Some(companions) = self.session.transfers.companions()
                {
                    companions.finder.take_off(by.character);
                }
            }
            CompanionRpc::Whisper(to) => {
                let is_early = state
                    .last_whisper_at
                    .is_some_and(|at| now.saturating_duration_since(at) < WHISPER_INTERVAL);
                if is_early {
                    tracing::debug!(character_id = by.character.0, "whispers opened too fast");
                    return;
                }
                state.last_whisper_at = Some(now);
                let companions = self.session.transfers.companions();
                if !companions.is_some_and(|companions| companions.finder.whisper(by, to)) {
                    self.service_line(id, FinderRefusal::Busy.text(), false);
                }
            }
            CompanionRpc::Away(is_away) => {
                if state.is_away != is_away {
                    state.is_away = is_away;
                    self.queue_companion_call(id, CompanionCall::Away(is_away));
                }
            }
        }
    }

    fn queue_companion_call(&mut self, id: PlayerId, call: CompanionCall) {
        match self.udp_session_mut(id) {
            Some(session) => session.queue_companion_call(call),
            None => tracing::debug!(player = ?id, "party board call without a udp session dropped"),
        }
    }
}
