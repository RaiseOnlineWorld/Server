//! The queue of an event with two teams, and the teams made of it (Phase 7 Task 14).
//!
//! The rule is the server's own (guessed); the client's structures fit it (RE 7-10: a pool per nation or
//! mixed, four classes in each). One queue belongs to one occurrence.
//!
//! - A party is one [`Entry`] and is never split.
//! - Two teams differ by one player at most. A larger difference, up to one whole party, is made only of
//!   entries that all said yes to it (`accept_unbalanced_party`).
//! - An event that separates levels (official, PN 3.1.2; K255 (2)) makes the rooms of its highest group first: from
//!   the entries of the group alone while they fill rooms, and what is left of it gets the free places of its last room
//!   filled from the next lower group, whoever of that came first. No place of the own group goes to a lower one.
//!   A party belongs to the group of its highest member, so that nobody brings a strong friend to weaker players
//!   (`guessed`).
//! - As many players as possible play; among equal choices whoever came first plays. An event that admits by the
//!   season battle-point ranking (official, PN 3.3.1 and the guide F 12820 for Crystal Fortress War) lets the higher
//!   ranked play first instead; a party stands at the rank of its best member (`guessed`, like its level group), and of
//!   equal rank whoever came first plays.
//! - An event that keeps parties apart (Blood Valley, official guide F 13020) matches parties with parties and players
//!   alone with players alone: each makes its own rooms.
//! - Then entries of equal size are exchanged as long as that evens out the classes, and after them the
//!   gear scores.
//! - An event whose parties the server makes by level (official for Inferno Temple, F 18698: "by level, not by gear
//!   score") lets the highest levels play first, among equal levels whoever came first, and evens out the levels in
//!   place of the gear scores. A party belongs to the level of its highest member (`guessed`, as for the groups).
//! - The rooms of an event where everybody fights everybody are filled evenly ([`free_rooms`]); the Mount Race and
//!   Deathmatch deal their players at random ([`free_rooms_at_random`], official).

use std::cmp::Reverse;
use std::collections::BTreeSet;

use rand::RngExt;
use ro_content::{CharacterClass, Nation};
use ro_util::CharacterId;

const CLASSES: usize = 4;

/// A registered player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Member {
    /// The character.
    pub character: CharacterId,
    /// Its class.
    pub class: CharacterClass,
    /// Its nation.
    pub nation: Nation,
    /// Its gear score.
    pub gear_score: u32,
    /// Its level group, 1 = the lowest; 0 where levels do not count.
    pub group: u8,
    /// Its battle points of the season (`loyalty_monthly`): its rank where the event admits by the ranking.
    pub season_points: i64,
    /// Its level.
    pub level: u8,
}

/// A player alone or a party.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The players.
    pub members: Vec<Member>,
    /// They play in uneven teams too.
    pub accept_unbalanced: bool,
}

impl Entry {
    /// The level group: that of the highest member.
    fn group(&self) -> u8 {
        self.members.iter().map(|m| m.group).max().unwrap_or(0)
    }

    /// The rank in the season ranking: the battle points of the best member (`guessed` for a party).
    fn standing(&self) -> i64 {
        self.members
            .iter()
            .map(|m| m.season_points)
            .max()
            .unwrap_or(i64::MIN)
    }

    /// Whether it is a party, not a player alone.
    fn is_party(&self) -> bool {
        self.members.len() > 1
    }

    /// The level: that of the highest member.
    fn level(&self) -> u8 {
        self.members.iter().map(|m| m.level).max().unwrap_or(0)
    }
}

/// Which entries a match is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pool {
    /// Every entry.
    All,
    /// Parties only.
    Parties,
    /// Players alone only.
    Alone,
}

impl Pool {
    fn takes(self, entry: &Entry) -> bool {
        match self {
            Self::All => true,
            Self::Parties => entry.is_party(),
            Self::Alone => !entry.is_party(),
        }
    }
}

/// How an event makes its teams.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchRules {
    /// The most players of a team.
    pub team_size: usize,
    /// The fewest players of a team.
    pub minimum_team_size: usize,
    /// Nation against nation; else both nations mix.
    pub by_nation: bool,
    /// A party plays complete or not at all (an event with a rule for the party).
    pub whole_party_only: bool,
    /// The higher season battle-point ranking plays first (PN 3.3.1); else whoever came first.
    pub by_ranking: bool,
    /// Parties fight parties and players alone fight players alone, each in rooms of their own (F 13020).
    pub parties_apart: bool,
    /// The server makes the parties by level: the highest levels play first and the teams are evened out by level.
    pub by_level: bool,
}

