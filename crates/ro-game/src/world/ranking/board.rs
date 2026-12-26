//! The board of the player rankings: loaded once at boot, kept by messages from the instances, never read
//! from the database for a request.
//!
//! - Two rankings stand side by side: the **season** over `loyalty_monthly` and the **overall** one over
//!   `loyalty`, each per nation.
//! - Order: more points first, then the lower character id, so equal points never change places by
//!   themselves.
//! - No points, no place: on the first day of a season nobody is a Legend with nothing (guessed).
//! - Every season value carries its season. A message sent before a reset and read after it cannot bring
//!   the old points back.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use ro_content::Nation;
use ro_util::CharacterId;

use super::RankingPeriodId;

/// One ordered list: characters of a nation, or clans.
#[derive(Debug, Clone)]
pub struct Ladder<Key> {
    points: BTreeMap<Key, i64>,
    /// Everybody with points above 0, sorted.
    order: Vec<(Reverse<i64>, Key)>,
}

/// A line of a ladder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ranked<Key> {
    /// Its place, from 1.
    pub place: usize,
    /// Who.
    pub key: Key,
    /// Its points.
    pub points: i64,
}

impl<Key> Default for Ladder<Key> {
    fn default() -> Self {
        Self {
            points: BTreeMap::new(),
            order: Vec::new(),
        }
    }
}

impl<Key: Ord + Copy> Ladder<Key> {
    /// Sets the points of `key`.
    pub fn set(&mut self, key: Key, points: i64) {
        if self.points.get(&key) == Some(&points) {
            return;
        }
        self.remove(key);
        self.points.insert(key, points);
        if points > 0 {
            let line = (Reverse(points), key);
            let at = self.order.partition_point(|other| *other < line);
            self.order.insert(at, line);
        }
    }

    /// Takes `key` off the ladder.
    pub fn remove(&mut self, key: Key) {
        let Some(points) = self.points.remove(&key) else {
            return;
        };
        if let Ok(at) = self.order.binary_search(&(Reverse(points), key)) {
            self.order.remove(at);
        }
    }

    /// The points of `key`; `None` = it is not on the ladder.
    pub fn points(&self, key: Key) -> Option<i64> {
        self.points.get(&key).copied()
    }

    /// The place of `key`, from 1; `None` without points.
    pub fn place(&self, key: Key) -> Option<usize> {
        let points = self.points(key)?;
        self.order
            .binary_search(&(Reverse(points), key))
            .ok()
            .map(|at| at + 1)
    }

    /// The first `count` places.
    pub fn top(&self, count: usize) -> Vec<Ranked<Key>> {
        self.order
            .iter()
            .take(count)
            .enumerate()
            .map(|(at, (points, key))| Ranked {
                place: at + 1,
                key: *key,
                points: points.0,
            })
            .collect()
    }
}

/// The two player rankings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RankingKind {
    /// The points of the season.
    Season,
    /// All points, never reset.
    Overall,
}

/// What an instance reports when battle points change, and what the boot loads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CharacterScore {
    /// The character.
    pub character: CharacterId,
    /// Its nation.
    pub nation: Nation,
    /// `loyalty`.
    pub overall: i64,
    /// `loyalty_monthly`.
    pub season: i64,
    /// The season [`Self::season`] belongs to.
    pub period: RankingPeriodId,
}

#[derive(Debug, Clone, Default)]
struct NationLadders {
    season: Ladder<CharacterId>,
    overall: Ladder<CharacterId>,
}

/// The end of a season.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeasonEnd {
    /// The season that ended.
    pub period: RankingPeriodId,
    /// Its places: `game.ranking_result` and the rank rewards.
    pub results: Vec<(Nation, Vec<Ranked<CharacterId>>)>,
    /// The season points the board held of every character with any. The reset message carries them:
    /// see [`after_reset`].
    pub held: Vec<(CharacterId, i64)>,
}

/// The nations with a ranking.
const NATIONS: [Nation; 2] = [Nation::Karus, Nation::Elmorad];

/// The board.
#[derive(Debug, Clone)]
pub struct RankingBoard {
    period: RankingPeriodId,
    karus: NationLadders,
    elmorad: NationLadders,
}

impl RankingBoard {
    /// An empty board of the open season.
    pub fn new(period: RankingPeriodId) -> Self {
        Self {
            period,
            karus: NationLadders::default(),
            elmorad: NationLadders::default(),
        }
    }

    /// The open season.
    pub fn period(&self) -> RankingPeriodId {
        self.period
    }

    fn ladders(&self, nation: Nation) -> Option<&NationLadders> {
        match nation {
            Nation::Karus => Some(&self.karus),
            Nation::Elmorad => Some(&self.elmorad),
            Nation::All | Nation::None => None,
        }
    }

