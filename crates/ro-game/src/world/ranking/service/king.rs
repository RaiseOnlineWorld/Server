//! The kings in the ranking service (Phase 7 Tasks 26 and 36): their elections, their titles, and what the kingdom
//! window asks ([`KingAsk`]).
//!
//! - **An election** goes by its stored times ([`ElectionTimes`]). The operator starts the first one of a nation; every
//!   end opens the next. The count reads the rows again, because the database decides what a vote is.
//! - **Who asks** is a character the clan socket verified. Its level, points, clan and premium are read here, never
//!   taken from the message.
//! - **A title** is given by the king of the nation; a holder that no longer fits loses it when it enters the game.
//! - **A candidate's note** (K258 (1)) comes with the nomination and is changed by the candidate until the count. Who
//!   is muted writes none: its punishments are read at the request, as the web shop does.

use std::collections::BTreeMap;
use std::sync::Arc;

use jiff::Timestamp;
use ro_content::{KingTitleId, Nation};
use ro_db::{
    CharacterRow, DbError, PastKing, StoredCandidate, StoredElection, StoredElectionTimes,
    StoredVote,
};
use ro_protocol::enums::EPremiumType;
use ro_util::CharacterId;
use tokio::sync::oneshot;

use super::{
    CLOSE_RETRY, Command, RankingError, RankingHandle, RankingService, candidate_of, nation_of,
    wall,
};
use crate::moderation::punishment::{Forbidden, Punishments};
use crate::world::ranking::clans::RankedClan;
use crate::world::ranking::election::{
    Candidate, CandidateNote, CycleSettings, Election, ElectionPhase, ElectionRules, ElectionTimes,
    NominatingClan, NominationRefusal, NoteRefusal, Person, Unfit, VoteRefusal,
};
use crate::world::ranking::title::TitleGiver;

/// The kings of the past a window shows (ours, `guessed`).
const PAST_KINGS: i64 = 50;
/// How long the lists show a character as it was read: a full window of titles is 16 of them (ours).
const SHOWN_FOR: std::time::Duration = std::time::Duration::from_secs(60);

/// What the kingdom window asks for the character of its socket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KingAsk {
    /// Who reigns.
    Current,
    /// Whether it reigns itself.
    IsKing,
    /// The open election of the own nation.
    Next,
    /// Its candidates.
    Applicants,
    /// The kings of the past.
    Past,
    /// The titles of the own nation and who holds them.
    Titles,
    /// The leader of a clan names a member, or itself.
    Nominate {
        /// Whom.
        candidate: CharacterId,
        /// The note, as the client sent it; empty = none.
        note: String,
    },
    /// A candidate writes its note; the king writes his own while he is no candidate (K325, K331; guessed: the
    /// window has one way to write a note); empty takes it away.
    Note {
        /// As the client sent it.
        note: String,
    },
    /// A vote.
    Vote {
        /// For whom.
        candidate: CharacterId,
    },
    /// The king gives a title.
    GiveTitle {
        /// Which, as the client sent it.
        title: i32,
        /// The name of who gets it.
        name: String,
    },
    /// The king takes a title back.
    TakeTitle {
        /// Which, as the client sent it.
        title: i32,
    },
    /// The treasury and the tax of the own nation (`options`, WP-2.2).
    Treasury,
    /// The offers of the king's events and those that run (`buffs`).
    KingEvents,
    /// The king sets the tax (`manage` `tax`).
    SetTax {
        /// Percent, as the client sent it.
        percent: u8,
    },
    /// The king sends gold of the treasury to a player (`manage` `send_gold`).
    SendGold {
        /// The name of who gets it.
        name: String,
        /// How much.
        gold: i64,
    },
    /// The king starts an event (`manage` `buff_active`).
    StartEvent {
        /// The offer, the kind's code.
        id: i16,
        /// The rate the slider chose.
        value: i32,
    },
}

/// Who reigns in the two nations.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reigns {
    /// The name of Lunaskar's king.
    pub lunaskar: Option<String>,
    /// The name of Protean's.
    pub protean: Option<String>,
    /// The king of Lunaskar before.
    pub old_lunaskar: Option<String>,
    /// The king of Protean before.
    pub old_protean: Option<String>,
    /// The own note of Lunaskar's king (K325, K331).
    pub lunaskar_note: Option<String>,
    /// The own note of Protean's king.
    pub protean_note: Option<String>,
}

