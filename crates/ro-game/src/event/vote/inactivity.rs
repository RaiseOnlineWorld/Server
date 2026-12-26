//! Removing a player who does nothing (RE 7-33). Both buttons of the client's window send "yes", so a no
//! cannot be told from a yes, and voices alone never remove anybody:
//!
//! - The server starts the vote itself, against a player without any input for a while. No client can.
//! - Any input of the player ends the vote at once and protects it for a few minutes.
//! - At the end the player goes only if more than half of the other members voted for it *and* there was
//!   still no input. No voice is a no; so is a real "no", should a client ever send one.
//!
//! What counts as input is the caller's: movement, attack, skill, item. Chat runs over another service and
//! does not count. A player who cannot act (dead, stunned) must be reported as active by the caller. A
//! player without a connection is no target and no voter: its place follows the 60 seconds of K226 (3).
//!
//! All times are guessed.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use ro_content::{EventSettingKey, EventSettings};
use ro_util::CharacterId;

use super::{CastRefusal, Tally, Vote};
use crate::deadline::lock_until;

/// The times of an inactivity vote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InactivityRules {
    /// A vote starts after so long without input.
    pub silent_for: Duration,
    /// How long it is open.
    pub lasts: Duration,
    /// No new vote against the player for so long.
    pub again_after: Duration,
}

impl InactivityRules {
    /// The numbers of `content.mechanic_setting`.
    pub fn of(settings: &EventSettings) -> Self {
        Self {
            silent_for: settings.duration(EventSettingKey::EventInactiveAfterMs),
            lasts: settings.duration(EventSettingKey::EventInactiveVoteMs),
            again_after: settings.duration(EventSettingKey::EventInactiveAgainMs),
        }
    }
}

impl Default for InactivityRules {
    fn default() -> Self {
        Self::of(&EventSettings::seeded())
    }
}

/// What the room has to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InactivityStep {
    /// Show the question to `voters`.
    Ask {
        /// The silent player.
        target: CharacterId,
        /// Who is asked.
        voters: Vec<CharacterId>,
        /// The voices needed.
        needed: usize,
    },
    /// Remove the player; it gets no reward.
    Remove {
        /// The silent player.
        target: CharacterId,
    },
    /// The vote ended without a majority.
    Stays {
        /// The player.
        target: CharacterId,
    },
}

#[derive(Debug)]
struct Watched {
    team: u8,
    is_connected: bool,
    last_input: Instant,
    protected_until: Option<Instant>,
}

#[derive(Debug)]
struct OpenVote {
    target: CharacterId,
    vote: Vote,
}

/// The players of one room with two teams and the open vote of each team.
#[derive(Debug)]
pub struct InactivityWatch {
    rules: InactivityRules,
    players: BTreeMap<CharacterId, Watched>,
    open: BTreeMap<u8, OpenVote>,
}

impl InactivityWatch {
    /// An empty room.
    pub fn new(rules: InactivityRules) -> Self {
        Self {
            rules,
            players: BTreeMap::new(),
            open: BTreeMap::new(),
        }
    }

    /// The player is in the fight from now on: at its start, and again when its connection is back.
    pub fn enter(&mut self, character: CharacterId, team: u8, now: Instant) {
        let protected_until = self
            .players
            .get(&character)
            .and_then(|player| player.protected_until);
        self.players.insert(
            character,
            Watched {
                team,
                is_connected: true,
                last_input: now,
                protected_until,
            },
        );
    }

    /// The player's connection broke.
    pub fn disconnect(&mut self, character: CharacterId) {
        if let Some(player) = self.players.get_mut(&character) {
            player.is_connected = false;
        }
        self.drop_from_votes(character);
    }

    /// The player gave up its place or was removed.
    pub fn leave(&mut self, character: CharacterId) {
        self.players.remove(&character);
        self.drop_from_votes(character);
    }

    fn drop_from_votes(&mut self, character: CharacterId) {
        self.open.retain(|_, open| open.target != character);
        for open in self.open.values_mut() {
            open.vote.leave(character);
        }
    }

    /// The player did something. `true` = that ended a vote against it.
    pub fn input(&mut self, character: CharacterId, now: Instant) -> bool {
        let Some(player) = self.players.get_mut(&character) else {
            return false;
        };
        player.last_input = now;
        let before = self.open.len();
        self.open.retain(|_, open| open.target != character);
        let has_ended = self.open.len() < before;
        if has_ended {
            player.protected_until = Some(lock_until(now, self.rules.again_after));
        }
        has_ended
    }

