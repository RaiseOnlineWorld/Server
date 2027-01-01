//! The registrations for events in the instance (Phase 7 Task 14, [`crate::event::registration`]): what the
//! players ask goes to the event service, and what it answers goes to the players. The instance decides
//! nothing; it only knows how its players are.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ro_protocol::TcpMessage;
use ro_protocol::enums::EPunishmentTypes;
use ro_protocol::tcp::SquadGameSignal;
use ro_util::{CharacterId, EventId};
use tokio::sync::oneshot;

use super::super::{Instance, InstancePlayer};
use crate::event::message::{Announcement, EventReport, NoticeKind};
use crate::event::notice::{EventCall, close_window};
use crate::event::registration::{
    PlayerFacts, RegistrationLine, RegistrationNotice, RegistrationRpc,
};
use crate::event::run::RunKey;
use crate::magic::gates::character_class;
use crate::unit::PlayerId;
use crate::world::event::registration::{Applicant, Occupied, admits};

/// The shortest time between two requests of one player (`guessed`). A request sooner is dropped without an answer.
const REQUEST_INTERVAL: Duration = Duration::from_millis(500);
/// How long a refused registration is not looked at again when the same player asks for the same again (`guessed`:
/// no source gives the official server's rule). User 2026-12-31: a refused client asked 8 times in 3 seconds, as each
/// answer brought the next request.
const REFUSAL_HOLD: Duration = Duration::from_secs(5);
/// How long a notice of an event waits for its player that has not arrived in the instance yet (`guessed`): World
/// tells of the arrival before the zone login brings the player here.
const NOTICE_WAIT: Duration = Duration::from_secs(30);

/// The registrations the players of an instance asked for, as far as their answers concern the next request.
#[derive(Debug, Default)]
pub(in crate::instance) struct RefusalHold {
    /// The last registration each player asked for that has no answer yet.
    asked: BTreeMap<CharacterId, RegistrationRpc>,
    /// The refused ones, and when they were refused.
    refused: BTreeMap<CharacterId, (RegistrationRpc, Instant)>,
}

impl RefusalHold {
    /// Whether `request` of `character` at `now` is not looked at: the same one was refused less than
    /// [`REFUSAL_HOLD`] ago. Taking back and the way out of a room are never held.
    fn holds(&mut self, character: CharacterId, request: RegistrationRpc, now: Instant) -> bool {
        self.refused
            .retain(|_, (_, at)| now.saturating_duration_since(*at) < REFUSAL_HOLD);
        self.refused
            .get(&character)
            .is_some_and(|(refused, _)| *refused == request)
    }

    /// `character` asks for `request`.
    fn ask(&mut self, character: CharacterId, request: RegistrationRpc) {
        if matches!(
            request,
            RegistrationRpc::Register { .. } | RegistrationRpc::Squad(_)
        ) {
            self.asked.insert(character, request);
        }
    }

    /// `character` is told `notice` at `now`: a refusal holds what it asked for.
    fn told(&mut self, character: CharacterId, notice: &RegistrationNotice, now: Instant) {
        match notice {
            RegistrationNotice::Refused(_) => {
                if let Some(request) = self.asked.remove(&character) {
                    self.refused.insert(character, (request, now));
                }
            }
            RegistrationNotice::Registered { .. } => self.forget(character),
            _ => {}
        }
    }

    /// `character` left the instance.
    pub(in crate::instance) fn forget(&mut self, character: CharacterId) {
        self.asked.remove(&character);
        self.refused.remove(&character);
    }
}

/// Notices of events for players that had not arrived when they came.
#[derive(Debug, Default)]
pub(in crate::instance) struct WaitingNotices {
    notices: Vec<(Announcement, Instant)>,
}

impl WaitingNotices {
    /// Keeps `notice` from `now` on.
    fn keep(&mut self, notice: Announcement, now: Instant) {
        self.notices.push((notice, now));
    }