/// The open election of a nation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElectionView {
    /// Its times.
    pub times: ElectionTimes,
    /// Where it stands.
    pub phase: ElectionPhase,
    /// Who may vote.
    pub rules: ElectionRules,
}

/// A candidate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateView {
    /// The character.
    pub character: CharacterId,
    /// Its name.
    pub name: String,
    /// Its level.
    pub level: i32,
    /// `PlayerClass`.
    pub class: i32,
    /// The clan it is in now.
    pub clan: String,
    /// Its share of the votes, percent.
    pub vote_percent: u8,
    /// Its note as a candidate.
    pub note: Option<String>,
}

/// Who holds a title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleView {
    /// The title.
    pub title: KingTitleId,
    /// Its name.
    pub name: String,
    /// The holder with its level, class and clan, and whether it plays.
    pub holder: Option<(CandidateView, bool)>,
}

/// The answer to a [`KingAsk`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KingAnswer {
    /// [`KingAsk::IsKing`].
    IsKing(bool),
    /// [`KingAsk::Current`].
    Current(Reigns),
    /// [`KingAsk::Next`]; `None` = the nation has no open election.
    Next(Option<Box<ElectionView>>),
    /// [`KingAsk::Applicants`].
    Applicants(Vec<CandidateView>),
    /// [`KingAsk::Past`].
    Past(Vec<PastKing>),
    /// [`KingAsk::Titles`].
    Titles(Vec<TitleView>),
    /// [`KingAsk::Treasury`].
    Treasury(super::kingdom::TreasuryView),
    /// [`KingAsk::KingEvents`].
    KingEvents(Vec<super::kingdom::KingEventView>),
    /// It is done.
    Done(&'static str),
    /// It is refused; nothing changed.
    Refused(String),
}

impl RankingHandle {
    /// Answers or carries out what the kingdom window of `by` asks.
    ///
    /// # Errors
    /// [`RankingError`]; nothing changed then.
    pub async fn king(&self, by: CharacterId, ask: KingAsk) -> Result<KingAnswer, RankingError> {
        self.ask(|reply| Command::King { by, ask, reply }).await
    }

    /// Opens the first election of a nation; its nomination begins now. `false` = one is open.
    ///
    /// # Errors
    /// [`RankingError`].
    pub async fn start_election(&self, nation: Nation) -> Result<bool, RankingError> {
        self.ask(|reply| Command::StartElection { nation, reply })
            .await
    }
}

/// The holders of the titles as the game state shows them: character numbers in the order of the client's list, 0 =
/// nobody.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KingHolders {
    /// Lunaskar's.
    pub lunaskar: [i32; KingTitleId::COUNT],
    /// Protean's.
    pub protean: [i32; KingTitleId::COUNT],
}

/// The open elections.
#[derive(Default)]
pub(super) struct Elections {
    /// By the number of the nation.
    open: BTreeMap<u8, (i64, Election)>,
    /// A count that failed is tried again then.
    retry_at: Option<std::time::Instant>,
    /// Who the window showed a moment ago, and until when that is shown again; `None` = no such character.
    shown: BTreeMap<CharacterId, (std::time::Instant, Option<CharacterRow>)>,
}

fn times_of(stored: &StoredElectionTimes) -> ElectionTimes {
    ElectionTimes {
        nomination_starts_at: stored.nomination_starts_at,
        voting_starts_at: stored.voting_starts_at,
        counting_starts_at: stored.counting_starts_at,
        reign_starts_at: stored.reign_starts_at,
        reign_ends_at: stored.reign_ends_at,
    }
}

fn stored_times(times: &ElectionTimes) -> StoredElectionTimes {
    StoredElectionTimes {
        nomination_starts_at: times.nomination_starts_at,
        voting_starts_at: times.voting_starts_at,
        counting_starts_at: times.counting_starts_at,
        reign_starts_at: times.reign_starts_at,
        reign_ends_at: times.reign_ends_at,
    }
}