/// Two teams for one room.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    /// Team A; the nation Karus where nations fight.
    pub team_a: Vec<CharacterId>,
    /// Team B.
    pub team_b: Vec<CharacterId>,
}

/// Why an entry is not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum JoinRefusal {
    /// Nobody is in it.
    #[error("no players")]
    Empty,
    /// More players than a team holds.
    #[error("the party is larger than a team")]
    TooLarge,
    /// The character is registered already, alone or with a party, or stands in the entry twice.
    #[error("character {} is registered already", .0.0)]
    Registered(CharacterId),
    /// Both nations in one party, or a character without one, where nations fight.
    #[error("the party has no single nation")]
    MixedNations,
}

/// What a leave changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Left {
    /// Party members that stay registered.
    pub staying: Vec<CharacterId>,
    /// Party members that lose their place with the one that left.
    pub removed: Vec<CharacterId>,
}

/// The registered players of one occurrence, in the order they came.
#[derive(Debug)]
pub struct Queue {
    rules: MatchRules,
    entries: Vec<Entry>,
}

impl Queue {
    /// An empty queue.
    pub fn new(rules: MatchRules) -> Self {
        Self {
            rules,
            entries: Vec::new(),
        }
    }

    /// Takes an entry.
    ///
    /// A player who is registered alone and comes again with a party is named in the refusal: nothing is
    /// replaced behind anybody's back, the player leaves first.
    ///
    /// # Errors
    /// [`JoinRefusal`]; the queue is unchanged then.
    pub fn join(&mut self, entry: Entry) -> Result<(), JoinRefusal> {
        let Some(first) = entry.members.first() else {
            return Err(JoinRefusal::Empty);
        };
        if entry.members.len() > self.rules.team_size {
            return Err(JoinRefusal::TooLarge);
        }
        for (index, member) in entry.members.iter().enumerate() {
            let is_twice = entry
                .members
                .iter()
                .take(index)
                .any(|other| other.character == member.character);
            if is_twice || self.holds(member.character) {
                return Err(JoinRefusal::Registered(member.character));
            }
        }
        if self.rules.by_nation
            && (!matches!(first.nation, Nation::Karus | Nation::Elmorad)
                || entry.members.iter().any(|m| m.nation != first.nation))
        {
            return Err(JoinRefusal::MixedNations);
        }
        self.entries.push(entry);
        Ok(())
    }

    /// Takes a character out: it left, logged out, changed the channel or its party. `None` = it was not
    /// registered.
    pub fn leave(&mut self, character: CharacterId) -> Option<Left> {
        let index = self
            .entries
            .iter()
            .position(|entry| entry.members.iter().any(|m| m.character == character))?;
        let entry = self.entries.get_mut(index)?;
        entry.members.retain(|m| m.character != character);
        let others: Vec<CharacterId> = entry.members.iter().map(|m| m.character).collect();
        if others.is_empty() || self.rules.whole_party_only {
            self.entries.remove(index);
            return Some(Left {
                staying: Vec::new(),
                removed: others,
            });
        }
        Some(Left {
            staying: others,
            removed: Vec::new(),
        })
    }

    /// The level group of a registered character is `group` now: it may have changed since it registered.
    pub fn set_group(&mut self, character: CharacterId, group: u8) {
        let mut members = self.entries.iter_mut().flat_map(|entry| &mut entry.members);
        if let Some(member) = members.find(|m| m.character == character) {
            member.group = group;
        }
    }

    /// The season battle points of a registered character are `points` now: they decide its rank at the start.
    pub fn set_season_points(&mut self, character: CharacterId, points: i64) {
        let mut members = self.entries.iter_mut().flat_map(|entry| &mut entry.members);
        if let Some(member) = members.find(|m| m.character == character) {
            member.season_points = points;
        }
    }

    /// Whether the character is registered here.
    pub fn holds(&self, character: CharacterId) -> bool {
        self.entries
            .iter()
            .flat_map(|entry| &entry.members)
            .any(|m| m.character == character)
    }

    /// Whether the character is registered together with others.
    pub fn is_with_others(&self, character: CharacterId) -> bool {
        self.entries.iter().any(|entry| {
            entry.members.len() > 1 && entry.members.iter().any(|m| m.character == character)
        })
    }

    /// The rules of the queue.
    pub fn rules(&self) -> MatchRules {
        self.rules
    }

    /// The number of registered players.
    pub fn players(&self) -> usize {
        self.entries.iter().map(|entry| entry.members.len()).sum()
    }

