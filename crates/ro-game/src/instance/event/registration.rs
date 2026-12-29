//! The registrations for events in the instance (Phase 7 Task 14, [`crate::event::registration`]): what the
//! players ask goes to the event service, and what it answers goes to the players. The instance decides
//! nothing; it only knows how its players are.

use std::time::Duration;

use ro_protocol::TcpMessage;
use ro_protocol::tcp::SquadGameSignal;
use ro_util::CharacterId;
use tokio::sync::oneshot;

use super::super::{Instance, InstancePlayer};
use crate::event::message::EventReport;
use crate::event::notice::EventCall;
use crate::event::registration::{
    PlayerFacts, RegistrationLine, RegistrationNotice, RegistrationRpc,
};
use crate::event::run::RunKey;
use crate::magic::gates::character_class;
use crate::unit::PlayerId;
use crate::world::event::registration::Occupied;

/// The shortest time between two requests of one player (`guessed`).
const REQUEST_INTERVAL: Duration = Duration::from_millis(500);

impl Instance {
    /// Apply phase: a request of the player `id`.
    pub(super) fn registration_request(&mut self, id: PlayerId, request: RegistrationRpc) {
        let now = self.tick_at;
        let Some(character) = self.players.get(id).map(InstancePlayer::character) else {
            return;
        };
        self.events
            .asked
            .retain(|_, at| now.saturating_duration_since(*at) < REQUEST_INTERVAL);
        if self.events.asked.contains_key(&character) {
            self.tell_registration(
                character,
                &RegistrationNotice::Refused(RegistrationLine::TooSoon),
            );
            return;
        }
        self.events.asked.insert(character, now);
        if request == RegistrationRpc::Escape {
            self.escape(id);
            return;
        }
        let Some(service) = &self.events.service else {
            self.tell_registration(
                character,
                &RegistrationNotice::Refused(RegistrationLine::Closed),
            );
            return;
        };
        if request == RegistrationRpc::Unregister
            && let Some(placed) = self.players.get_mut(id)
        {
            placed.has_given_up = placed.is_registered;
        }
        service.send(EventReport::Registration {
            by: character,
            request,
        });
    }

    /// A request of the player `id` between ticks, as if its client sent it. Test support only: production
    /// takes requests from the sessions.
    #[doc(hidden)]
    pub fn event_rpc(&mut self, id: PlayerId, request: super::EventRpc) {
        self.apply_event(super::EventEffect::Request {
            player: id,
            request,
        });
    }

    /// `Server_PvpEscape`: the player gives its place in the room up. World sends it home.
    fn escape(&mut self, id: PlayerId) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let character = placed.character();
        let Some(seat) = placed.player.room else {
            tracing::debug!(
                character_id = character.0,
                "way out of an event asked for outside of a room"
            );
            return;
        };
        let counts = self
            .event_run(RunKey::Room(seat.run))
            .is_some_and(|run| run.member(character).is_some() && !run.state().is_over());
        let Some(service) = &self.events.service else {
            return;
        };
        service.send(EventReport::Left {
            room: seat.run,
            character,
            is_inside: true,
            counts,
        });
    }

    /// Answers the event service; a player that is not here gets no answer.
    pub(super) fn answer_for(&self, character: CharacterId, reply: oneshot::Sender<PlayerFacts>) {
        let Some(id) = self.player_id(character) else {
            return;
        };
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let player = &placed.player;
        // Only a class outside of the four categories, which no character has.
        let Some(class) = character_class(u8::from(player.class)) else {
            tracing::error!(character_id = character.0, "a player of an unknown class");
            return;
        };
        let occupied = if player.room.is_some() {
            Some(Occupied::Room)
        } else if placed.is_leaving() || placed.transfer_pending() {
            Some(Occupied::Moving)
        } else if self.duels.is_busy(id) {
            Some(Occupied::Duel)
        } else if player.trading() || self.trades.key_of(id).is_some() {
            Some(Occupied::Trade)
        } else {
            None
        };
        let unix_s = self.unix_s();
        // The service may have given up.
        let _ = reply.send(PlayerFacts {
            class,
            level: u32::try_from(player.level).unwrap_or(0),
            nation: player.nation,
            race: player.race,
            battle_points: player.loyalty,
            gear_score: u32::try_from(player.derived.gear.gear_score).unwrap_or(0),
            premiums: player
                .premiums
                .entries()
                .iter()
                .filter(|entry| player.premiums.works_here(entry) && !entry.has_ended(unix_s))
                .map(|entry| entry.kind.0)
                .collect(),
            is_alive: !player.is_dead(),
            occupied,
            is_in_pool: placed.is_in_pool,
            has_given_up: placed.has_given_up,
            has_mount: crate::animal::has_living_mount(player, &self.session.content.items, unix_s),
        });
    }

    /// Tells a player about its registration, and keeps whether it has one: a registered player neither
    /// trades nor duels.
    pub(super) fn tell_registration(
        &mut self,
        character: CharacterId,
        notice: &RegistrationNotice,
    ) {
        let Some(id) = self.player_id(character) else {
            return;
        };
        if let Some(is_registered) = notice.is_registered()
            && let Some(placed) = self.players.get_mut(id)
        {
            placed.is_registered = is_registered;
            placed.has_given_up = false;
        }
        match notice {
            RegistrationNotice::Registered { is_squad, .. } => {
                self.tell(character, EventCall::joined(true));
                if *is_squad {
                    self.queue_tcp(id, TcpMessage::SquadGameSignal(SquadGameSignal {}));
                }
            }
            RegistrationNotice::Refused(_) => self.tell(character, EventCall::joined(false)),
            RegistrationNotice::Entering => self.tell(character, EventCall::preparing()),
            RegistrationNotice::Over(_) | RegistrationNotice::Without(_) => {}
        }
        if let Some((text, is_good)) = notice.text(character) {
            self.service_line(id, &text, is_good);
        }
    }
}
