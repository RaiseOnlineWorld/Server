//! The event service (Phase 7 Task 5) over World, the keeper and records in memory. The test plays the
//! instances: it reads their queues and sends their reports.
//!
//! The director's times come from the `ManualClock`; the service wakes by the paused clock of tokio, so
//! [`pass`] waits exactly for its next looks at the clock.

use super::*;

use std::collections::BTreeSet;

use ro_content::event::EventRows;
use ro_content::event::definition::EventDefinitionRow;
use ro_content::event::reward::{MatchResult, ResultKey};
use ro_content::test_support::ContentBuilder;
use ro_content::{
    BonusKind, CharacterClass, Content, LevelSelection, Nation, Race, StartPoint, ValueStatus,
    ZoneDefinition, ZoneLevel,
};
use ro_db::{
    BonusPlace, EventLeaves, EventRunId, EventStateKey, LatestStart, LeaveChange, LeavesOf,
    NewEventRun, OpenEventRun, OpenRunError, RunMemory,
};
use ro_game::event::bonus::{BonusCommand, BonusOrder, BonusUpdate};
use ro_game::event::message::{EventInput, EventReport, EventReporter, NoticeKind, RoomResult};
use ro_game::event::registration::{
    PlayerFacts, RegistrationEnd, RegistrationLine, RegistrationNotice, RegistrationRpc, Squad,
};
use ro_game::event::run::{RunKey, RunSetup};
use ro_game::event::script::{DataOnlyEvents, Winner};
use ro_game::reward::choice::Participant;
use ro_game::world::event::director::{RunScope, StartRefusal};
use ro_game::world::event::registration::{MemberRefusal, Occupied};
use ro_game::world::event::runs::{RunFuture, RunLedger};
use ro_game::world::event::schedule::EventZone;
use ro_game::world::event::service::{
    EventCommandError, EventDeps, EventDirectorHandle, EventService, Stopped,
};
use ro_protocol::enums::{ESquadPlayerRole, ZoneAbilityType};
use ro_util::ClientBuild;

#[path = "castle.rs"]
mod castle;
#[path = "collection_race.rs"]
mod collection_race;
#[path = "hunting.rs"]
mod hunting;
#[path = "lucky_draw.rs"]
mod lucky_draw;

use hunting::Hunts;
use lucky_draw::Rounds;

const BOSS: EventId = EventId(-1);
const WAR: EventId = EventId(-6);
const LOST_WAR: EventId = EventId(-7);
/// A zone the fake rooms do not open.
const NO_ENDPOINT: ZoneId = ZoneId(17_500);
const BONUS: EventId = EventId(-31);
const LEVEL: &str = "/Game/Maps/War/L_War";
const FESTIVAL: EventId = EventId(-24);
const LUCKY: EventId = EventId(-9);
const HUNT: EventId = EventId(-36);

/// The records of the occurrences with the rules of the tables.
#[derive(Default)]
struct Runs {
    rows: Mutex<Vec<Row>>,
    rates: Mutex<BTreeMap<EventId, u16>>,
    memory: Mutex<BTreeMap<EventRunId, RunMemory>>,
    leaves: Mutex<BTreeMap<CharacterId, EventLeaves>>,
    /// The GM's event bans counted in events, with the events left (K413 (3)).
    banned: Mutex<BTreeMap<CharacterId, u8>>,
    /// The next `open` writes its row and loses the answer.
    loses_answer: Mutex<bool>,
    /// The rows of the castles (`game.event_state`).
    castles: Mutex<Vec<(EventStateKey, ro_db::CastleState)>>,
    /// The deposits of the tax share that reached a castle (P9-491). The fake books them straight into the balance;
    /// the weekly move of the share into the balance is the database's (K409 (7), `ro-db` tests).
    deposits: Mutex<Vec<(EventStateKey, ro_db::TaxDeposit)>>,
    /// The weeks the service asked to assign, by castle (K409 (7)).
    assigned: Mutex<Vec<(EventStateKey, i64)>>,
    /// The castle tax the window's withdrawals put into a box, by castle (P11-104): clan, leader and gold.
    withdrawn: Mutex<Vec<(EventStateKey, ro_util::ClanId, CharacterId, ro_util::Gold)>>,
    /// The castles' tax histories, the newest first (K418 (1); written by the database in `ro-db`).
    tax_history: Mutex<Vec<(EventStateKey, ro_db::CastleTaxEntry)>>,
    /// While set, a read of a castle's row waits for a permit: a slow database.
    castle_gate: Mutex<Option<Arc<tokio::sync::Semaphore>>>,
}

struct Row {
    run: EventRunId,
    event: EventId,
    zone: Option<ZoneId>,
    channel: Option<i16>,
    ends_at: Option<Timestamp>,
    end: Option<EndReason>,
}

impl Runs {
    fn row(&self, event: EventId, zone: Option<ZoneId>, ends_at: Option<Timestamp>) -> EventRunId {
        let mut rows = self.rows.lock().unwrap();
        let run = EventRunId(i64::try_from(rows.len()).unwrap() + 1);
        rows.push(Row {
            run,
            event,
            zone,
            channel: None,
            ends_at,
            end: None,
        });
        run
    }

    /// The ends of the rows, in their order; `None` = open.
    fn ends(&self) -> Vec<(EventId, Option<EndReason>)> {
        let rows = self.rows.lock().unwrap();
        rows.iter().map(|row| (row.event, row.end)).collect()
    }

    fn castle_row(&self, key: EventStateKey, state: ro_db::CastleState) {
        self.castles.lock().unwrap().push((key, state));
    }

    /// The deposits the balances took, in their order.
    fn deposits(&self) -> Vec<(EventStateKey, ro_db::TaxDeposit)> {
        self.deposits.lock().unwrap().clone()
    }

    /// The weeks the service asked to assign, in their order.
    fn assigned(&self) -> Vec<(EventStateKey, i64)> {
        self.assigned.lock().unwrap().clone()
    }

    /// The withdrawals that reached a box, in their order.
    fn withdrawn(&self) -> Vec<(EventStateKey, ro_util::ClanId, CharacterId, ro_util::Gold)> {
        self.withdrawn.lock().unwrap().clone()
    }

    /// An entry of the tax history of the castle of `key`, after (older than) those given before.
    fn tax_entry(&self, key: EventStateKey, entry: ro_db::CastleTaxEntry) {
        self.tax_history.lock().unwrap().push((key, entry));
    }

    /// The balance of the castle of `key`.
    fn balance(&self, key: EventStateKey) -> Option<ro_util::Gold> {
        let castles = self.castles.lock().unwrap();
        castles
            .iter()
            .find(|(at, _)| *at == key)
            .map(|(_, state)| state.balance)
    }

    fn change<T>(&self, run: EventRunId, change: impl FnOnce(&mut Row) -> T) -> Option<T> {
        let mut rows = self.rows.lock().unwrap();
        rows.iter_mut().find(|row| row.run == run).map(change)
    }
}

fn ready<'a, T: Send + 'a>(value: T) -> RunFuture<'a, T> {
    Box::pin(std::future::ready(value))
}

impl RunLedger for Runs {
    fn open<'a>(&'a self, new: &'a NewEventRun) -> RunFuture<'a, Result<EventRunId, OpenRunError>> {
        let run = self.row(new.event, new.zone, new.ends_at);
        self.change(run, |row| row.channel = new.channel);
        if std::mem::take(&mut *self.loses_answer.lock().unwrap()) {
            return ready(Err(OpenRunError::Db(DbError::CommitUnknown(
                sqlx::Error::WorkerCrashed,
            ))));
        }
        ready(Ok(run))
    }