    /// Everybody who is registered, in the order they came: whom to tell when the event is cancelled.
    pub fn everybody(&self) -> impl Iterator<Item = CharacterId> {
        self.entries
            .iter()
            .flat_map(|entry| &entry.members)
            .map(|m| m.character)
    }

    /// Makes as many matches as the queue holds and takes their players out. Whoever is left over stays.
    /// `rng` only decides which of two mixed teams is called A.
    pub fn try_match(&mut self, rng: &mut impl rand::Rng) -> Vec<Match> {
        let mut matches = Vec::new();
        // No loop takes an entry of a higher group: the groups of now are those of the end.
        let groups: BTreeSet<u8> = self.entries.iter().map(Entry::group).collect();
        let pools: &[Pool] = if self.rules.parties_apart {
            &[Pool::Parties, Pool::Alone]
        } else {
            &[Pool::All]
        };
        for group in groups.into_iter().rev() {
            for pool in pools {
                self.match_group(group, *pool, rng, &mut matches);
            }
        }
        matches
    }

    fn match_group(
        &mut self,
        group: u8,
        pool: Pool,
        rng: &mut impl rand::Rng,
        matches: &mut Vec<Match>,
    ) {
        while let Some(teams) = self.best_teams(group, pool) {
            let ids = |team: &[usize]| -> Vec<CharacterId> {
                team.iter()
                    .filter_map(|index| self.entries.get(*index))
                    .flat_map(|entry| &entry.members)
                    .map(|m| m.character)
                    .collect()
            };
            let (mut team_a, mut team_b) = (ids(&teams.a), ids(&teams.b));
            if !self.rules.by_nation && rng.random_range(0..2_u8) == 1 {
                std::mem::swap(&mut team_a, &mut team_b);
            }
            let mut index = 0;
            self.entries.retain(|_| {
                let stays = !teams.a.contains(&index) && !teams.b.contains(&index);
                index += 1;
                stays
            });
            matches.push(Match { team_a, team_b });
        }
    }

