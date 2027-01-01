//! The ranking service (Phase 7 Tasks 25 and 26): the one task that owns the board, the season and the book of
//! the king's titles. The instances report the battle points of their players; the service tells each player's
//! instance the titles it holds. Nobody reads the database for a ranking.
//!
//! **What an instance knows is compared, not announced**, as with the events: once a second the service looks
//! which instances exist and tells each the open season, or its end. An instance that could not take a message
//! gets it with the next look.
//!
//! **The end of a season** is written first ([`RankingLedger::close_season`]), in one transaction with the places
//! and the points of the month; then the board starts again and the instances are told how much the board held of
//! each player, so that what was won in between counts for the new season. It ends at `ends_at` of its row, or by
//! the operator ([`RankingHandle::close_season`]): the official server ends it by a maintenance in the first
//! days of a month (docs/research/web/2026-12-22-open-rules.md section 9), so without a rule no season ends by
//! itself. One whose end passed while the server was down ends once, at the boot.
//!
//! **The rank rewards** of the places are parked in the same transaction ([`super::prize`], P9-480); the online
//! winners' instances are told after it.
//!
//! **Not here:** the ranking the client's window shows, which is that of the zone ([`crate::zone_ranking`]).

use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};

use jiff::Timestamp;
use ro_content::{Content, KingTitleId, Nation, PlayerClass, Race};
use ro_db::{CharacterRow, DbError, KingTitleHolder, SeasonPlace, SeasonPrize, StoredSeason};
use ro_util::{CharacterId, Clock};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::MissedTickBehavior;

use super::RankingPeriodId;
use super::board::{CharacterScore, RankingBoard};
use super::clans::RankedClans;
use super::ledger::RankingLedger;
use super::message::{RankingInput, RankingReport, RankingReporter, SeasonReset};
use super::period::SeasonRule;
use super::title::{
    CLAN_TITLES, KingTitles, RANK_INTERVAL, TitleCandidate, TitleFeed, TitleGiver, TitleRefusal,
    TitleUpdate,
};
use crate::event::message::EventInput;
use crate::instance::{InstanceHandle, InstanceId, InstanceInput};
use crate::world::WorldHandle;
use crate::world::room_moves::wall_time as wall;

mod king;
mod kingdom;

use king::Elections;
pub use king::{CandidateView, ElectionView, KingAnswer, KingAsk, KingHolders, Reigns, TitleView};
pub use kingdom::{KingEventView, TreasuryView};

/// How often the service looks at the clock and the instances.
const TICK: Duration = Duration::from_secs(1);
/// How long it waits for a place in the queue of an instance.
const SEND_WAIT: Duration = Duration::from_millis(500);
/// The wait before the end of a season that could not be written is tried again.
const CLOSE_RETRY: Duration = Duration::from_secs(10);
/// The places of a season that are kept: those with a title ([`super::board::RankTitle`]).
const RESULT_PLACES: usize = 50;
const COMMANDS: usize = 16;

/// The answer of [`Halls`]; `None` = the server stops.
pub type Listing<'a> = Pin<Box<dyn Future<Output = Option<Vec<InstanceHandle>>> + Send + 'a>>;

/// The running instances: World in the server.
pub trait Halls: Send + Sync {
    /// All of them.
    fn instances(&self) -> Listing<'_>;
}

impl Halls for WorldHandle {
    fn instances(&self) -> Listing<'_> {
        Box::pin(async move {
            let places = self.places().await.ok()?;
            Some(places.into_iter().map(|place| place.handle).collect())
        })
    }
}

/// What the service needs.
pub struct RankingDeps {
    /// The instances.
    pub halls: Arc<dyn Halls>,
    /// The records.
    pub ledger: Arc<dyn RankingLedger>,
    /// The clans.
    pub clans: Arc<dyn RankedClans>,
    /// The content: the titles.
    pub content: Arc<Content>,
    /// The clock.
    pub clock: Arc<dyn Clock>,
    /// When a season ends by itself; `None` = only by the operator.
    pub rule: Option<SeasonRule>,
    /// The market's owner of the My Orders boxes, told to read a box again after a king's gold went into it, whether
    /// its owner plays or not; `None` = only the instance of a player who plays is told.
    pub boxes: Option<Arc<dyn crate::social::clan::BoxKeeper>>,
}