    fn written<'a>(
        &'a self,
        new: &'a NewEventRun,
    ) -> RunFuture<'a, Result<Option<EventRunId>, DbError>> {
        let rows = self.rows.lock().unwrap();
        let found = rows
            .iter()
            .find(|row| row.event == new.event && row.end.is_none())
            .map(|row| row.run);
        ready(Ok(found))
    }

    fn close(
        &self,
        run: EventRunId,
        reason: EndReason,
        _state: i16,
        _at: Timestamp,
    ) -> RunFuture<'_, Result<bool, DbError>> {
        let closed = self.change(run, |row| {
            let was_open = row.end.is_none();
            row.end.get_or_insert(reason);
            was_open
        });
        ready(Ok(closed.unwrap_or(false)))
    }

    fn set_end(
        &self,
        run: EventRunId,
        ends_at: Timestamp,
        _at: Timestamp,
    ) -> RunFuture<'_, Result<bool, DbError>> {
        let set = self.change(run, |row| row.ends_at = Some(ends_at));
        ready(Ok(set.is_some()))
    }

    fn open_ones(&self) -> RunFuture<'_, Result<Vec<OpenEventRun>, DbError>> {
        let rows = self.rows.lock().unwrap();
        let open = rows
            .iter()
            .filter(|row| row.end.is_none())
            .map(|row| OpenEventRun {
                run: row.run,
                event: row.event,
                zone: row.zone,
                channel: row.channel,
                schedule_number: None,
                planned_start_at: None,
                ends_at: row.ends_at,
            })
            .collect();
        ready(Ok(open))
    }

    fn latest_planned(&self) -> RunFuture<'_, Result<Vec<LatestStart>, DbError>> {
        ready(Ok(Vec::new()))
    }

    fn keep_memory<'a>(
        &'a self,
        _key: EventStateKey,
        run: EventRunId,
        _state: i16,
        memory: &'a RunMemory,
        _at: Timestamp,
    ) -> RunFuture<'a, Result<(), DbError>> {
        self.memory.lock().unwrap().insert(run, memory.clone());
        ready(Ok(()))
    }

    fn memory(
        &self,
        _key: EventStateKey,
        run: EventRunId,
    ) -> RunFuture<'_, Result<RunMemory, DbError>> {
        let kept = self.memory.lock().unwrap().get(&run).cloned();
        ready(Ok(kept.unwrap_or_default()))
    }

    fn store_rate(
        &self,
        place: BonusPlace,
        percent: u16,
        _at: Timestamp,
    ) -> RunFuture<'_, Result<(), DbError>> {
        self.rates.lock().unwrap().insert(place.event, percent);
        ready(Ok(()))
    }

    fn leaves_of<'a>(
        &'a self,
        characters: &'a [CharacterId],
        _zone: ZoneId,
        event: EventId,
    ) -> RunFuture<'a, Result<Vec<LeavesOf>, DbError>> {
        let leaves = self.leaves.lock().unwrap();
        let rows = self.rows.lock().unwrap();
        let of = |character: &CharacterId| {
            let leaves = *leaves.get(character)?;
            let since = rows.iter().filter(|row| {
                row.event == event
                    && leaves.banned_after.is_some_and(|run| row.run > run)
                    && row.end != Some(EndReason::Cancelled)
            });
            Some(LeavesOf {
                character: *character,
                leaves,
                occurrences_since: u32::try_from(since.count()).unwrap(),
            })
        };
        ready(Ok(characters.iter().filter_map(of).collect()))
    }

    fn banned_by_count<'a>(
        &'a self,
        characters: &'a [CharacterId],
    ) -> RunFuture<'a, Result<Vec<(CharacterId, u8)>, DbError>> {
        let banned = self.banned.lock().unwrap();
        ready(Ok(characters
            .iter()
            .filter_map(|character| Some((*character, *banned.get(character)?)))
            .collect()))
    }

    fn count_leave<'a>(
        &'a self,
        character: CharacterId,
        _zone: ZoneId,
        _at: Timestamp,
        change: LeaveChange<'a>,
    ) -> RunFuture<'a, Result<(), DbError>> {
        let mut leaves = self.leaves.lock().unwrap();
        let now = leaves.get(&character).copied().unwrap_or_default();
        if let Some(next) = change(&now) {
            leaves.insert(character, next);
        }
        ready(Ok(()))
    }

    fn rate(&self, place: BonusPlace) -> RunFuture<'_, Result<Option<u16>, DbError>> {
        ready(Ok(self.rates.lock().unwrap().get(&place.event).copied()))
    }

    fn castle(
        &self,
        key: EventStateKey,
    ) -> RunFuture<'_, Result<Option<ro_db::CastleState>, DbError>> {
        let castles = self.castles.lock().unwrap();
        let row = castles
            .iter()
            .find(|(at, _)| *at == key)
            .map(|(_, state)| *state);
        let gate = self.castle_gate.lock().unwrap().clone();
        Box::pin(async move {
            if let Some(gate) = gate {
                let _permit = gate.acquire().await;
            }
            Ok(row)
        })
    }

    fn change_owner<'a>(
        &'a self,
        key: EventStateKey,
        _: i16,
        change: &'a ro_db::OwnerChange,
        _: Timestamp,
    ) -> RunFuture<'a, Result<bool, DbError>> {
        let mut castles = self.castles.lock().unwrap();
        let row = castles.iter_mut().find(|(at, _)| *at == key);
        let done = match row {
            Some((_, state)) if state.owner == change.from => {
                state.owner = change.to;
                state.alliance = change.alliance;
                true
            }
            Some(_) => false,
            None if change.from.is_none() => {
                castles.push((
                    key,
                    ro_db::CastleState {
                        owner: change.to,
                        alliance: change.alliance,
                        balance: ro_util::Gold(0),
                    },
                ));
                true
            }
            None => false,
        };
        ready(Ok(done))
    }

    /// As `EventStateRepo::collect_tax`: only for the owner of the row, up to the cap.
    fn collect_tax<'a>(
        &'a self,
        key: EventStateKey,
        deposit: &'a ro_db::TaxDeposit,
        _: Timestamp,
    ) -> RunFuture<'a, Result<Option<ro_util::Gold>, DbError>> {
        let mut castles = self.castles.lock().unwrap();
        let row = castles
            .iter_mut()
            .find(|(at, state)| *at == key && state.owner == Some(deposit.owner));
        let Some((_, state)) = row else {
            return ready(Ok(None));
        };
        let cap = deposit.cap.map_or(i64::MAX, |cap| cap.0);
        let room = cap.saturating_sub(state.balance.0).max(0);
        state.balance = ro_util::Gold(state.balance.0 + deposit.gold.0.min(room));
        self.deposits.lock().unwrap().push((key, *deposit));
        ready(Ok(Some(state.balance)))
    }

    /// As `EventStateRepo::assign_tax`: each week once; the balance is the fake's own.
    fn assign_tax(
        &self,
        key: EventStateKey,
        week_start: i64,
        _: Option<ro_util::Gold>,
        _: Timestamp,
    ) -> RunFuture<'_, Result<Option<ro_util::Gold>, DbError>> {
        let mut assigned = self.assigned.lock().unwrap();
        if assigned
            .iter()
            .any(|(at, week)| *at == key && *week >= week_start)
        {
            return ready(Ok(None));
        }
        assigned.push((key, week_start));
        ready(Ok(self.balance(key)))
    }

    /// As `EventStateRepo::withdraw_tax_to_box`: only for the owner of the row, never below 0.
    fn withdraw_tax(
        &self,
        key: EventStateKey,
        owner: ro_util::ClanId,
        to: CharacterId,
        gold: ro_util::Gold,
        _: Timestamp,
    ) -> RunFuture<'_, Result<Option<ro_util::Gold>, DbError>> {
        let mut castles = self.castles.lock().unwrap();
        let row = castles
            .iter_mut()
            .find(|(at, state)| *at == key && state.owner == Some(owner));
        let Some((_, state)) = row else {
            return ready(Ok(None));
        };
        if gold.0 <= 0 || gold > state.balance {
            return ready(Ok(None));
        }
        state.balance = ro_util::Gold(state.balance.0 - gold.0);
        self.withdrawn.lock().unwrap().push((key, owner, to, gold));
        ready(Ok(Some(state.balance)))
    }

    /// As `EventStateRepo::tax_history`: the castle's own entries, at most `limit`.
    fn tax_history(
        &self,
        key: EventStateKey,
        limit: i64,
    ) -> RunFuture<'_, Result<Vec<ro_db::CastleTaxEntry>, DbError>> {
        let room = usize::try_from(limit).unwrap_or(0);
        let history = self.tax_history.lock().unwrap();
        let page = history
            .iter()
            .filter(|(at, _)| *at == key)
            .map(|(_, entry)| entry.clone())
            .take(room)
            .collect();
        ready(Ok(page))
    }
}

