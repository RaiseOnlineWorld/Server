//! The ways of the monsters around what blocks them (Phase 8 Task 18; K18, spec 10).
//!
//! A monster walks straight to its goal while the navmesh lets a body walk that line
//! ([`NavValidator::line_of_sight`]). When it does not, [`Steering::steer`] gives the next corner of
//! a way the path search ([`super::path`]) found, and keeps the way for the following ticks while the
//! goal stays within [`REPATH_CM`] of the one it was found for.
//!
//! **Bounded (R-ARCH-1).** A search in the tick opens at most [`SteerLimits::max_polygons`]
//! (256, guessed), and all searches of one instance in one tick at most
//! [`SteerLimits::polygons_per_tick`] ([`super::path::POLYGONS_PER_TICK`], guessed). A search that
//! does not fit into what is left is not begun: the body stands this tick ([`Steer::Hold`]) and asks
//! again in the next. A search that stops at its limit before the goal gives its partial way at once,
//! and a longer search ([`SteerLimits::long_polygons`], guessed) of the same way runs on
//! `spawn_blocking`, off the tick; its answer comes back as a message on the instance's channel and
//! takes the partial way's place at the start of a later tick ([`Steering::begin_tick`]). Never more
//! than [`SteerLimits::long_searches`] of them run for one instance; without a runtime (a test that
//! ticks by hand) none starts.
//!
//! **Where nothing leads.** A search that finds no way at all ([`PathOutcome::None`]) leaves the body
//! walking straight, as without a navmesh: a stuck body is worse than one that crosses a corner of
//! the mesh. At the end of a partial way a chasing monster stands (its target is on a ledge or beyond
//! a gap; its give-up rule ends the chase); a body that wanders, flees or walks home goes on straight
//! (our rule, registered in `docs/phase-8/guessed-values.md`).
//!
//! Points here are at the height of the **feet**; the caller converts a body's location.

use std::collections::HashMap;
use std::hash::Hash;
use std::sync::Arc;

use glam::Vec3;
use ro_content::NavMesh;
use tokio::sync::mpsc;

use super::NavValidator;
use super::path::{MAX_POLYGONS, POLYGONS_PER_TICK, PathBudget, PathFinder, PathOutcome};

/// The polygons a search off the tick opens (guessed): sixteen tick searches, a way across some
/// dozens of cells.
pub const LONG_POLYGONS: u16 = 4096;
/// The searches off the tick one instance runs at the same time (guessed).
pub const LONG_SEARCHES: usize = 4;
/// How far a goal may move from the one a way was found for before the way is searched again, cm
/// (guessed): a target that steps aside keeps its hunter's way.
pub const REPATH_CM: f32 = 200.0;
/// The corners ahead a way installed from a search off the tick is cut short by, at most: the body
/// walked on while the search ran, so it goes straight to the farthest of them it can walk to
/// (guessed).
pub const SKIP_CORNERS: usize = 8;

/// The limits of one instance's searches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SteerLimits {
    /// The most polygons one search in the tick opens.
    pub max_polygons: u16,
    /// The polygons all searches of one tick open.
    pub polygons_per_tick: u32,
    /// The most polygons a search off the tick opens.
    pub long_polygons: u16,
    /// The searches off the tick that run at the same time.
    pub long_searches: usize,
}

impl Default for SteerLimits {
    /// [`MAX_POLYGONS`], [`POLYGONS_PER_TICK`], [`LONG_POLYGONS`], [`LONG_SEARCHES`].
    fn default() -> Self {
        Self {
            max_polygons: MAX_POLYGONS,
            polygons_per_tick: POLYGONS_PER_TICK,
            long_polygons: LONG_POLYGONS,
            long_searches: LONG_SEARCHES,
        }
    }
}

/// Where a body walks this tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Steer {
    /// Straight to its goal.
    Goal,
    /// To this corner of its way (feet).
    Corner(Vec3),
    /// Nowhere: its search waits for the next tick's budget, or a chase stands at the end of its
    /// partial way.
    Hold,
}