fn election_of(stored: StoredElection) -> Option<(u8, (i64, Election))> {
    let nation = nation_of(stored.nation)?;
    let candidates = stored
        .candidates
        .iter()
        .map(|c| Candidate {
            character: c.character,
            clan: c.clan,
            nominated_by: c.nominated_by,
            nominated_at: c.at,
        })
        .collect();
    // A note the table holds fits; one that does not is shown as none rather than dropping the election.
    let notes: Vec<(CharacterId, CandidateNote)> = stored
        .candidates
        .iter()
        .filter_map(|c| {
            let note = CandidateNote::new(c.note.as_deref()?).ok()??;
            Some((c.character, note))
        })
        .collect();
    let election = Election::new(
        nation,
        times_of(&stored.times),
        ElectionRules::default(),
        candidates,
        stored.votes,
    )
    .with_notes(notes);
    Some((u8::from(nation), (stored.id, election)))
}

const fn unfit_text(why: Unfit) -> &'static str {
    match why {
        Unfit::Nation => "This is for the other nation.",
        Unfit::Level => "The level is too low.",
        Unfit::Premium => "An active premium is needed.",
        Unfit::BattlePoints => "There are not enough battle points.",
        Unfit::SeasonPoints => "There are not enough battle points of this month.",
        Unfit::NationChanged => "Not within 72 hours of a change of nation.",
    }
}

// Our own texts (`guessed`): the client shows whatever the message says.
const fn nomination_text(why: NominationRefusal) -> &'static str {
    match why {
        NominationRefusal::Phase => "No candidates are taken now.",
        NominationRefusal::NotLeader => "Only the leader of a clan names a candidate.",
        NominationRefusal::ClanPlace => "Your clan is not among the first of the ranking.",
        NominationRefusal::ClanGrade => "The grade of your clan is too low.",
        NominationRefusal::ClanNationChanged => {
            "Your clan changed its nation less than 72 hours ago."
        }
        NominationRefusal::OtherClan => "The candidate is not in your clan.",
        NominationRefusal::Candidate(why) => unfit_text(why),
        NominationRefusal::ClanHasCandidate => "Your clan has its candidate.",
    }
}

const fn vote_text(why: VoteRefusal) -> &'static str {
    match why {
        VoteRefusal::Phase => "No votes are taken now.",
        VoteRefusal::Voter(why) => unfit_text(why),
        VoteRefusal::NoCandidate => "This player is no candidate.",
        VoteRefusal::AlreadyVoted => "You have voted already.",
    }
}

const fn note_text(why: NoteRefusal) -> &'static str {
    match why {
        NoteRefusal::Phase => "Notes are not taken now.",
        NoteRefusal::NotCandidate => "Only a candidate writes its note.",
        NoteRefusal::TooLong => "The note is too long.",
        NoteRefusal::Text => "The note holds a character that is not allowed.",
        NoteRefusal::Muted => "You may not write a note while you are muted.",
    }
}

const NO_ELECTION: &str = "There is no election now.";
const NAMED: &str = "The candidate is named.";
const NAMED_WITHOUT_NOTE: &str = "The candidate is named. You are muted: the note is not kept.";
const NOT_ANSWERED: &str = "The clans do not answer. Try again later.";

pub(super) fn refused(text: &str) -> KingAnswer {
    KingAnswer::Refused(text.to_owned())
}

impl RankingService {
    /// Reads the open elections; at the boot and after each end.
    pub(super) async fn load_elections(&mut self) -> Result<(), DbError> {
        let stored = self.deps.ledger.elections().await?;
        self.elections.open = stored.into_iter().filter_map(election_of).collect();
        Ok(())
    }

    /// Once a second: counts the votes of an election whose time has come.
    pub(super) async fn count_votes(&mut self) {
        let (now, at) = (wall(&*self.deps.clock), self.deps.clock.now());
        if self.elections.retry_at.is_some_and(|retry| at < retry) {
            return;
        }
        self.elections.retry_at = None;
        let due: Vec<u8> = self
            .elections
            .open
            .iter()
            .filter(|(_, (_, election))| election.times().is_count_due(now))
            .map(|(nation, _)| *nation)
            .collect();
        for nation in due {
            if let Err(error) = self.end_election(nation, now).await {
                tracing::error!(nation, %error, "the count of an election was not written; it is tried again");
                self.elections.retry_at = at.checked_add(CLOSE_RETRY);
            }
        }
    }