/// The instances of the test answer the questions of the service while the test waits.
#[derive(Clone, Default)]
struct Hall {
    facts: Arc<Mutex<BTreeMap<CharacterId, PlayerFacts>>>,
    /// What a player says of itself from the question after the next on.
    later: Arc<Mutex<BTreeMap<CharacterId, PlayerFacts>>>,
    service: Arc<Mutex<Option<EventReporter>>>,
}

fn facts() -> PlayerFacts {
    PlayerFacts {
        class: CharacterClass::Warrior,
        level: 80,
        nation: Nation::Karus,
        race: Race::try_from(12_u8).unwrap(),
        battle_points: 0,
        gear_score: 0,
        premiums: Vec::new(),
        is_alive: true,
        occupied: None,
        is_in_pool: false,
        has_given_up: false,
        has_mount: true,
        season_battle_points: 0,
        is_attack_restricted: false,
    }
}

impl Hall {
    /// Answers what comes for a channel; everything else waits in the returned queue.
    fn hosts(&self, mut queue: mpsc::Receiver<InstanceInput>) -> mpsc::Receiver<InstanceInput> {
        let (tx, rx) = mpsc::channel(1_000);
        let hall = self.clone();
        tokio::spawn(async move {
            while let Some(input) = queue.recv().await {
                match input {
                    InstanceInput::Event(EventInput::Connect(service)) => {
                        *hall.service.lock().unwrap() = Some(service);
                    }
                    InstanceInput::Event(EventInput::Ask { character, reply }) => {
                        let facts = hall.facts.lock().unwrap().get(&character).cloned();
                        if let Some(next) = hall.later.lock().unwrap().remove(&character) {
                            hall.facts.lock().unwrap().insert(character, next);
                        }
                        if let Some(facts) = facts {
                            reply.send(facts).unwrap();
                        }
                    }
                    other => {
                        if tx.send(other).await.is_err() {
                            return;
                        }
                    }
                }
            }
        });
        rx
    }

    fn knows(&self, player: &Player, change: impl FnOnce(&mut PlayerFacts)) {
        let mut facts = facts();
        change(&mut facts);
        self.facts.lock().unwrap().insert(player.character, facts);
    }

    fn says(&self, report: EventReport) {
        self.service.lock().unwrap().as_ref().unwrap().send(report);
    }

    fn asks(&self, by: &Player, request: RegistrationRpc) {
        self.says(EventReport::Registration {
            by: by.character,
            request,
        });
    }
}

fn definition(event: EventId, code: &str, module: &str) -> EventDefinitionRow {
    EventDefinitionRow {
        event,
        code: code.to_owned(),
        name: code.to_owned(),
        module: module.to_owned(),
        room_type: None,
        zone: Some(DORION),
        run_mode: "attach".to_owned(),
        minimum_level: None,
        maximum_level: None,
        minimum_battle_point: None,
        duration_minutes: None,
        preparation_minutes: None,
        pause_minutes: None,
        winning_score: None,
        priority: 0,
        exclusive_group: None,
        rule_override: "{}".to_owned(),
        configuration: "{}".to_owned(),
        configuration_version: 1,
        is_enabled: true,
        row_status: ValueStatus::Guessed,
    }
}

fn content() -> Arc<Content> {
    content_with(true)
}

/// `has_lucky_draw`: the event of the lucky draw is on.
fn content_with(has_lucky_draw: bool) -> Arc<Content> {
    Arc::new(builder_with(has_lucky_draw).build().unwrap())
}

/// The rows of [`content_with`], for a test that adds rows of its own.
fn builder_with(has_lucky_draw: bool) -> ContentBuilder {
    let level = |zone, path: &str| ZoneLevel {
        zone_id: zone,
        level_path: path.to_owned(),
        map_name: None,
        level_selection: LevelSelection::Only,
        is_default: true,
        landing_level_number: None,
        row_status: ValueStatus::Verified,
    };
    let two_players = r#"{"minimum_team_size": 1, "leave_ban":
        {"leaves": 2, "window_days": 7, "barred_events": 3}}"#;
    let start = |nation, x| StartPoint {
        level_path: LEVEL.to_owned(),
        actor_name: format!("Start {x}"),
        location_cm: Vec3::new(x, 0.0, 0.0),
        rotation_pitch_deg: 0.0,
        rotation_yaw_deg: 180.0,
        rotation_roll_deg: 0.0,
        town_nation: nation,
        random_radius_cm: 0.0,
        nation,
        minimum_level: 1,
        maximum_level: 85,
        level_number: ROOM_ZONE.0,
        gate_name: String::new(),
        player_level_cap: 0,
    };
    let definitions = vec![
        definition(BOSS, "boss", "boss_time"),
        EventDefinitionRow {
            duration_minutes: Some(60),
            ..definition(FESTIVAL, "festival", "seasonal")
        },
        EventDefinitionRow {
            zone: Some(ROOM_ZONE),
            run_mode: "instance".to_owned(),
            duration_minutes: Some(30),
            minimum_level: Some(70),
            configuration: two_players.to_owned(),
            ..definition(WAR, "war", "team_war")
        },
        EventDefinitionRow {
            zone: Some(NO_ENDPOINT),
            run_mode: "instance".to_owned(),
            duration_minutes: Some(30),
            configuration: two_players.to_owned(),
            ..definition(LOST_WAR, "lost_war", "team_war")
        },
        EventDefinitionRow {
            zone: None,
            duration_minutes: Some(60),
            configuration: r#"{"bonus_type": 1, "bonus_rate": 100}"#.to_owned(),
            ..definition(BONUS, "bonus_experience", "bonus")
        },
        EventDefinitionRow {
            zone: None,
            is_enabled: has_lucky_draw,
            ..definition(LUCKY, "lucky_draw", "lucky_draw")
        },
        hunting::definition_row(),
    ];
    ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
        .zone_level(level(DORION, "/Game/Maps/Dorion/L_Dorion"))
        .zone_level(level(ROOM_ZONE, LEVEL))
        .zone_level(level(NO_ENDPOINT, LEVEL))
        .start_point(start(Nation::Karus, 100.0))
        .start_point(start(Nation::Elmorad, 200.0))
        .lucky_draws(lucky_draw::draws())
        .item(hunting::coins())
        .events(EventRows {
            definitions,
            rewards: hunting::prizes(),
            ..EventRows::default()
        })
}

/// The room zone's row with the `RoomType` of the 8v8 arena (content 0000: zone 13000, whose level's room actor
/// `EventRoom_Bp_C` says PartyvsParty); its other values are Dorion's of the player tests.
fn party_arena_zone() -> ZoneDefinition {
    ZoneDefinition {
        zone_id: ROOM_ZONE,
        zone_name: "PartyArena".to_owned(),
        zone_packet_name: "Pvp_BigArena_Party".to_owned(),
        room_type: RoomType::PartyvsParty,
        event_room_type: None,
        dungeon_type: None,
        zone_type: ZoneAbilityType::ZoneAbilityNeutral,
        zone_flags: 0,
        tariff: 10,
        minimum_level: 1,
        maximum_level: 85,
        general_chat_id: ROOM_ZONE.0,
        trade_chat_id: ROOM_ZONE.0,
        loyalty_source: 0,
        loyalty_target: 0,
        is_pvp_coin_drop: false,
        is_add_loyalty_monthly: false,
        is_trade_other_nation: false,
        is_trade_same_nation: true,
        trade_player_merchant: 1,
        is_talk_other_nation: false,
        is_talk_same_nation: true,
        is_attack_same_nation: false,
        is_attack_other_nation: true,
        is_war_zone: false,
        is_friendly_npc: false,
        is_clan_update: false,
        is_blink_enabled: false,
        is_player_kill_zone: false,
        is_player_kill_event_zone: false,
        is_event_zone: true,
        is_block_pawn: false,
        maximum_users: 1000,
        row_status: ValueStatus::Guessed,
    }
}