/// A way being walked.
#[derive(Debug, Clone, PartialEq)]
struct Way {
    /// The goal it was found for.
    goal: Vec3,
    /// Its corners, the goal (or the nearest point reached) last.
    corners: Vec<Vec3>,
    /// The corner walked to now.
    next: usize,
    /// Found or partial.
    outcome: PathOutcome,
    /// A search off the tick for the same goal runs.
    waiting: bool,
    /// The corners came from a search off the tick: cut short at the next step.
    resume: bool,
}

impl Way {
    /// The corner to walk to from `from`; the corners already reached are passed.
    fn corner(&mut self, from: Vec3) -> Option<Vec3> {
        while let Some(&corner) = self.corners.get(self.next) {
            if corner.truncate() != from.truncate() {
                return Some(corner);
            }
            self.next += 1;
        }
        None
    }

    /// Jumps to the farthest of the next [`SKIP_CORNERS`] corners a body at `from` can walk to.
    fn cut_short(&mut self, nav: &dyn NavValidator, from: Vec3) {
        let end = self
            .corners
            .len()
            .min(self.next.saturating_add(SKIP_CORNERS));
        for index in (self.next.saturating_add(1)..end).rev() {
            if self
                .corners
                .get(index)
                .is_some_and(|&corner| nav.line_of_sight(from, corner))
            {
                self.next = index;
                return;
            }
        }
    }
}

/// The answer of a search off the tick.
#[derive(Debug)]
struct LongAnswer<K> {
    key: K,
    goal: Vec3,
    outcome: PathOutcome,
    corners: Vec<Vec3>,
}

/// The ways of one instance's bodies, by key; written in the apply phase only (R-ARCH-2).
#[derive(Debug)]
pub struct Steering<K> {
    limits: SteerLimits,
    finder: PathFinder,
    budget: PathBudget,
    ways: HashMap<K, Way>,
    answers: mpsc::UnboundedSender<LongAnswer<K>>,
    inbox: mpsc::UnboundedReceiver<LongAnswer<K>>,
    /// Searches off the tick whose answer has not come back.
    running: usize,
}

impl<K> Default for Steering<K>
where
    K: Copy + Eq + Hash + Send + 'static,
{
    fn default() -> Self {
        Self::new(SteerLimits::default())
    }
}