    /// No notice of `event` is told any more: its registration closed.
    fn close(&mut self, event: EventId) {
        self.notices.retain(|(notice, _)| notice.event != event);
    }

    /// The notices for `character` at `now`, which are given up here, their seconds counted down to `now`; older
    /// ones than [`NOTICE_WAIT`] are dropped.
    fn take(&mut self, character: CharacterId, now: Instant) -> Vec<Announcement> {
        self.notices
            .retain(|(_, at)| now.saturating_duration_since(*at) < NOTICE_WAIT);
        let (taken, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.notices)
            .into_iter()
            .partition(|(notice, _)| notice.to == Some(character));
        self.notices = kept;
        taken
            .into_iter()
            .filter_map(|(notice, at)| notice.later(now.saturating_duration_since(at)))
            .collect()
    }
}

/// The notice of an event that came here, when, and the players it was told.
#[derive(Debug)]
struct Heard {
    notice: Announcement,
    at: Instant,
    told: BTreeSet<CharacterId>,
}

/// The last notice of each event that came to the instance until its start, and whom it was told: a player that
/// could not enter the event then and may now (a level up) hears of it with the seconds left (user 2026-12-31: a
/// character raised to the Deathmatch's level during the registration was not told).
#[derive(Debug, Default)]
pub(in crate::instance) struct HeardNotices {
    heard: Vec<Heard>,
}

impl HeardNotices {
    /// `notice` came at `now`. One for every player stands for its event from now on; one that names a player is
    /// kept only for an event none stands for yet.
    fn keep(&mut self, notice: &Announcement, now: Instant) {
        let stands = self
            .heard
            .iter()
            .position(|heard| heard.notice.event == notice.event);
        let kept = Announcement {
            to: None,
            ..notice.clone()
        };
        match stands {
            Some(index) if notice.to.is_none() => {
                if let Some(heard) = self.heard.get_mut(index) {
                    heard.notice = kept;
                    heard.at = now;
                }
            }
            Some(_) => {}
            None => self.heard.push(Heard {
                notice: kept,
                at: now,
                told: BTreeSet::new(),
            }),
        }
    }

    /// `character` was told the notice of `event`.
    fn told(&mut self, event: EventId, character: CharacterId) {
        if let Some(heard) = self
            .heard
            .iter_mut()
            .find(|heard| heard.notice.event == event)
        {
            heard.told.insert(character);
        }
    }

    /// The notices `character` was not told yet, as they stand at `now`; the ones whose start has come are dropped.
    fn untold(&mut self, character: CharacterId, now: Instant) -> Vec<Announcement> {
        self.heard.retain(|heard| {
            heard
                .notice
                .later(now.saturating_duration_since(heard.at))
                .is_some()
        });
        self.heard
            .iter()
            .filter(|heard| !heard.told.contains(&character))
            .filter_map(|heard| heard.notice.later(now.saturating_duration_since(heard.at)))
            .collect()
    }

    /// The registration of `event` closed: its notice is told nobody any more.
    fn close(&mut self, event: EventId) {
        self.heard.retain(|heard| heard.notice.event != event);
    }

    /// `character` left the instance.
    pub(in crate::instance) fn forget(&mut self, character: CharacterId) {
        for heard in &mut self.heard {
            heard.told.remove(&character);
        }
    }
}

impl Instance {
    /// Apply phase: a request of the player `id`. A request too soon after the last one, or the same as one refused
    /// a moment ago, is dropped without an answer: the answer to the first one stands.
    pub(super) fn registration_request(&mut self, id: PlayerId, request: RegistrationRpc) {
        let now = self.tick_at;
        let Some(character) = self.players.get(id).map(InstancePlayer::character) else {
            return;
        };
        self.events
            .asked
            .retain(|_, at| now.saturating_duration_since(*at) < REQUEST_INTERVAL);
        if self.events.asked.contains_key(&character) {
            tracing::debug!(
                character_id = character.0,
                "registration request too soon: dropped"
            );
            return;
        }
        if self.events.refusals.holds(character, request, now) {
            tracing::debug!(
                character_id = character.0,
                "refused registration asked again: dropped"
            );
            return;
        }
        self.events.asked.insert(character, now);
        if request == RegistrationRpc::Escape {
            self.escape(id);
            return;
        }
        self.events.refusals.ask(character, request);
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
        let Some(facts) = self.player_id(character).and_then(|id| self.facts_of(id)) else {
            return;
        };
        // The service may have given up.
        let _ = reply.send(facts);
    }

