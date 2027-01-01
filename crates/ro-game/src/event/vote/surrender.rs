//! Giving up (official: Crystal Fortress and Inferno Temple, more than half of the team). The times are
//! not in the client and guessed.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use ro_content::{EventSettingKey, EventSettings};
use ro_util::CharacterId;

use super::{CastRefusal, Tally, Vote, VoteOutcome};
use crate::deadline::lock_until;

/// The times of a surrender vote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurrenderRules {
    /// The first vote so long after the start of the fight.
    pub earliest: Duration,
    /// How long a vote is open.
    pub lasts: Duration,
    /// The next vote of the team so long after a lost one.
    pub again_after: Duration,
}

impl SurrenderRules {
    /// The numbers of `content.mechanic_setting`.
    pub fn of(settings: &EventSettings) -> Self {
        Self {
            earliest: settings.duration(EventSettingKey::EventSurrenderEarliestMs),
            lasts: settings.duration(EventSettingKey::EventSurrenderVoteMs),
            again_after: settings.duration(EventSettingKey::EventSurrenderAgainMs),
        }
    }
}

impl Default for SurrenderRules {
    fn default() -> Self {
        Self::of(&EventSettings::seeded())
    }
}

/// Why no vote starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SurrenderRefusal {
    /// The event has no surrender (`TeamWarConfig::is_surrender_allowed`).
    #[error("this event has no surrender")]
    NotAllowed,
    /// A team has given up: the fight is over.
    #[error("the fight is over")]
    Over,
    /// The fight is too young, or the last vote too near.
    #[error("too early")]
    TooEarly,
    /// The team votes already.
    #[error("a vote is open")]
    Voting,
    /// The other team votes: while one team's vote runs, the other cannot start one (official, F 30904,
    /// 2026-07-17).
    #[error("the other team votes")]
    OtherTeamVoting,
    /// Whoever asks is not in the team.
    #[error("no member of the team")]
    NoMember,
}

/// A vote that ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurrenderEnd {
    /// The team.
    pub team: u8,
    /// It gives up.
    pub is_surrendered: bool,
    /// The voices.
    pub tally: Tally,
}

/// The surrender votes of one room: one vote at a time in the whole room, as the official guide F 30904
/// (2026-07-17) says that while team A's vote runs team B cannot start one.
#[derive(Debug)]
pub struct SurrenderVotes {
    rules: SurrenderRules,
    is_allowed: bool,
    not_before: Instant,
    open: BTreeMap<u8, Vote>,
    blocked_until: BTreeMap<u8, Instant>,
    is_decided: bool,
}

impl SurrenderVotes {
    /// The votes of a fight that began at `started`.
    pub fn new(rules: SurrenderRules, is_allowed: bool, started: Instant) -> Self {
        Self {
            rules,
            is_allowed,
            not_before: lock_until(started, rules.earliest),
            open: BTreeMap::new(),
            blocked_until: BTreeMap::new(),
            is_decided: false,
        }
    }

    /// `by` asks its `team` to give up. `members` are the players who have a place in the team now; they
    /// vote, and the request is `by`'s Yes (official, the window of PN 14.0.0).
    ///
    /// # Errors
    /// [`SurrenderRefusal`].
    pub fn start(
        &mut self,
        team: u8,
        by: CharacterId,
        members: &[CharacterId],
        now: Instant,
    ) -> Result<Tally, SurrenderRefusal> {
        if !self.is_allowed {
            return Err(SurrenderRefusal::NotAllowed);
        }
        if self.is_decided {
            return Err(SurrenderRefusal::Over);
        }
        if !members.contains(&by) {
            return Err(SurrenderRefusal::NoMember);
        }
        if self.open.contains_key(&team) {
            return Err(SurrenderRefusal::Voting);
        }
        if !self.open.is_empty() {
            return Err(SurrenderRefusal::OtherTeamVoting);
        }
        let blocked = self.blocked_until.get(&team).is_some_and(|end| now < *end);
        if now < self.not_before || blocked {
            return Err(SurrenderRefusal::TooEarly);
        }
        let mut vote = Vote::new(members.iter().copied(), lock_until(now, self.rules.lasts));
        // The request is the starter's Yes (official: PN 14.0.0 shows "Current Yes:1" right after the start).
        let tally = vote.cast(by, true, now).unwrap_or_else(|_| vote.tally());
        self.open.insert(team, vote);
        Ok(tally)
    }