/// Why a command was not carried out.
#[derive(Debug, thiserror::Error)]
pub enum RankingError {
    /// The database did not take it.
    #[error("not written: {0}")]
    NotWritten(#[from] DbError),
    /// The rules refuse it.
    #[error(transparent)]
    Refused(#[from] TitleRefusal),
    /// No such character.
    #[error("no character {0}")]
    UnknownCharacter(i64),
    /// The character has a nation, class or race the server does not know.
    #[error("character {0} has no valid nation, class or race")]
    Identity(i64),
    /// The service has ended.
    #[error("the ranking service has stopped")]
    Gone,
}

/// The open season and the holders of the king's titles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RankingOverview {
    /// The number of the season.
    pub season: i64,
    /// Its end, if it has one.
    pub ends_at: Option<Timestamp>,
    /// Nation, title and holder.
    pub titles: Vec<(Nation, KingTitleId, CharacterId)>,
}

type Reply<T> = oneshot::Sender<Result<T, RankingError>>;

/// A command to the service.
enum Command {
    Overview {
        reply: Reply<RankingOverview>,
    },
    CloseSeason {
        reply: Reply<i64>,
    },
    GiveTitle {
        title: KingTitleId,
        to: CharacterId,
        reply: Reply<()>,
    },
    TakeTitle {
        title: KingTitleId,
        nation: Nation,
        reply: Reply<CharacterId>,
    },
    King {
        by: CharacterId,
        ask: KingAsk,
        reply: king::KingReply,
    },
    StartElection {
        nation: Nation,
        reply: Reply<bool>,
    },
}

/// What a [`RankingHandle`] sends, for [`RankingService::boot`].
pub struct RankingCommands(mpsc::Receiver<Command>);

impl std::fmt::Debug for RankingCommands {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RankingCommands")
    }
}

/// The address of the ranking service, for the operator.
#[derive(Clone)]
pub struct RankingHandle(mpsc::Sender<Command>);

impl std::fmt::Debug for RankingHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RankingHandle")
    }
}

impl RankingHandle {
    /// The address and what the service reads.
    pub fn channel() -> (Self, RankingCommands) {
        let (sender, receiver) = mpsc::channel(COMMANDS);
        (Self(sender), RankingCommands(receiver))
    }

    async fn ask<T>(&self, command: impl FnOnce(Reply<T>) -> Command) -> Result<T, RankingError> {
        let (reply, answer) = oneshot::channel();
        self.0
            .send(command(reply))
            .await
            .map_err(|_| RankingError::Gone)?;
        answer.await.map_err(|_| RankingError::Gone)?
    }

    /// The open season and the king's titles.
    ///
    /// # Errors
    /// [`RankingError::Gone`].
    pub async fn overview(&self) -> Result<RankingOverview, RankingError> {
        self.ask(|reply| Command::Overview { reply }).await
    }

    /// Ends the season now; the number of the new one.
    ///
    /// # Errors
    /// [`RankingError`]; nothing changed then.
    pub async fn close_season(&self) -> Result<i64, RankingError> {
        self.ask(|reply| Command::CloseSeason { reply }).await
    }

    /// Gives a title in the king's place.
    ///
    /// # Errors
    /// [`RankingError`]; nothing changed then.
    pub async fn give_title(
        &self,
        title: KingTitleId,
        to: CharacterId,
    ) -> Result<(), RankingError> {
        self.ask(|reply| Command::GiveTitle { title, to, reply })
            .await
    }

