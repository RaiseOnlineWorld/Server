//! The port to the records of the rankings (Phase 7 Tasks 25 and 26): Postgres in the server, a memory of the
//! same rules in the tests.

use std::future::Future;
use std::pin::Pin;

use jiff::Timestamp;
use ro_db::moderation::PunishmentRow;
use ro_db::{
    CharacterRepo, CharacterRow, DbError, KingElectionRepo, KingNote, KingTitleHolder,
    KingTitleRepo, PastKing, PgCharacterRepo, PgPool, RankingRepo, SeasonPlace, SeasonPrize,
    StoredCandidate, StoredElection, StoredElectionTimes, StoredScore, StoredSeason, StoredVote,
};
use ro_util::{AccountId, CharacterId};

/// The answer of a [`RankingLedger`].
pub type RankingFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, DbError>> + Send + 'a>>;

/// The records of the rankings.
pub trait RankingLedger: Send + Sync {
    /// The open season ([`RankingRepo::open_season`]).
    fn open_season(
        &self,
        now: Timestamp,
        ends_at: Option<Timestamp>,
    ) -> RankingFuture<'_, StoredSeason>;

    /// Everybody with battle points ([`RankingRepo::scores`]).
    fn scores(&self, open: i64) -> RankingFuture<'_, Vec<StoredScore>>;

    /// Ends a season and parks its rank rewards ([`RankingRepo::close_season`]).
    fn close_season<'a>(
        &'a self,
        id: i64,
        places: &'a [SeasonPlace],
        prizes: &'a [SeasonPrize],
        at: Timestamp,
        ends_at: Option<Timestamp>,
    ) -> RankingFuture<'a, Option<StoredSeason>>;

    /// Who holds the titles of the kings ([`KingTitleRepo::holders`]).
    fn king_holders(&self) -> RankingFuture<'_, Vec<KingTitleHolder>>;

    /// The kings' own notes ([`KingTitleRepo::notes`], K331).
    fn king_notes(&self) -> RankingFuture<'_, Vec<KingNote>>;

    /// Writes or takes away the note of `king`, the king of `nation`; `false` = he does not reign there
    /// ([`KingTitleRepo::set_note`]).
    fn set_king_note<'a>(
        &'a self,
        nation: i32,
        king: CharacterId,
        note: Option<&'a str>,
        at: Timestamp,
    ) -> RankingFuture<'a, bool>;

    /// Gives a title; `by` = the king ([`KingTitleRepo::assign`]).
    fn give_title(
        &self,
        holder: KingTitleHolder,
        by: Option<CharacterId>,
        at: Timestamp,
    ) -> RankingFuture<'_, bool>;

    /// Takes a title ([`KingTitleRepo::take`]).
    fn take_title(&self, holder: KingTitleHolder) -> RankingFuture<'_, bool>;

    /// A character that exists.
    fn character(&self, id: CharacterId) -> RankingFuture<'_, Option<CharacterRow>>;

    /// The living character of this name ([`KingElectionRepo::living_character`]).
    fn character_called<'a>(&'a self, name: &'a str) -> RankingFuture<'a, Option<CharacterId>>;

    /// Whether the account holds a premium of another kind than `but` ([`KingElectionRepo::has_premium_but`]).
    fn has_premium_but(
        &self,
        account: AccountId,
        but: i16,
        at: Timestamp,
    ) -> RankingFuture<'_, bool>;

    /// The open elections of the kings ([`KingElectionRepo::open`]).
    fn elections(&self) -> RankingFuture<'_, Vec<StoredElection>>;

    /// Opens an election; `false` = one is open ([`KingElectionRepo::start`]).
    fn start_election<'a>(
        &'a self,
        nation: i32,
        times: &'a StoredElectionTimes,
    ) -> RankingFuture<'a, bool>;

    /// Adds a candidate ([`KingElectionRepo::nominate`]).
    fn nominate<'a>(&'a self, election: i64, who: &'a StoredCandidate) -> RankingFuture<'a, bool>;

    /// Writes or takes away the note of a candidate ([`KingElectionRepo::set_note`]).
    fn set_note<'a>(
        &'a self,
        election: i64,
        candidate: CharacterId,
        note: Option<&'a str>,
        at: Timestamp,
    ) -> RankingFuture<'a, bool>;

    /// The punishments of the account and of the character, ended ones included ([`CharacterRepo::punishments`]):
    /// a muted player writes no note (K258 (1)).
    fn punishments(
        &self,
        account: AccountId,
        character: CharacterId,
    ) -> RankingFuture<'_, Vec<PunishmentRow>>;

    /// Adds a vote ([`KingElectionRepo::vote`]).
    fn vote<'a>(&'a self, election: i64, vote: &'a StoredVote) -> RankingFuture<'a, bool>;

    /// Ends an election ([`KingElectionRepo::close`]).
    fn close_election<'a>(
        &'a self,
        election: i64,
        king: Option<CharacterId>,
        next: Option<&'a StoredElectionTimes>,
        at: Timestamp,
    ) -> RankingFuture<'a, bool>;

    /// The last elected kings ([`KingElectionRepo::past`]).
    fn past_kings(&self, limit: i64) -> RankingFuture<'_, Vec<PastKing>>;
}