struct Scene {
    f: Fixture,
    runs: Arc<Runs>,
    rounds: Arc<Rounds>,
    hunts: Arc<Hunts>,
    races: Arc<collection_race::Races>,
    hall: Hall,
    events: EventDirectorHandle,
}

/// The service after its boot over `runs`; it runs.
async fn scene_over(f: Fixture, runs: Arc<Runs>) -> Scene {
    scene_with(f, runs, Arc::default()).await
}

async fn scene_with(f: Fixture, runs: Arc<Runs>, rounds: Arc<Rounds>) -> Scene {
    scene_of(f, runs, rounds, content()).await
}

async fn scene_of(
    f: Fixture,
    runs: Arc<Runs>,
    rounds: Arc<Rounds>,
    content: Arc<Content>,
) -> Scene {
    let hunts = Arc::new(Hunts::default());
    scene_all(f, runs, rounds, hunts, content).await
}

async fn scene_all(
    f: Fixture,
    runs: Arc<Runs>,
    rounds: Arc<Rounds>,
    hunts: Arc<Hunts>,
    content: Arc<Content>,
) -> Scene {
    scene_taxed(f, runs, rounds, hunts, content, None).await
}

/// The service that hears the tax of the market's sales from `taxes` (P9-491).
async fn scene_taxed(
    f: Fixture,
    runs: Arc<Runs>,
    rounds: Arc<Rounds>,
    hunts: Arc<Hunts>,
    content: Arc<Content>,
    taxes: Option<mpsc::UnboundedReceiver<ro_game::event::castle_war::tax::CollectedTax>>,
) -> Scene {
    scene_told(f, runs, rounds, hunts, content, taxes, None).await
}

/// [`scene_taxed`] that also hears the clans' disbands from `disbands` (K425 (b), K426).
async fn scene_told(
    f: Fixture,
    runs: Arc<Runs>,
    rounds: Arc<Rounds>,
    hunts: Arc<Hunts>,
    content: Arc<Content>,
    taxes: Option<mpsc::UnboundedReceiver<ro_game::event::castle_war::tax::CollectedTax>>,
    disbands: Option<mpsc::UnboundedReceiver<ro_util::ClanId>>,
) -> Scene {
    let races = Arc::new(collection_race::Races::default());
    let (events, inbox) = EventDirectorHandle::channel();
    let service = EventService::boot(
        EventDeps {
            world: f.world.clone(),
            rooms: Arc::clone(&f.keeper),
            runs: runs.clone(),
            content,
            clock: f.clock.clone(),
            rng: Box::new(StdRng::seed_from_u64(5)),
            lucky: rounds.clone(),
            hunts: hunts.clone(),
            races: races.clone(),
            lucky_news: None,
            castle_war_news: None,
            taxes,
            disbands,
            seeds: Box::new(StdRng::seed_from_u64(6)),
            boxes: None,
            scripts: Arc::new(DataOnlyEvents),
            zone: EventZone::parse("Etc/GMT-3").unwrap(),
            closed: BTreeSet::new(),
        },
        inbox,
    )
    .await
    .unwrap();
    tokio::spawn(service.run());
    Scene {
        f,
        runs,
        rounds,
        hunts,
        races,
        hall: Hall::default(),
        events,
    }
}

async fn scene() -> Scene {
    scene_over(fixture(), Arc::default()).await
}

/// The request of the client, which knows the event by the number without its sign.
fn register(event: EventId) -> RegistrationRpc {
    RegistrationRpc::Register {
        event: -event.0,
        accept_unbalanced: false,
    }
}

fn refused(line: RegistrationLine) -> RegistrationNotice {
    RegistrationNotice::Refused(line)
}

fn over(end: RegistrationEnd) -> RegistrationNotice {
    RegistrationNotice::Over(end)
}

fn lacks(player: &Player, why: MemberRefusal) -> RegistrationNotice {
    refused(RegistrationLine::Member {
        character: player.character,
        why,
    })
}

/// Lets the service look at its clock at least once.
async fn pass() {
    tokio::time::sleep(Duration::from_millis(2_100)).await;
}

/// What an instance was told of the events since the last look.
#[derive(Default)]
struct Told {
    attached: Vec<(Arc<RunSetup>, EventReporter)>,
    detached: Vec<RunKey>,
    stopped: Vec<RunKey>,
    paid: Vec<RunKey>,
    status: Vec<Vec<EventId>>,
    bonuses: Vec<BonusUpdate>,
    notices: Vec<(CharacterId, RegistrationNotice)>,
    /// The notices before an event: the event, the join window or a line, and whom it names.
    announced: Vec<(EventId, NoticeKind, Option<CharacterId>)>,
    /// The closes of the join windows (K419): the event and whose windows stay.
    closed: Vec<(EventId, Vec<CharacterId>)>,
}

fn told(queue: &mut mpsc::Receiver<InstanceInput>) -> Told {
    let mut told = Told::default();
    while let Ok(input) = queue.try_recv() {
        match input {
            InstanceInput::Event(EventInput::Attach(attach)) => {
                told.attached.push((attach.setup, attach.reports));
            }
            InstanceInput::Event(EventInput::Detach { run }) => told.detached.push(run),
            InstanceInput::Event(EventInput::Stop { run }) => told.stopped.push(run),
            InstanceInput::Event(EventInput::Paid { run }) => told.paid.push(run),
            InstanceInput::Event(EventInput::Status(lines)) => {
                told.status
                    .push(lines.iter().map(|line| line.event).collect());
            }
            InstanceInput::Event(EventInput::Registration { character, notice }) => {
                told.notices.push((character, notice));
            }
            InstanceInput::Event(EventInput::Announce(notice)) => {
                told.announced.push((notice.event, notice.kind, notice.to));
            }
            InstanceInput::Event(EventInput::CloseWindows { event, spare, .. }) => {
                told.closed.push((event, spare));
            }
            InstanceInput::Bonuses(update) => told.bonuses.push(update),
            _ => {}
        }
    }
    told
}

impl Scene {
    /// A channel of Dorion whose instance answers.
    async fn dorion(&self) -> mpsc::Receiver<InstanceInput> {
        let queue = self.f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
        self.hall.hosts(queue)
    }

    /// A player that is ready for the war.
    async fn ready(&self, name: &str) -> Player {
        let player = self.f.player(name).await;
        self.hall.knows(&player, |_| {});
        player
    }

    /// Announces the event and registers `players`, each alone.
    async fn register(&self, code: &str, event: EventId, players: &[&Player]) {
        self.events.start(code, "tester").await.unwrap();
        pass().await;
        for player in players {
            self.hall.asks(player, register(event));
        }
        pass().await;
    }

    /// Starts the war for `players`, who are at its door then, and returns its room.
    async fn war(&self, players: &[&Player]) -> OpenedRoom {
        self.register("war", WAR, players).await;
        self.past_the_registration().await;
        let [room] = self.f.world.rooms().await.unwrap()[..] else {
            panic!("one room stands");
        };
        OpenedRoom {
            run: room.run,
            key: room.key,
            event: WAR,
            room_type: RoomType::None,
        }
    }

    async fn registered(&self) -> usize {
        let lines = self.events.list().await.unwrap();
        lines.iter().map(|line| line.registered).sum()
    }