    /// A voice of a member of `team`. The outcome comes with the next [`Self::tick`].
    ///
    /// # Errors
    /// [`CastRefusal`].
    pub fn cast(
        &mut self,
        team: u8,
        voter: CharacterId,
        is_yes: bool,
        now: Instant,
    ) -> Result<Tally, CastRefusal> {
        self.open
            .get_mut(&team)
            .ok_or(CastRefusal::NoVote)?
            .cast(voter, is_yes, now)
    }

    /// The seconds until the vote of `team` is over, a part of one counted as one; 0 without a vote.
    pub fn seconds_left(&self, team: u8, now: Instant) -> u64 {
        self.open.get(&team).map_or(0, |vote| {
            let left = vote.ends().saturating_duration_since(now);
            left.as_secs()
                .saturating_add(u64::from(left.subsec_nanos() > 0))
        })
    }

    /// The character gave up its place in the room. A broken connection does not count before its 60
    /// seconds are over (K226 (3)).
    pub fn leave(&mut self, character: CharacterId) {
        for vote in self.open.values_mut() {
            vote.leave(character);
        }
    }

    /// The votes that ended. Once a team gives up, the other team's vote is void: a fight has one loser.
    pub fn tick(&mut self, now: Instant) -> Vec<SurrenderEnd> {
        let mut ended = Vec::new();
        for (team, vote) in &self.open {
            let is_surrendered = match vote.outcome(now) {
                VoteOutcome::Open => continue,
                VoteOutcome::Passed => true,
                VoteOutcome::Failed => false,
            };
            ended.push(SurrenderEnd {
                team: *team,
                is_surrendered,
                tally: vote.tally(),
            });
            if is_surrendered {
                self.is_decided = true;
                break;
            }
        }
        for end in &ended {
            self.open.remove(&end.team);
            self.blocked_until
                .insert(end.team, lock_until(now, self.rules.again_after));
        }
        if self.is_decided {
            self.open.clear();
        }
        ended
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    const A: u8 = 1;
    const B: u8 = 2;

    fn seconds(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    fn team(range: std::ops::RangeInclusive<i64>) -> Vec<CharacterId> {
        range.map(CharacterId).collect()
    }

    /// The votes of a fight whose first five minutes are over now.
    fn votes() -> (SurrenderVotes, Instant) {
        let started = Instant::now();
        (
            SurrenderVotes::new(SurrenderRules::default(), true, started),
            started + seconds(300),
        )
    }

    #[test]
    fn blood_valley_has_no_surrender() {
        let started = Instant::now();
        let mut votes = SurrenderVotes::new(SurrenderRules::default(), false, started);
        assert_eq!(
            votes.start(A, CharacterId(1), &team(1..=8), started + seconds(600)),
            Err(SurrenderRefusal::NotAllowed)
        );
    }

    #[test]
    fn the_first_vote_waits_for_the_fifth_minute() {
        let (mut votes, now) = votes();
        let early = now.checked_sub(seconds(1)).unwrap();
        assert_eq!(
            votes.start(A, CharacterId(1), &team(1..=8), early),
            Err(SurrenderRefusal::TooEarly)
        );
        assert_eq!(
            votes.start(A, CharacterId(9), &team(1..=8), now),
            Err(SurrenderRefusal::NoMember)
        );
        assert_eq!(
            votes.start(A, CharacterId(1), &team(1..=8), now),
            Ok(Tally {
                yes: 1,
                no: 0,
                needed: 5
            })
        );
    }

    /// The player who starts the vote is its first Yes (official: the window of PN 14.0.0, 16 Jul 2026, shows
    /// "Current Yes:1, No:0" right after the start), and cannot vote again.
    #[test]
    fn the_starter_counts_as_yes() {
        let (mut four, now) = votes();
        let tally = four.start(A, CharacterId(1), &team(1..=4), now).unwrap();
        assert_eq!((tally.yes, tally.no, tally.needed), (1, 0, 3));
        assert_eq!(
            four.cast(A, CharacterId(1), false, now),
            Err(CastRefusal::VotedAlready)
        );
        // Alone in its team, the starter decides at once.
        let (mut alone, now) = votes();
        alone.start(B, CharacterId(9), &team(9..=9), now).unwrap();
        let ended = alone.tick(now);
        assert_eq!(ended.len(), 1);
        assert!(ended[0].is_surrendered);
    }

    #[test]
    fn second_vote_is_refused() {
        let (mut votes, now) = votes();
        votes.start(A, CharacterId(1), &team(1..=3), now).unwrap();
        assert_eq!(
            votes.start(A, CharacterId(2), &team(1..=3), now),
            Err(SurrenderRefusal::Voting)
        );
        // The other team has no voice in this one.
        assert_eq!(
            votes.cast(A, CharacterId(11), true, now),
            Err(CastRefusal::NoVoter)
        );
    }

    /// WP-2.5: while team A's vote runs, team B cannot start one (official, F 30904, 2026-07-17); once A's vote
    /// has ended without giving up, B may.
    #[test]
    fn the_other_team_waits_for_the_open_vote() {
        let (mut votes, now) = votes();
        votes.start(A, CharacterId(1), &team(1..=3), now).unwrap();
        assert_eq!(
            votes.start(B, CharacterId(11), &team(11..=13), now),
            Err(SurrenderRefusal::OtherTeamVoting)
        );
        assert_eq!(votes.seconds_left(B, now), 0, "no vote of B was opened");
        let end = now + seconds(30);
        let ended = votes.tick(end);
        assert_eq!(ended.len(), 1);
        assert!(!ended[0].is_surrendered);
        let tally = votes
            .start(B, CharacterId(11), &team(11..=13), end)
            .unwrap();
        assert_eq!((tally.yes, tally.needed), (1, 2));
    }

    #[test]
    fn a_lost_vote_blocks_the_next_one_for_three_minutes() {
        let (mut votes, now) = votes();
        votes.start(A, CharacterId(1), &team(1..=3), now).unwrap();
        assert_eq!(votes.tick(now + seconds(29)), []);
        let end = now + seconds(30);
        assert_eq!(
            votes.tick(end),
            [SurrenderEnd {
                team: A,
                is_surrendered: false,
                tally: Tally {
                    yes: 1,
                    no: 0,
                    needed: 2
                }
            }]
        );
        assert_eq!(votes.tick(end), []);
        assert_eq!(
            votes.start(A, CharacterId(1), &team(1..=3), end + seconds(179)),
            Err(SurrenderRefusal::TooEarly)
        );
        votes
            .start(A, CharacterId(1), &team(1..=3), end + seconds(180))
            .unwrap();
    }

    #[test]
    fn a_leaver_can_decide_the_vote_by_leaving() {
        let (mut votes, now) = votes();
        votes.start(A, CharacterId(1), &team(1..=4), now).unwrap();
        votes.cast(A, CharacterId(2), true, now).unwrap();
        assert_eq!(votes.tick(now), []);
        votes.leave(CharacterId(3));
        let ended = votes.tick(now);
        assert_eq!(ended.len(), 1);
        assert!(ended[0].is_surrendered);
    }

    #[test]
    fn only_one_team_can_give_up() {
        let (mut votes, now) = votes();
        votes.start(A, CharacterId(1), &team(1..=1), now).unwrap();
        assert_eq!(
            votes.start(B, CharacterId(2), &team(2..=2), now),
            Err(SurrenderRefusal::OtherTeamVoting)
        );
        let ended = votes.tick(now);
        assert_eq!(ended.len(), 1);
        assert_eq!((ended[0].team, ended[0].is_surrendered), (A, true));
        assert_eq!(votes.tick(now + seconds(60)), []);
        assert_eq!(
            votes.start(B, CharacterId(2), &team(2..=2), now + seconds(600)),
            Err(SurrenderRefusal::Over)
        );
    }
}
