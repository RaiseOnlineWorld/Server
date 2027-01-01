//! The election of a nation's king (Phase 7 Task 36), as a state machine without the database and the
//! kingdom window.
//!
//! **The cycle** ([`ElectionTimes`]): one day of nomination, one day of voting, a short count, and a month from
//! one king to the next: the candidates on the 13th, the votes on the 14th, the new king on the 15th (K279; the
//! official forum post F 19669 of 15 Sep 2024; PN 7.0.0 of 2023 had 15 days). The old king reigns until the count is
//! done, so an open
//! election is in [`ElectionPhase::Reign`] until its nomination begins. The phase comes from the stored
//! times and the clock alone: a restart changes nothing, and a count that fell into a stop is made at
//! the boot.
//!
//! **What decides is the database.** [`Election::check_nomination`] and [`Election::check_vote`] judge a
//! request; the insert of the row decides, by its keys (one candidate a clan, one vote an account), and
//! only then the row is added here. The count reads the rows again after the voting has ended, so a vote
//! under way at the last second is counted or refused, never lost. It is stored once, on the condition that
//! the election is still open.
//!
//! **The king's money and bonuses** are the kingdom's ([`super::kingdom`], WP-2.2: the tax of 0 to 3 %, the treasury
//! of 2,000,000,000 at the start of every reign, the events of at most 3 hours); the prices of the events are not
//! known (RE-2.4). [`KING_SIGILS`] is the one gift of the election itself.
//!
//! **Who may stand and vote** ([`ElectionRules::default`], WP-2.3): a clan of grade 5 names its candidate (official
//! king guide F 18550); 72 hours after a nation change nobody votes or stands and the clan names nobody (F 19669
//! note 3, from 2025-10-14; the times of a change are not stored yet, see the notes of p11-fw2); the voters of K279
//! (2) (K411 (10)). A king who changes the nation loses the throne at the next entry (`check_titles`, K299 (4)).
//!
//! **A candidate's note** (K258 (1)): the leader writes it with the nomination, the candidate changes it until the
//! count. It is kept with the candidate's row, at most [`LONGEST_NOTE_CHARS`] characters; a muted player writes
//! none (the service asks the punishments).

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::num::NonZeroU8;

use jiff::civil::Date;
use jiff::tz::Offset;
use jiff::{SignedDuration, Timestamp};
use ro_content::Nation;
use ro_util::{AccountId, CharacterId, ItemId};

use crate::server_zone::ServerZone;

/// What a king receives once a reign: 10 Sigils of Monster Summon (official, PN 12.0.0). Not paid yet:
/// the use of the item is not built (G-P3-136).
pub const KING_SIGILS: (ItemId, u32) = (ItemId(800_028_000), 10);

/// The day of the month on which the nominations of an election begin (K279, F 19669).
pub const NOMINATION_DAY: NonZeroU8 = NonZeroU8::MIN.saturating_add(12);
/// The latest day every month has.
const LAST_DAY_OF_EVERY_MONTH: u8 = 28;
/// How many months an election may lie ahead: a server that was down longer opens none (ours).
const MOST_MONTHS_AHEAD: usize = 1_200;

/// The lengths and the day of a cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CycleSettings {
    /// For nominations.
    pub nomination: SignedDuration,
    /// For votes.
    pub voting: SignedDuration,
    /// For the count (guessed).
    pub counting: SignedDuration,
    /// The nominations of the next election begin on this day of a month, at the hour the current one began, in
    /// the server's time; `None` = no next election.
    pub nomination_day: Option<NonZeroU8>,
}

impl Default for CycleSettings {
    fn default() -> Self {
        Self {
            nomination: SignedDuration::from_hours(24),
            voting: SignedDuration::from_hours(24),
            counting: SignedDuration::from_mins(10),
            nomination_day: Some(NOMINATION_DAY),
        }
    }
}

/// The offset of the server's own time (UTC+3, the official zone; `ServerZone::default`), in which the days of the
/// cycle are counted.
fn server_offset() -> Offset {
    let seconds = ServerZone::default().wire_s(0);
    i32::try_from(seconds)
        .ok()
        .and_then(|seconds| Offset::from_seconds(seconds).ok())
        .unwrap_or(Offset::UTC)
}