impl<K> Steering<K>
where
    K: Copy + Eq + Hash + Send + 'static,
{
    /// No ways yet, a full budget, `limits`.
    pub fn new(limits: SteerLimits) -> Self {
        let (answers, inbox) = mpsc::unbounded_channel();
        Self {
            limits,
            finder: PathFinder::new(limits.max_polygons),
            budget: PathBudget::new(limits.polygons_per_tick),
            ways: HashMap::new(),
            answers,
            inbox,
            running: 0,
        }
    }

    /// The start of a tick's apply phase: a full budget, and the answers of the searches off the
    /// tick that came back take the place of the partial ways they were started for (unless the
    /// goal moved away since, or the body no longer walks one).
    pub fn begin_tick(&mut self) {
        self.budget = PathBudget::new(self.limits.polygons_per_tick);
        while let Ok(answer) = self.inbox.try_recv() {
            self.running = self.running.saturating_sub(1);
            let Some(way) = self.ways.get_mut(&answer.key) else {
                continue;
            };
            if !way.waiting || !near(way.goal, answer.goal) {
                continue;
            }
            way.waiting = false;
            if matches!(answer.outcome, PathOutcome::Found | PathOutcome::Partial) {
                way.corners = answer.corners;
                way.next = 0;
                way.outcome = answer.outcome;
                way.resume = true;
            }
        }
    }

    /// What is left of this tick's budget.
    pub fn budget(&self) -> PathBudget {
        self.budget
    }

    /// The searches off the tick whose answer has not been taken yet.
    pub fn running(&self) -> usize {
        self.running
    }

    /// The corners of the way of `key` and whether it is found or partial; `None` while the body
    /// walks straight.
    pub fn way(&self, key: K) -> Option<(&[Vec3], PathOutcome)> {
        self.ways
            .get(&key)
            .map(|way| (way.corners.as_slice(), way.outcome))
    }

    /// Forgets the way of `key`: the body stopped, died or left.
    pub fn forget(&mut self, key: K) {
        self.ways.remove(&key);
    }

    /// Where the body `key` at `from` walks this tick on its way to `goal` (both feet), over the
    /// mesh of `nav` (see [the module](self)). `holds_at_end`: the body stands at the end of a partial
    /// way (a chase) instead of going on straight.
    pub fn steer(
        &mut self,
        nav: &dyn NavValidator,
        key: K,
        from: Vec3,
        goal: Vec3,
        holds_at_end: bool,
    ) -> Steer {
        let Some(mesh) = nav.mesh() else {
            self.ways.remove(&key);
            return Steer::Goal;
        };
        if nav.line_of_sight(from, goal) {
            self.ways.remove(&key);
            return Steer::Goal;
        }
        if let Some(way) = self.ways.get_mut(&key)
            && near(way.goal, goal)
        {
            if way.resume {
                way.resume = false;
                way.cut_short(nav, from);
            }
            if let Some(corner) = way.corner(from) {
                return Steer::Corner(corner);
            }
            // The way is walked and the goal is still out of reach.
            match way.outcome {
                PathOutcome::Partial if holds_at_end || way.waiting => return Steer::Hold,
                PathOutcome::Partial => return Steer::Goal,
                // A found way that ends short of a goal that moved: search again.
                PathOutcome::Found | PathOutcome::None | PathOutcome::Postponed => {}
            }
        }
        let mut corners = self
            .ways
            .remove(&key)
            .map(|way| way.corners)
            .unwrap_or_default();
        let max = self.limits.max_polygons;
        let outcome = self
            .finder
            .find(mesh, from, goal, max, &mut self.budget, &mut corners);
        match outcome {
            PathOutcome::Postponed => Steer::Hold,
            PathOutcome::None => Steer::Goal,
            PathOutcome::Found | PathOutcome::Partial => {
                let waiting =
                    self.finder.hit_limit() && self.search_off_the_tick(mesh, key, from, goal);
                let mut way = Way {
                    goal,
                    corners,
                    next: 0,
                    outcome,
                    waiting,
                    resume: false,
                };
                let step = way.corner(from).map_or(Steer::Hold, Steer::Corner);
                self.ways.insert(key, way);
                step
            }
        }
    }

    /// Starts the longer search of the way from `from` to `goal` on `spawn_blocking`; whether it runs.
    fn search_off_the_tick(&mut self, mesh: &Arc<NavMesh>, key: K, from: Vec3, goal: Vec3) -> bool {
        if self.running >= self.limits.long_searches {
            return false;
        }
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return false;
        };
        let mesh = Arc::clone(mesh);
        let answers = self.answers.clone();
        let polygons = self.limits.long_polygons;
        runtime.spawn_blocking(move || {
            let mut finder = PathFinder::new(polygons);
            let mut budget = PathBudget::new(u32::from(polygons));
            let mut corners = Vec::new();
            let outcome = finder.find(&mesh, from, goal, polygons, &mut budget, &mut corners);
            // The instance may have ended meanwhile.
            let _ = answers.send(LongAnswer {
                key,
                goal,
                outcome,
                corners,
            });
        });
        self.running = self.running.saturating_add(1);
        true
    }
}

/// Whether two goals are one for a way: at most [`REPATH_CM`] apart seen from above.
fn near(a: Vec3, b: Vec3) -> bool {
    a.truncate().distance(b.truncate()) <= REPATH_CM
}
