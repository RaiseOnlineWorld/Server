#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

use std::sync::Mutex;

use ro_content::king_title::KingTitleRow;
use ro_content::test_support::ContentBuilder;
use ro_db::StoredScore;
use ro_db::moderation::{PunishmentOwner, PunishmentRow};
use ro_db::{
    Appearance, KingNote, MORPH_ARRAY_LEN, PastKing, StoredCandidate, StoredElection,
    StoredElectionTimes, StoredVote,
};
use ro_protocol::enums::EPunishmentTypes;
use ro_util::{AccountId, ClientBuild, ManualClock};

use super::super::clans::{ClanFuture, RankedClan};
use super::super::election::LONGEST_NOTE_CHARS;
use super::super::ledger::RankingFuture;
use super::*;

const HERO: CharacterId = CharacterId(1);
const RIVAL: CharacterId = CharacterId(2);
const HALL: InstanceId = InstanceId(7);
const OTHER_HALL: InstanceId = InstanceId(8);
/// The clock starts here, seconds.
const START: i64 = 1_797_000_000;

fn ready<'a, T: Send + 'a>(value: T) -> RankingFuture<'a, T> {
    Box::pin(std::future::ready(Ok(value)))
}

fn second(seconds: i64) -> Timestamp {
    Timestamp::from_second(START + seconds).unwrap()
}

/// The table: one open season, and what was written at each end.
#[derive(Default)]
struct Table {
    open: i64,
    ends_at: Option<Timestamp>,
    scores: Vec<StoredScore>,
    ends: Vec<(i64, Vec<SeasonPlace>)>,
    /// The rank rewards parked at each end (P9-480).
    prizes: Vec<(i64, Vec<SeasonPrize>)>,
    holders: Vec<KingTitleHolder>,
    elections: Vec<StoredElection>,
    /// The living characters.
    characters: Vec<CharacterRow>,
    /// The kings that were elected, by nation.
    crowned: Vec<(i32, Option<CharacterId>)>,
    /// The punishments of all accounts and characters.
    punishments: Vec<PunishmentRow>,
    /// The kings' own notes (K331).
    king_notes: Vec<KingNote>,
    /// The next end of a season is refused by the database.
    is_down: bool,
    /// The kingdoms (WP-2.2).
    kingdoms: Vec<ro_db::StoredKingdom>,
    /// The events of the reigns.
    king_events: Vec<(i64, ro_db::StoredKingEvent)>,
    /// The gold sent from a treasury.
    gifts: Vec<(CharacterId, i64)>,
    /// The last nation change of each account.
    nation_changes: Vec<(AccountId, Timestamp)>,
}

#[derive(Default)]
struct Memory(Mutex<Table>);

