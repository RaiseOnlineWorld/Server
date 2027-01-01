//! Who registered for the events with rooms (Phase 7 Task 14), and the rooms that makes.
//!
//! **Kept in memory only.** A registration costs nothing, so a stop of the server takes nothing from anybody:
//! after the boot the registration of a start that still lies ahead opens again, and who wants to play
//! registers again. What an entry costs is written with the entry itself ([`super::super::keeper`]).
//!
//! | What happens | The registration |
//! |---|---|
//! | the player logs out, loses the connection, changes the zone or the channel | is over (plan Task 14) |
//! | it leaves its party, or is lost by it | is over for the one that left; for all where an event takes whole parties only |
//! | it is dead, trades, duels, moves or stands in a room at the start | is over: the teams are made of whoever is ready |
//! | the teams have no place for it | is over; it is told |
//! | the event does not take place | is over for everybody |
//! | the request comes after the start | is refused |
//!
//! **The look at the players is beside the service.** The instances of all members are asked at once, and the
//! answers come back as a message; whatever changed meanwhile (the start, another registration of a member) is
//! checked again when they arrive, in one step.

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU8;
use std::sync::Arc;
use std::time::Duration;

use ro_content::event::config::{EventConfig, LeaveBan, TeamWarConfig};
use ro_content::event::definition::EventDefinition;
use ro_content::{Content, EventSettingKey as Key};
use ro_db::{EntryCharge, EventLeaves, EventRoomRunId, EventRunId};
use ro_util::{CharacterId, EventId, ZoneId};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::{broadcast, mpsc, oneshot};

use super::super::director::RunTicket;
use super::super::keeper::RoomMember;
use super::super::keeper::retried;
use super::super::leave_ban::LeaveRecord;
use super::super::matching::{
    Entry, JoinRefusal, MatchRules, Member, Queue, free_rooms, free_rooms_at_random,
};
use super::super::registration::{
    Applicant, MemberRefusal, Occupied, Registered, RegistrationBook, RegistrationRefusal,
    SquadRefusal, check_registration, role_fits, squad_members,
};
use super::super::runs::RunLedger;
use super::super::status::wire_event_id;
use super::EventService;
use super::instances::{event, send};
use super::rooms::MatchedRoom;
use crate::event::message::EventInput;
use crate::event::registration::{
    PlayerFacts, RegistrationEnd, RegistrationLine, RegistrationNotice, RegistrationRpc, Squad,
};
use crate::party::{PartyCause, PartyEnd, PartyUpdate};
use crate::world::{
    HomePlace, Presence, PresenceUpdate, RoomEntrant, RoomPlace, TEAM_A, TEAM_B, WorldHandle,
    side_of_team,
};

/// How long an instance may take to say how a player is. It answers within a tick; one that hangs must not
/// hold up the start of an event.
const QUESTION_TIME: Duration = Duration::from_secs(1);
/// The fewest registered players a castle war opens its room for (`guessed`, K399 (1)): the war has no least number
/// in the official texts, and its machine keeps out who may not fight.
const CASTLE_WAR_LEAST_PLAYERS: usize = 1;

/// The names of the two teams (`guessed`; the nations are called as the client calls them).
const TEAM_NAMES: [&str; 2] = ["Team A", "Team B"];
const NATION_NAMES: [&str; 2] = ["Lunaskar", "Protean"];

/// How an event fills its rooms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Places {
    /// Two teams.
    Teams,
    /// Everybody against everybody: so few and so many players in a room; `at_random` = the players go to the rooms
    /// in a drawn order, not in the order they came.
    Free {
        least: usize,
        most: usize,
        at_random: bool,
    },
}

/// The open registration of one occurrence.
struct OpenRegistration {
    event: EventId,
    places: Places,
    is_nation_war: bool,
    queue: Queue,
}

/// A request whose players have been looked at.
struct Application {
    by: CharacterId,
    ticket: RunTicket,
    accept_unbalanced: bool,
    is_squad: bool,
    players: Result<Vec<(Applicant, PlayerFacts)>, RegistrationLine>,
}

/// The registrations of the server.
pub(super) struct Registrations {
    open: BTreeMap<RunTicket, OpenRegistration>,
    book: RegistrationBook,
    /// Whose request is being looked at.
    asking: BTreeSet<CharacterId>,
    /// Who lost its registration by leaving its zone: told on arrival.
    moved: BTreeSet<CharacterId>,
    answers: mpsc::UnboundedSender<Application>,
    answered: mpsc::UnboundedReceiver<Application>,
    presence: broadcast::Receiver<PresenceUpdate>,
    parties: broadcast::Receiver<PartyUpdate>,
}