/// The first `day` of a month after `after`, at the time of day of `time_of`, in the server's time.
fn next_day_of_month(after: Timestamp, time_of: Timestamp, day: NonZeroU8) -> Option<Timestamp> {
    if day.get() > LAST_DAY_OF_EVERY_MONTH {
        return None;
    }
    let offset = server_offset();
    let time = offset.to_datetime(time_of).time();
    let from = offset.to_datetime(after).date();
    let (mut year, mut month) = (from.year(), from.month());
    let day = i8::try_from(day.get()).ok()?;
    for _ in 0..MOST_MONTHS_AHEAD {
        let candidate = offset
            .to_timestamp(Date::new(year, month, day).ok()?.to_datetime(time))
            .ok()?;
        if candidate > after {
            return Some(candidate);
        }
        (year, month) = if month == 12 {
            (year.checked_add(1)?, 1)
        } else {
            (year, month + 1)
        };
    }
    None
}

/// Where an open election is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElectionPhase {
    /// The last king reigns; the nomination has not begun.
    Reign,
    /// Clans name their candidates.
    Nomination,
    /// Votes are taken.
    Voting,
    /// Votes are counted; the last king still reigns.
    Counting,
}

/// The times of one election (`game.king_election`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ElectionTimes {
    /// The nomination begins.
    pub nomination_starts_at: Timestamp,
    /// The voting begins.
    pub voting_starts_at: Timestamp,
    /// The count begins.
    pub counting_starts_at: Timestamp,
    /// The new king reigns; from here on the count may be stored.
    pub reign_starts_at: Timestamp,
    /// The next king reigns.
    pub reign_ends_at: Timestamp,
}

impl ElectionTimes {
    /// The election whose nomination begins at `start`; `None` when a time leaves the calendar.
    pub fn starting(start: Timestamp, settings: &CycleSettings) -> Option<Self> {
        let voting = start.checked_add(settings.nomination).ok()?;
        let counting = voting.checked_add(settings.voting).ok()?;
        let reign = counting.checked_add(settings.counting).ok()?;
        Some(Self {
            nomination_starts_at: start,
            voting_starts_at: voting,
            counting_starts_at: counting,
            reign_starts_at: reign,
            reign_ends_at: match settings.nomination_day {
                Some(day) => Self::reign_of(next_day_of_month(reign, start, day)?, settings)?,
                None => reign,
            },
        })
    }

    /// When the king of an election whose nomination begins at `start` reigns.
    fn reign_of(start: Timestamp, settings: &CycleSettings) -> Option<Timestamp> {
        start
            .checked_add(settings.nomination)
            .ok()?
            .checked_add(settings.voting)
            .ok()?
            .checked_add(settings.counting)
            .ok()
    }

    /// The election after this one: its nomination on the next [`CycleSettings::nomination_day`] after this
    /// king's reign began. Elections whose nomination would be over at `now` (the server was down for weeks)
    /// are left out, so the next election always takes candidates. `None` without a day.
    pub fn next(&self, now: Timestamp, settings: &CycleSettings) -> Option<Self> {
        let day = settings.nomination_day?;
        let mut after = self.reign_starts_at;
        for _ in 0..MOST_MONTHS_AHEAD {
            let nomination = next_day_of_month(after, self.nomination_starts_at, day)?;
            let times = Self::starting(nomination, settings)?;
            if times.voting_starts_at > now {
                return Some(times);
            }
            after = nomination;
        }
        None
    }

    /// The phase at `now`.
    pub fn phase(&self, now: Timestamp) -> ElectionPhase {
        if now < self.nomination_starts_at {
            ElectionPhase::Reign
        } else if now < self.voting_starts_at {
            ElectionPhase::Nomination
        } else if now < self.counting_starts_at {
            ElectionPhase::Voting
        } else {
            ElectionPhase::Counting
        }
    }

    /// Whether the count is to be stored at `now`.
    pub fn is_count_due(&self, now: Timestamp) -> bool {
        now >= self.reign_starts_at
    }
}

/// What a player must have to stand or to vote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PersonRules {
    /// The lowest level.
    pub minimum_level: i32,
    /// A premium that carries the vote (every kind but Elite, official shop text).
    pub needs_premium: bool,
    /// The least battle points.
    pub minimum_battle_points: i64,
    /// The least season points.
    pub minimum_season_points: i64,
}

impl Default for PersonRules {
    /// The voter's conditions: level 80 (official, PN 9.3.1) and the premium; no points.
    fn default() -> Self {
        Self {
            minimum_level: 80,
            needs_premium: true,
            minimum_battle_points: 0,
            minimum_season_points: 0,
        }
    }
}