/// The records in Postgres.
#[derive(Debug, Clone)]
pub struct PgRankingLedger {
    rankings: RankingRepo,
    kings: KingTitleRepo,
    elections: KingElectionRepo,
    characters: PgCharacterRepo,
}

impl PgRankingLedger {
    /// The records over `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self {
            rankings: RankingRepo::new(pool.clone()),
            kings: KingTitleRepo::new(pool.clone()),
            elections: KingElectionRepo::new(pool.clone()),
            characters: PgCharacterRepo::new(pool),
        }
    }
}

impl RankingLedger for PgRankingLedger {
    fn open_season(
        &self,
        now: Timestamp,
        ends_at: Option<Timestamp>,
    ) -> RankingFuture<'_, StoredSeason> {
        Box::pin(self.rankings.open_season(now, ends_at))
    }

    fn scores(&self, open: i64) -> RankingFuture<'_, Vec<StoredScore>> {
        Box::pin(self.rankings.scores(open))
    }

    fn close_season<'a>(
        &'a self,
        id: i64,
        places: &'a [SeasonPlace],
        prizes: &'a [SeasonPrize],
        at: Timestamp,
        ends_at: Option<Timestamp>,
    ) -> RankingFuture<'a, Option<StoredSeason>> {
        Box::pin(self.rankings.close_season(id, places, prizes, at, ends_at))
    }

    fn king_holders(&self) -> RankingFuture<'_, Vec<KingTitleHolder>> {
        Box::pin(self.kings.holders())
    }

    fn king_notes(&self) -> RankingFuture<'_, Vec<KingNote>> {
        Box::pin(self.kings.notes())
    }

    fn set_king_note<'a>(
        &'a self,
        nation: i32,
        king: CharacterId,
        note: Option<&'a str>,
        at: Timestamp,
    ) -> RankingFuture<'a, bool> {
        Box::pin(self.kings.set_note(nation, king, note, at))
    }

    fn give_title(
        &self,
        holder: KingTitleHolder,
        by: Option<CharacterId>,
        at: Timestamp,
    ) -> RankingFuture<'_, bool> {
        Box::pin(self.kings.assign(holder, by, at))
    }

    fn take_title(&self, holder: KingTitleHolder) -> RankingFuture<'_, bool> {
        Box::pin(self.kings.take(holder))
    }

    fn character(&self, id: CharacterId) -> RankingFuture<'_, Option<CharacterRow>> {
        Box::pin(self.characters.load(id))
    }

    fn character_called<'a>(&'a self, name: &'a str) -> RankingFuture<'a, Option<CharacterId>> {
        Box::pin(self.elections.living_character(name))
    }

    fn has_premium_but(
        &self,
        account: AccountId,
        but: i16,
        at: Timestamp,
    ) -> RankingFuture<'_, bool> {
        Box::pin(self.elections.has_premium_but(account, but, at))
    }

    fn elections(&self) -> RankingFuture<'_, Vec<StoredElection>> {
        Box::pin(self.elections.open())
    }

    fn start_election<'a>(
        &'a self,
        nation: i32,
        times: &'a StoredElectionTimes,
    ) -> RankingFuture<'a, bool> {
        Box::pin(async move { Ok(self.elections.start(nation, times).await?.is_some()) })
    }

    fn nominate<'a>(&'a self, election: i64, who: &'a StoredCandidate) -> RankingFuture<'a, bool> {
        Box::pin(self.elections.nominate(election, who))
    }

    fn set_note<'a>(
        &'a self,
        election: i64,
        candidate: CharacterId,
        note: Option<&'a str>,
        at: Timestamp,
    ) -> RankingFuture<'a, bool> {
        Box::pin(self.elections.set_note(election, candidate, note, at))
    }

    fn punishments(
        &self,
        account: AccountId,
        character: CharacterId,
    ) -> RankingFuture<'_, Vec<PunishmentRow>> {
        Box::pin(self.characters.punishments(account, Some(character)))
    }

    fn vote<'a>(&'a self, election: i64, vote: &'a StoredVote) -> RankingFuture<'a, bool> {
        Box::pin(self.elections.vote(election, vote))
    }

    fn close_election<'a>(
        &'a self,
        election: i64,
        king: Option<CharacterId>,
        next: Option<&'a StoredElectionTimes>,
        at: Timestamp,
    ) -> RankingFuture<'a, bool> {
        Box::pin(self.elections.close(election, king, next, at))
    }

    fn past_kings(&self, limit: i64) -> RankingFuture<'_, Vec<PastKing>> {
        Box::pin(self.elections.past(limit))
    }
}