/// Something that concerns the registrations.
pub(super) enum Heard {
    /// The players of a request are looked at.
    Answered(Box<Answered>),
    /// Somebody came or went.
    Presence(PresenceUpdate),
    /// A party changed.
    Party(PartyUpdate),
    /// Messages were lost: everybody is looked at again.
    Lost,
}

/// [`Heard::Answered`].
pub(super) struct Answered(Application);

impl Registrations {
    pub(super) fn new(world: &WorldHandle) -> Self {
        let (answers, answered) = mpsc::unbounded_channel();
        Self {
            open: BTreeMap::new(),
            book: RegistrationBook::default(),
            asking: BTreeSet::new(),
            moved: BTreeSet::new(),
            answers,
            answered,
            presence: world.subscribe_presence(),
            parties: world.subscribe_party(),
        }
    }

    /// The next thing that concerns the registrations; waits for ever once World is gone. Dropping the future
    /// loses nothing.
    pub(super) async fn hear(&mut self) -> Heard {
        tokio::select! {
            // This side holds a sender itself.
            Some(application) = self.answered.recv() => Heard::Answered(Box::new(Answered(application))),
            update = self.presence.recv() => match update {
                Ok(update) => Heard::Presence(update),
                Err(RecvError::Lagged(_)) => Heard::Lost,
                Err(RecvError::Closed) => std::future::pending().await,
            },
            update = self.parties.recv() => match update {
                Ok(update) => Heard::Party(update),
                // A member that left its party stays registered with it: nobody loses anything by that.
                Err(RecvError::Lagged(_)) => Heard::Lost,
                Err(RecvError::Closed) => std::future::pending().await,
            },
        }
    }

    /// The registered players of an occurrence.
    pub(super) fn players(&self, ticket: RunTicket) -> usize {
        self.open
            .get(&ticket)
            .map_or(0, |registration| registration.queue.players())
    }

    /// Whether the occurrence `ticket` takes registrations now.
    pub(super) fn is_open(&self, ticket: RunTicket) -> bool {
        self.open.contains_key(&ticket)
    }

    /// Whether an occurrence of `event` takes registrations now.
    pub(super) fn takes(&self, event: EventId) -> bool {
        self.open.values().any(|open| open.event == event)
    }

    /// The open registration the client's number `wire` names.
    fn by_wire(&self, wire: i32) -> Option<RunTicket> {
        self.open
            .iter()
            .find(|(_, open)| wire_event_id(open.event) == Some(wire))
            .map(|(ticket, _)| *ticket)
    }

    /// The one team event that takes registrations; `None` = none, or several.
    fn only_team_event(&self) -> Option<RunTicket> {
        let mut teams = self
            .open
            .iter()
            .filter(|(_, open)| open.places == Places::Teams)
            .map(|(ticket, _)| *ticket);
        let first = teams.next()?;
        teams.next().is_none().then_some(first)
    }

    /// Takes the character out of whatever it is registered for: the others of its party that stay, and those
    /// that lose their place with it. `None` = it was not registered.
    fn take_out(&mut self, character: CharacterId) -> Option<Vec<CharacterId>> {
        let Some(Registered::Event(ticket)) = self.book.release(character) else {
            return None;
        };
        let left = self
            .open
            .get_mut(&ticket)
            .and_then(|open| open.queue.leave(character))
            .unwrap_or_default();
        for other in &left.removed {
            self.book.release(*other);
        }
        Some(left.removed)
    }

    /// Whether the character is registered together with others.
    fn is_with_party(&self, character: CharacterId) -> bool {
        match self.book.place_of(character) {
            Some(Registered::Event(ticket)) => self
                .open
                .get(&ticket)
                .is_some_and(|open| open.queue.is_with_others(character)),
            _ => false,
        }
    }
}

fn team_war(definition: &EventDefinition) -> Option<&TeamWarConfig> {
    match &definition.config {
        EventConfig::TeamWar(config) => Some(config),
        _ => None,
    }
}

/// The level group a character of `level` is matched in; 0 where levels do not count.
fn group_of(definition: &EventDefinition, level: u32) -> u8 {
    let level = u8::try_from(level).unwrap_or(u8::MAX);
    team_war(definition).map_or(0, |config| config.match_group(level))
}

/// The rule for leaving the event early; `None` = it has none.
fn leave_rule(definition: &EventDefinition) -> Option<LeaveBan> {
    match &definition.config {
        EventConfig::TeamWar(config) => config.leave_ban,
        EventConfig::MountRace(config) => config.leave_ban,
        _ => None,
    }
}