impl RankingLedger for Memory {
    fn open_season(&self, _: Timestamp, _: Option<Timestamp>) -> RankingFuture<'_, StoredSeason> {
        let table = self.0.lock().unwrap();
        ready(StoredSeason {
            id: table.open,
            ends_at: table.ends_at,
        })
    }

    fn scores(&self, _: i64) -> RankingFuture<'_, Vec<StoredScore>> {
        ready(self.0.lock().unwrap().scores.clone())
    }

    fn close_season<'a>(
        &'a self,
        id: i64,
        places: &'a [SeasonPlace],
        prizes: &'a [SeasonPrize],
        _: Timestamp,
        ends_at: Option<Timestamp>,
    ) -> RankingFuture<'a, Option<StoredSeason>> {
        let mut table = self.0.lock().unwrap();
        if std::mem::take(&mut table.is_down) {
            return Box::pin(std::future::ready(Err(DbError::StoredValue("down"))));
        }
        if table.open != id {
            return ready(None);
        }
        table.open += 1;
        table.ends_at = ends_at;
        table.ends.push((id, places.to_vec()));
        table.prizes.push((id, prizes.to_vec()));
        ready(Some(StoredSeason {
            id: table.open,
            ends_at,
        }))
    }

    fn king_holders(&self) -> RankingFuture<'_, Vec<KingTitleHolder>> {
        ready(self.0.lock().unwrap().holders.clone())
    }

    fn king_notes(&self) -> RankingFuture<'_, Vec<KingNote>> {
        ready(self.0.lock().unwrap().king_notes.clone())
    }

    fn set_king_note<'a>(
        &'a self,
        nation: i32,
        king: CharacterId,
        note: Option<&'a str>,
        _: Timestamp,
    ) -> RankingFuture<'a, bool> {
        let mut table = self.0.lock().unwrap();
        let reigns = table
            .holders
            .iter()
            .any(|h| h.nation == nation && h.title == 1 && h.character == king);
        if !reigns {
            return ready(false);
        }
        table.king_notes.retain(|n| n.nation != nation);
        table.king_notes.extend(note.map(|note| KingNote {
            nation,
            king,
            note: note.to_owned(),
        }));
        ready(true)
    }

    fn give_title(
        &self,
        _: KingTitleHolder,
        _: Option<CharacterId>,
        _: Timestamp,
    ) -> RankingFuture<'_, bool> {
        ready(true)
    }

    fn take_title(&self, _: KingTitleHolder) -> RankingFuture<'_, bool> {
        ready(true)
    }

    fn character(&self, id: CharacterId) -> RankingFuture<'_, Option<CharacterRow>> {
        let table = self.0.lock().unwrap();
        ready(table.characters.iter().find(|row| row.id == id).cloned())
    }

    fn character_called<'a>(&'a self, name: &'a str) -> RankingFuture<'a, Option<CharacterId>> {
        let table = self.0.lock().unwrap();
        ready(
            table
                .characters
                .iter()
                .find(|row| row.name == name)
                .map(|row| row.id),
        )
    }

    fn has_premium_but(&self, _: AccountId, _: i16, _: Timestamp) -> RankingFuture<'_, bool> {
        ready(true)
    }

    fn elections(&self) -> RankingFuture<'_, Vec<StoredElection>> {
        ready(self.0.lock().unwrap().elections.clone())
    }

    fn start_election<'a>(
        &'a self,
        nation: i32,
        times: &'a StoredElectionTimes,
    ) -> RankingFuture<'a, bool> {
        let mut table = self.0.lock().unwrap();
        if table.elections.iter().any(|open| open.nation == nation) {
            return ready(false);
        }
        let id = i64::try_from(table.crowned.len()).unwrap() + 1;
        table.elections.push(StoredElection {
            id,
            nation,
            times: *times,
            candidates: Vec::new(),
            votes: Vec::new(),
        });
        ready(true)
    }

    fn nominate<'a>(&'a self, election: i64, who: &'a StoredCandidate) -> RankingFuture<'a, bool> {
        let mut table = self.0.lock().unwrap();
        let open = table
            .elections
            .iter_mut()
            .find(|e| e.id == election)
            .unwrap();
        open.candidates.push(who.clone());
        ready(true)
    }

    fn set_note<'a>(
        &'a self,
        election: i64,
        candidate: CharacterId,
        note: Option<&'a str>,
        _: Timestamp,
    ) -> RankingFuture<'a, bool> {
        let mut table = self.0.lock().unwrap();
        let open = table.elections.iter_mut().find(|e| e.id == election);
        let stored = open.and_then(|open| {
            open.candidates
                .iter_mut()
                .find(|c| c.character == candidate)
        });
        let Some(stored) = stored else {
            return ready(false);
        };
        stored.note = note.map(str::to_owned);
        ready(true)
    }

    fn punishments(
        &self,
        account: AccountId,
        character: CharacterId,
    ) -> RankingFuture<'_, Vec<PunishmentRow>> {
        let table = self.0.lock().unwrap();
        let own = |row: &&PunishmentRow| match row.owner {
            PunishmentOwner::Account(of) => of == account,
            PunishmentOwner::Character(of) => of == character,
        };
        ready(table.punishments.iter().filter(own).cloned().collect())
    }

    fn vote<'a>(&'a self, election: i64, vote: &'a StoredVote) -> RankingFuture<'a, bool> {
        let mut table = self.0.lock().unwrap();
        let open = table
            .elections
            .iter_mut()
            .find(|e| e.id == election)
            .unwrap();
        if open
            .votes
            .iter()
            .any(|(account, _)| *account == vote.account)
        {
            return ready(false);
        }
        open.votes.push((vote.account, vote.candidate));
        ready(true)
    }

    fn close_election<'a>(
        &'a self,
        election: i64,
        king: Option<CharacterId>,
        next: Option<&'a StoredElectionTimes>,
        _: Timestamp,
    ) -> RankingFuture<'a, bool> {
        let mut table = self.0.lock().unwrap();
        let place = table
            .elections
            .iter()
            .position(|e| e.id == election)
            .unwrap();
        let nation = table.elections.remove(place).nation;
        table.crowned.push((nation, king));
        // The count writes the king's row anew: his note goes with it.
        table.king_notes.retain(|n| n.nation != nation);
        table.holders = king
            .map(|character| KingTitleHolder {
                nation,
                title: 1,
                character,
            })
            .into_iter()
            .collect();
        // The count opens the new reign's treasury, full and without a tax (ro-db `open_reign`).
        table.kingdoms.push(ro_db::StoredKingdom {
            election,
            nation,
            tax_percent: 0,
            gold: crate::world::ranking::kingdom::TREASURY_AFTER_ELECTION.0,
        });
        table.elections.extend(next.map(|times| StoredElection {
            id: election + 1,
            nation,
            times: *times,
            candidates: Vec::new(),
            votes: Vec::new(),
        }));
        ready(true)
    }

    fn past_kings(&self, _: i64) -> RankingFuture<'_, Vec<PastKing>> {
        ready(Vec::new())
    }

    /// The newest reign of each nation, as ro-db's `DISTINCT ON (nation)`.
    fn kingdoms(&self) -> RankingFuture<'_, Vec<ro_db::StoredKingdom>> {
        let table = self.0.lock().unwrap();
        let mut newest = std::collections::BTreeMap::new();
        for kingdom in &table.kingdoms {
            let held = newest.entry(kingdom.nation).or_insert(*kingdom);
            if kingdom.election > held.election {
                *held = *kingdom;
            }
        }
        ready(newest.into_values().collect())
    }

    /// The events of every reign of `nation` that have not ended, as ro-db's `running_events`.
    fn king_events(
        &self,
        nation: i32,
        now: Timestamp,
    ) -> RankingFuture<'_, Vec<ro_db::StoredKingEvent>> {
        let table = self.0.lock().unwrap();
        let of_nation = |election: i64| {
            table
                .kingdoms
                .iter()
                .any(|kingdom| kingdom.election == election && kingdom.nation == nation)
        };
        let events = table.king_events.iter();
        let running = events.filter(|(of, event)| of_nation(*of) && event.ends_at > now);
        ready(running.map(|(_, event)| *event).collect())
    }

    fn set_kingdom_tax(
        &self,
        election: i64,
        percent: i16,
        _: Timestamp,
    ) -> RankingFuture<'_, bool> {
        let mut table = self.0.lock().unwrap();
        let row = table.kingdoms.iter_mut().find(|k| k.election == election);
        ready(row.map(|row| row.tax_percent = percent).is_some())
    }

    fn add_kingdom_gold(
        &self,
        election: i64,
        delta: i64,
        _: Timestamp,
    ) -> RankingFuture<'_, Option<i64>> {
        ready(self.move_gold(election, delta))
    }

    fn start_king_event<'a>(
        &'a self,
        election: i64,
        event: &'a ro_db::StoredKingEvent,
        _: Timestamp,
    ) -> RankingFuture<'a, Option<i64>> {
        let after = self.move_gold(election, -event.price);
        if after.is_some() {
            self.0.lock().unwrap().king_events.push((election, *event));
        }
        ready(after)
    }

    fn send_kingdom_gold(
        &self,
        election: i64,
        to: CharacterId,
        gold: i64,
        _: Timestamp,
    ) -> RankingFuture<'_, Option<i64>> {
        let after = self.move_gold(election, -gold);
        if after.is_some() {
            self.0.lock().unwrap().gifts.push((to, gold));
        }
        ready(after)
    }

    fn account_nation_changed_at(
        &self,
        account: AccountId,
    ) -> RankingFuture<'_, Option<Timestamp>> {
        let table = self.0.lock().unwrap();
        let at = table.nation_changes.iter().find(|(of, _)| *of == account);
        ready(at.map(|(_, at)| *at))
    }
}

impl Memory {
    /// The treasury after `delta`; `None` = no treasury, or it would fall below 0.
    fn move_gold(&self, election: i64, delta: i64) -> Option<i64> {
        let mut table = self.0.lock().unwrap();
        let row = table.kingdoms.iter_mut().find(|k| k.election == election)?;
        let after = row.gold.checked_add(delta).filter(|after| *after >= 0)?;
        row.gold = after;
        Some(after)
    }
}

/// The instances of the test.
struct Hall(Vec<InstanceHandle>);

impl Halls for Hall {
    fn instances(&self) -> Listing<'_> {
        Box::pin(std::future::ready(Some(self.0.clone())))
    }
}

/// The clans of the test, the first one leads.
#[derive(Default)]
struct Clans(Mutex<Vec<RankedClan>>);

impl RankedClans for Clans {
    fn leading(&self, count: usize) -> ClanFuture<'_, Vec<RankedClan>> {
        let clans = self.0.lock().unwrap().iter().take(count).cloned().collect();
        Box::pin(std::future::ready(Some(clans)))
    }

    fn of(&self, character: CharacterId) -> ClanFuture<'_, Option<RankedClan>> {
        let clans = self.0.lock().unwrap();
        let own = clans
            .iter()
            .find(|clan| clan.members.contains(&character))
            .cloned();
        Box::pin(std::future::ready(Some(own)))
    }
}

/// The market's owner of the boxes: whose box it was told to read again.
#[derive(Debug, Default)]
struct Boxes(Mutex<Vec<CharacterId>>);

impl crate::social::clan::BoxKeeper for Boxes {
    fn read_again(&self, character: CharacterId) {
        self.0.lock().unwrap().push(character);
    }
}

struct Scene {
    service: RankingService,
    memory: Arc<Memory>,
    boxes: Arc<Boxes>,
    clans: Arc<Clans>,
    clock: Arc<ManualClock>,
    hall: mpsc::Receiver<InstanceInput>,
    other: mpsc::Receiver<InstanceInput>,
    handle: RankingHandle,
}

async fn scene(table: Table) -> Scene {
    scene_with(table, |content| content).await
}