    async fn end_election(&mut self, nation: u8, now: Timestamp) -> Result<(), DbError> {
        // The rows decide, not what was believed here.
        self.load_elections().await?;
        // When the answer of an earlier try was lost, that election is closed and this is the next one.
        let due = self.elections.open.get(&nation);
        if let Some((id, election)) = due.filter(|(_, e)| e.times().is_count_due(now)) {
            let mut points = BTreeMap::new();
            for candidate in election.candidates() {
                let row = self.deps.ledger.character(candidate.character).await?;
                if let Some(row) =
                    row.filter(|row| nation_of(row.nation).is_some_and(|of| u8::from(of) == nation))
                {
                    points.insert(row.id, row.loyalty);
                }
            }
            let king = election.count(|character| points.get(&character).copied());
            let next = election.times().next(now, &CycleSettings::default());
            let next = next.as_ref().map(stored_times);
            self.deps
                .ledger
                .close_election(*id, king, next.as_ref(), now)
                .await?;
            tracing::info!(
                nation,
                king = king.map(|character| character.0),
                candidates = election.candidates().len(),
                "the king of a nation is elected"
            );
        }
        self.load_elections().await?;
        self.load_kings().await?;
        // The count (this one, or an earlier one whose answer was lost) opened the new reign's treasury (K411 (11)):
        // the new king acts on it from now on, not on the last reign's until the next read. The taxes collected so far
        // belong to the last reign.
        self.write_taxes().await;
        if let Err(error) = self.load_kingdoms().await {
            tracing::warn!(%error, "the new reign was not read; it is read with the next taxes");
        }
        self.ranks_at = None;
        Ok(())
    }

    pub(super) async fn start_election(&mut self, nation: Nation) -> Result<bool, RankingError> {
        let now = wall(&*self.deps.clock);
        let Some(times) = ElectionTimes::starting(now, &CycleSettings::default()) else {
            return Ok(false);
        };
        let number = i32::from(u8::from(nation));
        let started = self
            .deps
            .ledger
            .start_election(number, &stored_times(&times))
            .await?;
        self.load_elections().await?;
        tracing::info!(nation = number, started, "election of a king asked for");
        Ok(started)
    }

    pub(super) async fn answer_king(
        &mut self,
        by: CharacterId,
        ask: KingAsk,
    ) -> Result<KingAnswer, RankingError> {
        let row = self
            .deps
            .ledger
            .character(by)
            .await?
            .ok_or(RankingError::UnknownCharacter(by.0))?;
        let nation = nation_of(row.nation).ok_or(RankingError::Identity(by.0))?;
        match ask {
            KingAsk::Current => self.reigns().await,
            KingAsk::IsKing => Ok(KingAnswer::IsKing(
                self.kings.holder(nation, KingTitleId::KING) == Some(by),
            )),
            KingAsk::Past => Ok(KingAnswer::Past(
                self.deps.ledger.past_kings(PAST_KINGS).await?,
            )),
            KingAsk::Next => {
                let now = wall(&*self.deps.clock);
                let open = self.elections.open.get(&u8::from(nation));
                Ok(KingAnswer::Next(open.map(|(_, election)| {
                    Box::new(ElectionView {
                        times: *election.times(),
                        phase: election.times().phase(now),
                        rules: ElectionRules::default(),
                    })
                })))
            }
            KingAsk::Applicants => self.applicants(nation).await,
            KingAsk::Titles => self.title_views(nation).await,
            KingAsk::Nominate { candidate, note } => {
                self.nominate(&row, nation, candidate, &note).await
            }
            KingAsk::Note { note } => self.write_note(&row, nation, &note).await,
            KingAsk::Vote { candidate } => self.vote(&row, nation, candidate).await,
            KingAsk::GiveTitle { title, name } => self.king_gives(by, title, &name).await,
            KingAsk::TakeTitle { title } => {
                let Some(title) = title_of(title) else {
                    return Ok(refused("There is no such title."));
                };
                let taken = self
                    .take_title(TitleGiver::Character(by), title, nation)
                    .await;
                answered(taken.map(|_| ()), "The title is taken back.")
            }
            KingAsk::Treasury => Ok(self.treasury_view(nation)),
            KingAsk::KingEvents => Ok(self.king_event_views(nation)),
            KingAsk::SetTax { percent } => Ok(self.set_kingdom_tax(by, nation, percent).await?),
            KingAsk::SendGold { name, gold } => {
                Ok(self.send_kingdom_gold(by, nation, &name, gold).await?)
            }
            KingAsk::StartEvent { id, value } => {
                Ok(self.start_king_event(by, nation, id, value).await?)
            }
        }
    }

