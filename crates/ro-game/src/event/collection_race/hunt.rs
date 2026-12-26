//! The weekly hunting race (K233 (1)): what counts, how a party shares, who is ahead.
//!
//! **What counts** ([`HuntRules::counts`]). A kill counts for a player who would get experience for it
//! ([`crate::progression::exp::eligible`]: took part, alive, within 50 m, and not above the level up to
//! which the monster still gives experience). That is the server's one rule of a fitting monster: for the
//! monsters of the kingdoms the limit is their level + 10 (K161). Some monsters have no such limit, so the race
//! has the same bound of its own ([`HuntRules::levels_below`]). A monster above the player always fits.
//! Only monsters of a spawn point in the open world count: called ones and those of event and dungeon
//! rooms could be ordered in any number. The lowest level of a player keeps a character that stays low
//! on purpose, and kills everything with one blow, out of the race. The kills of the ROW Assistant count
//! (K304 (4)): it plays with the player's own pawn ([`crate::helper`]), so they are the player's kills. The
//! prizes cannot be traded (K304 (4), `ItemFlagNotTrade` on their reward rows).
//!
//! **Whoever took part shares a kill** ([`shares`]): a kill is worth [`KILL`] points and is divided equally among the
//! players it counts for, a party or not. [`KILL`] is divisible by 1 to 8, so nothing is lost, and a party of eight has
//! no advantage over eight players who hunt alone.
//!
//! **The board** ([`HuntBoard`]) is the only counter, kept by the event director; the instances report
//! kills to it. Changed scores are written together once a minute ([`HuntBoard::take_changed`]), never
//! per kill (K171), so a crash costs at most the last minute.
//!
//! **Order:** more points; at equal points whoever reached them first; then the lower character number,
//! so that the order never depends on chance.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use jiff::Timestamp;
use ro_content::EventTable;
use ro_content::event::config::EventConfig;
use ro_util::{CharacterId, EventId};

/// The points of one kill: the smallest number that 1 to 8 divide.
pub const KILL: u32 = 840;

/// The most members of a party.
const PARTY_MAXIMUM: usize = 8;

/// The settings of a hunting race (all `guessed`; proposed to the user).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HuntRules {
    /// The lowest level that takes part.
    pub minimum_level: i32,
    /// How many levels a monster may be below the player.
    pub levels_below: i32,
    /// The kills a player needs for a place.
    pub minimum_kills: u32,
    /// The places that get a prize.
    pub places: u16,
}

impl Default for HuntRules {
    fn default() -> Self {
        Self {
            minimum_level: 60,
            levels_below: 10,
            minimum_kills: 500,
            // K247 (3).
            places: 3,
        }
    }
}

impl HuntRules {
    /// The rules of the race `event`: its settings, and a place for every prize it has. `None` when it is none.
    pub fn of(event: EventId, events: &EventTable) -> Option<Self> {
        let EventConfig::HuntingRace(config) = events.definition(event)?.config else {
            return None;
        };
        Some(Self {
            minimum_level: i32::from(config.minimum_level.get()),
            levels_below: i32::from(config.levels_below),
            minimum_kills: config.minimum_kills.get(),
            places: events.rewards().last_paid_place(event),
        })
    }
}

/// A killed monster.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Prey {
    /// Its level.
    pub level: i32,
    /// It came from a spawn point of the open world: not called, not of an event or dungeon room.
    pub is_wild: bool,
}

impl HuntRules {
    /// Whether the kill of `prey` counts for a player of `level`. `gets_experience` is
    /// [`crate::progression::exp::eligible`] for that player and this kill.
    pub fn counts(&self, level: i32, gets_experience: bool, prey: Prey) -> bool {
        prey.is_wild
            && gets_experience
            && level >= self.minimum_level
            && prey.level >= level.saturating_sub(self.levels_below)
    }
}

/// The points each of `members` players gets for one kill that counts for all of them; 0 without one.
/// More members than a party has share as the largest party does.
pub fn shares(members: usize) -> u32 {
    u32::try_from(members.min(PARTY_MAXIMUM))
        .ok()
        .and_then(|members| KILL.checked_div(members))
        .unwrap_or(0)
}

/// The score of a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HuntScore {
    /// The points; [`KILL`] each.
    pub points: u64,
    /// When the last of them came.
    pub reached_at: Timestamp,
}