/// The empty registration of an event with rooms.
fn registration_of(content: &Content, definition: &EventDefinition) -> OpenRegistration {
    let count = |key| usize::try_from(content.event_settings.count(key)).unwrap_or(usize::MAX);
    let size =
        |own: Option<NonZeroU8>, key| own.map_or_else(|| count(key), |n| usize::from(n.get()));
    let config = team_war(definition);
    let places = match &definition.config {
        // PN 9.5.0 (21 Aug 2024): the death match deals its rooms at random.
        EventConfig::Deathmatch(config) => Places::Free {
            least: count(Key::EventMinimumTeamSize),
            most: config.maximum_players.map_or_else(
                || count(Key::EventFreeForAllPlayers),
                |most| usize::from(most.get()),
            ),
            at_random: true,
        },
        // K390 (3): everybody rides for itself, 20 riders per map (official guide F 16917, the content's number), dealt
        // to the maps at random (PN 6.1.2, 30 Aug 2023).
        EventConfig::MountRace(config) => Places::Free {
            least: count(Key::EventMinimumTeamSize),
            most: config.maximum_players.map_or_else(
                || count(Key::EventFreeForAllPlayers),
                |most| usize::from(most.get()),
            ),
            at_random: true,
        },
        // K399 (1): the castle war is one room of its own on its level, every registered player in it up to the war's
        // seats; the director's machine keeps out who may not fight (`guessed`: one player is enough).
        EventConfig::CastleWar(config) => Places::Free {
            least: CASTLE_WAR_LEAST_PLAYERS,
            most: usize::from(config.maximum_players.get()),
            at_random: false,
        },
        _ => Places::Teams,
    };
    let is_nation_war = config.is_some_and(|config| config.is_nation_war);
    let rules = match places {
        Places::Teams => MatchRules {
            team_size: size(config.and_then(|c| c.team_size), Key::EventTeamSize),
            minimum_team_size: size(
                config.and_then(|c| c.minimum_team_size),
                Key::EventMinimumTeamSize,
            ),
            by_nation: is_nation_war,
            by_ranking: config.is_some_and(|config| config.admits_by_ranking),
            parties_apart: config.is_some_and(|config| config.parties_apart),
            // Where the server makes the parties by level (Inferno Temple, F 18698) nobody comes as a whole party.
            whole_party_only: config
                .is_some_and(|config| config.party.is_some() && !config.parties_by_level),
            by_level: config.is_some_and(|config| config.parties_by_level),
        },
        // Only the order of the players counts.
        Places::Free { most, .. } => MatchRules {
            team_size: most,
            minimum_team_size: 1,
            by_nation: false,
            whole_party_only: false,
            by_ranking: false,
            parties_apart: false,
            by_level: false,
        },
    };
    OpenRegistration {
        event: definition.id,
        places,
        is_nation_war,
        queue: Queue::new(rules),
    }
}

/// Asks the instance of `character` how it is; `None` = it is in no instance, or that one takes no question.
async fn ask(
    world: &WorldHandle,
    character: CharacterId,
) -> Option<oneshot::Receiver<PlayerFacts>> {
    let instance = world.instance_of(character).await.ok()??;
    let (reply, answer) = oneshot::channel();
    let question = EventInput::Ask { character, reply };
    send(&instance, event(question)).await.then_some(answer)
}

/// How each of `characters` is; `None` = not in the game, or its instance did not answer in time. All are
/// asked before the first answer is waited for.
async fn ask_all(world: &WorldHandle, characters: &[CharacterId]) -> Vec<Option<PlayerFacts>> {
    let mut asked = Vec::with_capacity(characters.len());
    for character in characters {
        asked.push(ask(world, *character).await);
    }
    let latest = tokio::time::Instant::now() + QUESTION_TIME;
    let mut answers = Vec::with_capacity(asked.len());
    for answer in asked {
        answers.push(match answer {
            Some(answer) => tokio::time::timeout_at(latest, answer)
                .await
                .ok()
                .and_then(Result::ok),
            None => None,
        });
    }
    answers
}

/// Whether a player can go to its room now, and still wants to.
fn is_ready(facts: &PlayerFacts) -> bool {
    facts.is_alive && facts.occupied.is_none() && !facts.has_given_up
}

/// What a player reads that is not ready; `None` = its instance did not answer.
fn why_not(facts: Option<&PlayerFacts>) -> RegistrationEnd {
    if facts.is_some_and(|facts| facts.has_given_up) {
        RegistrationEnd::Own
    } else {
        RegistrationEnd::NotReady
    }
}