    /// The entries of `group` that `pool` takes, the first to play first: in the order they came, or by the ranking
    /// where the event admits by it (of equal rank in the order they came).
    fn of_group(&self, group: u8, pool: Pool) -> Vec<usize> {
        let mut indices: Vec<usize> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.group() == group && pool.takes(entry))
            .map(|(index, _)| index)
            .collect();
        if self.rules.by_ranking {
            // A stable sort keeps the order of arrival among equals.
            indices.sort_by_key(|index| {
                Reverse(self.entries.get(*index).map_or(i64::MIN, Entry::standing))
            });
        }
        if self.rules.by_level {
            // A stable sort: among equal levels the order of arrival stands.
            indices.sort_by_key(|index| Reverse(self.entries.get(*index).map_or(0, Entry::level)));
        }
        indices
    }

    /// The largest match of `group`: even teams, or uneven ones among those who accept them when more can play so.
    /// `None` = nobody of the group can play any more.
    fn best_teams(&self, group: u8, pool: Pool) -> Option<Teams> {
        let first = self.of_group(group, pool);
        let own: BTreeSet<usize> = first.iter().copied().collect();
        // The lowest group, and an event without groups, has nobody below it.
        let lower = group.checked_sub(1).filter(|lower| *lower > 0);
        let filling = lower
            .into_iter()
            .flat_map(|lower| self.of_group(lower, pool));
        let everybody: Vec<usize> = first.into_iter().chain(filling).collect();
        let willing: Vec<usize> = everybody
            .iter()
            .copied()
            .filter(|index| {
                self.entries
                    .get(*index)
                    .is_some_and(|entry| entry.accept_unbalanced)
            })
            .collect();
        let largest = willing.iter().map(|i| self.size(*i)).max().unwrap_or(0);
        let even = self.fill(&everybody, &own, 1);
        let uneven = if largest > 1 {
            self.fill(&willing, &own, largest)
        } else {
            None
        };
        let mut teams = match (even, uneven) {
            (Some(even), Some(uneven)) if self.count(&uneven, &own) > self.count(&even, &own) => {
                uneven
            }
            (Some(even), _) => even,
            (None, uneven) => uneven?,
        };
        if !self.rules.by_nation {
            self.balance(&mut teams);
        }
        Some(teams)
    }

    fn size(&self, index: usize) -> usize {
        self.entries
            .get(index)
            .map_or(0, |entry| entry.members.len())
    }

    /// The players of the teams: those of the group itself, then all.
    fn count(&self, teams: &Teams, own: &BTreeSet<usize>) -> (usize, usize) {
        let playing = || teams.a.iter().chain(&teams.b);
        let of_group = playing().filter(|i| own.contains(*i));
        (
            of_group.map(|i| self.size(*i)).sum(),
            playing().map(|i| self.size(*i)).sum(),
        )
    }

    /// Which teams an entry may play in: (A, B).
    fn sides(&self, index: usize) -> (bool, bool) {
        if !self.rules.by_nation {
            return (true, true);
        }
        match self
            .entries
            .get(index)
            .and_then(|entry| entry.members.first())
        {
            Some(m) => (m.nation == Nation::Karus, m.nation == Nation::Elmorad),
            None => (false, false),
        }
    }

    /// The best pair of teams made of `candidates` whose sizes differ by `difference` at most: as many players of `own`
    /// as possible, at least one, then as many as possible. It is one table of the sizes the candidates can fill, each
    /// with the most players of `own` in it and the step that reached that first; a later candidate is taken only when
    /// the earlier ones cannot do the same without it, and of two sides team A first.
    ///
    /// The table has (team size + 1)² cells and is filled in place, from the largest sizes down, so that each cell reads
    /// the candidates before the current one only; the steps that reached a cell are kept apart, one for each
    /// improvement. Its memory does not grow with the candidates times the table (Blood Valley: sides of 160).
    fn fill(
        &self,
        candidates: &[usize],
        own: &BTreeSet<usize>,
        difference: usize,
    ) -> Option<Teams> {
        let width = self.rules.team_size.checked_add(1)?;
        let cell = |a: usize, b: usize| a * width + b;
        let gain = |candidate: usize| {
            if own.contains(&candidate) {
                self.size(candidate)
            } else {
                0
            }
        };
        let mut best = vec![None::<Reached>; width.checked_mul(width)?];
        if let Some(empty) = best.first_mut() {
            *empty = Some(Reached {
                players: 0,
                step: None,
            });
        }
        let mut steps: Vec<Step> = Vec::new();
        for candidate in candidates {
            let size = self.size(*candidate);
            if size == 0 {
                continue;
            }
            let (in_a, in_b) = self.sides(*candidate);
            let gain = gain(*candidate);
            for a in (0..width).rev() {
                for b in (0..width).rev() {
                    let from = |rest: Option<(usize, usize)>| {
                        let (rest_a, rest_b) = rest?;
                        let before = best.get(cell(rest_a, rest_b)).copied().flatten()?;
                        Some((before.players.checked_add(gain)?, before.step))
                    };
                    let via_a = if in_a {
                        from(a.checked_sub(size).map(|rest| (rest, b)))
                    } else {
                        None
                    };
                    let via_b = if in_b {
                        from(b.checked_sub(size).map(|rest| (a, rest)))
                    } else {
                        None
                    };
                    let (players, to_a, before) = match (via_a, via_b) {
                        (Some(a_side), Some(b_side)) if b_side.0 > a_side.0 => {
                            (b_side.0, false, b_side.1)
                        }
                        (Some(a_side), _) => (a_side.0, true, a_side.1),
                        (None, Some(b_side)) => (b_side.0, false, b_side.1),
                        (None, None) => continue,
                    };
                    let Some(slot) = best.get_mut(cell(a, b)) else {
                        continue;
                    };
                    if slot.is_some_and(|now| now.players >= players) {
                        continue;
                    }
                    *slot = Some(Reached {
                        players,
                        step: Some(steps.len()),
                    });
                    steps.push(Step {
                        candidate: *candidate,
                        to_a,
                        before,
                    });
                }
            }
        }
        let minimum = self.rules.minimum_team_size.max(1);
        let (_, a, b) = (minimum..width)
            .flat_map(|a| (minimum..width).map(move |b| (a, b)))
            .filter(|(a, b)| a.abs_diff(*b) <= difference)
            .filter_map(|(a, b)| Some((best.get(cell(a, b)).copied().flatten()?.players, a, b)))
            .filter(|(players, _, _)| *players > 0)
            .max_by_key(|(players, a, b)| (*players, a + b, Reverse(a.abs_diff(*b)), *a))?;

        let mut teams = Teams::default();
        let mut next = best.get(cell(a, b)).copied().flatten()?.step;
        while let Some(at) = next {
            let step = steps.get(at)?;
            if step.to_a {
                teams.a.push(step.candidate);
            } else {
                teams.b.push(step.candidate);
            }
            next = step.before;
        }
        teams.a.reverse();
        teams.b.reverse();
        Some(teams)
    }

    /// Exchanges entries of equal size while that evens out the teams. Every step lowers
    /// [`Self::unevenness`], so it ends.
    fn balance(&self, teams: &mut Teams) {
        let mut best = self.unevenness(teams);
        loop {
            let mut step = None;
            for (at_a, in_a) in teams.a.iter().enumerate() {
                for (at_b, in_b) in teams.b.iter().enumerate() {
                    if self.size(*in_a) != self.size(*in_b) {
                        continue;
                    }
                    let mut tried = teams.clone();
                    tried.exchange(at_a, at_b);
                    let unevenness = self.unevenness(&tried);
                    if unevenness < best {
                        best = unevenness;
                        step = Some(tried);
                    }
                }
            }
            match step {
                Some(better) => *teams = better,
                None => return,
            }
        }
    }

    /// How far the teams are apart: players of each class, then gear score (by level: the levels).
    fn unevenness(&self, teams: &Teams) -> (u64, u64) {
        let a = self.strength(&teams.a);
        let b = self.strength(&teams.b);
        let classes = a
            .classes
            .iter()
            .zip(&b.classes)
            .map(|(a, b)| a.abs_diff(*b))
            .sum();
        let second = if self.rules.by_level {
            a.levels.abs_diff(b.levels)
        } else {
            a.gear_score.abs_diff(b.gear_score)
        };
        (classes, second)
    }

    fn strength(&self, team: &[usize]) -> Strength {
        let mut strength = Strength::default();
        for member in team
            .iter()
            .filter_map(|index| self.entries.get(*index))
            .flat_map(|entry| &entry.members)
        {
            strength.gear_score = strength
                .gear_score
                .saturating_add(u64::from(member.gear_score));
            strength.levels = strength.levels.saturating_add(u64::from(member.level));
            if let Some(count) = strength
                .classes
                .get_mut(usize::from(u8::from(member.class)))
            {
                *count += 1;
            }
        }
        strength
    }
}