    async fn king_gives(
        &mut self,
        by: CharacterId,
        title: i32,
        name: &str,
    ) -> Result<KingAnswer, RankingError> {
        let Some(title) = title_of(title) else {
            return Ok(refused("There is no such title."));
        };
        let Some(to) = self.deps.ledger.character_called(name.trim()).await? else {
            return Ok(refused("There is no player of this name."));
        };
        let given = self.give_title(TitleGiver::Character(by), title, to).await;
        answered(given, "The title is given.")
    }

    /// A character for the lists of the window, at most [`SHOWN_FOR`] old. What decides something is read anew.
    async fn shown(&mut self, character: CharacterId) -> Result<Option<CharacterRow>, DbError> {
        let now = self.deps.clock.now();
        self.elections.shown.retain(|_, (until, _)| now < *until);
        if let Some((_, row)) = self.elections.shown.get(&character) {
            return Ok(row.clone());
        }
        let row = self.deps.ledger.character(character).await?;
        if let Some(until) = now.checked_add(SHOWN_FOR) {
            let entry = (until, row.clone());
            self.elections.shown.insert(character, entry);
        }
        Ok(row)
    }

    /// A holder was deleted, which nobody tells this service: the rows say who still holds a title.
    async fn forget_the_gone(&mut self) -> Result<(), DbError> {
        self.load_kings().await?;
        self.ranks_at = None;
        Ok(())
    }

    /// The name of the king of `nation`; one that was deleted reigns no more.
    async fn king_of(&mut self, nation: Nation) -> Result<Option<String>, DbError> {
        let Some(king) = self.kings.holder(nation, KingTitleId::KING) else {
            return Ok(None);
        };
        let row = self.shown(king).await?;
        if row.is_none() {
            self.forget_the_gone().await?;
        }
        Ok(row.map(|row| row.name))
    }

    async fn reigns(&mut self) -> Result<KingAnswer, RankingError> {
        let lunaskar = self.king_of(Nation::Karus).await?;
        let protean = self.king_of(Nation::Elmorad).await?;
        let past = self.deps.ledger.past_kings(PAST_KINGS).await?;
        // The newest of the list reigns, or reigned until an empty throne.
        let before = |nation: Nation, reigning: &Option<String>| {
            past.iter()
                .filter(|king| nation_of(king.nation) == Some(nation))
                .find(|king| Some(&king.name) != reigning.as_ref())
                .map(|king| king.name.clone())
        };
        Ok(KingAnswer::Current(Reigns {
            old_lunaskar: before(Nation::Karus, &lunaskar),
            old_protean: before(Nation::Elmorad, &protean),
            lunaskar,
            protean,
            lunaskar_note: self.king_note(Nation::Karus),
            protean_note: self.king_note(Nation::Elmorad),
        }))
    }

    /// The note of the king of `nation`, if he wrote one: a note of a king who reigns no more is none.
    fn king_note(&self, nation: Nation) -> Option<String> {
        let (writer, note) = self.king_notes.get(&u8::from(nation))?;
        let reigns = self.kings.holder(nation, KingTitleId::KING) == Some(*writer);
        reigns.then(|| note.clone())
    }

    async fn view_of(
        &self,
        row: CharacterRow,
        vote_percent: u8,
        note: Option<String>,
    ) -> CandidateView {
        let clan = self.deps.clans.of(row.id).await.flatten();
        CandidateView {
            character: row.id,
            name: row.name,
            level: row.level,
            class: row.class,
            clan: clan.map_or_else(String::new, |clan| clan.name),
            vote_percent,
            note,
        }
    }