    /// The voice of `voter`. `claimed_target` is the player its message names; the vote and the voices it
    /// needs are always the server's own.
    ///
    /// # Errors
    /// [`CastRefusal`].
    pub fn cast(
        &mut self,
        voter: CharacterId,
        claimed_target: CharacterId,
        is_yes: bool,
        now: Instant,
    ) -> Result<Tally, CastRefusal> {
        let team = self.players.get(&voter).ok_or(CastRefusal::NoVoter)?.team;
        let open = self.open.get_mut(&team).ok_or(CastRefusal::NoVote)?;
        if open.target != claimed_target {
            return Err(CastRefusal::OtherTarget);
        }
        open.vote.cast(voter, is_yes, now)
    }

    /// Ends the votes whose time is over, then asks about the longest silent player of each team without a
    /// vote. A player alone in its team is never asked about: nobody could answer.
    pub fn tick(&mut self, now: Instant) -> Vec<InactivityStep> {
        let mut steps = Vec::new();
        let (over, open): (BTreeMap<u8, OpenVote>, BTreeMap<u8, OpenVote>) =
            std::mem::take(&mut self.open)
                .into_iter()
                .partition(|(_, open)| open.vote.is_over(now));
        self.open = open;
        for OpenVote { target, vote } in over.into_values() {
            let tally = vote.tally();
            if tally.yes >= tally.needed {
                self.leave(target);
                steps.push(InactivityStep::Remove { target });
            } else {
                if let Some(player) = self.players.get_mut(&target) {
                    player.protected_until = Some(lock_until(now, self.rules.again_after));
                }
                steps.push(InactivityStep::Stays { target });
            }
        }

        let mut silent: BTreeMap<u8, (Instant, CharacterId)> = BTreeMap::new();
        for (character, player) in &self.players {
            let is_silent =
                now.saturating_duration_since(player.last_input) >= self.rules.silent_for;
            let is_protected = player.protected_until.is_some_and(|until| now < until);
            if !player.is_connected
                || !is_silent
                || is_protected
                || self.open.contains_key(&player.team)
            {
                continue;
            }
            let candidate = (player.last_input, *character);
            silent
                .entry(player.team)
                .and_modify(|longest| *longest = candidate.min(*longest))
                .or_insert(candidate);
        }
        for (team, (_, target)) in silent {
            let voters: Vec<CharacterId> = self
                .players
                .iter()
                .filter(|(character, player)| {
                    **character != target && player.team == team && player.is_connected
                })
                .map(|(character, _)| *character)
                .collect();
            if voters.is_empty() {
                continue;
            }
            let vote = Vote::new(voters.iter().copied(), lock_until(now, self.rules.lasts));
            let needed = vote.tally().needed;
            self.open.insert(team, OpenVote { target, vote });
            steps.push(InactivityStep::Ask {
                target,
                voters,
                needed,
            });
        }
        steps
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    const TEAM: u8 = 1;
    const SILENT: CharacterId = CharacterId(1);

    fn seconds(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    /// A team of four whose player 1 has done nothing for a minute; its vote is open now.
    fn asked() -> (InactivityWatch, Instant) {
        let start = Instant::now();
        let mut watch = InactivityWatch::new(InactivityRules::default());
        for id in 1..=4 {
            watch.enter(CharacterId(id), TEAM, start);
        }
        for id in 2..=4 {
            watch.input(CharacterId(id), start + seconds(50));
        }
        assert_eq!(watch.tick(start + seconds(59)), []);
        let now = start + seconds(60);
        assert_eq!(
            watch.tick(now),
            [InactivityStep::Ask {
                target: SILENT,
                voters: vec![CharacterId(2), CharacterId(3), CharacterId(4)],
                needed: 2
            }]
        );
        (watch, now)
    }

    fn vote(watch: &mut InactivityWatch, voters: impl IntoIterator<Item = i64>, now: Instant) {
        for voter in voters {
            watch.cast(CharacterId(voter), SILENT, true, now).unwrap();
            watch.input(CharacterId(voter), now);
        }
    }

    #[test]
    fn inactive_player_with_votes_is_removed() {
        let (mut watch, now) = asked();
        vote(&mut watch, 2..=4, now);
        // All voices are in, and the player still has its time.
        assert_eq!(watch.tick(now + seconds(29)), []);
        assert_eq!(
            watch.tick(now + seconds(30)),
            [InactivityStep::Remove { target: SILENT }]
        );
        assert_eq!(watch.tick(now + seconds(31)), []);
    }

    #[test]
    fn inactive_player_without_votes_stays() {
        let (mut watch, now) = asked();
        vote(&mut watch, [2], now);
        let end = now + seconds(30);
        assert_eq!(watch.tick(end), [InactivityStep::Stays { target: SILENT }]);
        for id in 2..=4 {
            watch.input(CharacterId(id), end + seconds(170));
        }
        assert_eq!(watch.tick(end + seconds(179)), []);
        assert_eq!(watch.tick(end + seconds(180)).len(), 1);
    }

    #[test]
    fn input_during_the_vote_cancels_it() {
        let (mut watch, now) = asked();
        vote(&mut watch, 2..=3, now);
        assert!(watch.input(SILENT, now + seconds(29)));
        assert!(!watch.input(SILENT, now + seconds(29)));
        assert_eq!(watch.tick(now + seconds(30)), []);
        assert_eq!(
            watch.cast(CharacterId(4), SILENT, true, now + seconds(29)),
            Err(CastRefusal::NoVote)
        );
        // Silent again at once: protected for three minutes after the input.
        for id in 2..=4 {
            watch.input(CharacterId(id), now + seconds(200));
        }
        assert_eq!(watch.tick(now + seconds(208)), []);
        assert_eq!(watch.tick(now + seconds(209)).len(), 1);
    }

    #[test]
    fn votes_alone_never_remove_an_active_player() {
        let start = Instant::now();
        let mut watch = InactivityWatch::new(InactivityRules::default());
        for id in 1..=4 {
            watch.enter(CharacterId(id), TEAM, start);
        }
        let mut steps = 0;
        for second in 0..600 {
            let now = start + seconds(second);
            for id in 1..=4 {
                if second % 50 == 0 {
                    watch.input(CharacterId(id), now);
                }
            }
            assert_eq!(
                watch.cast(CharacterId(2), SILENT, true, now),
                Err(CastRefusal::NoVote)
            );
            steps += watch.tick(now).len();
        }
        assert_eq!(steps, 0);
    }

    #[test]
    fn a_vote_for_another_target_is_refused() {
        let (mut watch, now) = asked();
        assert_eq!(
            watch.cast(CharacterId(2), CharacterId(3), true, now),
            Err(CastRefusal::OtherTarget)
        );
        assert_eq!(
            watch.cast(CharacterId(77), SILENT, true, now),
            Err(CastRefusal::NoVoter)
        );
    }

    #[test]
    fn target_cannot_vote() {
        let (mut watch, now) = asked();
        assert_eq!(
            watch.cast(SILENT, SILENT, false, now),
            Err(CastRefusal::NoVoter)
        );
    }

    #[test]
    fn whoever_left_has_no_voice() {
        let (mut watch, now) = asked();
        vote(&mut watch, 2..=3, now);
        watch.leave(CharacterId(2));
        watch.disconnect(CharacterId(3));
        // One voter is left and did not vote.
        assert_eq!(
            watch.tick(now + seconds(30)),
            [InactivityStep::Stays { target: SILENT }]
        );
    }

    #[test]
    fn a_broken_connection_is_no_inactivity() {
        let (mut watch, now) = asked();
        vote(&mut watch, 2..=4, now);
        watch.disconnect(SILENT);
        assert_eq!(watch.tick(now + seconds(30)), []);
        // Back in time: the minute starts anew.
        let back = now + seconds(40);
        watch.enter(SILENT, TEAM, back);
        for id in 2..=4 {
            watch.input(CharacterId(id), back);
        }
        assert_eq!(watch.tick(back + seconds(59)), []);
        assert_eq!(watch.tick(back + seconds(60)).len(), 1);
    }

    #[test]
    fn a_player_alone_in_its_team_is_never_asked_about() {
        let start = Instant::now();
        let mut watch = InactivityWatch::new(InactivityRules::default());
        watch.enter(SILENT, TEAM, start);
        watch.enter(CharacterId(9), 2, start);
        assert_eq!(watch.tick(start + seconds(600)), []);
    }
}