impl HuntScore {
    /// Whole kills, as the player sees them.
    pub fn kills(&self) -> u64 {
        self.points / u64::from(KILL)
    }
}

/// A place of the race.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    /// 1 = first.
    pub place: u16,
    /// The player.
    pub character: CharacterId,
    /// The score.
    pub score: HuntScore,
}

/// The scores of one race.
#[derive(Debug, Clone)]
pub struct HuntBoard {
    rules: HuntRules,
    starts_at: Timestamp,
    ends_at: Timestamp,
    scores: BTreeMap<CharacterId, HuntScore>,
    changed: BTreeSet<CharacterId>,
}

impl HuntBoard {
    /// The board of a race from `starts_at` until before `ends_at`, new or taken up after a restart with
    /// the stored scores.
    pub fn new(
        rules: HuntRules,
        starts_at: Timestamp,
        ends_at: Timestamp,
        stored: impl IntoIterator<Item = (CharacterId, HuntScore)>,
    ) -> Self {
        Self {
            rules,
            starts_at,
            ends_at,
            scores: stored.into_iter().collect(),
            changed: BTreeSet::new(),
        }
    }

    /// The rules of the race.
    pub const fn rules(&self) -> &HuntRules {
        &self.rules
    }

    /// The race ends at another moment.
    pub fn set_end(&mut self, ends_at: Timestamp) {
        self.ends_at = ends_at;
    }

    /// Adds `points` for a kill at `at`; whether they counted. The time of the kill decides, not that of
    /// the report: a report that is late still counts, a kill after the end never does.
    pub fn add(&mut self, character: CharacterId, points: u32, at: Timestamp) -> bool {
        if points == 0 || at < self.starts_at || at >= self.ends_at {
            return false;
        }
        let score = self.scores.entry(character).or_insert(HuntScore {
            points: 0,
            reached_at: at,
        });
        score.points = score.points.saturating_add(u64::from(points));
        score.reached_at = score.reached_at.max(at);
        self.changed.insert(character);
        true
    }

    /// The score of `character`.
    pub fn score(&self, character: CharacterId) -> Option<HuntScore> {
        self.scores.get(&character).copied()
    }

    /// The scores that changed since the last call, to be written as they are.
    pub fn take_changed(&mut self) -> Vec<(CharacterId, HuntScore)> {
        std::mem::take(&mut self.changed)
            .into_iter()
            .filter_map(|character| Some((character, *self.scores.get(&character)?)))
            .collect()
    }

    /// The write of these scores failed: they go out with the next one.
    pub fn put_back(&mut self, characters: impl IntoIterator<Item = CharacterId>) {
        self.changed.extend(characters);
    }