    async fn applicants(&mut self, nation: Nation) -> Result<KingAnswer, RankingError> {
        let Some((_, election)) = self.elections.open.get(&u8::from(nation)) else {
            return Ok(KingAnswer::Applicants(Vec::new()));
        };
        let candidates: Vec<(CharacterId, usize, Option<String>)> = election
            .candidates()
            .iter()
            .map(|candidate| {
                let note = election.note_of(candidate.character);
                (
                    candidate.character,
                    election.votes_of(candidate.character),
                    note.map(|note| note.as_str().to_owned()),
                )
            })
            .collect();
        let all: usize = candidates.iter().map(|(_, votes, _)| votes).sum();
        let mut views = Vec::with_capacity(candidates.len());
        for (candidate, votes, note) in candidates {
            if let Some(row) = self.shown(candidate).await? {
                let percent = votes.saturating_mul(100).checked_div(all);
                let percent = u8::try_from(percent.unwrap_or(0)).unwrap_or(100);
                views.push(self.view_of(row, percent, note).await);
            }
        }
        // The window numbers the lines as they come.
        views.sort_by_key(|view| std::cmp::Reverse(view.vote_percent));
        Ok(KingAnswer::Applicants(views))
    }

    async fn title_views(&mut self, nation: Nation) -> Result<KingAnswer, RankingError> {
        let content = Arc::clone(&self.deps.content);
        let mut views = Vec::with_capacity(KingTitleId::COUNT);
        let mut is_one_gone = false;
        for title in KingTitleId::all() {
            let Some(known) = content.king_titles.title(title) else {
                continue;
            };
            let row = match self.kings.holder(nation, title) {
                Some(holder) => {
                    let row = self.shown(holder).await?;
                    is_one_gone |= row.is_none();
                    row
                }
                None => None,
            };
            let holder = match row {
                Some(row) => {
                    let is_online = self.online.contains_key(&row.id);
                    Some((self.view_of(row, 0, None).await, is_online))
                }
                None => None,
            };
            views.push(TitleView {
                title,
                name: known.name.clone(),
                holder,
            });
        }
        if is_one_gone {
            self.forget_the_gone().await?;
        }
        Ok(KingAnswer::Titles(views))
    }

    async fn person_of(
        &self,
        row: &CharacterRow,
        clan: Option<&RankedClan>,
        now: Timestamp,
    ) -> Result<Option<Person>, DbError> {
        let Some(nation) = nation_of(row.nation) else {
            return Ok(None);
        };
        let elite = i16::from(u8::from(EPremiumType::ElitePremium));
        let has_voting_premium = self
            .deps
            .ledger
            .has_premium_but(row.account, elite, now)
            .await?;
        Ok(Some(Person {
            character: row.id,
            nation,
            clan: clan.map(|clan| clan.clan),
            level: row.level,
            has_voting_premium,
            battle_points: row.loyalty,
            season_points: row.loyalty_monthly,
            // The 72 hours of WP-2.3 (K412 (5), `game.account.nation_changed_at`).
            nation_changed_at: self
                .deps
                .ledger
                .account_nation_changed_at(row.account)
                .await?,
        }))
    }

    /// Whether `row` may not write a line of the chat at `now`.
    async fn is_muted(&self, row: &CharacterRow, now: Timestamp) -> Result<bool, DbError> {
        let rows = self.deps.ledger.punishments(row.account, row.id).await?;
        Ok(Punishments::from_rows(&rows).forbids(Forbidden::Speech, now))
    }

