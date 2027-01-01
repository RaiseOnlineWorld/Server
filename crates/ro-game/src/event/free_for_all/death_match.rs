//! The match: its clock, the score, the places and the board (Phase 7 Task 17).
//!
//! Official: a minute of preparation, then 15 minutes or 1000 points (client room, PN 9.3.0). The places 1
//! to 10 are paid by the reward table; this module only says who has which place.
//!
//! **Places**: more kills, then fewer deaths (official, PN 9.3.0), then the earlier last kill, then the lower
//! character id, so that two players never share one (both `guessed`).
//!
//! **Who is inside.** A player who left keeps its score for a return, but has no place while it is away.
//! Whoever left `expelled_after_leaves` times does not come back (PN 10.0.3).
//!
//! **One class for everyone** (official: PN 10.0.6 began it for the 17:00 round, each room getting one random class
//! for all; PN 11.0.0 made every round play one class for all, the newest rule, and the official guide F 20151 of 2026
//! describes the same): a room of prepared characters draws one class family at its start ([`MatchRules::class`]), and
//! every character of the room is of it, before the fight and after every death. "Class" is the class family of the
//! prepared character (Warrior, Rogue, Mage, Priest: the thousands of its job); which job of the family a player takes
//! stays its own choice (`guessed`). The rule of PN 10.0.0 (122), another class after each death, is older and no
//! longer held. How the official client is told the room's class is not known (RE question); a choice of another
//! class is refused and the player is told the room's class in our own text (`guessed`).
//!
//! **The same victim again and again** counts like any other (K252 (3)): no limit of the official server is known. A
//! match in which a player has most of its kills from one victim is only written to the log, in one line
//! ([`Match::suspicious_pairs`]), for the operator.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::num::NonZeroU8;
use std::time::{Duration, Instant};

use ro_content::CharacterClass;
use ro_content::event::config::EventConfig;
use ro_content::event::definition::EventDefinition;
use ro_util::CharacterId;

use crate::deadline::lock_until;

/// Points of a kill. No source names it (guessed). With 1 the time ends a match, never the points.
const POINTS_PER_KILL: u32 = 1;
/// The board goes out at most this often.
pub const BOARD_INTERVAL: Duration = Duration::from_secs(1);
const SECONDS_PER_MINUTE: u64 = 60;
/// From so many kills of one victim on, when they are at least half of a player's kills, the log names the pair
/// (`guessed`).
const SUSPICIOUS_KILLS: u32 = 10;

/// The numbers of a match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchRules {
    /// The time before the fight.
    pub preparation: Duration,
    /// The time of the fight.
    pub duration: Duration,
    /// The points that end it; `None` = only the time does.
    pub winning_points: Option<u32>,
    /// Points of a kill.
    pub points_per_kill: u32,
    /// Whoever left this often stays out; `None` = no limit.
    pub expelled_after_leaves: Option<NonZeroU8>,
    /// The class family every character of the room is of (PN 11.0.0); `None` = any class.
    pub class: Option<CharacterClass>,
}

impl MatchRules {
    /// The rules of `event`; `None` when it is no such event or has no length.
    pub fn of(event: &EventDefinition) -> Option<Self> {
        let EventConfig::Deathmatch(config) = &event.config else {
            return None;
        };
        let minutes = |n: u32| Duration::from_secs(u64::from(n).saturating_mul(SECONDS_PER_MINUTE));
        Some(Self {
            preparation: minutes(event.preparation_minutes.unwrap_or(0)),
            duration: minutes(event.duration_minutes?),
            winning_points: event.winning_score,
            points_per_kill: POINTS_PER_KILL,
            expelled_after_leaves: config.expelled_after_leaves,
            class: None,
        })
    }
}

/// Where a match stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchPhase {
    /// Before the fight: characters are chosen, nobody can be hurt.
    Preparation,
    /// The fight.
    Fight,
    /// Over: the score stands.
    Over,
}

/// Why a player does not enter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EntryRefusal {
    /// It left too often.
    #[error("the player left too often")]
    Expelled,
    /// The match is over.
    #[error("the match is over")]
    Over,
}

/// Why a character is not given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ChoiceRefusal {
    /// The player is not in the match.
    #[error("the player is not in the match")]
    NotInside,
    /// A living player in the fight keeps its character (guessed): a change would heal it.
    #[error("no change of character during the fight")]
    Fighting,
    /// The room plays another class (PN 11.0.0): the one every character of it is of.
    #[error("the room plays {0:?}")]
    OtherClass(CharacterClass),
    /// The match is over.
    #[error("the match is over")]
    Over,
}