/// The grade a clan needs to name a candidate: 5 (official king guide F 18550, 2023-09-26; WP-2.3).
pub const NOMINATING_CLAN_GRADE: u8 = 5;

/// How long after a nation (race) change a player may neither vote nor stand, and a clan name no candidate: 72 hours
/// (official, F 19669 note 3, from 2025-10-14; WP-2.3).
pub const AFTER_NATION_CHANGE: SignedDuration = SignedDuration::from_hours(72);

/// The conditions of an election.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ElectionRules {
    /// A candidate's (guessed: those of a voter).
    pub candidate: PersonRules,
    /// A voter's.
    pub voter: PersonRules,
    /// Only the first clans of the ranking may name a candidate; `None` = every clan (guessed).
    pub ranked_clans: Option<u32>,
    /// The least grade of the clan.
    pub minimum_clan_grade: u8,
    /// How long after a nation change nobody votes or stands, and the clan names nobody.
    pub after_nation_change: SignedDuration,
}

impl Default for ElectionRules {
    /// The official conditions: grade 5 for the nominating clan and 72 hours after a nation change (WP-2.3); the
    /// voter's of [`PersonRules::default`] (K279 (2), K411 (10)); every clan of the ranking.
    fn default() -> Self {
        Self {
            candidate: PersonRules::default(),
            voter: PersonRules::default(),
            ranked_clans: None,
            minimum_clan_grade: NOMINATING_CLAN_GRADE,
            after_nation_change: AFTER_NATION_CHANGE,
        }
    }
}

/// Whether a nation change at `changed_at` still keeps its player or clan out at `now`.
fn is_too_soon(changed_at: Option<Timestamp>, wait: SignedDuration, now: Timestamp) -> bool {
    changed_at
        .and_then(|at| at.checked_add(wait).ok())
        .is_some_and(|until| now < until)
}

/// A player as the conditions see them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Person {
    /// The character.
    pub character: CharacterId,
    /// The nation.
    pub nation: Nation,
    /// The clan.
    pub clan: Option<i32>,
    /// The level.
    pub level: i32,
    /// Whether a premium that carries the vote is active.
    pub has_voting_premium: bool,
    /// Battle points.
    pub battle_points: i64,
    /// Season points.
    pub season_points: i64,
    /// When the nation of its account last changed; `None` = never, or not known.
    pub nation_changed_at: Option<Timestamp>,
}

/// The clan that names a candidate, and who asks for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NominatingClan {
    /// The clan.
    pub clan: i32,
    /// Its leader.
    pub leader: CharacterId,
    /// Its grade.
    pub grade: u8,
    /// Its place in the clan ranking of its nation, 1 = first.
    pub place: Option<u32>,
    /// When the clan last moved to the other nation; `None` = never, or not known.
    pub nation_changed_at: Option<Timestamp>,
}

/// Why a person may not stand or vote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unfit {
    /// Of the other nation.
    Nation,
    /// The level is too low.
    Level,
    /// No premium that carries the vote.
    Premium,
    /// Too few battle points.
    BattlePoints,
    /// Too few season points.
    SeasonPoints,
    /// The nation of its account changed less than 72 hours ago (official, F 19669).
    NationChanged,
}

impl PersonRules {
    fn check(&self, person: &Person, nation: Nation) -> Result<(), Unfit> {
        if person.nation != nation {
            Err(Unfit::Nation)
        } else if person.level < self.minimum_level {
            Err(Unfit::Level)
        } else if self.needs_premium && !person.has_voting_premium {
            Err(Unfit::Premium)
        } else if person.battle_points < self.minimum_battle_points {
            Err(Unfit::BattlePoints)
        } else if person.season_points < self.minimum_season_points {
            Err(Unfit::SeasonPoints)
        } else {
            Ok(())
        }
    }
}

/// Why a nomination is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NominationRefusal {
    /// It is not the time of the nominations.
    Phase,
    /// Only the leader of the clan names a candidate.
    NotLeader,
    /// The clan is not among the first of the ranking.
    ClanPlace,
    /// The grade of the clan is too low.
    ClanGrade,
    /// The clan moved to the other nation less than 72 hours ago (official, F 19669).
    ClanNationChanged,
    /// The candidate is not in the clan.
    OtherClan,
    /// The candidate does not meet the conditions.
    Candidate(Unfit),
    /// The clan has its candidate.
    ClanHasCandidate,
}