/// A scene whose content `extra` adds to.
async fn scene_with(table: Table, extra: impl FnOnce(ContentBuilder) -> ContentBuilder) -> Scene {
    let clock = Arc::new(ManualClock::new(START * 1_000));
    let memory = Arc::new(Memory(Mutex::new(table)));
    let (tx, hall) = mpsc::channel(100);
    let (other_tx, other) = mpsc::channel(100);
    let halls = Hall(vec![
        InstanceHandle { id: HALL, tx },
        InstanceHandle {
            id: OTHER_HALL,
            tx: other_tx,
        },
    ]);
    let (handle, commands) = RankingHandle::channel();
    let content = extra(
        ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap()).king_title(KingTitleRow {
            title: 2,
            name: "Queen".to_owned(),
            required_class: None,
            required_gender: None,
        }),
    )
    .build()
    .unwrap();
    let clans = Arc::new(Clans::default());
    let boxes = Arc::new(Boxes::default());
    let deps = RankingDeps {
        clans: Arc::clone(&clans) as Arc<dyn RankedClans>,
        halls: Arc::new(halls),
        ledger: Arc::clone(&memory) as Arc<dyn RankingLedger>,
        content: Arc::new(content),
        clock: Arc::clone(&clock) as Arc<dyn Clock>,
        rule: None,
        boxes: Some(Arc::clone(&boxes) as Arc<dyn crate::social::clan::BoxKeeper>),
    };
    let service = RankingService::boot(deps, commands).await.unwrap();
    Scene {
        service,
        memory,
        boxes,
        clans,
        clock,
        hall,
        other,
        handle,
    }
}

fn score(character: CharacterId, points: i64) -> StoredScore {
    StoredScore {
        character,
        nation: 1,
        overall: points,
        season: points,
    }
}

/// What an instance was told.
#[derive(Debug, Default, PartialEq)]
struct Told {
    connected: Vec<RankingPeriodId>,
    resets: Vec<Arc<SeasonReset>>,
    /// The character, its place above the head and its number of ranks.
    titles: Vec<(CharacterId, Option<usize>, usize)>,
    kings: Vec<Arc<KingHolders>>,
    /// Who was told that rewards wait.
    parked: Vec<CharacterId>,
}

fn told(queue: &mut mpsc::Receiver<InstanceInput>) -> Told {
    let mut told = Told::default();
    while let Ok(input) = queue.try_recv() {
        match input {
            InstanceInput::Event(EventInput::Ranking(RankingInput::Connect { season, .. })) => {
                told.connected.push(season);
            }
            InstanceInput::Event(EventInput::Ranking(RankingInput::NewSeason(reset))) => {
                told.resets.push(reset);
            }
            InstanceInput::Event(EventInput::Ranking(RankingInput::Kings(holders))) => {
                told.kings.push(holders);
            }
            InstanceInput::Titles(update) => told.titles.push((
                update.character,
                update.titles.personal_place,
                update.titles.ranks.len(),
            )),
            InstanceInput::RewardParked { character } => told.parked.push(character),
            other => panic!("{other:?}"),
        }
    }
    told
}

impl Scene {
    /// `character` is in `instance` with these points of the open season.
    fn reports(&mut self, character: CharacterId, instance: InstanceId, points: i64, is_new: bool) {
        let period = self.service.board.period();
        self.service.take_report(&RankingReport::Score {
            score: CharacterScore {
                character,
                nation: Nation::Karus,
                overall: points,
                season: points,
                period,
            },
            instance,
            is_new,
        });
    }

    async fn passes(&mut self, time: Duration) {
        self.clock.advance(time);
        assert!(self.service.pass().await);
    }
}

#[tokio::test]
async fn a_player_hears_its_titles_when_it_enters_and_when_they_change() {
    let mut s = scene(Table {
        open: 3,
        scores: vec![score(HERO, 50), score(RIVAL, 60)],
        ..Table::default()
    })
    .await;
    s.passes(TICK).await;
    assert_eq!(told(&mut s.hall).connected, [RankingPeriodId(3)]);
    s.reports(HERO, HALL, 50, true);
    s.passes(TICK).await;
    assert_eq!(told(&mut s.hall).titles, [(HERO, Some(2), 1)]);
    // It passes its rival; the ranks are looked at once a minute.
    s.reports(HERO, HALL, 70, false);
    s.passes(TICK).await;
    assert_eq!(told(&mut s.hall), Told::default());
    s.passes(RANK_INTERVAL).await;
    assert_eq!(told(&mut s.hall).titles, [(HERO, Some(1), 1)]);
    // Another instance knows nothing of it.
    s.reports(HERO, OTHER_HALL, 70, true);
    s.service.take_report(&RankingReport::Left {
        character: HERO,
        instance: HALL,
    });
    s.passes(TICK).await;
    assert!(told(&mut s.hall).titles.is_empty());
    assert_eq!(told(&mut s.other).titles, [(HERO, Some(1), 1)]);
}

#[tokio::test]
async fn the_operator_ends_a_season_once_and_every_instance_hears_it() {
    let mut s = scene(Table {
        open: 3,
        ..Table::default()
    })
    .await;
    s.reports(HERO, HALL, 50, true);
    s.passes(TICK).await;
    let _ = (told(&mut s.hall), told(&mut s.other));
    let (reply, answer) = oneshot::channel();
    s.service.take_command(Command::CloseSeason { reply }).await;
    assert_eq!(answer.await.unwrap().unwrap(), 4);
    s.passes(TICK).await;
    let reset = SeasonReset {
        closed: RankingPeriodId(3),
        open: RankingPeriodId(4),
        held: [(HERO, 50)].into(),
    };
    for queue in [&mut s.hall, &mut s.other] {
        let told = told(queue);
        assert_eq!(told.resets, [Arc::new(reset.clone())]);
        assert!(told.connected.is_empty());
    }
    let ends = s.memory.0.lock().unwrap().ends.clone();
    assert_eq!(
        ends,
        [(
            3,
            vec![SeasonPlace {
                nation: 1,
                place: 1,
                character: HERO,
                points: 50,
            }]
        )]
    );
}

// Row P9-480.
/// The end of a season parks the rank rewards of its places with it, and the instance of an online winner hears
/// that they wait. A place without a row gets nothing.
#[tokio::test]
async fn rank_rewards_go_with_the_end_of_the_season() {
    use ro_content::rank_reward::RankRewardRow;

    let reward = RankRewardRow {
        id: 12,
        ranking_index: 1,
        zone_id: super::super::prize::SEASON_REWARD_ZONE.0,
        nation: 0,
        player_job: 0,
        item: crate::loot::GOLD_ITEM,
        duration: 0,
        count: 500,
        rune_type: 0,
        flag: 0,
        expiration_time: 0,
        drop_rate: 10_000,
    };
    let mut s = scene_with(
        Table {
            open: 3,
            ..Table::default()
        },
        |content| content.rank_reward(reward),
    )
    .await;
    s.reports(HERO, HALL, 50, true);
    s.reports(RIVAL, OTHER_HALL, 40, true);
    s.passes(TICK).await;
    let _ = (told(&mut s.hall), told(&mut s.other));
    let (reply, answer) = oneshot::channel();
    s.service.take_command(Command::CloseSeason { reply }).await;
    assert_eq!(answer.await.unwrap().unwrap(), 4);
    let prizes = s.memory.0.lock().unwrap().prizes.clone();
    assert_eq!(
        prizes,
        [(
            3,
            vec![SeasonPrize {
                character: HERO,
                lines: vec![ro_db::RewardLineRow {
                    number: 1,
                    content: ro_db::RewardContent::Gold(500),
                }],
            }]
        )],
        "the first place gets its row, the second none"
    );
    assert_eq!(told(&mut s.hall).parked, [HERO]);
    assert!(told(&mut s.other).parked.is_empty());
}

