//! The duels of an instance (module [`crate::duel`]): the open questions, the stake windows, the running
//! duels and the truces after them. A pure state machine: it takes the time and the places of the players
//! and says what happens; the instance checks who may and tells the clients.

use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

use glam::Vec3;
use ro_protocol::enums::DualWinnerMode;

use super::{DuelRefusal, DuelRules};
use crate::unit::PlayerId;

/// What a request to duel became.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    /// A new question.
    Question,
    /// The player asked had asked first: this is its answer.
    Answer,
}

/// A step of the stake window that counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    /// The other player.
    pub partner: PlayerId,
    /// Both sides have taken the step.
    pub both: bool,
}

/// Where a player of a duel is, as the sweep reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    /// Its position.
    pub position: Vec3,
    /// Alive and not taken by something else (a trade, a transfer, ...).
    pub able: bool,
}

/// A duel that ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ended {
    /// The winner and the loser; `None` when the duel ended without one.
    pub result: Option<(PlayerId, PlayerId)>,
    /// How it was decided; `None` without a winner.
    pub mode: Option<DualWinnerMode>,
    /// The two players.
    pub sides: [PlayerId; 2],
}

/// What a sweep found due.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DuelDue {
    /// A stake window ends: a side walked away, died or did something else.
    WindowClosed([PlayerId; 2]),
    /// The countdown is over.
    Fight([PlayerId; 2]),
    /// A running duel ended.
    Over(Ended),
    /// The truce of a player is over.
    TruceOver(PlayerId),
}

/// Where a duel is.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Stage {
    /// Side 1 is asked since then.
    Asked(Instant),
    /// Both stake windows are open: who confirmed its stake, who is ready.
    Window { placed: [bool; 2], ready: [bool; 2] },
    /// The duel runs.
    Running {
        /// The middle of the ring.
        centre: Vec3,
        /// When it was started; the countdown and the longest time count from here.
        since: Instant,
        /// The countdown is over.
        fights: bool,
        /// Since when each side stands outside the ring.
        outside: [Option<Instant>; 2],
    },
}

/// One duel: side 0 asked, side 1 was asked.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Duel {
    sides: [PlayerId; 2],
    stage: Stage,
}

impl Duel {
    /// The side of `player` (0 or 1) and the other player.
    fn side_of(&self, player: PlayerId) -> Option<(usize, PlayerId)> {
        let [a, b] = self.sides;
        if player == a {
            Some((0, b))
        } else if player == b {
            Some((1, a))
        } else {
            None
        }
    }
}

/// Marks side `side`; whether it was not marked before.
fn mark(flags: &mut [bool; 2], side: usize) -> bool {
    flags
        .get_mut(side)
        .is_some_and(|flag| !std::mem::replace(flag, true))
}

/// How many times the length of a question the same asker waits before it asks the same player again (`guessed`).
const PAIR_WAITS: u32 = 2;

/// The duels of an instance. A player has at most one entry, a question included.
#[derive(Debug, Default)]
pub struct DuelBook {
    next: u64,
    open: BTreeMap<u64, Duel>,
    of: HashMap<PlayerId, u64>,
    asked_at: HashMap<PlayerId, Instant>,
    /// When each asker last asked each player.
    pairs: HashMap<(PlayerId, PlayerId), Instant>,
    truces: BTreeMap<PlayerId, Instant>,
}

impl DuelBook {
    fn duel_of(&self, player: PlayerId) -> Option<(u64, &Duel)> {
        let key = *self.of.get(&player)?;
        Some((key, self.open.get(&key)?))
    }

    fn duel_mut(&mut self, player: PlayerId) -> Option<&mut Duel> {
        let key = *self.of.get(&player)?;
        self.open.get_mut(&key)
    }

    fn remove(&mut self, key: u64) -> Option<Duel> {
        let duel = self.open.remove(&key)?;
        for player in duel.sides {
            if self.of.get(&player) == Some(&key) {
                self.of.remove(&player);
            }
        }
        Some(duel)
    }

    /// Whether `player` is in a stake window or a running duel: it cannot trade or be asked. An open
    /// question keeps nobody busy.
    pub fn is_busy(&self, player: PlayerId) -> bool {
        self.duel_of(player)
            .is_some_and(|(_, duel)| !matches!(duel.stage, Stage::Asked(_)))
    }

    /// Whether `asker` waits for the answer of `asked`.
    pub fn has_asked(&self, asker: PlayerId, asked: PlayerId) -> bool {
        self.duel_of(asker).is_some_and(|(_, duel)| {
            duel.sides == [asker, asked] && matches!(duel.stage, Stage::Asked(_))
        })
    }

