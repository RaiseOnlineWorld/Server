//! The way around an obstacle (Phase 8 Task 18; K18): A* over the polygons of a level's
//! [`NavMesh`], then the shortest line through the portals it crossed (the "funnel").
//!
//! **Pure.** Nothing here reads a clock, a map of the instance or a random number: the same mesh and
//! the same two points give the same way. [`PathFinder`] only keeps its lists between searches, so a
//! search allocates nothing once they have grown.
//!
//! **Bounded (R-ARCH-1).** A search opens at most its `max_polygons` polygons and gives up with the
//! way to the nearest point it reached. [`PathBudget`] is what one instance may open in one tick: a
//! search that might not fit is not begun ([`PathOutcome::Postponed`]) and the caller asks again
//! next tick. A search never runs over several ticks and never waits.
//!
//! **Heights.** Points are at the height of the feet. A corner of the way has the mesh's height
//! there, which only names the floor; every step still lands on the ground of
//! [`crate::nav::GroundHeight`].

use std::cmp::Ordering;
use std::collections::hash_map::Entry;
use std::collections::{BinaryHeap, HashMap};

use glam::{DVec3, Vec3};
use ro_content::navmesh::{Portal, turn};
use ro_content::{NavMesh, PolyRef};

/// The most polygons one search opens (guessed; the plan's Task 18). A cell of 988 cm has 11 detail
/// triangles on average in build 2026-12-04, so at most as many polygons.
pub const MAX_POLYGONS: u16 = 256;
/// The polygons all searches of one instance open in one tick (guessed): four full searches, or
/// some dozens of short ones.
pub const POLYGONS_PER_TICK: u32 = 1024;
/// How far from the mesh a start or a goal may be, cm (guessed): a body pushed off it, a player on a
/// rock.
pub const SNAP_CM: f64 = 300.0;

/// Nodes a search keeps for each polygon it may open: its neighbours, most of them seen twice.
const NODES_PER_POLYGON: usize = 4;
/// The parent of the first node.
const NO_PARENT: usize = usize::MAX;

/// What a search found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathOutcome {
    /// The way leads to the goal, or to the point of the mesh nearest to it.
    Found,
    /// The goal was not reached, because no way leads there or the search hit its limit; the way
    /// leads to the nearest point that was.
    Partial,
    /// No way: an end is too far from the mesh, or nothing is nearer to the goal than the start.
    None,
    /// Not searched: the tick's budget is used up. Ask again next tick.
    Postponed,
}

/// The polygons the searches of one tick may still open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathBudget {
    left: u32,
}

impl PathBudget {
    /// A full budget of `polygons`, made at the start of a tick.
    pub const fn new(polygons: u32) -> Self {
        Self { left: polygons }
    }

    /// What is left.
    pub const fn left(&self) -> u32 {
        self.left
    }
}

/// One polygon a search has seen.
#[derive(Debug, Clone, Copy)]
struct Node {
    polygon: PolyRef,
    /// The node it was entered from; [`NO_PARENT`] for the first.
    parent: usize,
    /// The portal it was entered through.
    portal: Portal,
    /// Where the search stands in it: the middle of that portal.
    at: DVec3,
    /// The way from the start to `at`.
    cost: f64,
    /// Whether it was opened: its way is final.
    closed: bool,
}

/// A node that waits to be opened.
#[derive(Debug, Clone, Copy)]
struct Open {
    /// The way so far and the straight rest.
    total: f64,
    /// The way so far, to tell an entry a better one replaced.
    cost: f64,
    node: usize,
}

impl PartialEq for Open {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Open {}

impl PartialOrd for Open {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Open {
    /// The heap gives its greatest first: the smallest total, then the node seen first.
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .total
            .total_cmp(&self.total)
            .then_with(|| other.node.cmp(&self.node))
            .then_with(|| other.cost.total_cmp(&self.cost))
    }
}

/// Searches ways. One per instance, kept between ticks for its lists.
#[derive(Debug, Default)]
pub struct PathFinder {
    nodes: Vec<Node>,
    by_polygon: HashMap<PolyRef, usize>,
    open: BinaryHeap<Open>,
    portals: Vec<Portal>,
    /// Whether the last search stopped at its limit before it reached the goal.
    limited: bool,
}

impl PathFinder {
    /// A finder with room for a search of `max_polygons`.
    pub fn new(max_polygons: u16) -> Self {
        let nodes = usize::from(max_polygons) * NODES_PER_POLYGON;
        Self {
            nodes: Vec::with_capacity(nodes),
            by_polygon: HashMap::with_capacity(nodes),
            open: BinaryHeap::with_capacity(nodes),
            portals: Vec::with_capacity(usize::from(max_polygons) + 1),
            limited: false,
        }
    }