#[tokio::test]
async fn a_period_end_missed_while_down_closes_once_at_boot() {
    let mut s = scene(Table {
        open: 3,
        ends_at: Some(second(-5)),
        scores: vec![score(HERO, 50)],
        ..Table::default()
    })
    .await;
    assert_eq!(s.service.board.period(), RankingPeriodId(4));
    s.passes(TICK).await;
    s.passes(TICK).await;
    assert_eq!(s.memory.0.lock().unwrap().ends.len(), 1);
    // The instances start with the new season.
    assert_eq!(told(&mut s.hall).connected, [RankingPeriodId(4)]);
}

/// WP-2.6 measures the last 5 days back from the season's own end, not from the moment it is closed: a season
/// whose end passed while the server was down for 2 days still costs the prize of a nation change 4 days before
/// its end (review world-1).
#[tokio::test]
async fn a_late_close_measures_the_nation_change_window_from_the_seasons_end() {
    use ro_content::rank_reward::RankRewardRow;

    const DAY: i64 = 24 * 60 * 60;
    let reward = |place: i32| RankRewardRow {
        id: place,
        ranking_index: place,
        zone_id: super::super::prize::SEASON_REWARD_ZONE.0,
        nation: 0,
        player_job: 0,
        item: crate::loot::GOLD_ITEM,
        duration: 0,
        count: 500,
        rune_type: 0,
        flag: 0,
        expiration_time: 0,
        drop_rate: 10_000,
    };
    let hero = citizen(HERO.0, "Hero");
    let rival = citizen(RIVAL.0, "Rival");
    let end = second(-2 * DAY);
    let s = scene_with(
        Table {
            open: 3,
            ends_at: Some(end),
            scores: vec![score(HERO, 50), score(RIVAL, 40)],
            nation_changes: vec![
                // Inside the season's last 5 days.
                (hero.account, second(-6 * DAY)),
                // Before them.
                (rival.account, second(-8 * DAY)),
            ],
            characters: vec![hero, rival],
            ..Table::default()
        },
        |content| content.rank_reward(reward(1)).rank_reward(reward(2)),
    )
    .await;
    assert_eq!(
        s.service.board.period(),
        RankingPeriodId(4),
        "closed at boot"
    );
    let prizes = s.memory.0.lock().unwrap().prizes.clone();
    let paid: Vec<CharacterId> = prizes
        .iter()
        .flat_map(|(_, prizes)| prizes.iter().map(|prize| prize.character))
        .collect();
    assert_eq!(
        paid,
        [RIVAL],
        "the change 4 days before the end costs the prize; one 6 days before does not"
    );
}

#[tokio::test]
async fn a_failed_end_is_tried_again_and_changes_nothing_before() {
    let mut s = scene(Table {
        open: 3,
        ends_at: Some(second(10)),
        scores: vec![score(HERO, 50)],
        is_down: true,
        ..Table::default()
    })
    .await;
    s.passes(TICK * 10).await;
    assert_eq!(s.service.board.period(), RankingPeriodId(3));
    s.passes(TICK).await;
    assert_eq!(s.service.board.period(), RankingPeriodId(3), "not at once");
    s.passes(CLOSE_RETRY).await;
    assert_eq!(s.service.board.period(), RankingPeriodId(4));
}

#[tokio::test]
async fn an_unknown_character_gets_no_title_and_a_title_is_taken() {
    let queen = KingTitleId::new(2).unwrap();
    let mut s = scene(Table {
        open: 1,
        holders: vec![KingTitleHolder {
            nation: 1,
            title: 2,
            character: HERO,
        }],
        ..Table::default()
    })
    .await;
    assert!(matches!(
        s.service
            .give_title(TitleGiver::GameMaster, queen, RIVAL)
            .await,
        Err(RankingError::UnknownCharacter(2))
    ));
    assert_eq!(
        s.service
            .take_title(TitleGiver::GameMaster, queen, Nation::Karus)
            .await
            .unwrap(),
        HERO
    );
    assert!(matches!(
        s.service
            .take_title(TitleGiver::GameMaster, queen, Nation::Karus)
            .await,
        Err(RankingError::Refused(TitleRefusal::NotHeld))
    ));
    // Nobody reads the commands any more: the operator is told.
    drop(s.service);
    assert!(matches!(s.handle.overview().await, Err(RankingError::Gone)));
}

/// K412 (8): the book of the king's titles is published for the market at once, and a change of it at the next pass.
#[tokio::test]
async fn the_book_of_titles_is_published_and_follows_a_change() {
    let queen = KingTitleId::new(2).unwrap();
    let mut s = scene(Table {
        open: 1,
        holders: vec![KingTitleHolder {
            nation: 1,
            title: 2,
            character: HERO,
        }],
        ..Table::default()
    })
    .await;
    let (to, book) = watch::channel(Arc::new(KingTitles::default()));
    s.service = s.service.publishing_titles(to);
    assert_eq!(book.borrow().title_of(HERO), Some(queen), "the loaded book");
    s.service
        .take_title(TitleGiver::GameMaster, queen, Nation::Karus)
        .await
        .unwrap();
    s.passes(TICK).await;
    assert_eq!(book.borrow().title_of(HERO), None);
    assert_eq!(**book.borrow(), KingTitles::default());
}

/// A character of Lunaskar that may vote and stand.
fn citizen(id: i64, name: &str) -> CharacterRow {
    CharacterRow {
        id: CharacterId(id),
        account: AccountId(id + 100),
        name: name.to_owned(),
        level: 80,
        slot: 0,
        nation: 1,
        race: 12,
        class: 101,
        experience: 0,
        health: 1,
        mana: 1,
        strength: 1,
        stamina: 1,
        dexterity: 1,
        intelligence: 1,
        charisma: 1,
        stat_points: 0,
        skill_points: [0; 11],
        awake_level: 0,
        action_points: 0,
        action_points_reset_day: None,
        gold: 0,
        loyalty: 5,
        loyalty_monthly: 5,
        loyalty_period: None,
        verify_rank: 0,
        zone_id: 7000,
        channel: None,
        position: glam::IVec3::ZERO,
        rotation_yaw: 0.0,
        appearance: Appearance {
            skin_color_index: 0,
            eye_index: 0,
            hair_index: 0,
            hair_color: 0,
            eye_color: 0,
            lip_edge_color: 0,
            lip_center_color: 0,
            eye_shadow_color: 0,
            eyelash_color: 0,
            head_tattoo_image_index: 0,
            tattoo_color: 0,
            mask_scalar: 0,
            fade_distance: 0,
            morph_array: vec![0; MORPH_ARRAY_LEN],
        },
        game_total_seconds: 0,
        logged_out_at: None,
        created_at: Timestamp::UNIX_EPOCH,
        resurrection_gate_name: None,
        hides_equipment_info: false,
    }
}

fn wolves() -> RankedClan {
    RankedClan {
        clan: 12,
        name: "Wolves".to_owned(),
        nation: Some(Nation::Karus),
        // A clan of grade 5 names a candidate (official, F 18550; WP-2.3).
        grade: 5,
        leader: HERO,
        members: vec![HERO, RIVAL],
    }
}

const DAY: Duration = Duration::from_secs(86_400);