    /// How player `id` is, as the event service asks it; `None` = it is not here.
    pub(super) fn facts_of(&self, id: PlayerId) -> Option<PlayerFacts> {
        let placed = self.players.get(id)?;
        let player = &placed.player;
        // Only a class outside of the four categories, which no character has.
        let Some(class) = character_class(u8::from(player.class)) else {
            tracing::error!(
                character_id = player.character.0,
                "a player of an unknown class"
            );
            return None;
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
        let at = jiff::Timestamp::from_millisecond(self.clock.unix_millis())
            .unwrap_or(jiff::Timestamp::UNIX_EPOCH);
        Some(PlayerFacts {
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
            season_battle_points: player.loyalty_monthly,
            is_attack_restricted: player
                .punishments
                .active(EPunishmentTypes::AttackAndSkillPunishment, at),
        })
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
        let now = self.tick_at;
        self.events.refusals.told(character, notice, now);
        if let Some(is_registered) = notice.is_registered()
            && let Some(placed) = self.players.get_mut(id)
        {
            placed.is_registered = is_registered;
            placed.is_market_locked = matches!(
                notice,
                RegistrationNotice::Registered {
                    locks_market: true,
                    ..
                }
            );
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

    /// Apply of a notice before an event: to every player here, or to the one it names, that may enter the event (user
    /// 2026-12-31: who has no right to enter is not told; [`admits`]). A named player that has not arrived yet hears it
    /// when it does ([`Self::tell_waiting_notices`]).
    pub(super) fn announce(&mut self, notice: Announcement) {
        let now = self.tick_at;
        // Only a join window is opened for who may enter later (K419).
        if notice.kind == NoticeKind::JoinWindow {
            self.events.heard_notices.keep(&notice, now);
        }
        let ids: Vec<PlayerId> = match notice.to {
            None => self.players.keys().collect(),
            Some(character) => {
                if let Some(id) = self.player_id(character) {
                    vec![id]
                } else {
                    self.events.waiting_notices.keep(notice, now);
                    return;
                }
            }
        };
        for id in ids {
            self.tell_notice(id, &notice);
        }
    }

    /// Apply of the entry of `character` as player `id` at `now`: the notices that came for it before it.
    pub(in crate::instance) fn tell_waiting_notices(
        &mut self,
        id: PlayerId,
        character: CharacterId,
        now: Instant,
    ) {
        for notice in self.events.waiting_notices.take(character, now) {
            self.tell_notice(id, &notice);
        }
    }

    /// Apply of a change of player `id` that may let it enter an event it could not (its level): the notices that
    /// came here and were not told it are, with the seconds left until the start, if it may enter now.
    pub(in crate::instance) fn tell_notices_now_open(&mut self, id: PlayerId) {
        let Some(character) = self.players.get(id).map(InstancePlayer::character) else {
            return;
        };
        let now = self.tick_at;
        for notice in self.events.heard_notices.untold(character, now) {
            self.tell_notice(id, &notice);
        }
    }

    /// Tells player `id` `notice` if it may enter the event ([`Self::may_enter`]): the join window (s2c 0x37
    /// `event_notify`) or the system line (K419).
    fn tell_notice(&mut self, id: PlayerId, notice: &Announcement) {
        match notice.kind {
            NoticeKind::JoinWindow => {
                let Some(record) = notice.record() else {
                    return;
                };
                let Some(character) = self.may_enter(id, notice.event) else {
                    return;
                };
                tracing::debug!(
                    character_id = character.0,
                    event_id = notice.event.0,
                    seconds_left = notice.seconds,
                    "event notice told"
                );
                self.queue_tcp(id, record);
                self.events.heard_notices.told(notice.event, character);
            }
            NoticeKind::Line => {
                let Some(character) = self.may_enter(id, notice.event) else {
                    return;
                };
                tracing::debug!(
                    character_id = character.0,
                    event_id = notice.event.0,
                    seconds_left = notice.seconds,
                    "event notice line told"
                );
                self.service_line(id, &notice.line(), true);
            }
        }
    }

    /// The character of player `id` if it may enter `event`: the event's lasting rules ([`admits`]); a player in a
    /// room is busy with its own event.
    fn may_enter(&self, id: PlayerId, event: EventId) -> Option<CharacterId> {
        let content = Arc::clone(&self.session.content);
        let definition = content.events.definition(event)?;
        let placed = self.players.get(id)?;
        if placed.player.room.is_some() {
            return None;
        }
        let character = placed.character();
        let may_enter = self
            .facts_of(id)
            .is_some_and(|facts| admits(definition, &Applicant::of(character, &facts, false)));
        if !may_enter {
            tracing::debug!(
                character_id = character.0,
                event_id = event.0,
                "event notice not told: the player may not enter"
            );
        }
        may_enter.then_some(character)
    }

    /// Apply of the close of `event`'s registration, or of its call-off (K419): every player here outside a room
    /// whose window does not stay (`spare`) gets the `event_notify` that closes it (a client without the window does
    /// nothing with it), and no notice of the event is told any more.
    pub(super) fn close_windows(&mut self, event: EventId, name: &str, spare: &[CharacterId]) {
        self.events.heard_notices.close(event);
        self.events.waiting_notices.close(event);
        let Some(record) = close_window(event, name) else {
            return;
        };
        let ids: Vec<PlayerId> = self
            .players
            .keys()
            .filter(|id| {
                self.players.get(*id).is_some_and(|placed| {
                    placed.player.room.is_none() && !spare.contains(&placed.character())
                })
            })
            .collect();
        tracing::debug!(
            event_id = event.0,
            players = ids.len(),
            "event join windows closed"
        );
        for id in ids {
            self.queue_tcp(id, record.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice(to: i64) -> Announcement {
        Announcement {
            event: EventId(-9),
            name: "Inferno Temple".to_owned(),
            seconds: 240,
            kind: NoticeKind::JoinWindow,
            to: Some(CharacterId(to)),
        }
    }

    /// The notice of the Deathmatch for every player, `seconds` before its start.
    fn deathmatch(seconds: u32) -> Announcement {
        Announcement {
            event: EventId(-10),
            name: "Deathmatch".to_owned(),
            seconds,
            kind: NoticeKind::JoinWindow,
            to: None,
        }
    }

    /// A notice for a player that has not arrived waits for it, for [`NOTICE_WAIT`] at most, and is given once.
    #[test]
    fn a_notice_waits_for_its_player_a_while() {
        let start = Instant::now();
        let mut waiting = WaitingNotices::default();
        waiting.keep(notice(1), start);
        waiting.keep(notice(2), start);
        assert_eq!(
            waiting.take(CharacterId(1), start),
            [notice(1)],
            "vacuum guard"
        );
        assert_eq!(waiting.take(CharacterId(1), start), [], "given once");
        assert_eq!(waiting.take(CharacterId(2), start + NOTICE_WAIT), []);
    }

    /// A notice that waited for its player is told with the seconds left when the player arrives.
    #[test]
    fn a_waiting_notice_counts_its_seconds_down() {
        let start = Instant::now();
        let mut waiting = WaitingNotices::default();
        waiting.keep(notice(1), start);
        let told = waiting.take(CharacterId(1), start + Duration::from_secs(10));
        assert_eq!(told.len(), 1, "vacuum guard: {told:?}");
        assert_eq!(told[0].seconds, 230);
    }

    /// User 2026-12-31: a character raised to the Deathmatch's level during the registration was not told. The
    /// notices that came are kept until the start, with whom they were told; a player not told hears them with the
    /// seconds left, and once only.
    #[test]
    fn a_notice_waits_for_who_may_enter_later() {
        let start = Instant::now();
        let (told, untold) = (CharacterId(1), CharacterId(2));
        let mut heard = HeardNotices::default();
        heard.keep(&deathmatch(240), start);
        heard.told(EventId(-10), told);
        assert_eq!(heard.untold(told, start), [], "told already");
        let later = start + Duration::from_secs(60);
        assert_eq!(
            heard.untold(untold, later),
            [deathmatch(180)],
            "vacuum guard: the seconds left"
        );
        heard.told(EventId(-10), untold);
        assert_eq!(heard.untold(untold, later), [], "told once");
        // A notice that names a player (an arrival) does not replace the one for everybody.
        let arrival = Announcement {
            to: Some(CharacterId(3)),
            ..deathmatch(100)
        };
        heard.keep(&arrival, later);
        assert_eq!(heard.untold(CharacterId(3), later), [deathmatch(180)]);
        // The next notice for everybody stands for its event, and the told stay told.
        heard.keep(&deathmatch(60), start + Duration::from_secs(180));
        let at = start + Duration::from_secs(200);
        assert_eq!(heard.untold(told, at), []);
        assert_eq!(heard.untold(CharacterId(3), at), [deathmatch(40)]);
        // A player that left is told again when it comes back and may enter.
        heard.forget(told);
        assert_eq!(heard.untold(told, at), [deathmatch(40)]);
        // Another event's notice is kept beside it, for everybody.
        heard.keep(&notice(5), at);
        let temple = |seconds| Announcement {
            to: None,
            seconds,
            ..notice(5)
        };
        assert_eq!(heard.untold(told, at), [deathmatch(40), temple(240)]);
        // K419: once its registration closed, an event's notice is told nobody.
        heard.close(EventId(-10));
        assert_eq!(heard.untold(CharacterId(4), at), [temple(240)]);
        // At its start a notice is gone.
        assert_eq!(
            heard.untold(CharacterId(3), start + Duration::from_secs(240)),
            [temple(200)]
        );
    }

    /// K419: a notice that waits for its player is not told once the event's registration closed.
    #[test]
    fn a_closed_registration_takes_its_waiting_notices() {
        let start = Instant::now();
        let mut waiting = WaitingNotices::default();
        waiting.keep(notice(1), start);
        waiting.keep(
            Announcement {
                to: Some(CharacterId(1)),
                ..deathmatch(240)
            },
            start,
        );
        waiting.close(EventId(-9));
        assert_eq!(
            waiting.take(CharacterId(1), start),
            [Announcement {
                to: Some(CharacterId(1)),
                ..deathmatch(240)
            }]
        );
    }

    /// The same refused request is held for [`REFUSAL_HOLD`]; another one, and taking back, are not.
    #[test]
    fn a_refusal_holds_the_same_request_only() {
        let start = Instant::now();
        let me = CharacterId(1);
        let temple = RegistrationRpc::Register {
            event: 9,
            accept_unbalanced: false,
        };
        let mut hold = RefusalHold::default();
        hold.ask(me, temple);
        assert!(
            !hold.holds(me, temple, start),
            "vacuum guard: nothing refused yet"
        );
        hold.told(
            me,
            &RegistrationNotice::Refused(RegistrationLine::Closed),
            start,
        );
        assert!(hold.holds(me, temple, start));
        let other = RegistrationRpc::Register {
            event: 6,
            accept_unbalanced: false,
        };
        assert!(!hold.holds(me, other, start));
        assert!(!hold.holds(me, RegistrationRpc::Unregister, start));
        assert!(!hold.holds(me, temple, start + REFUSAL_HOLD));
    }
}