    /// Takes a title in the king's place; who held it.
    ///
    /// # Errors
    /// [`RankingError`]; nothing changed then.
    pub async fn take_title(
        &self,
        title: KingTitleId,
        nation: Nation,
    ) -> Result<CharacterId, RankingError> {
        self.ask(|reply| Command::TakeTitle {
            title,
            nation,
            reply,
        })
        .await
    }
}

/// The service (module documentation).
pub struct RankingService {
    deps: RankingDeps,
    commands: mpsc::Receiver<Command>,
    reports: mpsc::UnboundedReceiver<RankingReport>,
    reporter: RankingReporter,
    board: RankingBoard,
    ends_at: Option<Timestamp>,
    /// The last end of a season, for the instances that have not heard of it.
    last_reset: Option<Arc<SeasonReset>>,
    kings: KingTitles,
    /// The king's own note of each nation, with the king who wrote it (K325, K331): shown while he reigns.
    king_notes: BTreeMap<u8, (CharacterId, String)>,
    feed: TitleFeed,
    /// Where each player is.
    online: BTreeMap<CharacterId, InstanceId>,
    /// Players whose instance does not know their titles.
    entered: BTreeSet<CharacterId>,
    /// Titles an instance had no room for in its queue.
    undelivered: BTreeMap<CharacterId, TitleUpdate>,
    /// The season each instance knows.
    told: BTreeMap<InstanceId, RankingPeriodId>,
    /// The holders of the king's titles, and what each instance was told of them; an instance starts with nobody.
    holders: Arc<KingHolders>,
    told_holders: BTreeMap<InstanceId, Arc<KingHolders>>,
    /// The place of the clan of each member of a clan with a title.
    clan_places: BTreeMap<CharacterId, usize>,
    /// Where the book of the king's titles is published for the market (K412 (8)); `None` = nobody reads it.
    published: Option<watch::Sender<Arc<KingTitles>>>,
    elections: Elections,
    /// The kingdoms of the reigns (WP-2.2).
    kingdoms: kingdom::Kingdoms,
    ranks_at: Option<Instant>,
    /// A failed end of the season is tried again then.
    retry_at: Option<Instant>,
}

fn nation_of(stored: i32) -> Option<Nation> {
    Nation::try_from(stored)
        .ok()
        .filter(|nation| matches!(nation, Nation::Karus | Nation::Elmorad))
}

fn candidate_of(row: &CharacterRow) -> Option<TitleCandidate> {
    let nation = nation_of(row.nation)?;
    let class = PlayerClass::try_from(u8::try_from(row.class).ok()?).ok()?;
    let race = Race::try_from(u8::try_from(row.race).ok()?).ok()?;
    Some(TitleCandidate::new(row.id, nation, class, race))
}

/// Queues `input`; `false` = the instance took it not in time, or it is gone.
async fn send(to: &InstanceHandle, input: InstanceInput) -> bool {
    matches!(
        tokio::time::timeout(SEND_WAIT, to.tx.send(input)).await,
        Ok(Ok(()))
    )
}