/// Why a vote is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoteRefusal {
    /// It is not the time of the votes.
    Phase,
    /// The voter does not meet the conditions.
    Voter(Unfit),
    /// Nobody of that number stands in this nation.
    NoCandidate,
    /// The account has voted.
    AlreadyVoted,
}

/// The longest note of a candidate, in characters: that of a chat line (`guessed`: the client's window shows no
/// limit).
pub const LONGEST_NOTE_CHARS: usize = 255;

/// Why a note is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteRefusal {
    /// It is not the time: before the nominations or from the count on (`guessed`).
    Phase,
    /// Only the candidate writes its note.
    NotCandidate,
    /// More than [`LONGEST_NOTE_CHARS`] characters.
    TooLong,
    /// A control character.
    Text,
    /// The writer is muted.
    Muted,
}

/// The note of a candidate (`game.king_candidate.note`): trimmed, not empty, at most [`LONGEST_NOTE_CHARS`]
/// characters, no control character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateNote(String);

impl CandidateNote {
    /// The note of `text`; `None` = there is nothing in it.
    ///
    /// # Errors
    /// [`NoteRefusal::TooLong`], [`NoteRefusal::Text`].
    pub fn new(text: &str) -> Result<Option<Self>, NoteRefusal> {
        let text = text.trim();
        if text.chars().any(char::is_control) {
            return Err(NoteRefusal::Text);
        }
        if text.chars().count() > LONGEST_NOTE_CHARS {
            return Err(NoteRefusal::TooLong);
        }
        Ok((!text.is_empty()).then(|| Self(text.to_owned())))
    }

    /// The text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A candidate (`game.king_candidate`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Candidate {
    /// The candidate.
    pub character: CharacterId,
    /// The clan that stands behind them.
    pub clan: i32,
    /// Its leader, who named them.
    pub nominated_by: CharacterId,
    /// When.
    pub nominated_at: Timestamp,
}

/// An open election of one nation.
#[derive(Debug, Clone)]
pub struct Election {
    nation: Nation,
    times: ElectionTimes,
    rules: ElectionRules,
    candidates: Vec<Candidate>,
    /// The notes of the candidates that wrote one.
    notes: BTreeMap<CharacterId, CandidateNote>,
    votes: BTreeMap<AccountId, CharacterId>,
}

impl Election {
    /// An election with the rows the database holds; a new one has none.
    pub fn new(
        nation: Nation,
        times: ElectionTimes,
        rules: ElectionRules,
        candidates: Vec<Candidate>,
        votes: impl IntoIterator<Item = (AccountId, CharacterId)>,
    ) -> Self {
        Self {
            nation,
            times,
            rules,
            candidates,
            notes: BTreeMap::new(),
            votes: votes.into_iter().collect(),
        }
    }

    /// The stored notes of its candidates; one of somebody else is not kept.
    #[must_use]
    pub fn with_notes(
        mut self,
        notes: impl IntoIterator<Item = (CharacterId, CandidateNote)>,
    ) -> Self {
        for (character, note) in notes {
            self.set_note(character, Some(note));
        }
        self
    }

    /// Its times.
    pub const fn times(&self) -> &ElectionTimes {
        &self.times
    }

    /// Its candidates, in the order of their nomination.
    pub fn candidates(&self) -> &[Candidate] {
        &self.candidates
    }

    /// Judges the nomination of `person` by `by`, whose clan is `clan`.
    ///
    /// # Errors
    /// The first condition that is not met.
    pub fn check_nomination(
        &self,
        by: CharacterId,
        clan: &NominatingClan,
        person: &Person,
        now: Timestamp,
    ) -> Result<Candidate, NominationRefusal> {
        if self.times.phase(now) != ElectionPhase::Nomination {
            return Err(NominationRefusal::Phase);
        }
        if by != clan.leader {
            return Err(NominationRefusal::NotLeader);
        }
        if let Some(first) = self.rules.ranked_clans
            && clan.place.is_none_or(|place| place > first)
        {
            return Err(NominationRefusal::ClanPlace);
        }
        if clan.grade < self.rules.minimum_clan_grade {
            return Err(NominationRefusal::ClanGrade);
        }
        if is_too_soon(clan.nation_changed_at, self.rules.after_nation_change, now) {
            return Err(NominationRefusal::ClanNationChanged);
        }
        if person.clan != Some(clan.clan) {
            return Err(NominationRefusal::OtherClan);
        }
        self.rules
            .candidate
            .check(person, self.nation)
            .map_err(NominationRefusal::Candidate)?;
        if is_too_soon(
            person.nation_changed_at,
            self.rules.after_nation_change,
            now,
        ) {
            return Err(NominationRefusal::Candidate(Unfit::NationChanged));
        }
        // Somebody who changed the clan after a nomination may be named by the old one already.
        if self
            .candidates
            .iter()
            .any(|c| c.clan == clan.clan || c.character == person.character)
        {
            return Err(NominationRefusal::ClanHasCandidate);
        }
        Ok(Candidate {
            character: person.character,
            clan: clan.clan,
            nominated_by: by,
            nominated_at: now,
        })
    }

