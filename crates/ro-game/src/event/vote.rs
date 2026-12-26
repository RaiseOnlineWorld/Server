//! The votes of a team (Phase 7 Task 16): giving up ([`surrender`]) and removing a player who does nothing
//! ([`inactivity`]). Both stand on [`Vote`]. In memory only (K171).
//!
//! One rule for whoever leaves: it is no voter any more, and its voice goes with it. So the number of
//! voices needed falls, and nobody decides about a fight it has left.

use std::collections::BTreeMap;
use std::time::Instant;

use ro_util::CharacterId;

pub mod inactivity;
pub mod surrender;

/// The voices so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tally {
    /// Voices for it.
    pub yes: usize,
    /// Voices against it.
    pub no: usize,
    /// The voices for it that decide: more than half of the voters.
    pub needed: usize,
}

/// Where a vote stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoteOutcome {
    /// Voices are missing.
    Open,
    /// More than half said yes.
    Passed,
    /// The time is over, or the missing voices cannot carry it any more.
    Failed,
}

/// Why a voice does not count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CastRefusal {
    /// No vote runs, or its time is over.
    #[error("no vote is open")]
    NoVote,
    /// The character has no voice in it.
    #[error("no voter")]
    NoVoter,
    /// It has voted; the first voice counts.
    #[error("voted already")]
    VotedAlready,
    /// The message names another player than the server's vote is about.
    #[error("the vote is about another player")]
    OtherTarget,
}

/// One vote.
#[derive(Debug, Clone)]
pub struct Vote {
    voices: BTreeMap<CharacterId, Option<bool>>,
    ends: Instant,
}

impl Vote {
    /// A vote of `voters` that is over at `ends`.
    pub fn new(voters: impl IntoIterator<Item = CharacterId>, ends: Instant) -> Self {
        Self {
            voices: voters.into_iter().map(|voter| (voter, None)).collect(),
            ends,
        }
    }

    /// Takes a voice.
    ///
    /// # Errors
    /// [`CastRefusal`]; the vote is unchanged then.
    pub fn cast(
        &mut self,
        voter: CharacterId,
        is_yes: bool,
        now: Instant,
    ) -> Result<Tally, CastRefusal> {
        if now >= self.ends {
            return Err(CastRefusal::NoVote);
        }
        let voice = self.voices.get_mut(&voter).ok_or(CastRefusal::NoVoter)?;
        if voice.is_some() {
            return Err(CastRefusal::VotedAlready);
        }
        *voice = Some(is_yes);
        Ok(self.tally())
    }

    /// The voter left: it and its voice are gone. `false` = it was no voter.
    pub fn leave(&mut self, voter: CharacterId) -> bool {
        self.voices.remove(&voter).is_some()
    }

    /// The voices so far.
    pub fn tally(&self) -> Tally {
        let count = |voice| self.voices.values().filter(|v| **v == Some(voice)).count();
        Tally {
            yes: count(true),
            no: count(false),
            needed: self.voices.len() / 2 + 1,
        }
    }

    /// When it is over.
    pub fn ends(&self) -> Instant {
        self.ends
    }

    /// Whether the time is over.
    pub fn is_over(&self, now: Instant) -> bool {
        now >= self.ends
    }

    /// Where the vote stands. A majority counts also at the very end.
    pub fn outcome(&self, now: Instant) -> VoteOutcome {
        let tally = self.tally();
        let can_still_vote = self.voices.len().saturating_sub(tally.yes + tally.no);
        if tally.yes >= tally.needed {
            VoteOutcome::Passed
        } else if self.is_over(now) || tally.yes + can_still_vote < tally.needed {
            VoteOutcome::Failed
        } else {
            VoteOutcome::Open
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use std::time::Duration;

    fn vote(voters: i64) -> (Vote, Instant) {
        let now = Instant::now();
        let ends = now + Duration::from_secs(60);
        (Vote::new((1..=voters).map(CharacterId), ends), now)
    }

    #[test]
    fn half_is_not_enough() {
        let (mut vote, now) = vote(8);
        for voter in 1..=4 {
            vote.cast(CharacterId(voter), true, now).unwrap();
        }
        assert_eq!(vote.outcome(now), VoteOutcome::Open);
        let tally = vote.cast(CharacterId(5), true, now).unwrap();
        assert_eq!(
            tally,
            Tally {
                yes: 5,
                no: 0,
                needed: 5
            }
        );
        assert_eq!(vote.outcome(now), VoteOutcome::Passed);
    }

    #[test]
    fn player_votes_once() {
        let (mut vote, now) = vote(3);
        vote.cast(CharacterId(1), false, now).unwrap();
        assert_eq!(
            vote.cast(CharacterId(1), true, now),
            Err(CastRefusal::VotedAlready)
        );
        assert_eq!((vote.tally().yes, vote.tally().no), (0, 1));
        assert_eq!(
            vote.cast(CharacterId(9), true, now),
            Err(CastRefusal::NoVoter)
        );
    }

    #[test]
    fn leaver_lowers_the_threshold() {
        let (mut vote, now) = vote(4);
        for voter in 1..=2 {
            vote.cast(CharacterId(voter), true, now).unwrap();
        }
        assert_eq!(vote.outcome(now), VoteOutcome::Open);
        assert!(vote.leave(CharacterId(4)));
        assert_eq!(vote.tally().needed, 2);
        assert_eq!(vote.outcome(now), VoteOutcome::Passed);
    }

    #[test]
    fn the_voice_of_a_leaver_does_not_count() {
        let (mut vote, now) = vote(5);
        for voter in 1..=2 {
            vote.cast(CharacterId(voter), true, now).unwrap();
        }
        vote.leave(CharacterId(1));
        assert!(!vote.leave(CharacterId(1)));
        assert_eq!(
            vote.tally(),
            Tally {
                yes: 1,
                no: 0,
                needed: 3
            }
        );
        // It cannot vote again from outside.
        assert_eq!(
            vote.cast(CharacterId(1), true, now),
            Err(CastRefusal::NoVoter)
        );
    }

    #[test]
    fn a_vote_everybody_left_fails() {
        let (mut vote, now) = vote(1);
        vote.leave(CharacterId(1));
        assert_eq!(vote.outcome(now), VoteOutcome::Failed);
    }

    #[test]
    fn a_vote_that_cannot_be_won_ends_early() {
        let (mut vote, now) = vote(4);
        vote.cast(CharacterId(1), false, now).unwrap();
        assert_eq!(vote.outcome(now), VoteOutcome::Open);
        // Two voices are left and three are needed.
        vote.cast(CharacterId(2), false, now).unwrap();
        assert_eq!(vote.outcome(now), VoteOutcome::Failed);
    }

    #[test]
    fn the_time_ends_the_vote() {
        let (mut vote, now) = vote(3);
        vote.cast(CharacterId(1), true, now).unwrap();
        let end = now + Duration::from_secs(60);
        assert_eq!(
            vote.cast(CharacterId(2), true, end),
            Err(CastRefusal::NoVote)
        );
        assert_eq!(vote.outcome(end), VoteOutcome::Failed);
    }
}