impl RankingService {
    /// Reads the open season, everybody's points and the king's titles, and ends a season whose time passed
    /// while the server was down. Before anybody can log in; the service runs once [`Self::run`] is spawned.
    ///
    /// # Errors
    /// [`DbError`]: the server must not let players in then.
    pub async fn boot(deps: RankingDeps, commands: RankingCommands) -> Result<Self, DbError> {
        let now = wall(&*deps.clock);
        for (row, why) in deps.content.rank_rewards.unpaid() {
            tracing::warn!(rank_reward_id = row, %why, "a rank reward row is not paid");
        }
        let season = deps
            .ledger
            .open_season(now, next_end(deps.rule.as_ref(), now))
            .await?;
        let mut board = RankingBoard::new(RankingPeriodId(season.id));
        for score in deps.ledger.scores(season.id).await? {
            let Some(nation) = nation_of(score.nation) else {
                continue;
            };
            board.update(&CharacterScore {
                character: score.character,
                nation,
                overall: score.overall,
                season: score.season,
                period: RankingPeriodId(season.id),
            });
        }
        let (reporter, reports) = RankingReporter::channel();
        let mut service = Self {
            deps,
            commands: commands.0,
            reports,
            reporter,
            board,
            ends_at: season.ends_at,
            last_reset: None,
            kings: KingTitles::default(),
            king_notes: BTreeMap::new(),
            feed: TitleFeed::default(),
            online: BTreeMap::new(),
            entered: BTreeSet::new(),
            undelivered: BTreeMap::new(),
            told: BTreeMap::new(),
            holders: Arc::default(),
            told_holders: BTreeMap::new(),
            clan_places: BTreeMap::new(),
            published: None,
            elections: Elections::default(),
            kingdoms: kingdom::Kingdoms::default(),
            ranks_at: None,
            retry_at: None,
        };
        service.load_kings().await?;
        service.load_elections().await?;
        service.load_kingdoms().await?;
        if service.is_over(now) {
            service.end_season(now).await?;
        }
        tracing::info!(
            season = service.board.period().0,
            ends_at = service.ends_at.map(|at| at.to_string()),
            "rankings loaded"
        );
        Ok(service)
    }

    async fn load_kings(&mut self) -> Result<(), DbError> {
        let holders = self.deps.ledger.king_holders().await?;
        self.kings = KingTitles::new(holders.into_iter().filter_map(|holder| {
            Some((
                nation_of(holder.nation)?,
                KingTitleId::from_stored(holder.title)?,
                holder.character,
            ))
        }));
        let notes = self.deps.ledger.king_notes().await?;
        self.king_notes = notes
            .into_iter()
            .filter_map(|n| Some((u8::from(nation_of(n.nation)?), (n.king, n.note))))
            .collect();
        Ok(())
    }

    /// Runs until World is gone. Nothing has to be saved at the end: the points are the characters'.
    pub async fn run(mut self) {
        let mut tick = tokio::time::interval(TICK);
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut has_operator = true;
        loop {
            tokio::select! {
                biased;
                Some(report) = self.reports.recv() => self.take_report(&report),
                command = self.commands.recv(), if has_operator => match command {
                    Some(command) => self.take_command(command).await,
                    None => has_operator = false,
                },
                _ = tick.tick() => if !self.pass().await {
                    return;
                },
            }
        }
    }

    fn is_over(&self, now: Timestamp) -> bool {
        self.ends_at.is_some_and(|end| now >= end)
    }

    fn take_report(&mut self, report: &RankingReport) {
        match report {
            RankingReport::Score {
                score,
                instance,
                is_new,
            } => {
                self.board.update(score);
                self.online.insert(score.character, *instance);
                if *is_new {
                    self.undelivered.remove(&score.character);
                    self.entered.insert(score.character);
                }
            }
            RankingReport::KingdomTax { nation, tax } => self.kingdoms.collect(*nation, *tax),
            // The report of the instance it left may come after that of the one it entered.
            RankingReport::Left {
                character,
                instance,
            } => {
                if self.online.get(character) == Some(instance) {
                    self.online.remove(character);
                    self.entered.remove(character);
                    self.undelivered.remove(character);
                    self.feed.forget(*character);
                }
            }
        }
    }

    /// Once a second. `false` = the server stops.
    async fn pass(&mut self) -> bool {
        let (now, at) = (wall(&*self.deps.clock), self.deps.clock.now());
        if self.is_over(now) && self.retry_at.is_none_or(|retry| at >= retry) {
            self.retry_at = None;
            if let Err(error) = self.end_season(now).await {
                tracing::error!(%error, "the end of the season was not written; it is tried again");
                self.retry_at = at.checked_add(CLOSE_RETRY);
            }
        }
        let Some(instances) = self.deps.halls.instances().await else {
            // The server stops: the collected taxes are written first.
            self.keep_kingdoms(&[], true).await;
            return false;
        };
        self.count_votes().await;
        self.tell_season(&instances).await;
        for update in std::mem::take(&mut self.undelivered).into_values() {
            self.tell_title(update, &instances).await;
        }
        let mut who = std::mem::take(&mut self.entered);
        for character in &who {
            self.feed.forget(*character);
        }
        let entered: Vec<CharacterId> = who.iter().copied().collect();
        self.check_titles(&entered).await;
        self.tell_holders(&instances).await;
        self.keep_kingdoms(&instances, false).await;
        if self.ranks_at.is_none_or(|next| at >= next) {
            self.ranks_at = at.checked_add(RANK_INTERVAL);
            who.extend(self.online.keys().copied());
            self.look_at_clans().await;
        }
        self.tell_titles(who, &instances).await;
        true
    }