    fn ladder(&self, kind: RankingKind, nation: Nation) -> Option<&Ladder<CharacterId>> {
        self.ladders(nation).map(|ladders| match kind {
            RankingKind::Season => &ladders.season,
            RankingKind::Overall => &ladders.overall,
        })
    }

    /// The nation whose ladders hold the character.
    fn nation_of(&self, character: CharacterId) -> Option<Nation> {
        NATIONS.into_iter().find(|nation| {
            self.ladders(*nation)
                .is_some_and(|ladders| ladders.overall.points(character).is_some())
        })
    }

    /// Takes the values of a character. The season points count only when they belong to the open season;
    /// otherwise the board keeps what it knows. A character that changed its nation changes the ladder.
    pub fn update(&mut self, score: &CharacterScore) {
        let known = self
            .nation_of(score.character)
            .and_then(|nation| self.ladders(nation))
            .and_then(|ladders| ladders.season.points(score.character));
        let season = if score.period == self.period {
            score.season
        } else {
            known.unwrap_or(0)
        };
        let (own, other) = match score.nation {
            Nation::Karus => (&mut self.karus, &mut self.elmorad),
            Nation::Elmorad => (&mut self.elmorad, &mut self.karus),
            Nation::All | Nation::None => {
                self.remove(score.character);
                return;
            }
        };
        other.season.remove(score.character);
        other.overall.remove(score.character);
        own.season.set(score.character, season);
        own.overall.set(score.character, score.overall);
    }

    /// The character was deleted.
    pub fn remove(&mut self, character: CharacterId) {
        for ladders in [&mut self.karus, &mut self.elmorad] {
            ladders.season.remove(character);
            ladders.overall.remove(character);
        }
    }

    /// The first `count` places of a nation.
    pub fn top(&self, kind: RankingKind, nation: Nation, count: usize) -> Vec<Ranked<CharacterId>> {
        self.ladder(kind, nation)
            .map(|ladder| ladder.top(count))
            .unwrap_or_default()
    }

    /// The place of a character in its nation; `None` without points.
    pub fn position(&self, kind: RankingKind, character: CharacterId) -> Option<usize> {
        self.ladder(kind, self.nation_of(character)?)?
            .place(character)
    }

    /// Ends the season and opens `next`: the first `places` of each nation are its results, and every
    /// season value is 0 again. `None` when `next` is not later than the open season: it was closed
    /// already, and nothing changes.
    ///
    /// Called after the database closed the season. The results of that transaction come from
    /// [`Self::season_end`] on the same board; the service reads no message in between.
    pub fn close_season(&mut self, next: RankingPeriodId, places: usize) -> Option<SeasonEnd> {
        if next <= self.period {
            return None;
        }
        let end = self.season_end(places);
        for ladders in [&mut self.karus, &mut self.elmorad] {
            for (character, _) in &end.held {
                if ladders.season.points(*character).is_some() {
                    ladders.season.set(*character, 0);
                }
            }
        }
        self.period = next;
        Some(end)
    }

    /// What the season would leave if it ended now.
    pub fn season_end(&self, places: usize) -> SeasonEnd {
        SeasonEnd {
            period: self.period,
            results: NATIONS
                .into_iter()
                .map(|nation| (nation, self.top(RankingKind::Season, nation, places)))
                .collect(),
            held: NATIONS
                .into_iter()
                .flat_map(|nation| self.top(RankingKind::Season, nation, usize::MAX))
                .map(|line| (line.key, line.points))
                .collect(),
        }
    }
}

/// The season points of a live character after a reset: what it won since the board last heard of it
/// belongs to the new season. `held` is the value of [`SeasonEnd::held`], 0 for a character that is not in
/// it. Points spent in between do not make the new season negative.
pub fn after_reset(current: i64, held: i64) -> i64 {
    current.saturating_sub(held).max(0)
}

/// The title of a place (official, F 21724).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RankTitle {
    /// Place 1.
    Legend,
    /// Places 2 and 3.
    Champion,
    /// Places 4 to 10.
    Epic,
    /// Places 11 to 20.
    Master,
    /// Places 21 to 50.
    Rookie,
}

impl RankTitle {
    /// Its number in `content.specific_title_bonus.rank_index`: 1 = Legend to 5 = Rookie. It is not the
    /// place: the fourth player is an Epic, grade 3.
    pub const fn grade(self) -> i32 {
        match self {
            Self::Legend => 1,
            Self::Champion => 2,
            Self::Epic => 3,
            Self::Master => 4,
            Self::Rookie => 5,
        }
    }

    /// The title of `place`, counted from 1.
    pub fn of_place(place: usize) -> Option<Self> {
        match place {
            1 => Some(Self::Legend),
            2..=3 => Some(Self::Champion),
            4..=10 => Some(Self::Epic),
            11..=20 => Some(Self::Master),
            21..=50 => Some(Self::Rookie),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
