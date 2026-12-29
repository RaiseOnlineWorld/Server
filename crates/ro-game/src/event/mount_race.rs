//! The mount race (Phase 7 Task 18): one run from the gate to the finish. The level holds one start and one
//! finish and nothing between them that counts (`docs/phase-7/client-event-assets.md`), so there are no
//! checkpoints and no laps.
//!
//! - **Places.** Whoever crossed the finish comes first, by the time of the crossing; the client's room
//!   gives its gifts in this order too (`PlayerRaceFinished`, RE 7-13). Behind them come the others by the
//!   way they made. Only a finisher gets the reward of its place.
//! - **Two in one tick.** The time is the moment *inside* the step at which the box of the finish was
//!   touched, not the tick. Equal times fall to the lower character id. A place is final when the race is
//!   over: a longer step that arrives later can hold an earlier crossing.
//! - **Cheating.** The caller passes only steps that the movement check accepted. Beyond that, nobody
//!   finishes sooner than the straight way takes at the fastest its own mount ran in the race: the race gives no
//!   mount, everybody rides its own (RE g1-mr, peer fbebe6d0e). A rider whose speed the server does not know is
//!   not judged, as the movement check does not judge it either.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use glam::Vec3;
use ro_util::CharacterId;

use crate::deadline::lock_until;

/// The whole way in [`Standing::way_permille`].
const WHOLE_WAY_PERMILLE: f32 = 1000.0;

/// An upright box of the level, without rotation, cm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TriggerBox {
    /// Its middle.
    pub center: Vec3,
    /// From the middle to a side.
    pub half_extent: Vec3,
}

impl TriggerBox {
    /// The part of the step from `from` to `to`, 0 to 1, after which it first touches the box; 0 when it
    /// starts inside, `None` when it never does.
    pub fn touched_after(&self, from: Vec3, to: Vec3) -> Option<f32> {
        let way = to - from;
        let (mut enters, mut leaves) = (0.0_f32, 1.0_f32);
        for axis in 0..3 {
            let low = self.center[axis] - self.half_extent[axis];
            let high = self.center[axis] + self.half_extent[axis];
            if way[axis] == 0.0 {
                if !(low..=high).contains(&from[axis]) {
                    return None;
                }
                continue;
            }
            let (one, two) = (
                (low - from[axis]) / way[axis],
                (high - from[axis]) / way[axis],
            );
            enters = enters.max(one.min(two));
            leaves = leaves.min(one.max(two));
        }
        (enters <= leaves).then_some(enters)
    }

    /// The straight distance from `from` to the nearest point of the box.
    fn distance_from(&self, from: Vec3) -> f32 {
        let nearest = from.clamp(
            self.center - self.half_extent,
            self.center + self.half_extent,
        );
        from.distance(nearest)
    }
}

/// The course of a race.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RaceCourse {
    finish: TriggerBox,
    limit: Duration,
}

impl RaceCourse {
    /// A course that ends in `finish`; `limit` the longest the race lasts. `None` for a box no level can have.
    pub fn new(finish: TriggerBox, limit: Duration) -> Option<Self> {
        let is_box = finish.center.is_finite()
            && finish.half_extent.is_finite()
            && finish.half_extent.min_element() >= 0.0;
        is_box.then_some(Self { finish, limit })
    }
}

/// An accepted step of a racer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RaceStep {
    /// Where it began.
    pub from: Vec3,
    /// Where it ended.
    pub to: Vec3,
    /// When it began.
    pub began: Instant,
    /// When it ended.
    pub ended: Instant,
    /// The speed the movement check judged it with, cm per second: the rider's own mount; `None` = not known.
    pub speed_cm_per_s: Option<f32>,
}

/// What a step did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaceProgress {
    /// The racer is on its way.
    OnTheWay,
    /// It crossed the finish so long after the start.
    Finished(Duration),
    /// It touched the finish sooner than the race speed allows: a violation, and no finish.
    TooFast,
    /// The step does not count: no racer, finished already, before the start or after the end.
    Ignored,
}

/// A line of the ranking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Standing {
    /// The racer.
    pub character: CharacterId,
    /// Its place, from 1.
    pub place: u32,
    /// Its time; `None` = on its way.
    pub time: Option<Duration>,
    /// The part of the way it made, 0 to 1000.
    pub way_permille: u16,
}

#[derive(Debug)]
struct Racer {
    /// Where it stood at the start.
    stood: Vec3,
    /// The fastest it was allowed to ride in a step of this race, cm per second; 0 = not known.
    fastest: f32,
    way_permille: u16,
    time: Option<Duration>,
    is_inside: bool,
}

/// One running race.
#[derive(Debug)]
pub struct Race {
    course: RaceCourse,
    started: Instant,
    racers: BTreeMap<CharacterId, Racer>,
}

