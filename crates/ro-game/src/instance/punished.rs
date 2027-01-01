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
//! | to attack or cast (kind 5, Phase 8 Task 19) | a basic attack, a skill's cast and an arrow's release ([`crate::combat::on_request`], [`crate::magic::gates::punished`]) |
//! | to teleport (kind 9, Phase 8 Task 19) | a town return, a gate, a skill or scroll that moves the player, a member's summon; judged again at apply. A GM's move passes, and a channel change is not asked (K364 (2)). The client is told the block's start and end (`Client_TeleportBlockStatusRep`, K365 (4)) |
//! | to gather, fish, exchange at the crafting table, dismantle (kinds 10, 11, 13, 22) | the item service's request ([`crate::item::service::ServiceRpc::punished_action`]) |
//! | to take a drop (kind 12) | `TryToLootBox`, `LootItem`, the Magical Looter |
//! | the item exchange (kind 17, guessed: the Fortune Teller's `Server_ExchangeItemRun`) | the opening, whose wheel gets its refusal |
//! | to upgrade (kind 14) | an upgrade at the anvil and in the accessory and rewindable windows; a preview passes |
//! | to sell to or buy from an NPC (kinds 15, 16) | `SendServerShopSelling`, `SendServerShopBuying` |
//! | to earn experience or battle points (kinds 18, 19) | every gain of a kill (no line: a gain is no request); a quest's owed experience is the player's already |
//! | the spin, event gifts, dungeons, the bank (kinds 23, 20, 25, 26, 30) | Phase 7's gates, [`Forbidden`] |
//! | the Castle War, the Titan War (kinds 27, 28) | the seat and base requests of their zones carry the punishment (`instance::event::world`, `instance::event::five_clan`) |
//! | Sevenfold (kind 29) | not yet: its zone entry is not wired into an instance (the rule takes `is_punished` already, `event::sevenfold`) |
//!
//! **Titan's Arena** forbids every teleport of a player's own wish while its fight runs in the zone, as a teleport
//! punishment does (RE-TA-4 bffa5cb65: the official teleport-off is a server-side refusal; the client's flags are not
//! replicated); a GM's move and the fight's own put-out pass.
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
use crate::buff::BuffType;
use crate::moderation::punishment::{Forbidden, Punishments};
use crate::moderation::report::{ReportLimit, ReportRequest};
use crate::options::OptionCall;
use crate::punished_action::PunishedAction;
use crate::unit::PlayerId;
use crate::world::AdmissionId;
use crate::zone::udp_join::UdpSession;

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
        self.tell_forbidden(id, what.kind())
    }

    /// Whether a punishment of the player `id` forbids `action` now: a gate of Phase 8 Task 19
    /// ([`PunishedAction`]), asked in memory like those of Phase 6 (K171). A teleport is also forbidden in the zone
    /// of a running Titan's Arena fight (the official rules: "teleport is disabled in the event"; that it goes the
    /// punishment's way, with its refusal and the client's block flag, follows RE-TA-4 bffa5cb65: the server refuses,
    /// and `Client_TeleportBlockStatusRep` carries only the block flag, RE-TA-5).
    pub(crate) fn forbids_action(&self, id: PlayerId, action: PunishedAction) -> bool {
        self.is_forbidden(id, action.kind())
            || (action == PunishedAction::Teleport && self.five_clan_forbids_teleport(id))
    }

    /// [`Self::forbids_action`] for a Summoning Scroll (warp 35) the player `id` casts or is brought by: a teleport
    /// punishment forbids it; in Titan's Arena it is allowed (F20957 rule 9) but for a player in a base (rule 7,
    /// [`Self::five_clan_forbids_party_summon`]), where the other teleports stay off.
    pub fn forbids_party_summon(&self, id: PlayerId) -> bool {
        self.is_forbidden(id, PunishedAction::Teleport.kind())
            || self.five_clan_forbids_party_summon(id)
    }

    /// Apply of [`crate::effect::Effect::PunishedNotice`]: the player `id` is told the client's line of the
    /// punishment that forbids `action`; nothing when none holds by now.
    pub(super) fn tell_punished(&mut self, id: PlayerId, action: PunishedAction) {
        self.tell_forbidden(id, action.kind());
    }

    /// Apply phase: whether a teleport punishment (kind 9, or 24) keeps the player `id` from a teleport of its
    /// own wish now. It hears s2c 0x38 [`crate::teleport::RejectReason::Blocked`], as under `TP Block`, and the client's line of
    /// the punishment. A GM's move never asks (Phase 8 Task 19).
    pub(super) fn refuses_punished_teleport(&mut self, id: PlayerId) -> bool {
        if !self.forbids_action(id, PunishedAction::Teleport) {
            return false;
        }
        let Some(placed) = self.players.get(id) else {
            return false;
        };
        tracing::debug!(
            character_id = placed.player.character.0,
            "teleport refused: a teleport punishment holds the player"
        );
        let msg = crate::teleport::town::blocked_refusal(&placed.player);
        self.queue_tcp(id, msg);
        self.tell_punished(id, PunishedAction::Teleport);
        true
    }

    /// Whether a punishment of the player `id` forbids what `kind` names now; the player is told then.
    fn tell_forbidden(&mut self, id: PlayerId, kind: Kind) -> bool {
        let now = self.wall_time();
        let notice = self.players.get(id).and_then(|placed| {
            let zone = placed.player.server_zone;
            placed.player.punishments.notice(kind, now, zone)
        });
        let Some(notice) = notice else {
            return false;
        };
        tracing::debug!(?id, ?kind, "punished: refused");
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
        self.tell_teleport_punishments(now);
    }

    /// K365 (4): `Client_TeleportBlockStatusRep(true)` on the pawn of a joined player once a teleport
    /// punishment (kind 9 or 24, the jail's included) holds it, `(false)` once none does. The client keeps one
    /// flag for this and `TP Block` (P9-152): while the buff holds, its landing told the client already and its
    /// end tells it, so nothing is pushed here then; and the buff's end pushes no `(false)` while a punishment
    /// holds ([`Self::is_teleport_punishment_told`]). Asked with the look of [`LOOK_INTERVAL`], so a start or an
    /// end reaches the client within a second (ours); a new pawn (each join) is told again.
    fn tell_teleport_punishments(&mut self, now: Instant) {
        let changed: Vec<(PlayerId, bool)> = self
            .players
            .iter()
            .filter(|(id, _)| self.udp_session(*id).is_some_and(UdpSession::is_joined))
            .filter_map(|(id, placed)| {
                let holds = self.forbids_action(id, PunishedAction::Teleport);
                (holds != placed.teleport_punishment_told).then_some((id, holds))
            })
            .collect();
        for (id, holds) in changed {
            let Some(placed) = self.players.get_mut(id) else {
                continue;
            };
            placed.teleport_punishment_told = holds;
            if !placed.player.unit.holds_buff(BuffType::NO_TELEPORT, now) {
                self.push_teleport_block(id, holds);
            }
        }
    }

    /// Whether the client of the player `id` was told that a teleport punishment blocks it (K365 (4)): `TP
    /// Block`'s landing and end push nothing then.
    pub(super) fn is_teleport_punishment_told(&self, id: PlayerId) -> bool {
        self.players
            .get(id)
            .is_some_and(|placed| placed.teleport_punishment_told)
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