/// What a request needs to be looked at, apart from the service.
struct Look {
    world: WorldHandle,
    runs: Arc<dyn RunLedger>,
    event: EventId,
    zone: Option<ZoneId>,
    rule: Option<LeaveBan>,
    squad: Option<Squad>,
}

impl Look {
    /// The players of the request of `by` and how they are.
    async fn players(
        &self,
        by: CharacterId,
    ) -> Result<Vec<(Applicant, PlayerFacts)>, RegistrationLine> {
        let party = self
            .world
            .party_of(by)
            .await
            .map_err(|_| RegistrationLine::Failed)?;
        let characters: Vec<CharacterId> = match &party {
            Some(party) if party.leader != by => return Err(RegistrationLine::NotLeader),
            Some(party) => party.members.iter().map(|m| m.character).collect(),
            None => vec![by],
        };
        if let Some(squad) = &self.squad {
            squad_members(&characters, squad.count).map_err(|refusal| match refusal {
                SquadRefusal::NotTheParty => RegistrationLine::NotTheParty,
                SquadRefusal::TooLarge => RegistrationLine::TooLarge,
            })?;
        }
        let barred = self.barred(&characters).await?;
        let facts = ask_all(&self.world, &characters).await;
        let mut players = Vec::with_capacity(characters.len());
        for (character, facts) in characters.into_iter().zip(facts) {
            let facts = facts.ok_or(RegistrationLine::Offline(character))?;
            if let Some(squad) = &self.squad
                && !role_fits(squad.role_of(character), facts.class)
            {
                return Err(RegistrationLine::Role);
            }
            let applicant = Applicant::of(character, &facts, barred.contains(&character));
            players.push((applicant, facts));
        }
        Ok(players)
    }

    /// Those of `characters` that a GM barred from the next events (K413 (3), every event), or that left this
    /// event too often. Without an answer of the database nobody is registered: a bar must not be escaped by a
    /// busy moment.
    async fn barred(
        &self,
        characters: &[CharacterId],
    ) -> Result<BTreeSet<CharacterId>, RegistrationLine> {
        let mut barred: BTreeSet<CharacterId> = self
            .runs
            .banned_by_count(characters)
            .await
            .map_err(|error| {
                tracing::warn!(event_id = self.event.0, %error, "event bans of a GM not read");
                RegistrationLine::Failed
            })?
            .into_iter()
            .map(|(character, _)| character)
            .collect();
        let (Some(rule), Some(zone)) = (&self.rule, self.zone) else {
            return Ok(barred);
        };
        let leaves = self
            .runs
            .leaves_of(characters, zone, self.event)
            .await
            .map_err(|error| {
                tracing::warn!(event_id = self.event.0, %error, "leaves of an event not read");
                RegistrationLine::Failed
            })?;
        barred.extend(
            leaves
                .into_iter()
                .filter(|of| record_of(&of.leaves).is_barred(Some(rule), of.occurrences_since))
                .map(|of| of.character),
        );
        Ok(barred)
    }
}

fn record_of(leaves: &EventLeaves) -> LeaveRecord {
    LeaveRecord {
        escape_count: leaves.escape_count,
        ban_count: leaves.ban_count,
        last_escape_at: leaves.last_escape_at.map(jiff::Timestamp::as_second),
        banned_after_run: leaves.banned_after.map(|run| run.0),
    }
}

impl EventService {
    pub(super) async fn take_heard(&mut self, heard: Heard) {
        match heard {
            Heard::Answered(answered) => self.take_application(answered.0).await,
            Heard::Presence(update) => match update.presence {
                // A logout, and every change of the zone or the channel, begins with this.
                Presence::Offline => {
                    if self.end_registration(update.character, None).await {
                        self.registrations.moved.insert(update.character);
                    }
                }
                Presence::Online { .. } => {
                    if self.registrations.moved.remove(&update.character) {
                        let over = RegistrationNotice::Over(RegistrationEnd::Moved);
                        self.tell_player(update.character, over).await;
                    }
                    self.announce_open_to(update.character).await;
                }
            },
            Heard::Party(update) => self.party_changed(&update).await,
            Heard::Lost => {
                tracing::warn!(
                    "event service missed who came and went; the registered are looked at again"
                );
                let registered: Vec<CharacterId> = self
                    .registrations
                    .open
                    .values()
                    .flat_map(|open| open.queue.everybody())
                    .collect();
                for character in registered {
                    if matches!(self.deps.world.instance_of(character).await, Ok(None)) {
                        self.end_registration(character, None).await;
                    }
                }
            }
        }
    }