#[tokio::test]
async fn a_nation_elects_its_king_who_gives_the_titles() {
    let table = Table {
        open: 1,
        characters: vec![citizen(1, "Hero"), citizen(2, "Rival"), citizen(3, "Voter")],
        ..Table::default()
    };
    let mut s = scene(table).await;
    s.clans.0.lock().unwrap().push(wolves());
    s.passes(Duration::from_secs(1)).await;
    told(&mut s.hall);
    assert!(s.service.start_election(Nation::Karus).await.unwrap());
    assert!(!s.service.start_election(Nation::Karus).await.unwrap());

    let voter = CharacterId(3);
    let name = |candidate| KingAsk::Nominate {
        candidate,
        note: String::new(),
    };
    let done = |answer: &KingAnswer| matches!(answer, KingAnswer::Done(_));
    // A member names nobody, the leader names one.
    let answer = s.service.answer_king(RIVAL, name(RIVAL)).await.unwrap();
    assert!(!done(&answer), "{answer:?}");
    assert!(done(
        &s.service.answer_king(HERO, name(RIVAL)).await.unwrap()
    ));
    assert!(!done(
        &s.service.answer_king(HERO, name(HERO)).await.unwrap()
    ));
    let vote = KingAsk::Vote { candidate: RIVAL };
    let early = s.service.answer_king(voter, vote.clone()).await.unwrap();
    assert!(!done(&early), "the nominations still run");
    s.passes(DAY).await;
    assert!(done(
        &s.service.answer_king(voter, vote.clone()).await.unwrap()
    ));
    assert!(
        !done(&s.service.answer_king(voter, vote).await.unwrap()),
        "once"
    );
    let KingAnswer::Applicants(views) = s
        .service
        .answer_king(voter, KingAsk::Applicants)
        .await
        .unwrap()
    else {
        panic!("the candidates")
    };
    assert_eq!(views.len(), 1);
    assert_eq!(
        (views[0].clan.as_str(), views[0].vote_percent),
        ("Wolves", 100)
    );

    s.passes(DAY + Duration::from_secs(600)).await;
    assert_eq!(s.memory.0.lock().unwrap().crowned, [(1, Some(RIVAL))]);
    let kings = told(&mut s.hall).kings;
    assert_eq!(kings.last().unwrap().lunaskar[0], 2);
    assert_eq!(kings.last().unwrap().protean, [0; 16]);
    // The next election is open, and nobody counts twice.
    s.passes(Duration::from_secs(60)).await;
    assert_eq!(s.memory.0.lock().unwrap().crowned.len(), 1);

    let give = |title, name: &str| KingAsk::GiveTitle {
        title,
        name: name.to_owned(),
    };
    let by_hero = s.service.answer_king(HERO, give(2, "Voter")).await.unwrap();
    assert!(!done(&by_hero), "only the king: {by_hero:?}");
    assert!(!done(
        &s.service
            .answer_king(RIVAL, give(1, "Voter"))
            .await
            .unwrap()
    ));
    assert!(!done(
        &s.service
            .answer_king(RIVAL, give(2, "Nobody"))
            .await
            .unwrap()
    ));
    let given = s
        .service
        .answer_king(RIVAL, give(2, "Voter"))
        .await
        .unwrap();
    assert!(done(&given), "{given:?}");
    let taken = KingAsk::TakeTitle { title: 2 };
    assert!(done(&s.service.answer_king(RIVAL, taken).await.unwrap()));
}

/// Every member of one of the first clans has its place, and loses it with the clan's.
#[tokio::test]
async fn members_of_a_leading_clan_have_its_title() {
    let mut s = scene(Table {
        open: 1,
        ..Table::default()
    })
    .await;
    s.clans.0.lock().unwrap().push(wolves());
    s.reports(HERO, HALL, 0, true);
    s.passes(Duration::from_secs(1)).await;
    assert_eq!(told(&mut s.hall).titles, [(HERO, None, 1)]);
    s.clans.0.lock().unwrap().clear();
    s.passes(RANK_INTERVAL).await;
    assert_eq!(told(&mut s.hall).titles, [(HERO, None, 0)]);
}

fn nation_of_wolves() -> Table {
    Table {
        open: 1,
        characters: vec![citizen(1, "Hero"), citizen(2, "Rival"), citizen(3, "Voter")],
        ..Table::default()
    }
}

/// The election of the wolves with Rival as their candidate, in the days of the votes.
async fn voting() -> Scene {
    let mut s = scene(nation_of_wolves()).await;
    s.clans.0.lock().unwrap().push(wolves());
    s.passes(Duration::from_secs(1)).await;
    s.service.start_election(Nation::Karus).await.unwrap();
    let name = KingAsk::Nominate {
        candidate: RIVAL,
        note: "For the wolves".to_owned(),
    };
    let named = s.service.answer_king(HERO, name).await.unwrap();
    assert!(matches!(named, KingAnswer::Done(_)), "{named:?}");
    s.passes(DAY).await;
    s
}

/// The treasury of the nation of the wolves, as the king window shows it.
async fn treasury_of_the_wolves(s: &mut Scene) -> kingdom::TreasuryView {
    let answer = s
        .service
        .answer_king(HERO, KingAsk::Treasury)
        .await
        .unwrap();
    let KingAnswer::Treasury(view) = answer else {
        panic!("{answer:?}");
    };
    view
}

/// K411 (11) (review r2-persistence-1): the count opens the new reign's full treasury in the database; the new king
/// acts on it at once, not on what the last reign left until the next read of the kingdoms a minute later.
#[tokio::test]
async fn the_new_king_rules_the_new_reigns_treasury_at_once() {
    use crate::world::ranking::kingdom::TREASURY_AFTER_ELECTION;
    const LEFT_BY_THE_LAST_REIGN: i64 = 5_000;
    let mut s = voting().await;
    s.memory
        .0
        .lock()
        .unwrap()
        .kingdoms
        .push(ro_db::StoredKingdom {
            election: 0,
            nation: 1,
            tax_percent: 2,
            gold: LEFT_BY_THE_LAST_REIGN,
        });
    // One vote for the rival, so the count crowns it (an election without a vote crowns nobody).
    let vote = KingAsk::Vote { candidate: RIVAL };
    let voted = s.service.answer_king(CharacterId(3), vote).await.unwrap();
    assert!(matches!(voted, KingAnswer::Done(_)), "{voted:?}");
    // Half a minute before the count the kingdoms are read, and written next a minute later.
    s.passes(DAY + Duration::from_secs(570)).await;
    let before = treasury_of_the_wolves(&mut s).await;
    assert_eq!(
        before.gold, LEFT_BY_THE_LAST_REIGN,
        "vacuum guard: the last reign is read"
    );
    s.passes(Duration::from_secs(30)).await;
    assert_eq!(
        s.memory.0.lock().unwrap().crowned,
        [(1, Some(RIVAL))],
        "vacuum guard: the count is made"
    );
    let after = treasury_of_the_wolves(&mut s).await;
    assert_eq!((after.gold, after.tax), (TREASURY_AFTER_ELECTION.0, 0));
    let send = KingAsk::SendGold {
        name: "Voter".to_owned(),
        gold: LEFT_BY_THE_LAST_REIGN,
    };
    let sent = s.service.answer_king(RIVAL, send).await.unwrap();
    assert!(matches!(sent, KingAnswer::Done(_)), "{sent:?}");
    let table = s.memory.0.lock().unwrap();
    let gold_of = |election| {
        table
            .kingdoms
            .iter()
            .find(|kingdom| kingdom.election == election)
            .unwrap()
            .gold
    };
    assert_eq!(gold_of(0), LEFT_BY_THE_LAST_REIGN, "the last reign's row");
    assert_eq!(
        gold_of(1),
        TREASURY_AFTER_ELECTION.0 - LEFT_BY_THE_LAST_REIGN
    );
}