    /// `asker` asks `asked`. Who asks gives up every other question it is part of (the client's dialog
    /// tells the server nothing when it is closed); who is asked by somebody else already, or duels, is
    /// not asked.
    ///
    /// # Errors
    /// The refusal of the client.
    pub fn ask(
        &mut self,
        asker: PlayerId,
        asked: PlayerId,
        now: Instant,
        rules: &DuelRules,
    ) -> Result<Asked, DuelRefusal> {
        if asker == asked {
            return Err(DuelRefusal::PvpDualShopOrDeadError);
        }
        if self.has_asked(asked, asker) {
            return Ok(Asked::Answer);
        }
        if self.is_busy(asker) || self.of.contains_key(&asked) {
            return Err(DuelRefusal::PvpDualalready);
        }
        let too_soon = self
            .asked_at
            .get(&asker)
            .is_some_and(|at| now.saturating_duration_since(*at) < rules.ask_cooldown);
        // A question holds its place for its whole time, also when the client closed it. So the same pair waits as long
        // again, or one player could keep every other from asking.
        let pair = rules.question.saturating_mul(PAIR_WAITS);
        self.pairs
            .retain(|_, at| now.saturating_duration_since(*at) < pair);
        if too_soon || self.pairs.contains_key(&(asker, asked)) {
            return Err(DuelRefusal::PvpDualStateError);
        }
        if let Some(key) = self.of.get(&asker).copied() {
            self.remove(key);
        }
        self.asked_at.insert(asker, now);
        self.pairs.insert((asker, asked), now);
        self.next = self.next.saturating_add(1);
        for player in [asker, asked] {
            self.of.insert(player, self.next);
        }
        self.open.insert(
            self.next,
            Duel {
                sides: [asker, asked],
                stage: Stage::Asked(now),
            },
        );
        Ok(Asked::Question)
    }

    /// `who` accepts the question of `asker`: the stake window opens for both. `false` when there is no
    /// such question (any more).
    pub fn accept(&mut self, who: PlayerId, asker: PlayerId) -> bool {
        if !self.has_asked(asker, who) {
            return false;
        }
        let Some(duel) = self.duel_mut(who) else {
            return false;
        };
        duel.stage = Stage::Window {
            placed: [false; 2],
            ready: [false; 2],
        };
        // They agreed: a second duel may follow the first.
        self.pairs.remove(&(asker, who));
        true
    }

    /// `who` confirms its stake; `None` outside the window and for a second confirmation.
    pub fn place(&mut self, who: PlayerId) -> Option<Progress> {
        let duel = self.duel_mut(who)?;
        let (side, partner) = duel.side_of(who)?;
        let Stage::Window { placed, .. } = &mut duel.stage else {
            return None;
        };
        mark(placed, side).then_some(Progress {
            partner,
            both: *placed == [true; 2],
        })
    }

    /// `who` is ready; `None` before both stakes are confirmed and for a second time.
    pub fn ready(&mut self, who: PlayerId) -> Option<Progress> {
        let duel = self.duel_mut(who)?;
        let (side, partner) = duel.side_of(who)?;
        let Stage::Window { placed, ready } = &mut duel.stage else {
            return None;
        };
        if *placed != [true; 2] {
            return None;
        }
        mark(ready, side).then_some(Progress {
            partner,
            both: *ready == [true; 2],
        })
    }

    /// The duel of `who`, both sides ready, starts around `centre`: its players; `None` when it is not
    /// ready to start.
    pub fn start(&mut self, who: PlayerId, centre: Vec3, now: Instant) -> Option<[PlayerId; 2]> {
        let duel = self.duel_mut(who)?;
        if !matches!(duel.stage, Stage::Window { ready, .. } if ready == [true; 2]) {
            return None;
        }
        duel.stage = Stage::Running {
            centre,
            since: now,
            fights: false,
            outside: [None; 2],
        };
        let sides = duel.sides;
        for player in sides {
            self.truces.remove(&player);
        }
        Some(sides)
    }

    /// The stake window of `who` closes: its players; `None` when it has none. A running duel has no
    /// window to close.
    pub fn close_window(&mut self, who: PlayerId) -> Option<[PlayerId; 2]> {
        let (key, duel) = self.duel_of(who)?;
        if !matches!(duel.stage, Stage::Window { .. }) {
            return None;
        }
        self.remove(key).map(|duel| duel.sides)
    }