    /// A request of a client.
    pub(super) async fn registration_asked(&mut self, by: CharacterId, request: RegistrationRpc) {
        let (ticket, accept_unbalanced, squad) = match request {
            RegistrationRpc::Unregister => {
                self.end_registration(by, Some(RegistrationEnd::Own)).await;
                return;
            }
            // An instance sends it as `EventReport::Left`.
            RegistrationRpc::Escape => return,
            RegistrationRpc::Register {
                event,
                accept_unbalanced,
            } => (self.registrations.by_wire(event), accept_unbalanced, None),
            RegistrationRpc::Squad(squad) => {
                (self.registrations.only_team_event(), false, Some(squad))
            }
        };
        let definition = ticket
            .and_then(|ticket| self.registrations.open.get(&ticket))
            .and_then(|open| self.deps.content.events.definition(open.event));
        let (Some(ticket), Some(definition)) = (ticket, definition) else {
            self.refuse(by, RegistrationLine::Closed).await;
            return;
        };
        let look = Look {
            world: self.deps.world.clone(),
            runs: Arc::clone(&self.deps.runs),
            event: definition.id,
            zone: definition.zone,
            rule: leave_rule(definition),
            squad,
        };
        if !self.registrations.asking.insert(by) {
            // Its request before is looked at and is answered once (user 2026-12-31: an answer to every repeat fed
            // a client that asked again at once).
            tracing::debug!(
                character_id = by.0,
                "registration asked again while looked at"
            );
            return;
        }
        let answers = self.registrations.answers.clone();
        tokio::spawn(async move {
            let players = look.players(by).await;
            // The service is gone only when the server stops.
            let _ = answers.send(Application {
                by,
                ticket,
                accept_unbalanced,
                is_squad: look.squad.is_some(),
                players,
            });
        });
    }

    async fn take_application(&mut self, application: Application) {
        let Application {
            by,
            ticket,
            accept_unbalanced,
            is_squad,
            players,
        } = application;
        self.registrations.asking.remove(&by);
        let joined = match players {
            Ok(players) => self.join(ticket, accept_unbalanced, players),
            Err(line) => Err(line),
        };
        let players = match joined {
            Ok(players) => players,
            Err(line) => {
                self.refuse(by, line).await;
                return;
            }
        };
        let event_id = self.registrations.open.get(&ticket).map(|open| open.event);
        let definition = event_id.and_then(|event| self.deps.content.events.definition(event));
        let name = definition.map_or_else(String::new, |definition| definition.name.clone());
        // K410 (8): only an event whose settings say so closes the market (Inferno Temple).
        let locks_market = definition.is_some_and(|definition| {
            matches!(&definition.config, EventConfig::TeamWar(config) if config.locks_market)
        });
        let now = self.deps.clock.now();
        let starts_in = self
            .director
            .announced(now)
            .into_iter()
            .find(|waiting| waiting.ticket == ticket)
            .map_or(0, |waiting| waiting.starts_in_seconds);
        tracing::info!(
            event_id = event_id.map(|event| event.0),
            character_id = by.0,
            players = players.len(),
            "registered for an event"
        );
        for character in players {
            let notice = RegistrationNotice::Registered {
                event: name.clone(),
                starts_in,
                is_squad,
                locks_market,
            };
            self.tell_player(character, notice).await;
        }
    }

    /// Registers the players of a request, all or nobody.
    fn join(
        &mut self,
        ticket: RunTicket,
        accept_unbalanced: bool,
        players: Vec<(Applicant, PlayerFacts)>,
    ) -> Result<Vec<CharacterId>, RegistrationLine> {
        let registrations = &mut self.registrations;
        // The event may have started since the request.
        let open = registrations
            .open
            .get_mut(&ticket)
            .ok_or(RegistrationLine::Closed)?;
        let definition = self
            .deps
            .content
            .events
            .definition(open.event)
            .ok_or(RegistrationLine::Closed)?;
        let taken = |character| RegistrationLine::Member {
            character,
            why: MemberRefusal::Occupied(Occupied::Registered),
        };
        let applicants: Vec<Applicant> = players.iter().map(|(who, _)| who.clone()).collect();
        let characters: Vec<CharacterId> = applicants.iter().map(|who| who.character).collect();
        if let Some(registered) = characters
            .iter()
            .find(|who| registrations.book.place_of(**who).is_some())
        {
            return Err(taken(*registered));
        }
        check_registration(definition, team_war(definition), true, &applicants).map_err(
            |refusal| match refusal {
                RegistrationRefusal::Closed => RegistrationLine::Closed,
                RegistrationRefusal::Classes => RegistrationLine::Classes,
                RegistrationRefusal::Member { character, why } => {
                    RegistrationLine::Member { character, why }
                }
            },
        )?;
        let entry = Entry {
            members: players
                .iter()
                .map(|(who, facts)| Member {
                    character: who.character,
                    class: who.class,
                    nation: facts.nation,
                    gear_score: who.gear_score,
                    group: group_of(definition, who.level),
                    season_points: facts.season_battle_points,
                    level: u8::try_from(who.level).unwrap_or(u8::MAX),
                })
                .collect(),
            accept_unbalanced,
        };
        open.queue.join(entry).map_err(|refusal| match refusal {
            JoinRefusal::Empty => RegistrationLine::Failed,
            JoinRefusal::TooLarge => RegistrationLine::TooLarge,
            JoinRefusal::MixedNations => RegistrationLine::MixedNations,
            JoinRefusal::Registered(character) => taken(character),
        })?;
        // Nobody of them is in it: that was looked at above.
        if let Err(character) = registrations
            .book
            .register(&characters, Registered::Event(ticket))
        {
            tracing::error!(character_id = character.0, "registered at two places");
        }
        Ok(characters)
    }