/// K424 (2) (review r2-lifecycle-4): a king's event still running when a new reign begins runs to its end; the new king
/// cannot start a second one of the same kind meanwhile, and may once it ended.
#[tokio::test]
async fn the_last_kings_event_runs_to_its_end_in_the_new_reign() {
    use crate::world::ranking::kingdom::{KingEventKind, KingdomBoard};
    use jiff::SignedDuration;
    const WHEN_READ: Duration = Duration::from_secs(86_400 + 570);
    let mut s = voting().await;
    let read_at = wall(&*s.clock)
        .checked_add(SignedDuration::try_from(WHEN_READ).unwrap())
        .unwrap();
    // The last reign's king started an experience event shortly before the count; it ends three hours later.
    let started = read_at.checked_sub(SignedDuration::from_mins(5)).unwrap();
    let ends_at = started.checked_add(SignedDuration::from_hours(3)).unwrap();
    {
        let mut table = s.memory.0.lock().unwrap();
        table.kingdoms.push(ro_db::StoredKingdom {
            election: 0,
            nation: 1,
            tax_percent: 0,
            gold: 1_000_000_000,
        });
        table.king_events.push((
            0,
            ro_db::StoredKingEvent {
                kind: KingEventKind::Experience.code(),
                value: 20,
                price: 100_000_000,
                starts_at: started,
                ends_at,
            },
        ));
    }
    // One vote for the rival, so the count crowns it and a new reign begins (an election without a vote crowns
    // nobody; as the treasury test).
    let vote = KingAsk::Vote { candidate: RIVAL };
    let voted = s.service.answer_king(CharacterId(3), vote).await.unwrap();
    assert!(matches!(voted, KingAnswer::Done(_)), "{voted:?}");
    let running_xp = |answer: KingAnswer| {
        let KingAnswer::KingEvents(views) = answer else {
            panic!("{answer:?}");
        };
        views
            .iter()
            .find(|view| view.offer.kind == KingEventKind::Experience)
            .and_then(|view| view.running)
    };
    s.passes(WHEN_READ).await;
    let before = s.service.answer_king(HERO, KingAsk::KingEvents).await;
    assert_eq!(
        running_xp(before.unwrap()),
        Some((20, ends_at)),
        "vacuum guard: the last reign's event is read"
    );
    s.passes(Duration::from_secs(30)).await;
    assert_eq!(
        s.memory.0.lock().unwrap().crowned,
        [(1, Some(RIVAL))],
        "vacuum guard: the count is made and a new reign begins"
    );
    // The kingdoms are read again with the count and once more a minute later: the event stays.
    s.passes(kingdom::TAX_WRITE_INTERVAL).await;
    let after = s.service.answer_king(RIVAL, KingAsk::KingEvents).await;
    assert_eq!(running_xp(after.unwrap()), Some((20, ends_at)));
    let board: Vec<Arc<KingdomBoard>> = std::iter::from_fn(|| s.hall.try_recv().ok())
        .filter_map(|input| match input {
            InstanceInput::Event(EventInput::Ranking(RankingInput::Kingdoms(board))) => Some(board),
            _ => None,
        })
        .collect();
    assert_eq!(
        board.last().map(|board| board.lunaskar.events.len()),
        Some(1),
        "the instances keep the event"
    );
    let start = |id| KingAsk::StartEvent { id, value: 10 };
    let xp = KingEventKind::Experience.code();
    let second = s.service.answer_king(RIVAL, start(xp)).await.unwrap();
    assert!(matches!(second, KingAnswer::Refused(_)), "{second:?}");
    let other = KingEventKind::Gold.code();
    let gold = s.service.answer_king(RIVAL, start(other)).await.unwrap();
    assert!(
        matches!(gold, KingAnswer::Done(_)),
        "vacuum guard: the new king may start another kind; {gold:?}"
    );
    // Once the last king's event has ended, the new king may start one of its kind.
    s.passes(Duration::from_secs(3 * 60 * 60)).await;
    let later = s.service.answer_king(RIVAL, start(xp)).await.unwrap();
    assert!(matches!(later, KingAnswer::Done(_)), "{later:?}");
}

/// Two characters of one account, of which the service has heard only one: the row decides, and the count has one vote.
#[tokio::test]
async fn two_votes_of_an_account_at_the_same_moment_count_once() {
    let mut s = voting().await;
    let voter = CharacterId(3);
    // The other vote was written, and its answer was lost.
    let account = AccountId(103);
    s.memory.0.lock().unwrap().elections[0]
        .votes
        .push((account, RIVAL));
    let vote = KingAsk::Vote { candidate: RIVAL };
    let answer = s.service.answer_king(voter, vote).await.unwrap();
    assert!(matches!(answer, KingAnswer::Refused(_)), "{answer:?}");
    let asked = s.service.answer_king(voter, KingAsk::Applicants).await;
    let KingAnswer::Applicants(views) = asked.unwrap() else {
        panic!("the candidates")
    };
    assert_eq!(views[0].vote_percent, 100, "the written vote is shown");
    s.passes(DAY + Duration::from_secs(600)).await;
    let table = s.memory.0.lock().unwrap();
    assert_eq!(table.crowned, [(1, Some(RIVAL))]);
}

/// The end was committed, but its answer was lost: the next election is not counted in its place.
#[tokio::test]
async fn a_lost_answer_of_the_count_ends_no_second_election() {
    let mut s = voting().await;
    {
        let mut table = s.memory.0.lock().unwrap();
        let mut next = table.elections.remove(0);
        next.id += 1;
        next.candidates.clear();
        let later = |at: &mut Timestamp| *at += DAY * 15;
        for at in [
            &mut next.times.nomination_starts_at,
            &mut next.times.voting_starts_at,
            &mut next.times.counting_starts_at,
            &mut next.times.reign_starts_at,
            &mut next.times.reign_ends_at,
        ] {
            later(at);
        }
        table.elections.push(next);
        table.holders = vec![KingTitleHolder {
            nation: 1,
            title: 1,
            character: RIVAL,
        }];
    }
    s.passes(DAY + Duration::from_secs(600)).await;
    assert!(s.memory.0.lock().unwrap().crowned.is_empty());
    let asked = s.service.answer_king(RIVAL, KingAsk::IsKing).await.unwrap();
    assert_eq!(
        asked,
        KingAnswer::IsKing(true),
        "the king of the lost answer reigns"
    );
}

/// A restart in each state of an election: what the rows say goes on, and a count that is due is made up for.
#[tokio::test]
async fn an_election_goes_on_after_a_restart_in_each_state() {
    // Nominations, votes, the time of the count, and long after it.
    for (wait, crowned) in [
        (Duration::ZERO, false),
        (DAY, false),
        (DAY * 2, false),
        (DAY * 2 + Duration::from_secs(600), true),
        (DAY * 4, true),
    ] {
        let s = voting().await;
        let mut stored = s.memory.0.lock().unwrap().elections[0].clone();
        stored.votes.push((AccountId(103), RIVAL));
        let mut again = scene(Table {
            elections: vec![stored.clone()],
            ..nation_of_wolves()
        })
        .await;
        let start = wall(&*again.clock);
        let shift = start.duration_since(stored.times.nomination_starts_at);
        assert!(
            shift <= jiff::SignedDuration::ZERO,
            "the test clock starts anew"
        );
        let to = stored
            .times
            .nomination_starts_at
            .duration_since(start)
            .unsigned_abs()
            + wait;
        again.passes(to).await;
        let table = again.memory.0.lock().unwrap();
        assert_eq!(!table.crowned.is_empty(), crowned, "{wait:?}");
        assert_eq!(table.elections.len(), 1, "one is open in every state");
    }
}