    async fn past_the_registration(&self) {
        self.f.clock.advance(Duration::from_secs(24 * 3_600));
        pass().await;
    }
}

#[tokio::test(start_paused = true)]
async fn the_boot_settles_the_last_run_before_anybody_comes_in() {
    let f = fixture();
    let runs = Arc::new(Runs::default());
    let now = Timestamp::from_millisecond(START_MILLIS).unwrap();
    let in_minutes = |minutes: u64| now.checked_add(Duration::from_secs(minutes * 60)).unwrap();
    runs.row(WAR, Some(ROOM_ZONE), Some(in_minutes(20)));
    let festival = runs.row(FESTIVAL, Some(DORION), Some(in_minutes(15)));
    let past = now.checked_sub(Duration::from_secs(60)).unwrap();
    runs.row(BONUS, None, Some(past));
    let kept = RunMemory {
        values: BTreeMap::from([("wave".to_owned(), 4)]),
        ..RunMemory::default()
    };
    runs.memory.lock().unwrap().insert(festival, kept.clone());

    let mut dorion = f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let s = scene_over(f, runs).await;
    // Already at the end of the boot, before the service runs.
    assert_eq!(
        s.runs.ends(),
        [
            (WAR, Some(EndReason::ServerStop)),
            (FESTIVAL, None),
            (BONUS, Some(EndReason::ServerStop))
        ]
    );
    pass().await;
    let told = told(&mut dorion);
    let [(setup, _)] = &told.attached[..] else {
        panic!("the festival goes on");
    };
    assert_eq!(setup.key, RunKey::Occurrence(festival));
    assert_eq!(setup.duration, Some(Duration::from_secs(15 * 60)));
    assert_eq!(setup.memory, kept);
}

#[tokio::test(start_paused = true)]
async fn a_channel_that_opens_later_gets_the_rest_of_the_event() {
    let s = scene().await;
    let mut first = s.f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let mut elsewhere = s.f.channel(LUNASKAR, 1, LUNASKAR_ENDPOINT, 10).await;
    s.events.start("festival", "tester").await.unwrap();
    pass().await;
    let at_first = told(&mut first);
    assert_eq!(at_first.attached.len(), 1);
    // The official map of the running events does not name a season: its line reaches the instances unlisted, for
    // the bingo card (Task 29; `StatusLine::is_listed`).
    assert_eq!(at_first.status, [vec![FESTIVAL]]);

    s.f.clock.advance(Duration::from_secs(20 * 60));
    let mut second = s.f.channel(DORION, 2, DORION_2_ENDPOINT, 10).await;
    pass().await;
    let later = told(&mut second);
    let [(setup, _)] = &later.attached[..] else {
        panic!("the new channel has the event");
    };
    assert_eq!(setup.duration, Some(Duration::from_secs(40 * 60)));
    // Nobody is told twice, and no other zone at all.
    assert!(told(&mut first).attached.is_empty());
    assert!(told(&mut elsewhere).attached.is_empty());

    s.f.clock.advance(Duration::from_secs(40 * 60));
    pass().await;
    assert_eq!(told(&mut first).detached.len(), 1);
    assert_eq!(told(&mut second).detached.len(), 1);
    assert_eq!(s.runs.ends(), [(FESTIVAL, Some(EndReason::Completed))]);
}

#[tokio::test(start_paused = true)]
async fn an_event_without_a_length_ends_once_every_channel_is_done() {
    let s = scene().await;
    let mut first = s.f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let mut second = s.f.channel(DORION, 2, DORION_2_ENDPOINT, 10).await;
    s.events.start("boss", "tester").await.unwrap();
    pass().await;
    let (one, two) = (told(&mut first), told(&mut second));
    assert_eq!(one.status, [vec![BOSS]]);
    let done = |told: &Told, instance| {
        let (setup, reports) = &told.attached[0];
        reports.send(EventReport::Done {
            run: setup.key,
            instance: InstanceId(instance),
        });
    };
    done(&one, 1);
    pass().await;
    assert_eq!(s.runs.ends(), [(BOSS, None)], "the boss lives in channel 2");
    done(&two, 2);
    pass().await;
    assert_eq!(s.runs.ends(), [(BOSS, Some(EndReason::Completed))]);
}