    /// `loser` loses its running duel; `None` when it runs none, so a second hit of the same tick, or a
    /// death after the last hit, decides nothing again.
    pub fn lose(&mut self, loser: PlayerId, mode: DualWinnerMode, now: Instant) -> Option<Ended> {
        let (key, duel) = self.duel_of(loser)?;
        if !matches!(duel.stage, Stage::Running { .. }) {
            return None;
        }
        let (_, winner) = duel.side_of(loser)?;
        self.end(key, Some((winner, loser)), Some(mode), now)
    }

    fn end(
        &mut self,
        key: u64,
        result: Option<(PlayerId, PlayerId)>,
        mode: Option<DualWinnerMode>,
        now: Instant,
    ) -> Option<Ended> {
        let sides = self.remove(key)?.sides;
        for player in sides {
            self.truces.insert(player, now);
        }
        Some(Ended {
            result,
            mode,
            sides,
        })
    }

    /// `who` left the instance, its running duel lost before ([`Self::lose`]): nothing of it stays. The
    /// players of its stake window, if one was open.
    pub fn forget(&mut self, who: PlayerId) -> Option<[PlayerId; 2]> {
        let window = self.close_window(who);
        if let Some(key) = self.of.get(&who).copied() {
            self.remove(key);
        }
        self.asked_at.remove(&who);
        self.pairs.retain(|(a, b), _| *a != who && *b != who);
        self.truces.remove(&who);
        window
    }

    /// What is due at `now`, the players standing where `place` says (`None`: gone). Questions that ran
    /// out end silently: the client has no word for it.
    pub fn sweep(
        &mut self,
        now: Instant,
        rules: &DuelRules,
        place: impl Fn(PlayerId) -> Option<Place>,
    ) -> Vec<DuelDue> {
        let mut due = Vec::new();
        let mut silent = Vec::new();
        let mut closed = Vec::new();
        let mut over: Vec<(u64, Option<usize>)> = Vec::new();
        for (key, duel) in &mut self.open {
            let places = duel.sides.map(&place);
            match &mut duel.stage {
                Stage::Asked(since) => {
                    if now.saturating_duration_since(*since) >= rules.question {
                        silent.push(*key);
                    }
                }
                Stage::Window { .. } => {
                    let together = match places {
                        [Some(a), Some(b)] => {
                            a.able && b.able && a.position.distance(b.position) < rules.ask_range_cm
                        }
                        _ => false,
                    };
                    if !together {
                        closed.push(*key);
                    }
                }
                Stage::Running {
                    centre,
                    since,
                    fights,
                    outside,
                } => {
                    let runs_for = now.saturating_duration_since(*since);
                    if !*fights && runs_for >= rules.countdown {
                        *fights = true;
                        due.push(DuelDue::Fight(duel.sides));
                    }
                    for (left, at) in outside.iter_mut().zip(places) {
                        let inside = at
                            .is_some_and(|p| p.position.distance(*centre) <= rules.ring_radius_cm);
                        *left = if inside { None } else { left.or(Some(now)) };
                    }
                    // Who left first loses; both in one tick: nobody.
                    let gone = |left: Option<Instant>| {
                        left.filter(|at| now.saturating_duration_since(*at) >= rules.outside)
                    };
                    let left = *outside;
                    let [a, b] = left.map(gone);
                    match (a, b) {
                        (Some(a), Some(b)) if a == b => over.push((*key, None)),
                        (Some(a), Some(b)) => over.push((*key, Some(usize::from(b < a)))),
                        (Some(_), None) => over.push((*key, Some(0))),
                        (None, Some(_)) => over.push((*key, Some(1))),
                        (None, None) if runs_for >= rules.maximum => over.push((*key, None)),
                        (None, None) => {}
                    }
                }
            }
        }
        for key in silent {
            self.remove(key);
        }
        for key in closed {
            if let Some(duel) = self.remove(key) {
                due.push(DuelDue::WindowClosed(duel.sides));
            }
        }
        for (key, loser) in over {
            let result = self.open.get(&key).and_then(|duel| {
                let [a, b] = duel.sides;
                match loser? {
                    0 => Some((b, a)),
                    _ => Some((a, b)),
                }
            });
            let mode = result.map(|_| DualWinnerMode::DistanceDual);
            due.extend(self.end(key, result, mode, now).map(DuelDue::Over));
        }
        self.truces.retain(|player, since| {
            let holds = now.saturating_duration_since(*since) < rules.truce;
            if !holds {
                due.push(DuelDue::TruceOver(*player));
            }
            holds
        });
        due
    }
}