/// A king that is deleted reigns no more, and one that has a new name is shown by it.
#[tokio::test]
async fn a_king_that_is_deleted_or_renamed_is_seen_so() {
    let mut s = scene(Table {
        holders: vec![
            KingTitleHolder {
                nation: 1,
                title: 1,
                character: RIVAL,
            },
            KingTitleHolder {
                nation: 1,
                title: 2,
                character: HERO,
            },
        ],
        ..nation_of_wolves()
    })
    .await;
    s.passes(Duration::from_secs(1)).await;
    assert_eq!(
        told(&mut s.hall).kings.last().unwrap().lunaskar[..2],
        [2, 1]
    );
    let voter = CharacterId(3);
    let king = |answer: KingAnswer| match answer {
        KingAnswer::Current(reigns) => reigns.lunaskar,
        other => panic!("{other:?}"),
    };
    let current = s
        .service
        .answer_king(voter, KingAsk::Current)
        .await
        .unwrap();
    assert_eq!(king(current).as_deref(), Some("Rival"));
    s.memory.0.lock().unwrap().characters[1].name = "Cem".to_owned();
    s.passes(Duration::from_secs(60)).await;
    let current = s
        .service
        .answer_king(voter, KingAsk::Current)
        .await
        .unwrap();
    assert_eq!(king(current).as_deref(), Some("Cem"));

    // Hero, who holds a title, is deleted: the king gives it to somebody else.
    let drop_character = |s: &Scene, id| {
        let mut table = s.memory.0.lock().unwrap();
        table.characters.retain(|row| row.id != id);
        table.holders.retain(|holder| holder.character != id);
    };
    drop_character(&s, HERO);
    let give = KingAsk::GiveTitle {
        title: 2,
        name: "Voter".to_owned(),
    };
    let given = s.service.answer_king(RIVAL, give).await.unwrap();
    assert!(matches!(given, KingAnswer::Done(_)), "{given:?}");
    // And the king itself.
    drop_character(&s, RIVAL);
    s.passes(Duration::from_secs(60)).await;
    told(&mut s.hall);
    let current = s
        .service
        .answer_king(voter, KingAsk::Current)
        .await
        .unwrap();
    assert_eq!(king(current), None);
    s.passes(Duration::from_secs(1)).await;
    assert_eq!(told(&mut s.hall).kings.last().unwrap().lunaskar[0], 0);
}

/// K325, K331: the king writes a note of his own while he reigns, with the window's `applicant_note` (guessed);
/// `current` shows it for his nation; a restart keeps it; nobody else writes it, and the next king starts without one.
#[tokio::test]
async fn the_king_writes_a_note_of_his_own() {
    let mut s = scene(Table {
        holders: vec![KingTitleHolder {
            nation: 1,
            title: 1,
            character: RIVAL,
        }],
        ..nation_of_wolves()
    })
    .await;
    s.passes(Duration::from_secs(1)).await;
    let write = |note: &str| KingAsk::Note {
        note: note.to_owned(),
    };
    let notes = |answer: KingAnswer| match answer {
        KingAnswer::Current(reigns) => (reigns.lunaskar_note, reigns.protean_note),
        other => panic!("{other:?}"),
    };
    let current = s.service.answer_king(HERO, KingAsk::Current).await;
    assert_eq!(notes(current.unwrap()), (None, None), "none yet");
    let answer = s
        .service
        .answer_king(RIVAL, write("  For the realm "))
        .await
        .unwrap();
    assert!(matches!(answer, KingAnswer::Done(_)), "{answer:?}");
    assert_eq!(
        s.memory.0.lock().unwrap().king_notes,
        [KingNote {
            nation: 1,
            king: RIVAL,
            note: "For the realm".to_owned(),
        }]
    );
    let current = s.service.answer_king(HERO, KingAsk::Current).await;
    assert_eq!(
        notes(current.unwrap()),
        (Some("For the realm".to_owned()), None)
    );
    // Not the king: no election is open, so there is nothing to write.
    let answer = s.service.answer_king(HERO, write("Mine")).await.unwrap();
    assert!(matches!(answer, KingAnswer::Refused(_)), "{answer:?}");
    let too_long = write(&"x".repeat(LONGEST_NOTE_CHARS + 1));
    let answer = s.service.answer_king(RIVAL, too_long).await.unwrap();
    assert!(matches!(answer, KingAnswer::Refused(_)), "{answer:?}");
    // A restart reads it again.
    s.service.load_kings().await.unwrap();
    let current = s.service.answer_king(HERO, KingAsk::Current).await;
    assert_eq!(
        notes(current.unwrap()),
        (Some("For the realm".to_owned()), None)
    );
    // Another king: the note was his predecessor's.
    {
        let mut table = s.memory.0.lock().unwrap();
        table.holders[0].character = HERO;
    }
    s.service.load_kings().await.unwrap();
    let current = s.service.answer_king(HERO, KingAsk::Current).await;
    assert_eq!(notes(current.unwrap()), (None, None));
    // Taken away with an empty note.
    let answer = s.service.answer_king(HERO, write("Mine")).await.unwrap();
    assert!(matches!(answer, KingAnswer::Done(_)), "{answer:?}");
    let answer = s.service.answer_king(HERO, write("")).await.unwrap();
    assert!(matches!(answer, KingAnswer::Done(_)), "{answer:?}");
    assert_eq!(s.memory.0.lock().unwrap().king_notes, []);
}

/// A mute of the chat, given to `owner` without an end./// A mute of the chat, given to `owner` without an end.
fn mute(owner: PunishmentOwner) -> PunishmentRow {
    PunishmentRow {
        affect_ip: false,
        affect_hardware: false,
        id: 1,
        owner,
        kind: i16::from(u8::from(EPunishmentTypes::ChatWithoutWhisperPunishment)),
        starts_at: Timestamp::UNIX_EPOCH,
        ends_at: None,
    }
}

/// The note of each candidate in the window's list.
async fn notes(s: &mut Scene) -> Vec<(CharacterId, Option<String>)> {
    let asked = s.service.answer_king(HERO, KingAsk::Applicants).await;
    let KingAnswer::Applicants(views) = asked.unwrap() else {
        panic!("the candidates")
    };
    views.into_iter().map(|v| (v.character, v.note)).collect()
}

/// K258 (1): the leader's note comes with the nomination, the candidate changes it until the count, and a restart keeps
/// it, because the row holds it.
#[tokio::test]
async fn a_candidates_note_is_kept_shown_and_changed_by_the_candidate() {
    let mut s = voting().await;
    let stored = s.memory.0.lock().unwrap().elections[0].candidates[0]
        .note
        .clone();
    assert_eq!(stored.as_deref(), Some("For the wolves"));
    assert_eq!(
        notes(&mut s).await,
        [(RIVAL, Some("For the wolves".to_owned()))]
    );

    let write = |note: &str| KingAsk::Note {
        note: note.to_owned(),
    };
    let by_leader = s.service.answer_king(HERO, write("Mine")).await.unwrap();
    assert!(
        matches!(by_leader, KingAnswer::Refused(_)),
        "only the candidate: {by_leader:?}"
    );
    let too_long = write(&"x".repeat(LONGEST_NOTE_CHARS + 1));
    let answer = s.service.answer_king(RIVAL, too_long).await.unwrap();
    assert!(matches!(answer, KingAnswer::Refused(_)), "{answer:?}");
    let answer = s
        .service
        .answer_king(RIVAL, write("  Vote Rival "))
        .await
        .unwrap();
    assert!(matches!(answer, KingAnswer::Done(_)), "{answer:?}");
    assert_eq!(
        notes(&mut s).await,
        [(RIVAL, Some("Vote Rival".to_owned()))]
    );

    s.service.load_elections().await.unwrap();
    assert_eq!(
        notes(&mut s).await,
        [(RIVAL, Some("Vote Rival".to_owned()))],
        "after a restart"
    );
    let answer = s.service.answer_king(RIVAL, write("")).await.unwrap();
    assert!(matches!(answer, KingAnswer::Done(_)), "{answer:?}");
    assert_eq!(notes(&mut s).await, [(RIVAL, None)], "taken away");
    assert_eq!(
        s.memory.0.lock().unwrap().elections[0].candidates[0].note,
        None
    );

    s.passes(DAY).await;
    let late = s.service.answer_king(RIVAL, write("Late")).await.unwrap();
    assert!(
        matches!(late, KingAnswer::Refused(_)),
        "the count has begun: {late:?}"
    );
}