    /// Tells each instance the season it does not know.
    async fn tell_season(&mut self, instances: &[InstanceHandle]) {
        let open = self.board.period();
        self.told
            .retain(|id, _| instances.iter().any(|instance| instance.id == *id));
        for instance in instances {
            let input = match (self.told.get(&instance.id), &self.last_reset) {
                (Some(known), _) if *known == open => continue,
                (Some(known), Some(reset)) if *known == reset.closed => {
                    RankingInput::NewSeason(Arc::clone(reset))
                }
                _ => RankingInput::Connect {
                    reports: self.reporter.clone(),
                    season: open,
                },
            };
            if send(instance, InstanceInput::Event(EventInput::Ranking(input))).await {
                self.told.insert(instance.id, open);
            }
        }
    }

    /// The clans with a title and their members, as the clans' owner has them now. Without an answer the last ones stay.
    async fn look_at_clans(&mut self) {
        let Some(clans) = self.deps.clans.leading(CLAN_TITLES).await else {
            return;
        };
        let mut places = BTreeMap::new();
        for nation in [Nation::Karus, Nation::Elmorad] {
            let of_nation = clans.iter().filter(|clan| clan.nation == Some(nation));
            for (place, clan) in (1..).zip(of_nation) {
                places.extend(clan.members.iter().map(|member| (*member, place)));
            }
        }
        self.clan_places = places;
    }

    /// The service that publishes the book of the king's titles to `to`: now, and after every change at its next pass,
    /// a second later at most. The market reads it when it judges a sale (K412 (8): the Trader pays no tax), so it
    /// never waits for this service.
    #[must_use]
    pub fn publishing_titles(mut self, to: watch::Sender<Arc<KingTitles>>) -> Self {
        to.send_replace(Arc::new(self.kings.clone()));
        self.published = Some(to);
        self
    }

    /// Publishes the book when it is not the one published last.
    fn publish_titles(&self) {
        if let Some(to) = &self.published {
            to.send_if_modified(|seen| {
                let is_new = **seen != self.kings;
                if is_new {
                    *seen = Arc::new(self.kings.clone());
                }
                is_new
            });
        }
    }

    /// Tells each instance the holders of the king's titles, when they are not those it knows; publishes the book.
    async fn tell_holders(&mut self, instances: &[InstanceHandle]) {
        self.publish_titles();
        let holders = self.holders();
        if holders != self.holders {
            self.holders = holders;
        }
        self.told_holders
            .retain(|id, _| instances.iter().any(|instance| instance.id == *id));
        for instance in instances {
            let is_known = match self.told_holders.get(&instance.id) {
                Some(known) => known == &self.holders,
                None => *self.holders == KingHolders::default(),
            };
            if is_known {
                continue;
            }
            let input = RankingInput::Kings(Arc::clone(&self.holders));
            if send(instance, InstanceInput::Event(EventInput::Ranking(input))).await {
                self.told_holders
                    .insert(instance.id, Arc::clone(&self.holders));
            }
        }
    }

    /// Tells the instances of `characters` the titles that changed.
    async fn tell_titles(
        &mut self,
        characters: BTreeSet<CharacterId>,
        instances: &[InstanceHandle],
    ) {
        let places = &self.clan_places;
        let named = characters
            .into_iter()
            .map(|character| (character, places.get(&character).copied()));
        let changes = self.feed.changes(named, &self.board, &self.kings);
        for update in changes {
            self.tell_title(update, instances).await;
        }
    }