    async fn refuse(&mut self, by: CharacterId, line: RegistrationLine) {
        tracing::debug!(character_id = by.0, ?line, "registration refused");
        self.tell_player(by, RegistrationNotice::Refused(line))
            .await;
    }

    /// Ends the registration of `character`, and of those that lose their place with it. `why` is what the
    /// character itself is told; `None` = it is not there to be told. `false` = it was not registered.
    async fn end_registration(
        &mut self,
        character: CharacterId,
        why: Option<RegistrationEnd>,
    ) -> bool {
        let Some(removed) = self.registrations.take_out(character) else {
            return false;
        };
        if let Some(why) = why {
            self.tell_player(character, RegistrationNotice::Over(why))
                .await;
        }
        for other in removed {
            let over = RegistrationNotice::Over(RegistrationEnd::Party);
            self.tell_player(other, over).await;
        }
        true
    }

    /// Who is no member of its party any more loses the place it has by it.
    async fn party_changed(&mut self, update: &PartyUpdate) {
        let gone: Vec<CharacterId> = match update {
            PartyUpdate::Changed {
                cause: PartyCause::Left | PartyCause::Kicked | PartyCause::Lost,
                who,
                ..
            } => vec![*who],
            PartyUpdate::Ended {
                members,
                end: PartyEnd::Disbanded,
                ..
            } => members.clone(),
            _ => return,
        };
        for character in gone {
            if self.registrations.is_with_party(character) {
                self.end_registration(character, Some(RegistrationEnd::Party))
                    .await;
            }
        }
    }

    /// Tells a player, wherever it is; one that is in no instance is not told.
    async fn tell_player(&mut self, character: CharacterId, notice: RegistrationNotice) {
        tell(&self.deps.world, character, notice).await;
    }

    /// The registration of an occurrence opens.
    pub(super) fn open_registration(&mut self, ticket: RunTicket, event: EventId) {
        let Some(definition) = self.deps.content.events.definition(event) else {
            return;
        };
        let registration = registration_of(&self.deps.content, definition);
        self.registrations.open.insert(ticket, registration);
    }

    /// The occurrence does not take place: everybody is told.
    pub(super) async fn call_off_registration(&mut self, ticket: RunTicket) {
        let Some(open) = self.close_registration(ticket) else {
            return;
        };
        for character in open.queue.everybody() {
            let over = RegistrationNotice::Over(RegistrationEnd::Cancelled);
            self.tell_player(character, over).await;
        }
        // K419: the join windows close.
        self.close_windows(open.event, Vec::new()).await;
    }

    fn close_registration(&mut self, ticket: RunTicket) -> Option<OpenRegistration> {
        let open = self.registrations.open.remove(&ticket);
        self.registrations.book.clear(Registered::Event(ticket));
        if self.registrations.open.is_empty() {
            self.registrations.moved.clear();
        }
        open
    }