/// A line of the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoardLine {
    /// The place, from 1.
    pub place: u32,
    /// The player.
    pub character: CharacterId,
    /// Its points.
    pub points: u32,
    /// Its kills.
    pub kills: u32,
    /// Its deaths.
    pub deaths: u32,
}

#[derive(Debug, Default)]
struct Fighter {
    kills: u32,
    deaths: u32,
    last_kill_at: Option<Instant>,
    leaves: u8,
    is_inside: bool,
    /// It has chosen a character.
    has_character: bool,
    /// The class of the character it plays in this stay.
    class: Option<CharacterClass>,
}

/// One running match.
#[derive(Debug)]
pub struct Match {
    rules: MatchRules,
    fight_at: Instant,
    ends_at: Instant,
    /// The points were reached, or an operator ended it.
    ended_early: bool,
    fighters: BTreeMap<CharacterId, Fighter>,
    /// The kills by killer and victim.
    pairs: BTreeMap<(CharacterId, CharacterId), u32>,
    /// The score changed since the last board.
    is_board_stale: bool,
    board_sent_at: Option<Instant>,
    /// The board of the end went out.
    is_final_board_sent: bool,
}

impl Match {
    /// A match whose preparation begins at `now`.
    pub fn new(rules: MatchRules, now: Instant) -> Self {
        let fight_at = lock_until(now, rules.preparation);
        Self {
            rules,
            fight_at,
            ends_at: lock_until(fight_at, rules.duration),
            ended_early: false,
            fighters: BTreeMap::new(),
            pairs: BTreeMap::new(),
            is_board_stale: false,
            board_sent_at: None,
            is_final_board_sent: false,
        }
    }

    /// Where the match stands.
    pub fn phase(&self, now: Instant) -> MatchPhase {
        if self.ended_early || now >= self.ends_at {
            MatchPhase::Over
        } else if now >= self.fight_at {
            MatchPhase::Fight
        } else {
            MatchPhase::Preparation
        }
    }

    /// The player comes in, for the first time or again; its score is the one it had.
    ///
    /// # Errors
    /// [`EntryRefusal`].
    pub fn enter(&mut self, character: CharacterId, now: Instant) -> Result<(), EntryRefusal> {
        if self.phase(now) == MatchPhase::Over {
            return Err(EntryRefusal::Over);
        }
        let limit = self.rules.expelled_after_leaves.map(NonZeroU8::get);
        let fighter = self.fighters.entry(character).or_default();
        if limit.is_some_and(|limit| fighter.leaves >= limit) {
            return Err(EntryRefusal::Expelled);
        }
        fighter.is_inside = true;
        // A new stay begins as the player's own character and chooses again.
        fighter.has_character = false;
        fighter.class = None;
        self.is_board_stale = true;
        Ok(())
    }

    /// The player is gone for good or gave its place up. `is_leave` = it counts as leaving: on purpose, or
    /// away for too long; not when the room sends everybody home.
    pub fn leave(&mut self, character: CharacterId, is_leave: bool) {
        let Some(fighter) = self.fighters.get_mut(&character) else {
            return;
        };
        if !fighter.is_inside {
            return;
        }
        fighter.is_inside = false;
        if is_leave {
            fighter.leaves = fighter.leaves.saturating_add(1);
        }
        self.is_board_stale = true;
    }

    /// Whether the player may choose a character of `class` now: before the fight, as long as it has none, and
    /// while it is dead; always of the room's class, where it has one (PN 11.0.0).
    ///
    /// # Errors
    /// [`ChoiceRefusal`].
    pub fn may_choose(
        &self,
        character: CharacterId,
        class: CharacterClass,
        is_dead: bool,
        now: Instant,
    ) -> Result<(), ChoiceRefusal> {
        let fighter = self
            .fighters
            .get(&character)
            .filter(|fighter| fighter.is_inside)
            .ok_or(ChoiceRefusal::NotInside)?;
        match self.phase(now) {
            MatchPhase::Over => Err(ChoiceRefusal::Over),
            MatchPhase::Fight if fighter.has_character && !is_dead => Err(ChoiceRefusal::Fighting),
            MatchPhase::Fight | MatchPhase::Preparation => match self.rules.class {
                Some(room) if room != class => Err(ChoiceRefusal::OtherClass(room)),
                _ => Ok(()),
            },
        }
    }

    /// The class family every character of the room is of; `None` = any.
    pub fn class(&self) -> Option<CharacterClass> {
        self.rules.class
    }

