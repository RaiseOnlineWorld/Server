//! What a punished player may not do here (Phase 6 Task 19, [`crate::moderation`]). The gates ask with every
//! request, in memory, so a punishment ends by itself at its time.
//!
//! | Forbidden | Asked at |
//! |---|---|
//! | to play | once a second: the player is disconnected, with its final save |
//! | to trade | a request, its answer, the confirmation; an open window closes |
//! | the merchant | opening a stall, a hired merchant and orders, buying at each of them, the My Orders box; an open stall closes. What was listed before stays and may be taken back |
//! | a party | an invitation, its answer, a question to the leader of a board entry |
//! | to speak | an item shown in the chat, founding or renaming a clan (free text), its notice. The chat service asks for its lines itself |
//!
//! The clan socket's requests (founding, description, an entry of the party board) ask World ([`crate::world::WorldHandle::punishments_of`]).
//!
//! **What the player hears** is the client's own line for the punishment, with its end
//! ([`crate::moderation::punishment::Punishments::notice`]).

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use jiff::Timestamp;
use ro_protocol::enums::EPunishmentTypes as Kind;
use ro_protocol::rpcs::social_system_component_c::ReportPmChatParams;
use ro_util::CharacterId;

use super::{Instance, InstanceInput, LeaveReason};
use crate::moderation::punishment::{Forbidden, Punishments};
use crate::moderation::report::{ReportLimit, ReportRequest};
use crate::options::OptionCall;
use crate::unit::PlayerId;
use crate::world::AdmissionId;

/// How often the instance looks for players who may not play any more (ours).
const LOOK_INTERVAL: Duration = Duration::from_secs(1);
/// How long the punishments of a player who is not in yet are kept (ours): World sends them the moment it admits
/// the player, whose join may still be on its way.
const KEPT: Duration = Duration::from_secs(60);

/// New punishments of a player who is not in yet.
#[derive(Debug)]
struct Waiting {
    admission: AdmissionId,
    version: u64,
    punishments: Arc<Punishments>,
    since: Instant,
}

/// The moderation of an instance.
#[derive(Debug, Default)]
pub(super) struct Moderation {
    waiting: BTreeMap<CharacterId, Waiting>,
    looked_at: Option<Instant>,
    /// The reports about chat of the players here.
    reports: ReportLimit,
}

impl Instance {
    /// The wall clock.
    pub(super) fn wall_time(&self) -> Timestamp {
        Timestamp::from_millisecond(self.clock.unix_millis()).unwrap_or(Timestamp::UNIX_EPOCH)
    }

    /// Whether a punishment of the player `id` forbids now what `kind` names. For every kind of the client's
    /// enum: one of everything contains each but the login.
    pub(super) fn is_forbidden(&self, id: PlayerId, kind: Kind) -> bool {
        self.players
            .get(id)
            .is_some_and(|placed| placed.player.punishments.active(kind, self.wall_time()))
    }

    /// [`Self::is_forbidden`] for a gate of this phase.
    pub(super) fn forbids(&self, id: PlayerId, what: Forbidden) -> bool {
        self.is_forbidden(id, what.kind())
    }

    /// Whether the player `id` may not do `what`, which it is told then.
    pub(super) fn is_refused(&mut self, id: PlayerId, what: Forbidden) -> bool {
        let now = self.wall_time();
        let notice = self.players.get(id).and_then(|placed| {
            let zone = placed.player.server_zone;
            placed.player.punishments.notice(what.kind(), now, zone)
        });
        let Some(notice) = notice else {
            return false;
        };
        tracing::debug!(?id, ?what, "punished: refused");
        if let Some(session) = self.udp_session_mut(id) {
            session.queue_option_call(OptionCall::Forbidden(Box::new(notice)));
        }
        true
    }

    /// Apply phase, once at its end, after the joins and leaves: takes what World sent, and disconnects who may
    /// not play any more.
    pub(super) fn punishment_pass(&mut self) {
        let now = self.tick_at;
        let mut is_new = false;
        for slot in &mut self.inputs {
            if !matches!(slot, Some(InstanceInput::Punished { .. })) {
                continue;
            }
            let Some(InstanceInput::Punished {
                character,
                admission,
                version,
                punishments,
            }) = slot.take()
            else {
                continue;
            };
            is_new = true;
            let waiting = &mut self.moderation.waiting;
            // Two changes may arrive the wrong way round.
            let is_older = waiting
                .get(&character)
                .is_some_and(|other| other.admission == admission && other.version > version);
            if !is_older {
                let news = Waiting {
                    admission,
                    version,
                    punishments,
                    since: now,
                };
                waiting.insert(character, news);
            }
        }
        self.take_punishments(now);
        let is_due = self
            .moderation
            .looked_at
            .is_none_or(|at| now.saturating_duration_since(at) >= LOOK_INTERVAL);
        if !is_new && !is_due {
            return;
        }
        self.moderation.looked_at = Some(now);
        let banned: Vec<PlayerId> = self
            .players
            .iter()
            .map(|(id, _)| id)
            .filter(|id| self.forbids(*id, Forbidden::Login))
            .collect();
        for id in banned {
            tracing::info!(?id, "disconnected: the player is banned");
            self.remove_player(id, LeaveReason::Kicked);
        }
    }

    fn take_punishments(&mut self, now: Instant) {
        let players = &mut self.players;
        let by_character = &self.by_character;
        self.moderation.waiting.retain(|character, news| {
            let placed = by_character
                .get(character)
                .and_then(|id| players.get_mut(*id));
            match placed {
                Some(placed) if placed.admission == news.admission => {
                    if news.version > placed.punished_version {
                        placed.punished_version = news.version;
                        placed.player.punishments = Arc::clone(&news.punishments);
                    }
                    false
                }
                _ => now.saturating_duration_since(news.since) < KEPT,
            }
        });
    }

    /// `ReportPMChat`: hands the report to the task that keeps it. The client has no message for an answer, so
    /// none is given.
    pub(super) fn on_chat_report(&mut self, id: PlayerId, params: &ReportPmChatParams) {
        let now = self.wall_time();
        let Some(reporter) = self.players.get(id).map(|placed| placed.player.character) else {
            return;
        };
        let request = match ReportRequest::read(reporter, params, now) {
            Ok(request) => request,
            Err(refusal) => {
                tracing::debug!(character_id = reporter.0, %refusal, "no chat report");
                return;
            }
        };
        if !self.moderation.reports.take(reporter, now) {
            tracing::debug!(
                character_id = reporter.0,
                "chat reports over the hourly limit"
            );
            return;
        }
        let port = self.session.transfers.reports();
        if !port.is_some_and(|port| port.send(request)) {
            tracing::error!(character_id = reporter.0, "chat report lost");
        }
    }
}