    /// Whether the last search opened all the polygons it was allowed without reaching the goal: a
    /// [`PathOutcome::Partial`] that a longer search might turn into a way (`steer`'s searches off
    /// the tick). `false` after a search that found its goal, had none or was not begun.
    pub fn hit_limit(&self) -> bool {
        self.limited
    }

    /// The way from `from` to `to` (feet) over `mesh`: `way` is emptied and gets the corners to walk
    /// to one after the other, without the start, the goal last. It stays empty for
    /// [`PathOutcome::None`] and [`PathOutcome::Postponed`]. Opens at most `max_polygons` and takes
    /// them from `budget`, at least one for each search.
    pub fn find(
        &mut self,
        mesh: &NavMesh,
        from: Vec3,
        to: Vec3,
        max_polygons: u16,
        budget: &mut PathBudget,
        way: &mut Vec<Vec3>,
    ) -> PathOutcome {
        way.clear();
        self.limited = false;
        if budget.left < u32::from(max_polygons.max(1)) {
            return PathOutcome::Postponed;
        }
        budget.left -= 1;
        let ends = mesh
            .nearest(from.as_dvec3(), SNAP_CM)
            .zip(mesh.nearest(to.as_dvec3(), SNAP_CM));
        let Some(((first, start), (last, goal))) = ends else {
            return PathOutcome::None;
        };
        let (reached, opened) = self.search(mesh, (first, start), (last, goal), max_polygons);
        self.limited = matches!(reached, Reached::Nearest(_)) && opened >= u32::from(max_polygons);
        // The first polygon was taken above.
        budget.left = budget.left.saturating_sub(opened.saturating_sub(1));
        let (outcome, end) = match reached {
            Reached::Goal(node) => (PathOutcome::Found, Some((node, goal))),
            Reached::Nearest(node) => {
                let end = self
                    .nodes
                    .get(node)
                    .and_then(|n| mesh.closest_point(n.polygon, goal));
                (PathOutcome::Partial, end.map(|end| (node, end)))
            }
        };
        let Some((node, end)) = end else {
            return PathOutcome::None;
        };
        if outcome == PathOutcome::Partial
            && end.distance_squared(goal) >= start.distance_squared(goal)
        {
            return PathOutcome::None;
        }
        self.collect_portals(node);
        pull(start, end, &self.portals, way);
        outcome
    }

    /// A* from `start` to `goal`: the node it ended in and how many polygons it opened.
    fn search(
        &mut self,
        mesh: &NavMesh,
        (first, start): (PolyRef, DVec3),
        (last, goal): (PolyRef, DVec3),
        max_polygons: u16,
    ) -> (Reached, u32) {
        self.nodes.clear();
        self.by_polygon.clear();
        self.open.clear();
        self.nodes.push(Node {
            polygon: first,
            parent: NO_PARENT,
            portal: Portal {
                target: first,
                left: start,
                right: start,
            },
            at: start,
            cost: 0.0,
            closed: false,
        });
        self.by_polygon.insert(first, 0);
        self.open.push(Open {
            total: start.distance(goal),
            cost: 0.0,
            node: 0,
        });
        let mut nearest = (f64::INFINITY, 0);
        let mut opened = 0;
        while let Some(Open { cost, node, .. }) = self.open.pop() {
            let Some(current) = self.nodes.get_mut(node) else {
                continue;
            };
            // A better way to it was opened, or waits, instead of this entry.
            if current.closed || cost > current.cost {
                continue;
            }
            if opened >= u32::from(max_polygons) {
                break;
            }
            current.closed = true;
            opened += 1;
            let current = *current;
            if current.polygon == last {
                return (Reached::Goal(node), opened);
            }
            let rest = mesh
                .closest_point(current.polygon, goal)
                .map_or(f64::INFINITY, |point| point.distance_squared(goal));
            if rest < nearest.0 {
                nearest = (rest, node);
            }
            for portal in mesh.portals(current.polygon) {
                self.see(portal, node, &current, (last, goal), max_polygons);
            }
        }
        (Reached::Nearest(nearest.1), opened)
    }