    async fn nominate(
        &mut self,
        by: &CharacterRow,
        nation: Nation,
        candidate: CharacterId,
        note: &str,
    ) -> Result<KingAnswer, RankingError> {
        let now = wall(&*self.deps.clock);
        let note = match CandidateNote::new(note) {
            Ok(note) => note,
            Err(why) => return Ok(refused(note_text(why))),
        };
        // The nomination goes through; the note of a muted leader is not kept (K258 (1)).
        let (note, answer) = if note.is_some() && self.is_muted(by, now).await? {
            (None, NAMED_WITHOUT_NOTE)
        } else {
            (note, NAMED)
        };
        let Some(own) = self.deps.clans.of(by.id).await else {
            return Ok(refused(NOT_ANSWERED));
        };
        let Some(own) = own else {
            return Ok(refused(nomination_text(NominationRefusal::NotLeader)));
        };
        let Some(row) = self.deps.ledger.character(candidate).await? else {
            return Ok(refused(nomination_text(NominationRefusal::OtherClan)));
        };
        let its_clan = own.members.contains(&candidate).then_some(&own);
        let Some(person) = self.person_of(&row, its_clan, now).await? else {
            return Ok(refused(unfit_text(Unfit::Nation)));
        };
        let place = self.clan_places.get(&by.id).copied();
        let clan = NominatingClan {
            clan: own.clan,
            leader: own.leader,
            grade: own.grade,
            place: place.and_then(|place| u32::try_from(place).ok()),
            // A clan that moved names nobody for 72 hours (WP-2.3, K412 (5)).
            nation_changed_at: self.deps.ledger.clan_nation_changed_at(own.clan).await?,
        };
        let Some((id, election)) = self.elections.open.get_mut(&u8::from(nation)) else {
            return Ok(refused(NO_ELECTION));
        };
        let named = match election.check_nomination(by.id, &clan, &person, now) {
            Ok(named) => named,
            Err(why) => return Ok(refused(nomination_text(why))),
        };
        let stored = StoredCandidate {
            character: named.character,
            clan: named.clan,
            nominated_by: named.nominated_by,
            at: named.nominated_at,
            note: note.as_ref().map(|note| note.as_str().to_owned()),
        };
        if !self.deps.ledger.nominate(*id, &stored).await? {
            // The rows know a candidate this service does not.
            self.load_elections().await?;
            return Ok(refused(nomination_text(
                NominationRefusal::ClanHasCandidate,
            )));
        }
        election.add_candidate(named);
        election.set_note(named.character, note);
        tracing::info!(
            character_id = named.character.0,
            by = by.id.0,
            "candidate of an election named"
        );
        Ok(KingAnswer::Done(answer))
    }

    /// The candidate `by` writes its note, or takes it away with an empty one.
    async fn write_note(
        &mut self,
        by: &CharacterRow,
        nation: Nation,
        note: &str,
    ) -> Result<KingAnswer, RankingError> {
        let now = wall(&*self.deps.clock);
        let note = match CandidateNote::new(note) {
            Ok(note) => note,
            Err(why) => return Ok(refused(note_text(why))),
        };
        let is_king = self.kings.holder(nation, KingTitleId::KING) == Some(by.id);
        let is_candidate =
            self.elections
                .open
                .get(&u8::from(nation))
                .is_some_and(|(_, election)| {
                    election
                        .candidates()
                        .iter()
                        .any(|candidate| candidate.character == by.id)
                });
        if is_king && !is_candidate {
            return self.write_king_note(by, nation, note, now).await;
        }
        let Some((_, election)) = self.elections.open.get(&u8::from(nation)) else {
            return Ok(refused(NO_ELECTION));
        };
        if let Err(why) = election.check_note(by.id, now) {
            return Ok(refused(note_text(why)));
        }
        if self.is_muted(by, now).await? {
            return Ok(refused(note_text(NoteRefusal::Muted)));
        }
        let Some((id, election)) = self.elections.open.get_mut(&u8::from(nation)) else {
            return Ok(refused(NO_ELECTION));
        };
        let text = note.as_ref().map(CandidateNote::as_str);
        if !self.deps.ledger.set_note(*id, by.id, text, now).await? {
            // The rows know better: the election ended, or the candidate is gone.
            self.load_elections().await?;
            return Ok(refused(note_text(NoteRefusal::Phase)));
        }
        election.set_note(by.id, note);
        Ok(KingAnswer::Done("Your note is kept."))
    }