/// K258 (1): a muted leader names its candidate, but its note is not stored; a muted candidate cannot change its note.
#[tokio::test]
async fn a_muted_player_writes_no_note() {
    let mut table = nation_of_wolves();
    table.punishments = vec![
        mute(PunishmentOwner::Character(HERO)),
        mute(PunishmentOwner::Account(AccountId(RIVAL.0 + 100))),
    ];
    let mut s = scene(table).await;
    s.clans.0.lock().unwrap().push(wolves());
    s.passes(Duration::from_secs(1)).await;
    s.service.start_election(Nation::Karus).await.unwrap();
    let name = KingAsk::Nominate {
        candidate: RIVAL,
        note: "For the wolves".to_owned(),
    };
    let named = s.service.answer_king(HERO, name).await.unwrap();
    assert!(matches!(named, KingAnswer::Done(_)), "{named:?}");
    assert_eq!(
        s.memory.0.lock().unwrap().elections[0].candidates[0].note,
        None
    );
    assert_eq!(notes(&mut s).await, [(RIVAL, None)]);
    let write = KingAsk::Note {
        note: "Vote Rival".to_owned(),
    };
    let answer = s.service.answer_king(RIVAL, write).await.unwrap();
    assert!(matches!(answer, KingAnswer::Refused(_)), "{answer:?}");
    assert_eq!(
        s.memory.0.lock().unwrap().elections[0].candidates[0].note,
        None
    );
}

/// A nomination whose note the table would refuse is refused as a whole: nothing is written.
#[tokio::test]
async fn a_nomination_with_a_note_too_long_names_nobody() {
    let mut s = scene(nation_of_wolves()).await;
    s.clans.0.lock().unwrap().push(wolves());
    s.passes(Duration::from_secs(1)).await;
    s.service.start_election(Nation::Karus).await.unwrap();
    let name = KingAsk::Nominate {
        candidate: RIVAL,
        note: "x".repeat(LONGEST_NOTE_CHARS + 1),
    };
    let answer = s.service.answer_king(HERO, name).await.unwrap();
    assert!(matches!(answer, KingAnswer::Refused(_)), "{answer:?}");
    assert!(
        s.memory.0.lock().unwrap().elections[0]
            .candidates
            .is_empty()
    );
}

/// WP-2.2 (K412 (5) to (7); official F 18550): the king of the nation sets the tax, starts an event and sends gold, all
/// paid from the treasury that never goes below 0; nobody else may; the taxes the instances report are written once a
/// minute, and the board the instances read carries the tax and the event.
#[tokio::test]
async fn the_king_rules_the_treasury_and_the_taxes_fill_it() {
    use crate::world::ranking::kingdom::{
        self as kingdom_rules, KingdomBoard, TREASURY_AFTER_ELECTION,
    };
    let mut s = scene(Table {
        open: 1,
        characters: vec![citizen(1, "Hero"), citizen(2, "Rival"), citizen(3, "Voter")],
        holders: vec![KingTitleHolder {
            nation: 1,
            title: 1,
            character: RIVAL,
        }],
        kingdoms: vec![ro_db::StoredKingdom {
            election: 9,
            nation: 1,
            tax_percent: 0,
            gold: TREASURY_AFTER_ELECTION.0,
        }],
        ..Table::default()
    })
    .await;
    let done = |answer: &KingAnswer| matches!(answer, KingAnswer::Done(_));
    let tax = |percent| KingAsk::SetTax { percent };
    assert!(
        !done(&s.service.answer_king(HERO, tax(3)).await.unwrap()),
        "only the king"
    );
    assert!(
        !done(&s.service.answer_king(RIVAL, tax(4)).await.unwrap()),
        "0 to 3 %"
    );
    assert!(done(&s.service.answer_king(RIVAL, tax(3)).await.unwrap()));
    let treasury = s
        .service
        .answer_king(HERO, KingAsk::Treasury)
        .await
        .unwrap();
    let KingAnswer::Treasury(view) = treasury else {
        panic!("{treasury:?}");
    };
    assert_eq!(
        (view.gold, view.tax, view.minimum_tax, view.maximum_tax),
        (2_000_000_000, 3, 0, 3)
    );
    // A9: the window's send-gold field is bounded by the server's limit (guessed value).
    assert_eq!(view.send_gold_limit, kingdom_rules::SEND_GOLD_LIMIT.0);
    // An event of the first offer at 20 %, paid from the treasury; out of range is refused.
    let event = |value| KingAsk::StartEvent { id: 1, value };
    assert!(!done(
        &s.service.answer_king(RIVAL, event(51)).await.unwrap()
    ));
    assert!(done(
        &s.service.answer_king(RIVAL, event(20)).await.unwrap()
    ));
    assert!(
        !done(&s.service.answer_king(RIVAL, event(20)).await.unwrap()),
        "one of a kind"
    );
    let gold = |gold| KingAsk::SendGold {
        name: "Voter".to_owned(),
        gold,
    };
    assert!(!done(
        &s.service.answer_king(RIVAL, gold(i64::MAX)).await.unwrap()
    ));
    assert!(done(
        &s.service.answer_king(RIVAL, gold(1_000)).await.unwrap()
    ));
    let table = s.memory.0.lock().unwrap().kingdoms[0];
    assert_eq!(table.gold, 2_000_000_000 - 100_000_000 - 1_000);
    assert_eq!(s.memory.0.lock().unwrap().gifts, [(CharacterId(3), 1_000)]);
    // Voter does not play: the market reads its box again all the same, so the gift shows at its next login
    // (review r2-persistence-3).
    assert!(
        !s.service.online.contains_key(&CharacterId(3)),
        "vacuum guard: offline"
    );
    assert_eq!(*s.boxes.0.lock().unwrap(), [CharacterId(3)]);
    // A tax reported by an instance is written within a minute.
    s.service.take_report(&RankingReport::KingdomTax {
        nation: Nation::Karus,
        tax: ro_util::Gold(30),
    });
    s.passes(kingdom::TAX_WRITE_INTERVAL).await;
    assert_eq!(
        s.memory.0.lock().unwrap().kingdoms[0].gold,
        2_000_000_000 - 100_000_000 - 1_000 + 30
    );
    // The instances read the tax and the running event.
    let board: Vec<Arc<KingdomBoard>> = std::iter::from_fn(|| s.hall.try_recv().ok())
        .filter_map(|input| match input {
            InstanceInput::Event(EventInput::Ranking(RankingInput::Kingdoms(board))) => Some(board),
            _ => None,
        })
        .collect();
    assert!(!board.is_empty(), "vacuum guard: the board was sent");
    let last = board.last().unwrap();
    assert_eq!(last.lunaskar.tax.percent(), 3);
    assert_eq!(last.lunaskar.events.len(), 1);
    assert_eq!(last.protean, Default::default());
}