impl Race {
    /// The gate opens at `started`; `racers` with the places they stand at.
    pub fn new(
        course: RaceCourse,
        racers: impl IntoIterator<Item = (CharacterId, Vec3)>,
        started: Instant,
    ) -> Self {
        Self {
            course,
            started,
            racers: racers
                .into_iter()
                .map(|(character, stood)| {
                    (
                        character,
                        Racer {
                            stood,
                            fastest: 0.0,
                            way_permille: 0,
                            time: None,
                            is_inside: true,
                        },
                    )
                })
                .collect(),
        }
    }

    /// A rider joins at `stood`, where it stands when it first moves (K390 (3)); nothing for one that is a racer
    /// already or gave its place up as a finisher.
    pub fn join(&mut self, character: CharacterId, stood: Vec3) {
        self.racers.entry(character).or_insert(Racer {
            stood,
            fastest: 0.0,
            way_permille: 0,
            time: None,
            is_inside: true,
        });
    }

    /// Whether `character` crossed the finish.
    pub fn has_finished(&self, character: CharacterId) -> bool {
        self.racers
            .get(&character)
            .is_some_and(|racer| racer.time.is_some())
    }

    /// The racer that crossed the finish first and is still inside, if one did.
    pub fn first(&self) -> Option<CharacterId> {
        self.rewarded().first().map(|(character, _)| *character)
    }

    /// An accepted step of a racer.
    pub fn step(&mut self, character: CharacterId, step: &RaceStep) -> RaceProgress {
        let Some(racer) = self.racers.get_mut(&character) else {
            return RaceProgress::Ignored;
        };
        if racer.time.is_some()
            || !racer.is_inside
            || step.ended <= self.started
            || step.ended.saturating_duration_since(self.started) > self.course.limit
        {
            return RaceProgress::Ignored;
        }
        if let Some(speed) = step.speed_cm_per_s.filter(|speed| speed.is_finite()) {
            racer.fastest = racer.fastest.max(speed);
        }
        let finish = &self.course.finish;
        let Some(part) = finish.touched_after(step.from, step.to) else {
            racer.way_permille = way_permille(racer.stood, finish.center, step.to);
            return RaceProgress::OnTheWay;
        };
        // The part of the step before the start does not make the time negative: it counts as the start.
        let into_step = step
            .ended
            .saturating_duration_since(step.began)
            .mul_f64(f64::from(part.clamp(0.0, 1.0)));
        let time = lock_until(step.began, into_step).saturating_duration_since(self.started);
        if racer.fastest > 0.0 {
            let seconds = finish.distance_from(racer.stood) / racer.fastest;
            let shortest = Duration::try_from_secs_f32(seconds).unwrap_or(Duration::MAX);
            if time < shortest {
                return RaceProgress::TooFast;
            }
        }
        racer.time = Some(time);
        racer.way_permille = way_permille(racer.stood, finish.center, finish.center);
        RaceProgress::Finished(time)
    }

    /// The racer gave up its place in the room. A finisher keeps its place in the ranking, so nobody moves
    /// up, but gets nothing: a reward goes to who is inside at the end (K226 (3)). Anybody else is out of
    /// the race.
    pub fn leave(&mut self, character: CharacterId) {
        if let Some(racer) = self.racers.get_mut(&character) {
            if racer.time.is_some() {
                racer.is_inside = false;
            } else {
                self.racers.remove(&character);
            }
        }
    }

    /// Whether the race is over: the time is up, or nobody is on the way any more.
    pub fn is_over(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.started) >= self.course.limit
            || self.racers.values().all(|racer| racer.time.is_some())
    }

    /// The ranking.
    pub fn standings(&self) -> Vec<Standing> {
        let mut order: Vec<(&CharacterId, &Racer)> = self.racers.iter().collect();
        order.sort_by_key(|(character, racer)| {
            (
                racer.time.is_none(),
                racer.time,
                Reverse(racer.way_permille),
                **character,
            )
        });
        (1..)
            .zip(order)
            .map(|(place, (character, racer))| Standing {
                character: *character,
                place,
                time: racer.time,
                way_permille: racer.way_permille,
            })
            .collect()
    }

    /// Who gets the reward of which place: the finishers who are still inside.
    pub fn rewarded(&self) -> Vec<(CharacterId, u32)> {
        self.standings()
            .into_iter()
            .filter(|standing| {
                standing.time.is_some()
                    && self
                        .racers
                        .get(&standing.character)
                        .is_some_and(|racer| racer.is_inside)
            })
            .map(|standing| (standing.character, standing.place))
            .collect()
    }
}

/// How far `at` is along the straight line from `from` to `to`, 0 to 1000. The course is no straight line,
/// so this orders the racers for the display and decides nothing else.
fn way_permille(from: Vec3, to: Vec3, at: Vec3) -> u16 {
    let line = to - from;
    let length = line.length_squared();
    if length <= 0.0 {
        return 0;
    }
    let part = ((at - from).dot(line) / length).clamp(0.0, 1.0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "between 0 and 1000 after the clamp"
    )]
    let permille = (part * WHOLE_WAY_PERMILLE) as u16;
    permille
}

pub mod racing;

#[cfg(test)]
mod tests;