    /// The king's own note (K325, K331): the same rules as a candidate's, kept on his row.
    async fn write_king_note(
        &mut self,
        by: &CharacterRow,
        nation: Nation,
        note: Option<CandidateNote>,
        now: Timestamp,
    ) -> Result<KingAnswer, RankingError> {
        if self.is_muted(by, now).await? {
            return Ok(refused(note_text(NoteRefusal::Muted)));
        }
        let text = note.as_ref().map(CandidateNote::as_str);
        let number = i32::from(u8::from(nation));
        if !self
            .deps
            .ledger
            .set_king_note(number, by.id, text, now)
            .await?
        {
            // The rows know better: he reigns no more.
            self.load_kings().await?;
            return Ok(refused(note_text(NoteRefusal::NotCandidate)));
        }
        match note {
            Some(note) => {
                self.king_notes
                    .insert(u8::from(nation), (by.id, note.as_str().to_owned()));
            }
            None => {
                self.king_notes.remove(&u8::from(nation));
            }
        }
        Ok(KingAnswer::Done("Your note is kept."))
    }

    async fn vote(
        &mut self,
        by: &CharacterRow,
        nation: Nation,
        candidate: CharacterId,
    ) -> Result<KingAnswer, RankingError> {
        let now = wall(&*self.deps.clock);
        // The clan of a voter does not matter.
        let Some(person) = self.person_of(by, None, now).await? else {
            return Ok(refused(unfit_text(Unfit::Nation)));
        };
        let Some((id, election)) = self.elections.open.get_mut(&u8::from(nation)) else {
            return Ok(refused(NO_ELECTION));
        };
        if let Err(why) = election.check_vote(by.account, &person, candidate, now) {
            return Ok(refused(vote_text(why)));
        }
        let vote = StoredVote {
            account: by.account,
            voter: by.id,
            candidate,
            at: now,
        };
        if !self.deps.ledger.vote(*id, &vote).await? {
            self.load_elections().await?;
            return Ok(refused(vote_text(VoteRefusal::AlreadyVoted)));
        }
        election.add_vote(by.account, candidate);
        Ok(KingAnswer::Done("Your vote is counted."))
    }

    /// The titles of the players that just entered: whoever changed the nation, class or gender since may have to give
    /// its title up (K299 (4): a title whose condition it no longer meets).
    pub(super) async fn check_titles(&mut self, entered: &[CharacterId]) {
        for character in entered {
            if self.kings.title_of(*character).is_none() {
                continue;
            }
            let row = match self.deps.ledger.character(*character).await {
                Ok(row) => row,
                Err(error) => {
                    tracing::warn!(character_id = character.0, %error, "holder of a title not read");
                    continue;
                }
            };
            let Some(now) = row.as_ref().and_then(candidate_of) else {
                continue;
            };
            let titles = &self.deps.content.king_titles;
            if let Some((nation, title)) = self.kings.no_longer_fits(&now, titles)
                && let Err(error) = self.take_title(TitleGiver::GameMaster, title, nation).await
            {
                tracing::warn!(character_id = character.0, %error, "title not taken from who no longer fits");
            }
        }
    }

    /// The holders for the game states.
    pub(super) fn holders(&self) -> Arc<KingHolders> {
        let list = |nation| {
            let mut numbers = [0; KingTitleId::COUNT];
            for (number, holder) in numbers.iter_mut().zip(self.kings.list(nation)) {
                *number = holder.and_then(|h| i32::try_from(h.0).ok()).unwrap_or(0);
            }
            numbers
        };
        Arc::new(KingHolders {
            lunaskar: list(Nation::Karus),
            protean: list(Nation::Elmorad),
        })
    }
}

fn title_of(number: i32) -> Option<KingTitleId> {
    u8::try_from(number).ok().and_then(KingTitleId::new)
}

/// The answer to a request about a title: a rule that refuses it is a line for the king, a database that fails is not.
fn answered(
    done: Result<(), RankingError>,
    text: &'static str,
) -> Result<KingAnswer, RankingError> {
    match done {
        Ok(()) => Ok(KingAnswer::Done(text)),
        Err(RankingError::Refused(why)) => Ok(KingAnswer::Refused(why.to_string())),
        Err(error) => Err(error),
    }
}

/// What the commands of this module send back.
pub(super) type KingReply = oneshot::Sender<Result<KingAnswer, RankingError>>;