    /// The player plays a prepared character of `class` now.
    pub fn chose(&mut self, character: CharacterId, class: CharacterClass) {
        if let Some(fighter) = self.fighters.get_mut(&character) {
            fighter.has_character = true;
            fighter.class = Some(class);
        }
    }

    /// Whether `attacker` may hurt `victim`: in the fight, both inside and with a prepared character, and
    /// not itself. The nation does not matter.
    pub fn may_attack(&self, attacker: CharacterId, victim: CharacterId, now: Instant) -> bool {
        attacker != victim && self.is_fighter(attacker, now) && self.is_fighter(victim, now)
    }

    /// Whether the player fights now: in the fight, inside and with a prepared character.
    pub fn is_fighter(&self, character: CharacterId, now: Instant) -> bool {
        self.phase(now) == MatchPhase::Fight
            && self
                .fighters
                .get(&character)
                .is_some_and(|fighter| fighter.is_inside && fighter.has_character)
    }

    /// `victim` died by `killer`; `None` = by nobody. Counts in the fight only, and only the death of a player that
    /// plays a prepared character (the first spawn of Death Valley's mode puts a player down before it chose one, F
    /// 20151). Returns whether the points ended the match with it.
    pub fn died(&mut self, victim: CharacterId, killer: Option<CharacterId>, now: Instant) -> bool {
        if self.phase(now) != MatchPhase::Fight {
            return false;
        }
        let Some(fallen) = self
            .fighters
            .get_mut(&victim)
            .filter(|f| f.is_inside && f.has_character)
        else {
            return false;
        };
        fallen.deaths = fallen.deaths.saturating_add(1);
        self.is_board_stale = true;
        // A killer that left before its victim fell keeps the kill for its return.
        let Some((by, killer)) = killer
            .filter(|killer| *killer != victim)
            .and_then(|killer| Some((killer, self.fighters.get_mut(&killer)?)))
        else {
            return false;
        };
        let of_the_pair = self.pairs.entry((by, victim)).or_default();
        *of_the_pair = of_the_pair.saturating_add(1);
        killer.kills = killer.kills.saturating_add(1);
        killer.last_kill_at = Some(now);
        let points = killer.kills.saturating_mul(self.rules.points_per_kill);
        self.ended_early = self
            .rules
            .winning_points
            .is_some_and(|winning| points >= winning);
        self.ended_early
    }

    /// Killer, victim and kills of every pair in which one victim gave at least [`SUSPICIOUS_KILLS`] and half of the
    /// killer's kills. It is no proof: with two players in a match there is nobody else.
    pub fn suspicious_pairs(&self) -> Vec<(CharacterId, CharacterId, u32)> {
        self.pairs
            .iter()
            .filter(|((killer, _), kills)| {
                let all = self.fighters.get(killer).map_or(0, |f| f.kills);
                **kills >= SUSPICIOUS_KILLS && kills.saturating_mul(2) >= all
            })
            .map(|((killer, victim), kills)| (*killer, *victim, *kills))
            .collect()
    }

    /// The players inside by place.
    pub fn board(&self) -> Vec<BoardLine> {
        let mut inside: Vec<(&CharacterId, &Fighter)> =
            self.fighters.iter().filter(|(_, f)| f.is_inside).collect();
        inside.sort_by_key(|(character, f)| {
            // Without a kill there is no last one; the kills have put those behind already.
            (Reverse(f.kills), f.deaths, f.last_kill_at, **character)
        });
        inside
            .into_iter()
            .zip(1_u32..)
            .map(|((character, f), place)| BoardLine {
                place,
                character: *character,
                points: f.kills.saturating_mul(self.rules.points_per_kill),
                kills: f.kills,
                deaths: f.deaths,
            })
            .collect()
    }

    /// The board to send now, if any: after a change, at most every [`BOARD_INTERVAL`], and once more, at
    /// once, when the match is over (`IsEventFinished`).
    pub fn board_due(&mut self, now: Instant) -> Option<Vec<BoardLine>> {
        if self.phase(now) == MatchPhase::Over {
            if self.is_final_board_sent {
                return None;
            }
            self.is_final_board_sent = true;
            let pairs = self.suspicious_pairs();
            if !pairs.is_empty() {
                tracing::warn!(
                    ?pairs,
                    "death match with many kills of one victim (killer, victim, kills)"
                );
            }
        } else {
            let waits = self
                .board_sent_at
                .is_some_and(|sent| now.saturating_duration_since(sent) < BOARD_INTERVAL);
            if !self.is_board_stale || waits {
                return None;
            }
        }
        self.is_board_stale = false;
        self.board_sent_at = Some(now);
        Some(self.board())
    }
}

#[cfg(test)]
mod tests;