    async fn tell_title(&mut self, update: TitleUpdate, instances: &[InstanceHandle]) {
        let character = update.character;
        let place = self
            .online
            .get(&character)
            .and_then(|id| instances.iter().find(|instance| instance.id == *id));
        // Without a place the player is on its way: the instance it enters hears everything.
        let Some(place) = place else {
            return;
        };
        let titles = InstanceInput::Titles(Box::new(update.clone()));
        if !send(place, titles).await {
            // The next look tells it again.
            self.undelivered.insert(character, update);
        }
    }

    /// Ends the season at `now` and opens the next one.
    async fn end_season(&mut self, now: Timestamp) -> Result<(), DbError> {
        let closed = self.board.period();
        let end = self.board.season_end(RESULT_PLACES);
        let places: Vec<SeasonPlace> = end
            .results
            .iter()
            .flat_map(|(nation, lines)| {
                lines.iter().filter_map(|line| {
                    Some(SeasonPlace {
                        nation: i32::from(u8::from(*nation)),
                        place: i32::try_from(line.place).ok()?,
                        character: line.key,
                        points: line.points,
                    })
                })
            })
            .collect();
        let content = &self.deps.content;
        // WP-2.6 (K412 (5)): who changed the nation in the season's last days wins nothing.
        let mut changed = BTreeMap::new();
        for place in &places {
            if let Some(row) = self.deps.ledger.character(place.character).await?
                && let Some(at) = self
                    .deps
                    .ledger
                    .account_nation_changed_at(row.account)
                    .await?
            {
                changed.insert(place.character, at);
            }
        }
        // The last days are those before the season's own end, even when it is closed later (a boot after a
        // downtime, a retry); an operator's early close ends it now.
        let season_end = self.ends_at.map_or(now, |end| end.min(now));
        let paid = super::prize::with_prize(
            &places,
            season_end,
            super::prize::NATION_CHANGE_WITHOUT_PRIZE,
            |character| changed.get(&character).copied(),
        );
        let prizes = super::prize::season_prizes(&content.rank_rewards, &content.items, &paid);
        let next_end = next_end(self.deps.rule.as_ref(), now);
        let ledger = &self.deps.ledger;
        let next: StoredSeason = match ledger
            .close_season(closed.0, &places, &prizes, now, next_end)
            .await?
        {
            Some(next) => next,
            // An earlier try was committed and its answer lost.
            None => ledger.open_season(now, next_end).await?,
        };
        let open = RankingPeriodId(next.id);
        self.ends_at = next.ends_at;
        let Some(end) = self.board.close_season(open, RESULT_PLACES) else {
            tracing::error!(
                season = next.id,
                "the new season is not later than the old one"
            );
            return Ok(());
        };
        self.last_reset = Some(Arc::new(SeasonReset {
            closed,
            open,
            held: end.held.into_iter().collect(),
        }));
        // The titles of the season end with it.
        self.ranks_at = None;
        tracing::info!(
            season = closed.0,
            next = next.id,
            places = places.len(),
            prizes = prizes.len(),
            "season of the battle points ended"
        );
        self.tell_prizes(&prizes).await;
        Ok(())
    }

    /// Tells the instances of the online winners that their rank rewards wait (P9-480). Who is not online, or
    /// whose instance takes nothing now, gets them at the next entry.
    async fn tell_prizes(&self, prizes: &[SeasonPrize]) {
        if prizes.is_empty() {
            return;
        }
        let Some(instances) = self.deps.halls.instances().await else {
            return;
        };
        for prize in prizes {
            let character = prize.character;
            let place = self
                .online
                .get(&character)
                .and_then(|id| instances.iter().find(|instance| instance.id == *id));
            if let Some(place) = place {
                let _ = send(place, InstanceInput::RewardParked { character }).await;
            }
        }
    }