    /// The row of a candidate is committed.
    pub fn add_candidate(&mut self, candidate: Candidate) {
        if !self
            .candidates
            .iter()
            .any(|c| c.character == candidate.character)
        {
            self.candidates.push(candidate);
        }
    }

    /// The note of `candidate`.
    pub fn note_of(&self, candidate: CharacterId) -> Option<&CandidateNote> {
        self.notes.get(&candidate)
    }

    /// Judges whether `by` may write its note now: a candidate, from the nominations until the count.
    ///
    /// # Errors
    /// [`NoteRefusal::Phase`], [`NoteRefusal::NotCandidate`].
    pub fn check_note(&self, by: CharacterId, now: Timestamp) -> Result<(), NoteRefusal> {
        if !matches!(
            self.times.phase(now),
            ElectionPhase::Nomination | ElectionPhase::Voting
        ) {
            return Err(NoteRefusal::Phase);
        }
        if !self.candidates.iter().any(|c| c.character == by) {
            return Err(NoteRefusal::NotCandidate);
        }
        Ok(())
    }

    /// The row of a note is committed; `None` takes it away. Only a candidate has one.
    pub fn set_note(&mut self, candidate: CharacterId, note: Option<CandidateNote>) {
        match note {
            Some(note) if self.candidates.iter().any(|c| c.character == candidate) => {
                self.notes.insert(candidate, note);
            }
            _ => {
                self.notes.remove(&candidate);
            }
        }
    }

    /// Judges a vote of `person`, who plays on `account`, for `candidate`.
    ///
    /// # Errors
    /// The first condition that is not met.
    pub fn check_vote(
        &self,
        account: AccountId,
        person: &Person,
        candidate: CharacterId,
        now: Timestamp,
    ) -> Result<(), VoteRefusal> {
        if self.times.phase(now) != ElectionPhase::Voting {
            return Err(VoteRefusal::Phase);
        }
        self.rules
            .voter
            .check(person, self.nation)
            .map_err(VoteRefusal::Voter)?;
        if is_too_soon(
            person.nation_changed_at,
            self.rules.after_nation_change,
            now,
        ) {
            return Err(VoteRefusal::Voter(Unfit::NationChanged));
        }
        if !self.candidates.iter().any(|c| c.character == candidate) {
            return Err(VoteRefusal::NoCandidate);
        }
        if self.votes.contains_key(&account) {
            return Err(VoteRefusal::AlreadyVoted);
        }
        Ok(())
    }

    /// The row of a vote is committed. The first vote of an account stays.
    pub fn add_vote(&mut self, account: AccountId, candidate: CharacterId) {
        self.votes.entry(account).or_insert(candidate);
    }

    /// The votes for `candidate`.
    pub fn votes_of(&self, candidate: CharacterId) -> usize {
        self.votes.values().filter(|c| **c == candidate).count()
    }

    /// The elected king; `None` = the throne stays empty until the next election (nobody stood, or nobody
    /// voted for one who can still reign). `battle_points` gives the points of a candidate who still exists
    /// and still belongs to the nation, `None` for every other: they cannot win.
    ///
    /// Equal votes: more battle points win, then the earlier nomination, then the lower character number
    /// (guessed).
    pub fn count(&self, battle_points: impl Fn(CharacterId) -> Option<i64>) -> Option<CharacterId> {
        self.candidates
            .iter()
            .filter_map(|c| {
                let votes = self.votes_of(c.character);
                let points = battle_points(c.character)?;
                (votes > 0).then_some((
                    votes,
                    points,
                    Reverse(c.nominated_at),
                    Reverse(c.character),
                ))
            })
            .max()
            .map(|(_, _, _, Reverse(character))| character)
    }
}

#[cfg(test)]
mod tests;