    /// Notes the polygon behind `portal` of `current`, unless a way at least as short is known or
    /// the lists are full.
    fn see(
        &mut self,
        portal: Portal,
        parent: usize,
        current: &Node,
        (last, goal): (PolyRef, DVec3),
        max_polygons: u16,
    ) {
        let at = portal.middle();
        let cost = current.cost + current.at.distance(at);
        let found = Node {
            polygon: portal.target,
            parent,
            portal,
            at,
            cost,
            closed: false,
        };
        let limit = usize::from(max_polygons) * NODES_PER_POLYGON;
        let node = match self.by_polygon.entry(portal.target) {
            Entry::Occupied(entry) => {
                let index = *entry.get();
                match self.nodes.get_mut(index) {
                    Some(known) if !known.closed && cost < known.cost => *known = found,
                    _ => return,
                }
                index
            }
            // The goal's polygon is always taken: the search is about to end.
            Entry::Vacant(entry) if self.nodes.len() < limit || portal.target == last => {
                let index = self.nodes.len();
                entry.insert(index);
                self.nodes.push(found);
                index
            }
            Entry::Vacant(_) => return,
        };
        self.open.push(Open {
            total: cost + at.distance(goal),
            cost,
            node,
        });
    }

    /// The portals from the start to `node`, in the order they are walked through.
    fn collect_portals(&mut self, node: usize) {
        self.portals.clear();
        let mut next = node;
        // A parent was opened before its child, so the chain is no longer than the list.
        for _ in 0..self.nodes.len() {
            let Some(node) = self.nodes.get(next) else {
                break;
            };
            if node.parent == NO_PARENT {
                break;
            }
            self.portals.push(node.portal);
            next = node.parent;
        }
        self.portals.reverse();
    }
}

/// Where a search ended.
#[derive(Debug, Clone, Copy)]
enum Reached {
    /// In the goal's polygon.
    Goal(usize),
    /// Elsewhere: the opened node whose polygon comes nearest to the goal.
    Nearest(usize),
}

/// The shortest line from `start` to `end` through `portals`, its corners appended to `way` ("simple
/// stupid funnel", M. Mononen 2010). Looking from the last corner, `left` and `right` are the sides
/// of the opening all portals so far leave; when a portal lies wholly beside it, the line bends
/// around that side.
fn pull(start: DVec3, end: DVec3, portals: &[Portal], way: &mut Vec<Vec3>) {
    // The opening past every portal is the goal itself.
    let sides = |index: usize| match portals.get(index) {
        Some(portal) => (portal.left, portal.right),
        None => (end, end),
    };
    let mut corner = start;
    let (mut left, mut right) = (start, start);
    let (mut left_at, mut right_at) = (0, 0);
    let mut index = 0;
    while index <= portals.len() {
        let (next_left, next_right) = sides(index);
        // The right side moves left, or stays.
        if side(corner, right, next_right) >= 0.0 {
            let turned = side(corner, left, next_right);
            if same(corner, left) || turned < 0.0 || (same(corner, right) && turned <= 0.0) {
                (right, right_at) = (next_right, index);
            } else {
                push(way, left);
                corner = left;
                index = left_at + 1;
                (right, right_at) = (corner, left_at);
                continue;
            }
        }
        // The left side moves right, or stays.
        if side(corner, left, next_left) <= 0.0 {
            let turned = side(corner, right, next_left);
            if same(corner, right) || turned > 0.0 || (same(corner, left) && turned >= 0.0) {
                (left, left_at) = (next_left, index);
            } else {
                push(way, right);
                corner = right;
                index = right_at + 1;
                (left, left_at) = (corner, right_at);
                continue;
            }
        }
        index += 1;
    }
    push(way, end);
}

/// On which side of the line `from` to `to` the point lies seen from above: positive left of it.
fn side(from: DVec3, to: DVec3, point: DVec3) -> f64 {
    turn(from.truncate(), to.truncate(), point.truncate())
}

/// Whether two points are one seen from above.
fn same(a: DVec3, b: DVec3) -> bool {
    a.truncate() == b.truncate()
}

/// Appends a corner, unless the way already ends there.
fn push(way: &mut Vec<Vec3>, corner: DVec3) {
    let corner = corner.as_vec3();
    if way
        .last()
        .is_none_or(|last| last.truncate() != corner.truncate())
    {
        way.push(corner);
    }
}