    /// The places that get a prize, best first. A player below the least number of kills has none, so a
    /// race that nearly nobody ran does not pay ten players.
    pub fn places(&self) -> Vec<Place> {
        let needed = u64::from(self.rules.minimum_kills).saturating_mul(u64::from(KILL));
        let mut ranked: Vec<_> = self
            .scores
            .iter()
            .filter(|(_, score)| score.points >= needed)
            .collect();
        ranked.sort_by_key(|(character, score)| {
            (Reverse(score.points), score.reached_at, **character)
        });
        ranked
            .into_iter()
            .zip(1..=self.rules.places)
            .map(|((character, score), place)| Place {
                place,
                character: *character,
                score: *score,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WEEK: i64 = 7 * 86_400;

    fn at(second: i64) -> Timestamp {
        Timestamp::from_second(1_800_000_000 + second).unwrap()
    }

    fn board(rules: HuntRules) -> HuntBoard {
        HuntBoard::new(rules, at(0), at(WEEK), [])
    }

    fn easy(places: u16) -> HuntRules {
        HuntRules {
            minimum_kills: 1,
            places,
            ..HuntRules::default()
        }
    }

    fn wild(level: i32) -> Prey {
        Prey {
            level,
            is_wild: true,
        }
    }

    fn order(board: &HuntBoard) -> Vec<(u16, i64)> {
        board
            .places()
            .iter()
            .map(|p| (p.place, p.character.0))
            .collect()
    }

    #[test]
    fn a_monster_up_to_ten_levels_below_fits() {
        let rules = HuntRules::default();
        assert!(rules.counts(80, true, wild(70)));
        assert!(!rules.counts(80, true, wild(69)));
        assert!(rules.counts(80, true, wild(120)));
    }

    #[test]
    fn a_kill_without_experience_does_not_count() {
        assert!(!HuntRules::default().counts(80, false, wild(80)));
    }

    #[test]
    fn called_monsters_and_those_of_rooms_do_not_count() {
        let called = Prey {
            level: 80,
            is_wild: false,
        };
        assert!(!HuntRules::default().counts(80, true, called));
    }

    #[test]
    fn below_level_60_nobody_takes_part() {
        let rules = HuntRules::default();
        assert!(!rules.counts(59, true, wild(59)));
        assert!(rules.counts(60, true, wild(60)));
    }

    #[test]
    fn a_party_shares_a_kill_without_a_rest() {
        assert_eq!(shares(0), 0);
        for members in 1..=8_u32 {
            let each = shares(usize::try_from(members).unwrap());
            assert_eq!(each * members, KILL, "{members} members");
        }
        assert_eq!(shares(20), shares(8));
    }

    #[test]
    fn only_kills_of_the_race_count() {
        let mut board = board(easy(10));
        assert!(!board.add(CharacterId(1), KILL, at(-1)));
        assert!(board.add(CharacterId(1), KILL, at(0)));
        assert!(board.add(CharacterId(1), KILL, at(WEEK - 1)));
        assert!(!board.add(CharacterId(1), KILL, at(WEEK)));
        assert!(!board.add(CharacterId(2), 0, at(5)));
        assert_eq!(board.score(CharacterId(1)).unwrap().kills(), 2);
        assert_eq!(board.score(CharacterId(2)), None);
    }

    #[test]
    fn at_equal_points_the_first_to_reach_them_is_ahead() {
        let mut board = board(easy(10));
        board.add(CharacterId(1), KILL, at(1));
        board.add(CharacterId(1), KILL, at(50));
        board.add(CharacterId(2), KILL, at(20));
        board.add(CharacterId(2), KILL, at(30));
        board.add(CharacterId(3), 3 * KILL, at(90));
        assert_eq!(order(&board), [(1, 3), (2, 2), (3, 1)]);
    }

    #[test]
    fn an_older_report_does_not_move_the_time_back() {
        let mut board = board(easy(10));
        board.add(CharacterId(1), KILL, at(50));
        board.add(CharacterId(1), KILL, at(10));
        assert_eq!(board.score(CharacterId(1)).unwrap().reached_at, at(50));
    }

    #[test]
    fn a_complete_tie_goes_by_character_number() {
        let mut board = board(easy(10));
        for character in [9, 4, 7] {
            board.add(CharacterId(character), KILL, at(5));
        }
        assert_eq!(order(&board), [(1, 4), (2, 7), (3, 9)]);
    }

    #[test]
    fn the_fourth_gets_no_place() {
        // Three paid places (K247 (3)).
        let mut board = board(easy(3));
        for character in 1..=12 {
            board.add(CharacterId(character), KILL, at(character));
        }
        let places = order(&board);
        assert_eq!(places, [(1, 1), (2, 2), (3, 3)]);
    }

    #[test]
    fn too_few_kills_give_no_place() {
        let mut board = board(HuntRules::default());
        board.add(CharacterId(1), 500 * KILL, at(1));
        board.add(CharacterId(2), 500 * KILL - 1, at(1));
        assert_eq!(order(&board), [(1, 1)]);
    }

    #[test]
    fn counters_match_after_a_restart() {
        let mut before = board(easy(10));
        before.add(CharacterId(1), KILL, at(1));
        before.add(CharacterId(2), 2 * KILL, at(2));
        let stored = before.take_changed();
        assert_eq!(stored.len(), 2);
        let mut after = HuntBoard::new(easy(10), at(0), at(WEEK), stored);
        assert_eq!(after.places(), before.places());
        assert!(after.take_changed().is_empty(), "stored scores are not new");
    }

    #[test]
    fn a_failed_write_is_repeated() {
        let mut board = board(easy(10));
        board.add(CharacterId(1), KILL, at(1));
        let lost = board.take_changed();
        assert!(board.take_changed().is_empty());
        board.put_back(lost.iter().map(|(character, _)| *character));
        board.add(CharacterId(1), KILL, at(2));
        let written = board.take_changed();
        assert_eq!(written.len(), 1);
        assert_eq!(written[0].1.kills(), 2);
    }
}