    /// The registration of an occurrence ends with its start: the rooms for whoever is ready now (none = too few
    /// players), and who was registered at the close.
    pub(super) async fn matched_rooms(
        &mut self,
        ticket: RunTicket,
    ) -> (Vec<MatchedRoom>, Vec<CharacterId>) {
        let Some(mut open) = self.close_registration(ticket) else {
            return (Vec::new(), Vec::new());
        };
        let registered: Vec<CharacterId> = open.queue.everybody().collect();
        // K419: the join windows close with the registration, but those of the registered, who go into the rooms;
        // who of them goes into none has its window closed once the rooms stand (`run_started`).
        self.close_windows(open.event, registered.clone()).await;
        let answers = ask_all(&self.deps.world, &registered).await;
        let mut ready: BTreeMap<CharacterId, PlayerFacts> = BTreeMap::new();
        let mut absent = Vec::new();
        for (character, facts) in registered.iter().zip(answers) {
            match facts {
                Some(facts) if is_ready(&facts) => {
                    ready.insert(*character, facts);
                }
                facts => absent.push((*character, why_not(facts.as_ref()))),
            }
        }
        for (character, why) in absent {
            // It may have lost its place with an earlier one of its party.
            let Some(left) = open.queue.leave(character) else {
                continue;
            };
            self.tell_player(character, RegistrationNotice::Over(why))
                .await;
            for other in left.removed {
                let over = RegistrationNotice::Over(RegistrationEnd::Party);
                self.tell_player(other, over).await;
            }
        }
        if let Some(definition) = self.deps.content.events.definition(open.event) {
            for (character, facts) in &ready {
                open.queue
                    .set_group(*character, group_of(definition, facts.level));
                // The rank of the start counts (PN 3.3.1): battle points may have changed while it waited.
                open.queue
                    .set_season_points(*character, facts.season_battle_points);
            }
        }
        let teams: Vec<[Vec<CharacterId>; 2]> = match open.places {
            Places::Teams => open
                .queue
                .try_match(&mut self.deps.rng)
                .into_iter()
                .map(|teams| [teams.team_a, teams.team_b])
                .collect(),
            Places::Free {
                least,
                most,
                at_random,
            } => {
                let players: Vec<CharacterId> = open.queue.everybody().collect();
                let rooms = if at_random {
                    free_rooms_at_random(&players, least, most, &mut self.deps.rng)
                } else {
                    free_rooms(&players, least, most)
                };
                if !rooms.is_empty() {
                    open.queue = Queue::new(open.queue.rules());
                }
                rooms.into_iter().map(|room| [room, Vec::new()]).collect()
            }
        };
        for character in open.queue.everybody() {
            let over = RegistrationNotice::Over(RegistrationEnd::NoPlace);
            self.tell_player(character, over).await;
        }
        let Some(definition) = self.deps.content.events.definition(open.event) else {
            return (Vec::new(), registered);
        };
        let rooms = teams
            .into_iter()
            .filter_map(|teams| self.room_of(definition, &open, teams, &ready))
            .collect();
        (rooms, registered)
    }

    /// Those of `members` that still want to enter their room, which took a while to open; the others are told. What
    /// a player asked meanwhile waits in the queue of this service, so its instance is asked.
    ///
    /// Nobody stays outside silently (P9-286): the one that stays out reads why, and the members of its team that
    /// go in read its name.
    pub(super) async fn still_ready(&mut self, members: Vec<RoomMember>) -> Vec<RoomMember> {
        let characters: Vec<CharacterId> = members.iter().map(|m| m.entrant.character).collect();
        let answers = ask_all(&self.deps.world, &characters).await;
        let mut staying = Vec::with_capacity(members.len());
        let mut outside = Vec::new();
        for (member, facts) in members.into_iter().zip(answers) {
            if facts.as_ref().is_some_and(is_ready) {
                staying.push(member);
            } else {
                let over = RegistrationNotice::Over(why_not(facts.as_ref()));
                self.tell_player(member.entrant.character, over).await;
                outside.push(member.entrant);
            }
        }
        for gone in &outside {
            let Some(team) = gone.team else {
                continue;
            };
            tracing::info!(
                character_id = gone.character.0,
                team = team.get(),
                "a member stays outside its room at the start"
            );
            let mates: Vec<CharacterId> = staying
                .iter()
                .filter(|member| member.entrant.team == Some(team))
                .map(|member| member.entrant.character)
                .collect();
            for mate in mates {
                self.tell_player(mate, RegistrationNotice::Without(gone.character))
                    .await;
            }
        }
        staying
    }