/// The rooms for `players` where everybody fights everybody: at most `most` in each, spread evenly, in the
/// order they came. With fewer than `least` players there is no room at all.
pub fn free_rooms(players: &[CharacterId], least: usize, most: usize) -> Vec<Vec<CharacterId>> {
    let most = most.max(1);
    if players.is_empty() || players.len() < least {
        return Vec::new();
    }
    let rooms = players.len().div_ceil(most);
    let mut filled = vec![Vec::with_capacity(most); rooms];
    for (player, room) in players.iter().zip((0..rooms).cycle()) {
        if let Some(room) = filled.get_mut(room) {
            room.push(*player);
        }
    }
    filled
}

/// A cell of the table of `Queue::fill`: the most players of the own group these sizes hold, and the step that reached
/// them first; `None` = the empty start.
#[derive(Debug, Clone, Copy)]
struct Reached {
    players: usize,
    step: Option<usize>,
}

/// A candidate taken into a team on the way to a cell, and the step before it.
#[derive(Debug, Clone, Copy)]
struct Step {
    candidate: usize,
    to_a: bool,
    before: Option<usize>,
}

/// [`free_rooms`] for `players` in an order drawn from `rng`: the official free-for-all events deal their rooms at
/// random, not by the order of the registration (Mount Race PN 6.1.2, 30 Aug 2023; Deathmatch PN 9.5.0, 21 Aug 2024).
/// The sizes of the rooms stay those of [`free_rooms`].
pub fn free_rooms_at_random(
    players: &[CharacterId],
    least: usize,
    most: usize,
    rng: &mut impl rand::Rng,
) -> Vec<Vec<CharacterId>> {
    let mut drawn = players.to_vec();
    // Fisher-Yates: each place takes one of the players not placed yet, every order equally likely.
    for place in (1..drawn.len()).rev() {
        let other = rng.random_range(0..=place);
        drawn.swap(place, other);
    }
    free_rooms(&drawn, least, most)
}

/// Two teams as indices into the entries.
#[derive(Debug, Clone, Default)]
struct Teams {
    a: Vec<usize>,
    b: Vec<usize>,
}

impl Teams {
    fn exchange(&mut self, at_a: usize, at_b: usize) {
        if let (Some(a), Some(b)) = (self.a.get_mut(at_a), self.b.get_mut(at_b)) {
            std::mem::swap(a, b);
        }
    }
}

#[derive(Debug, Default)]
struct Strength {
    classes: [u64; CLASSES],
    gear_score: u64,
    /// The levels of the members together.
    levels: u64,
}

#[cfg(test)]
mod tests;