#[tokio::test(start_paused = true)]
async fn a_lost_answer_never_makes_a_second_row() {
    let s = scene().await;
    *s.runs.loses_answer.lock().unwrap() = true;
    s.events.start("festival", "tester").await.unwrap();
    pass().await;
    pass().await;
    assert_eq!(s.runs.ends(), [(FESTIVAL, None)]);
    assert_eq!(s.events.list().await.unwrap().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_game_master_starts_an_event_once_and_stops_it() {
    let s = scene().await;
    let mut dorion = s.f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    assert_eq!(
        s.events.start("no_event", "tester").await,
        Err(EventCommandError::UnknownEvent("no_event".to_owned()))
    );
    s.events.start("festival", "tester").await.unwrap();
    pass().await;
    assert_eq!(
        s.events.start("festival", "tester").await,
        Err(EventCommandError::Refused(StartRefusal::StillRunning))
    );
    let run = s.events.list().await.unwrap()[0].run.unwrap();
    assert_eq!(s.events.stop(&run.to_string()).await, Ok(Stopped::Run));
    assert_eq!(
        s.events.stop(&run.to_string()).await,
        Err(EventCommandError::UnknownRun(run))
    );
    assert_eq!(
        told(&mut dorion).detached,
        [RunKey::Occurrence(EventRunId(run))]
    );
    // Called off before its start: no row, and it can be started again.
    s.events.start("war", "tester").await.unwrap();
    pass().await;
    assert_eq!(s.events.stop("war").await, Ok(Stopped::Announced));
    s.events.start("war", "tester").await.unwrap();
    assert_eq!(s.runs.ends(), [(FESTIVAL, Some(EndReason::Stopped))]);
}

#[tokio::test(start_paused = true)]
async fn an_event_without_players_is_cancelled() {
    let s = scene().await;
    s.events.start("war", "tester").await.unwrap();
    s.past_the_registration().await;
    assert_eq!(s.runs.ends(), [(WAR, Some(EndReason::Cancelled))]);
    assert_eq!(s.f.open_rooms().await, 0);
}

#[tokio::test(start_paused = true)]
async fn a_room_that_cannot_open_cancels_the_event_and_costs_nothing() {
    let s = scene().await;
    let mut dorion = s.dorion().await;
    let (ali, kaan) = (s.ready("Ali").await, s.ready("Kaan").await);
    s.register("lost_war", LOST_WAR, &[&ali, &kaan]).await;
    told(&mut dorion);
    s.past_the_registration().await;
    assert_eq!(s.runs.ends(), [(LOST_WAR, Some(EndReason::Cancelled))]);
    assert_eq!(s.f.ledger.ends(), [Some(EndReason::Cancelled)]);
    assert_eq!(s.f.ledger.purse(ali.character), 1);
    let mut notices = told(&mut dorion).notices;
    notices.sort_by_key(|(character, _)| *character);
    let not_entered = over(RegistrationEnd::NotEntered);
    assert_eq!(
        notices,
        [
            (ali.character, not_entered.clone()),
            (kaan.character, not_entered)
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn a_room_knows_its_event_before_its_players_and_is_paid_once() {
    let mut s = scene().await;
    let mut dorion = s.dorion().await;
    let (ali, kaan) = (s.ready("Ali").await, s.ready("Kaan").await);
    let room = s.war(&[&ali, &kaan]).await;
    let mut inside = s.f.queue(room);
    let start = told(&mut inside);
    let [(setup, reports)] = &start.attached[..] else {
        panic!("the room has its event");
    };
    assert_eq!((setup.key, setup.expected), (RunKey::Room(room.run), 2));
    let (ali, kaan) = s.f.follow_both(ali, kaan, &mut dorion).await;
    // Kaan loses the connection just before the end.
    let (account, key, late) = (kaan.account, kaan.key, kaan.character);
    kaan.held.leave.report(SaveCommitted::Saved);
    s.f.world.sweep_rooms().await.unwrap();

    let won = |character, is_inside| Participant {
        character,
        reached: ResultKey::Match {
            result: MatchResult::Win,
            gift_group: None,
            difficulty: None,
            gear_score: 0,
        },
        place: None,
        team: Some(1),
        is_inside,
        draws_from_pool: true,
    };
    let result = || {
        EventReport::Finished(Box::new(RoomResult {
            run: RunKey::Room(room.run),
            event: WAR,
            winner: Winner::Team(1),
            scores: Some([10, 3]),
            participants: vec![won(ali.character, true), won(late, true)],
        }))
    };
    reports.send(result());
    reports.send(result());
    pass().await;
    assert_eq!(
        s.f.ledger.end_of(room.run),
        Some(Some(EndReason::Completed))
    );
    assert_eq!(told(&mut inside).paid, [RunKey::Room(room.run)]);
    // The room and the record of the late player stay for a minute, and so does the occurrence.
    s.f.clock.advance(Duration::from_secs(59));
    pass().await;
    assert_eq!(s.f.open_rooms().await, 1);
    assert_eq!(s.runs.ends(), [(WAR, None)]);
    assert!(s.f.ledger.record(late).is_some());
    s.f.select(&account, &key, late).await;
    s.f.settle().await;
    assert_eq!(s.f.ledger.record(late), None, "settled with its return");

    s.f.clock.advance(Duration::from_secs(2));
    pass().await;
    assert_eq!(s.runs.ends(), [(WAR, Some(EndReason::Completed))]);
}

/// P11-028: the members of a room are told the `RoomType` of its zone in the 0x31 block, the value the start notice
/// carries (`zone_definition.room_type`, which the level's room actor sets: PartyvsParty for L_8v8Arena), not one the
/// event's `EEVTRoomType` would give (the 8v8 arena's event has none, so Event).
#[tokio::test(start_paused = true)]
async fn a_room_tells_its_members_the_room_type_of_its_zone() {
    let content = Arc::new(builder_with(true).zone(party_arena_zone()).build().unwrap());
    // vacuum guard: the event names no EEVTRoomType, the zone names PartyvsParty
    assert_eq!(
        content.events.definition(WAR).map(|d| d.room_type),
        Some(None)
    );
    assert_eq!(
        content.zones.definition(ROOM_ZONE).map(|z| z.room_type),
        Some(RoomType::PartyvsParty)
    );
    let s = scene_of(fixture(), Arc::default(), Arc::default(), content).await;
    let mut dorion = s.dorion().await;
    let (ali, kaan) = (s.ready("Ali").await, s.ready("Kaan").await);
    s.war(&[&ali, &kaan]).await;
    let (ali, kaan) = s.f.follow_both(ali, kaan, &mut dorion).await;
    for player in [&ali, &kaan] {
        let seat = player.held.room.expect("a seat in the room");
        assert_eq!(seat.wire_room_type(), RoomType::PartyvsParty);
    }
}

#[tokio::test(start_paused = true)]
async fn an_operator_stops_a_room_without_paying() {
    let s = scene().await;
    let _dorion = s.dorion().await;
    let (ali, kaan) = (s.ready("Ali").await, s.ready("Kaan").await);
    let room = s.war(&[&ali, &kaan]).await;
    let mut inside = s.f.queue(room);
    let run = s.events.list().await.unwrap()[0].run.unwrap();
    s.events.stop(&run.to_string()).await.unwrap();
    assert_eq!(told(&mut inside).stopped, [RunKey::Room(room.run)]);
    assert_eq!(s.f.ledger.end_of(room.run), Some(Some(EndReason::Stopped)));
    assert!(s.f.ledger.paid(room.run).is_empty());
    assert_eq!(s.runs.ends(), [(WAR, Some(EndReason::Stopped))]);
}

#[tokio::test(start_paused = true)]
async fn a_bonus_reaches_every_channel_and_ends_with_close_all() {
    let s = scene().await;
    let mut first = s.f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    let start = BonusCommand::Start(BonusOrder {
        kind: BonusKind::Experience,
        percent: 150,
        minutes: 30,
    });
    s.events
        .bonus(start, RunScope::SERVER, "tester")
        .await
        .unwrap();
    assert_eq!(s.runs.rates.lock().unwrap().get(&BONUS), Some(&150));
    let rate = |update: &BonusUpdate| {
        let now = s.f.clock.now();
        update.rates((DORION, 1), now).experience
    };
    assert_eq!(told(&mut first).bonuses.last().map(rate), Some(150));
    let mut second = s.f.channel(DORION, 2, DORION_2_ENDPOINT, 10).await;
    pass().await;
    let late = told(&mut second);
    assert_eq!(late.bonuses.last().map(rate), Some(150));
    assert!(late.attached.is_empty(), "the director alone runs a bonus");
    assert_eq!(
        s.events.bonus(start, RunScope::SERVER, "tester").await,
        Err(EventCommandError::Refused(StartRefusal::StillRunning))
    );
    s.events
        .bonus(BonusCommand::CloseAll, RunScope::SERVER, "tester")
        .await
        .unwrap();
    assert_eq!(told(&mut first).bonuses.last().map(rate), Some(0));
    assert_eq!(s.runs.ends(), [(BONUS, Some(EndReason::Stopped))]);
}

#[tokio::test(start_paused = true)]
async fn the_orderly_stop_ends_rooms_and_leaves_the_others_open() {
    let s = scene().await;
    let _dorion = s.dorion().await;
    let (ali, kaan) = (s.ready("Ali").await, s.ready("Kaan").await);
    let room = s.war(&[&ali, &kaan]).await;
    s.events.start("festival", "tester").await.unwrap();
    pass().await;
    s.events.shut_down().await;
    assert_eq!(
        s.runs.ends(),
        [(WAR, Some(EndReason::ServerStop)), (FESTIVAL, None)]
    );
    assert_eq!(
        s.f.ledger.end_of(room.run),
        Some(Some(EndReason::ServerStop))
    );
    assert_eq!(s.events.list().await, Err(EventCommandError::Gone));
}

#[tokio::test(start_paused = true)]
async fn a_player_registers_once_and_takes_it_back() {
    let s = scene().await;
    let mut dorion = s.dorion().await;
    let ali = s.ready("Ali").await;
    pass().await;
    s.hall.asks(&ali, register(WAR));
    pass().await;
    let me = ali.character;
    assert_eq!(
        told(&mut dorion).notices,
        [(me, refused(RegistrationLine::Closed))],
        "nothing is announced"
    );
    s.register("war", WAR, &[&ali]).await;
    let notices = told(&mut dorion).notices;
    assert!(
        matches!(&notices[..], [(who, RegistrationNotice::Registered { event, .. })]
            if *who == me && event == "war"),
        "{notices:?}"
    );
    assert_eq!(s.registered().await, 1);
    // Again for the same event, and for another one that opens meanwhile.
    s.events.start("lost_war", "tester").await.unwrap();
    pass().await;
    for event in [WAR, LOST_WAR] {
        s.hall.asks(&ali, register(event));
        pass().await;
        assert_eq!(
            told(&mut dorion).notices,
            [(
                me,
                lacks(&ali, MemberRefusal::Occupied(Occupied::Registered))
            )]
        );
    }
    s.hall.asks(&ali, RegistrationRpc::Unregister);
    s.hall.asks(&ali, RegistrationRpc::Unregister);
    pass().await;
    assert_eq!(
        told(&mut dorion).notices,
        [(me, over(RegistrationEnd::Own))],
        "taken back once"
    );
    assert_eq!(s.registered().await, 0);
}

/// A change of a player's facts for one case of a test.
type FactChange = fn(&mut PlayerFacts);

#[tokio::test(start_paused = true)]
async fn each_check_of_a_registration_is_told() {
    let s = scene().await;
    let mut dorion = s.dorion().await;
    let ali = s.ready("Ali").await;
    s.events.start("war", "tester").await.unwrap();
    pass().await;
    told(&mut dorion);
    let cases: [(FactChange, MemberRefusal); 4] = [
        (|facts| facts.level = 69, MemberRefusal::Level),
        (
            |facts| facts.occupied = Some(Occupied::Trade),
            MemberRefusal::Occupied(Occupied::Trade),
        ),
        (
            |facts| facts.occupied = Some(Occupied::Duel),
            MemberRefusal::Occupied(Occupied::Duel),
        ),
        (
            |facts| facts.is_in_pool = true,
            MemberRefusal::Occupied(Occupied::Registered),
        ),
    ];
    for (change, why) in cases {
        s.hall.knows(&ali, change);
        s.hall.asks(&ali, register(WAR));
        pass().await;
        assert_eq!(
            told(&mut dorion).notices,
            [(ali.character, lacks(&ali, why))]
        );
    }
    assert_eq!(s.registered().await, 0);
}

#[tokio::test(start_paused = true)]
async fn squad_list_from_the_client_is_not_trusted() {
    let s = scene().await;
    let mut dorion = s.dorion().await;
    let ali = s.ready("Ali").await;
    s.events.start("war", "tester").await.unwrap();
    pass().await;
    told(&mut dorion);
    let me = i32::try_from(ali.character.0).unwrap();
    let squad = |roles: &[(i32, ESquadPlayerRole)]| {
        RegistrationRpc::Squad(Squad::of(roles.iter().copied()))
    };
    for (request, line) in [
        // Ali has no party: whoever stands beside it in the packet is not asked.
        (
            squad(&[(me, ESquadPlayerRole::None), (99, ESquadPlayerRole::None)]),
            RegistrationLine::NotTheParty,
        ),
        (
            squad(&[(me, ESquadPlayerRole::Mage)]),
            RegistrationLine::Role,
        ),
    ] {
        s.hall.asks(&ali, request);
        pass().await;
        assert_eq!(told(&mut dorion).notices, [(ali.character, refused(line))]);
    }
    s.hall
        .asks(&ali, squad(&[(me, ESquadPlayerRole::Attacker)]));
    pass().await;
    assert_eq!(s.registered().await, 1);
}

#[tokio::test(start_paused = true)]
async fn disconnect_frees_the_queue_seat() {
    let s = scene().await;
    let mut dorion = s.dorion().await;
    let ali = s.ready("Ali").await;
    s.register("war", WAR, &[&ali]).await;
    assert_eq!(s.registered().await, 1);
    let (account, key, character) = (ali.account, ali.key, ali.character);
    ali.held.leave.report(SaveCommitted::Saved);
    pass().await;
    assert_eq!(s.registered().await, 0);
    // Back again, it is told and has to register anew.
    told(&mut dorion);
    let selection = s.f.select(&account, &key, character).await;
    let held =
        s.f.login(selection.zone_endpoint, &key, character)
            .await
            .unwrap()
            .hand_over();
    pass().await;
    assert_eq!(
        told(&mut dorion).notices,
        [(character, over(RegistrationEnd::Moved))]
    );
    assert_eq!(s.registered().await, 0);
    drop(held);
}

/// User 2026-12-31: whoever comes into the game while a registration is open hears of it as the others did when it
/// opened (its instance tells it only if it may enter); before the opening nobody is told anything.
#[tokio::test(start_paused = true)]
async fn an_arrival_hears_of_the_open_registration() {
    let s = scene().await;
    let mut dorion = s.dorion().await;
    let early = s.ready("Ali").await;
    pass().await;
    assert_eq!(told(&mut dorion).announced, [], "nothing is open yet");
    s.events.start("war", "tester").await.unwrap();
    pass().await;
    assert_eq!(
        told(&mut dorion).announced,
        [(WAR, NoticeKind::JoinWindow, None)],
        "vacuum guard: the opening is told to every channel"
    );
    let late = s.ready("Deniz").await;
    pass().await;
    assert_eq!(
        told(&mut dorion).announced,
        [(WAR, NoticeKind::JoinWindow, Some(late.character))]
    );
    drop(early);
}

#[tokio::test(start_paused = true)]
async fn who_is_not_ready_at_the_start_keeps_nobody_out() {
    let s = scene().await;
    let mut dorion = s.dorion().await;
    let (ali, kaan, can) = (
        s.ready("Ali").await,
        s.ready("Kaan").await,
        s.ready("Can").await,
    );
    s.register("war", WAR, &[&ali, &kaan, &can]).await;
    told(&mut dorion);
    s.hall.knows(&can, |facts| facts.is_alive = false);
    s.past_the_registration().await;
    assert_eq!(s.f.open_rooms().await, 1);
    let notices = told(&mut dorion).notices;
    // P9-286: a teammate of who stays outside hears its name; that notice is checked below.
    let of = |player: &Player| -> Vec<&RegistrationNotice> {
        let own = notices.iter().filter(|(who, notice)| {
            *who == player.character && !matches!(notice, RegistrationNotice::Without(_))
        });
        own.map(|(_, notice)| notice).collect()
    };
    for (to, notice) in &notices {
        if let RegistrationNotice::Without(whom) = notice {
            assert_eq!(*whom, can.character);
            assert!([ali.character, kaan.character].contains(to), "{to:?}");
        }
    }
    assert_eq!(of(&can), [&over(RegistrationEnd::NotReady)]);
    assert_eq!(of(&ali), [&RegistrationNotice::Entering]);
    assert_eq!(of(&kaan), [&RegistrationNotice::Entering]);
    // Late: the teams stand.
    s.hall.knows(&can, |_| {});
    s.hall.asks(&can, register(WAR));
    pass().await;
    assert_eq!(
        told(&mut dorion).notices,
        [(can.character, refused(RegistrationLine::Closed))]
    );
}

/// Whose windows each close of `closed` spares, in the order of the closes.
fn spared_by(closed: &[(EventId, Vec<CharacterId>)]) -> Vec<BTreeSet<CharacterId>> {
    closed
        .iter()
        .map(|(_, spare)| spare.iter().copied().collect())
        .collect()
}

/// K419 (review world-2): the registration's close spares the windows of the registered; one that then goes into no
/// room (here: not ready at the start) has its window closed once the rooms stand, and only who went in keeps its own.
#[tokio::test(start_paused = true)]
async fn a_registered_player_that_goes_into_no_room_has_its_window_closed() {
    let s = scene().await;
    let mut dorion = s.dorion().await;
    let (ali, kaan, can) = (
        s.ready("Ali").await,
        s.ready("Kaan").await,
        s.ready("Can").await,
    );
    s.register("war", WAR, &[&ali, &kaan, &can]).await;
    told(&mut dorion);
    s.hall.knows(&can, |facts| facts.is_alive = false);
    s.past_the_registration().await;
    assert_eq!(s.f.open_rooms().await, 1, "vacuum guard: the room stands");
    let closed = told(&mut dorion).closed;
    assert!(closed.iter().all(|(event, _)| *event == WAR), "{closed:?}");
    let everybody = BTreeSet::from([ali.character, kaan.character, can.character]);
    let inside = BTreeSet::from([ali.character, kaan.character]);
    assert_eq!(spared_by(&closed), [everybody, inside]);
}

/// K419 (world-2 check): when every registered player goes into a room, the registration's close was the only one
/// needed; the windows are not closed a second time on every instance.
#[tokio::test(start_paused = true)]
async fn a_start_that_leaves_nobody_out_closes_the_windows_once() {
    let s = scene().await;
    let mut dorion = s.dorion().await;
    let (ali, kaan) = (s.ready("Ali").await, s.ready("Kaan").await);
    s.register("war", WAR, &[&ali, &kaan]).await;
    told(&mut dorion);
    s.past_the_registration().await;
    assert_eq!(s.f.open_rooms().await, 1, "vacuum guard: the room stands");
    let closed = told(&mut dorion).closed;
    let everybody = BTreeSet::from([ali.character, kaan.character]);
    assert_eq!(spared_by(&closed), [everybody], "{closed:?}");
}

/// Players take themselves out: before the teams are made, and while its room is opened, when the request itself waits for
/// the service. None of them goes in, nobody of the others is kept out.
#[tokio::test(start_paused = true)]
async fn who_leaves_the_queue_while_the_room_is_made_stays_outside() {
    for is_late in [false, true] {
        let s = scene().await;
        let mut dorion = s.dorion().await;
        let (ali, kaan) = (s.ready("Ali").await, s.ready("Kaan").await);
        let (can, ece) = (s.ready("Can").await, s.ready("Ece").await);
        s.register("war", WAR, &[&ali, &kaan, &can, &ece]).await;
        told(&mut dorion);
        for player in [&can, &ece] {
            let gone = PlayerFacts {
                has_given_up: true,
                ..facts()
            };
            let answers = if is_late {
                &s.hall.later
            } else {
                &s.hall.facts
            };
            answers.lock().unwrap().insert(player.character, gone);
        }
        s.past_the_registration().await;
        // What they asked arrives when the room is open: it finds no registration.
        for player in [&can, &ece] {
            s.hall.asks(player, RegistrationRpc::Unregister);
        }
        pass().await;
        assert_eq!(s.f.open_rooms().await, 1, "{is_late}");
        let at_start = told(&mut dorion);
        // K419 (review world-2): only who went in keeps its join window.
        let inside = BTreeSet::from([ali.character, kaan.character]);
        assert_eq!(
            spared_by(&at_start.closed).last(),
            Some(&inside),
            "{is_late}"
        );
        let notices = at_start.notices;
        for (player, expected) in [
            (&ali, RegistrationNotice::Entering),
            (&kaan, RegistrationNotice::Entering),
            (&can, over(RegistrationEnd::Own)),
            (&ece, over(RegistrationEnd::Own)),
        ] {
            let own: Vec<_> = notices
                .iter()
                .filter(|(who, notice)| {
                    *who == player.character && !matches!(notice, RegistrationNotice::Without(_))
                })
                .map(|(_, notice)| notice)
                .collect();
            assert_eq!(own, [&expected], "{is_late}");
        }
        // P9-286: nobody stays outside silently. A teammate of one of them who goes in hears its name; nobody
        // else hears of it.
        let gone = [can.character, ece.character];
        for (to, notice) in &notices {
            if let RegistrationNotice::Without(whom) = notice {
                assert!(gone.contains(whom), "{is_late}: {whom:?}");
                assert!(
                    [ali.character, kaan.character].contains(to),
                    "{is_late}: {to:?} goes in"
                );
            }
        }
    }
}

#[tokio::test(start_paused = true)]
async fn an_event_that_is_called_off_tells_everybody_and_can_start_again() {
    let s = scene().await;
    let mut dorion = s.dorion().await;
    let ali = s.ready("Ali").await;
    s.register("war", WAR, &[&ali]).await;
    told(&mut dorion);
    s.events.stop("war").await.unwrap();
    pass().await;
    let cancelled = (ali.character, over(RegistrationEnd::Cancelled));
    let after_stop = told(&mut dorion);
    assert_eq!(after_stop.notices, [cancelled]);
    // K419: the join windows close with the call-off.
    assert_eq!(after_stop.closed, [(WAR, vec![])]);
    s.register("war", WAR, &[&ali]).await;
    assert_eq!(s.registered().await, 1);
    // Alone it makes no team.
    told(&mut dorion);
    s.past_the_registration().await;
    let no_place = (ali.character, over(RegistrationEnd::NoPlace));
    let after_start = told(&mut dorion);
    assert_eq!(after_start.notices, [no_place]);
    assert_eq!(s.runs.ends(), [(WAR, Some(EndReason::Cancelled))]);
    // K419: the registration's close spares the registered window; the cancel closes it too.
    assert_eq!(
        after_start.closed,
        [(WAR, vec![ali.character]), (WAR, vec![])]
    );
}

#[tokio::test(start_paused = true)]
async fn the_second_leave_bars_and_a_leave_counts_once() {
    let s = scene().await;
    let mut dorion = s.dorion().await;
    let (ali, kaan) = (s.ready("Ali").await, s.ready("Kaan").await);
    let first = EventLeaves {
        escape_count: 1,
        last_escape_at: Some(Timestamp::from_millisecond(START_MILLIS).unwrap()),
        ..EventLeaves::default()
    };
    s.runs.leaves.lock().unwrap().insert(ali.character, first);
    let room = s.war(&[&ali, &kaan]).await;
    let ali = s.f.follow(ali, &mut dorion).await;
    let out = || EventReport::Left {
        room: room.run,
        character: ali.character,
        is_inside: true,
        counts: true,
    };
    s.hall.says(out());
    s.hall.says(out());
    pass().await;
    let leaves = s.runs.leaves.lock().unwrap()[&ali.character];
    assert_eq!((leaves.escape_count, leaves.ban_count), (0, 1));
    assert_eq!(leaves.banned_after, Some(EventRunId(1)));

    assert_eq!(s.runs.leaves.lock().unwrap().len(), 1, "Kaan stayed");
}

#[tokio::test(start_paused = true)]
async fn a_barred_player_is_refused() {
    let s = scene().await;
    let mut dorion = s.dorion().await;
    let ali = s.ready("Ali").await;
    let banned = EventLeaves {
        ban_count: 1,
        banned_after: Some(EventRunId(1)),
        ..EventLeaves::default()
    };
    s.runs.leaves.lock().unwrap().insert(ali.character, banned);
    s.register("war", WAR, &[&ali]).await;
    assert_eq!(
        told(&mut dorion).notices,
        [(ali.character, lacks(&ali, MemberRefusal::Barred))]
    );
}

/// K413 (3): a GM's ban counted in events bars from the registration of every event while events are left, the
/// leaves of the event aside.
#[tokio::test(start_paused = true)]
async fn a_player_with_events_left_of_a_gm_ban_is_refused() {
    let s = scene().await;
    let mut dorion = s.dorion().await;
    let ali = s.ready("Ali").await;
    s.runs.banned.lock().unwrap().insert(ali.character, 3);
    s.register("war", WAR, &[&ali]).await;
    assert_eq!(
        told(&mut dorion).notices,
        [(ali.character, lacks(&ali, MemberRefusal::Barred))]
    );
    assert!(s.runs.leaves.lock().unwrap().is_empty(), "no leave stood");
}

#[tokio::test(start_paused = true)]
async fn the_orderly_stop_pays_who_could_still_come_back() {
    let s = scene().await;
    let mut dorion = s.dorion().await;
    let (ali, kaan) = (s.ready("Ali").await, s.ready("Kaan").await);
    let room = s.war(&[&ali, &kaan]).await;
    let (ali, kaan) = s.f.follow_both(ali, kaan, &mut dorion).await;
    kaan.held.leave.report(SaveCommitted::Saved);
    s.f.world.sweep_rooms().await.unwrap();
    let roll = s.f.keeper.settle(room.run).await.unwrap();
    assert_eq!(roll.late, [kaan.character]);
    let pay = |character| EventPayment {
        character,
        basis: ro_db::RewardBasis::default(),
        lines: Vec::new(),
    };
    let gifts = ro_game::reward::choice::Payments {
        now: vec![pay(ali.character)],
        late: vec![pay(kaan.character)],
        drawn: Vec::new(),
    };
    let result = ro_game::world::event::RoomResult::default();
    let payment = s.f.keeper.pay(room.run, &roll, result, gifts).await;
    assert_eq!(payment.paid(), [ali.character]);
    assert_eq!(s.f.ledger.paid(room.run), [ali.character]);
    s.events.shut_down().await;
    assert_eq!(
        s.f.ledger.paid(room.run),
        [ali.character, kaan.character],
        "once each"
    );
}