    /// The room for two teams, or for the first list alone where everybody fights everybody.
    fn room_of(
        &self,
        definition: &EventDefinition,
        open: &OpenRegistration,
        teams: [Vec<CharacterId>; 2],
        ready: &BTreeMap<CharacterId, PlayerFacts>,
    ) -> Option<MatchedRoom> {
        let zones = &self.deps.content.zones;
        let level = definition.level_path.as_deref()?;
        let points = zones.start_points(level);
        let has_teams = open.places == Places::Teams;
        // The castle war moves every character to its first teleport point, and a login back into the room lands at the
        // member's start (official: PN 10.0.0 item 18, forum thread 20959); never inside the castle.
        let first_point = matches!(definition.config, EventConfig::CastleWar(_))
            .then(|| zones.first_teleport_point(level))
            .flatten();
        let mut members = Vec::new();
        // Team A stands at the points of Karus, team B at those of El Morad, as the levels place them; a town
        // revive uses the same side (`side_of_team`, P9-482).
        for (team, players) in [(TEAM_A, &teams[0]), (TEAM_B, &teams[1])] {
            let nation = NonZeroU8::new(team).and_then(side_of_team)?;
            for (place, character) in players.iter().enumerate() {
                let own = if has_teams {
                    zones.start_point(level, nation)
                } else if first_point.is_some() {
                    first_point
                } else {
                    place
                        .checked_rem(points.len())
                        .and_then(|index| points.get(index))
                };
                let Some(point) = own.or_else(|| points.first()) else {
                    tracing::error!(
                        level_path = level,
                        "level of an event without a start point"
                    );
                    return None;
                };
                let facts = ready.get(character)?;
                members.push(RoomMember {
                    entrant: RoomEntrant {
                        character: *character,
                        team: has_teams.then(|| NonZeroU8::new(team)).flatten(),
                        start: RoomPlace {
                            position: point.location_cm,
                            rotation_yaw: point.rotation_yaw_deg,
                        },
                        fallback: self.home_of(facts),
                    },
                    // No event with teams has a price.
                    charge: EntryCharge::Free,
                });
            }
        }
        let names = match (has_teams, open.is_nation_war) {
            (false, _) => ["", ""],
            (true, true) => NATION_NAMES,
            (true, false) => TEAM_NAMES,
        };
        Some(MatchedRoom {
            members,
            team_names: names.map(str::to_owned),
            difficulty: None,
        })
    }

    /// The start place of a new character of the player's kind, for the way home when its old zone is full.
    fn home_of(&self, facts: &PlayerFacts) -> Option<HomePlace> {
        let row = self
            .deps
            .content
            .classes
            .starts()
            .find(|row| row.race == facts.race && row.nation == facts.nation)?;
        Some(HomePlace {
            zone: row.zone_id,
            channel: None,
            place: RoomPlace {
                position: row.location_cm,
                rotation_yaw: row.rotation_yaw_deg,
            },
        })
    }

    /// The players of a matched room are on their way, or could not enter it.
    pub(super) async fn tell_matched(&mut self, players: &[CharacterId], enter: bool) {
        for character in players {
            let notice = if enter {
                RegistrationNotice::Entering
            } else {
                RegistrationNotice::Over(RegistrationEnd::NotEntered)
            };
            self.tell_player(*character, notice).await;
        }
    }

    /// A player left a room for good. Only a leave out of a fight counts against it, once.
    pub(super) async fn left_room(
        &mut self,
        room: EventRoomRunId,
        character: CharacterId,
        is_inside: bool,
        counts: bool,
    ) {
        if is_inside && let Err(refusal) = self.deps.world.leave_this_room(room, character).await {
            // It is on its way already: a second press of the button.
            tracing::debug!(character_id = character.0, room_run = room.0, %refusal, "way out of a room refused");
            return;
        }
        if !counts {
            return;
        }
        let Some((run, event)) = self.first_leave(room, character) else {
            return;
        };
        let definition = self.deps.content.events.definition(event);
        let Some((definition, zone)) = definition.and_then(|d| Some((d, d.zone?))) else {
            return;
        };
        let Some(rule) = leave_rule(definition) else {
            return;
        };
        let at = self.wall();
        let change = move |leaves: &EventLeaves| {
            let next = record_of(leaves).after_leave(Some(&rule), run.0, at.as_second())?;
            Some(EventLeaves {
                escape_count: next.escape_count,
                ban_count: next.ban_count,
                last_escape_at: Some(leaves.last_escape_at.map_or(at, |last| last.max(at))),
                banned_after: next.banned_after_run.map(EventRunId),
            })
        };
        retried("leave of an event", || {
            self.deps.runs.count_leave(character, zone, at, &change)
        })
        .await;
        tracing::info!(
            character_id = character.0,
            event_id = event.0,
            run_id = run.0,
            "left a running event"
        );
    }
}

async fn tell(world: &WorldHandle, character: CharacterId, notice: RegistrationNotice) {
    let Ok(Some(instance)) = world.instance_of(character).await else {
        return;
    };
    send(
        &instance,
        event(EventInput::Registration { character, notice }),
    )
    .await;
}