    async fn take_command(&mut self, command: Command) {
        match command {
            Command::Overview { reply } => {
                let titles = [Nation::Karus, Nation::Elmorad]
                    .into_iter()
                    .flat_map(|nation| {
                        KingTitleId::all()
                            .zip(self.kings.list(nation))
                            .filter_map(move |(title, holder)| Some((nation, title, holder?)))
                    })
                    .collect();
                let _ = reply.send(Ok(RankingOverview {
                    season: self.board.period().0,
                    ends_at: self.ends_at,
                    titles,
                }));
            }
            Command::CloseSeason { reply } => {
                let ended = self.end_season(wall(&*self.deps.clock)).await;
                let _ = reply.send(ended.map(|()| self.board.period().0).map_err(Into::into));
            }
            Command::GiveTitle { title, to, reply } => {
                let given = self.give_title(TitleGiver::GameMaster, title, to).await;
                let _ = reply.send(given);
            }
            Command::TakeTitle {
                title,
                nation,
                reply,
            } => {
                let taken = self.take_title(TitleGiver::GameMaster, title, nation).await;
                let _ = reply.send(taken);
            }
            Command::King { by, ask, reply } => {
                let _ = reply.send(self.answer_king(by, ask).await);
            }
            Command::StartElection { nation, reply } => {
                let _ = reply.send(self.start_election(nation).await);
            }
        }
    }

    async fn give_title(
        &mut self,
        by: TitleGiver,
        title: KingTitleId,
        to: CharacterId,
    ) -> Result<(), RankingError> {
        let row = self
            .deps
            .ledger
            .character(to)
            .await?
            .ok_or(RankingError::UnknownCharacter(to.0))?;
        let candidate = candidate_of(&row).ok_or(RankingError::Identity(to.0))?;
        let titles = &self.deps.content.king_titles;
        let is_taken = matches!(
            self.kings.check_assign(by, title, &candidate, titles),
            Err(TitleRefusal::Taken(_))
        );
        if is_taken {
            // Perhaps by a character that was deleted, which nobody tells this service.
            self.load_kings().await?;
        }
        self.kings
            .check_assign(by, title, &candidate, &self.deps.content.king_titles)?;
        let holder = stored_holder(candidate.nation, title, to);
        let at = wall(&*self.deps.clock);
        let giver = match by {
            TitleGiver::Character(king) => Some(king),
            TitleGiver::GameMaster => None,
        };
        if !self.deps.ledger.give_title(holder, giver, at).await? {
            // The table knows better than the book.
            return Err(TitleRefusal::Taken(to).into());
        }
        self.kings.assigned(candidate.nation, title, to);
        self.ranks_at = None;
        tracing::info!(
            character_id = to.0,
            title = title.get(),
            "title of the king given"
        );
        Ok(())
    }

    async fn take_title(
        &mut self,
        by: TitleGiver,
        title: KingTitleId,
        nation: Nation,
    ) -> Result<CharacterId, RankingError> {
        let held = self.kings.check_take(by, nation, title)?;
        // A row that is gone already is what was asked for.
        self.deps
            .ledger
            .take_title(stored_holder(nation, title, held))
            .await?;
        self.kings.removed(held);
        self.ranks_at = None;
        tracing::info!(
            character_id = held.0,
            title = title.get(),
            "title of the king taken"
        );
        Ok(held)
    }
}

fn stored_holder(nation: Nation, title: KingTitleId, character: CharacterId) -> KingTitleHolder {
    KingTitleHolder {
        nation: i32::from(u8::from(nation)),
        title: i16::from(title.get()),
        character,
    }
}

/// The end of a season that opens at `now`.
fn next_end(rule: Option<&SeasonRule>, now: Timestamp) -> Option<Timestamp> {
    Timestamp::from_second(rule?.next_reset_after(now.as_second())?).ok()
}

#[cfg(test)]
mod tests;
