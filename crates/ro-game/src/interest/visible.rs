//! The visible set of one viewer and its update (spec 9.5, K113 Q4).

use super::{InterestConfig, InterestRadius, PERCENT};
use crate::unit::UnitRef;
use glam::Vec3;
use std::cmp::Ordering;
use std::collections::BTreeSet;

/// The units one viewer sees, in [`UnitRef`] order (deterministic iteration). Changed only by
/// [`VisibleSet::apply`], in the apply phase (R-ARCH-2).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VisibleSet {
    units: BTreeSet<UnitRef>,
}

impl VisibleSet {
    /// Whether `unit` is visible.
    pub fn contains(&self, unit: UnitRef) -> bool {
        self.units.contains(&unit)
    }

    /// The number of visible units.
    pub fn len(&self) -> usize {
        self.units.len()
    }

    /// Whether nothing is visible.
    pub fn is_empty(&self) -> bool {
        self.units.is_empty()
    }

    /// The visible units in [`UnitRef`] order.
    pub fn iter(&self) -> impl Iterator<Item = UnitRef> + '_ {
        self.units.iter().copied()
    }

    /// Adds `unit`; `false` when it was already visible. Apply phase only.
    pub(crate) fn insert(&mut self, unit: UnitRef) -> bool {
        self.units.insert(unit)
    }

    /// Removes `unit`; `false` when it was not visible. Apply phase only.
    pub(crate) fn remove(&mut self, unit: UnitRef) -> bool {
        self.units.remove(&unit)
    }

    /// Applies an update of [`update_visible`]: removes the leaving units, adds the entering ones.
    pub fn apply(&mut self, diff: &VisibleDiff) {
        for unit in &diff.leave {
            self.units.remove(unit);
        }
        self.units.extend(diff.enter.iter().copied());
    }
}

impl FromIterator<UnitRef> for VisibleSet {
    fn from_iter<I: IntoIterator<Item = UnitRef>>(iter: I) -> Self {
        Self {
            units: iter.into_iter().collect(),
        }
    }
}

/// A unit a viewer may see: where it is, its class's interest radius, and whether its class is
/// always relevant (`bAlwaysRelevant`; none in Dorion, R-01).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Subject {
    /// The unit.
    pub unit: UnitRef,
    /// Its position.
    pub pos: Vec3,
    /// Its class's interest radius.
    pub radius: InterestRadius,
    /// Visible at any distance; never leaves.
    pub always_relevant: bool,
}

/// What changes in a viewer's [`VisibleSet`]: `enter` nearest first (ties by [`UnitRef`]),
/// `leave` in [`UnitRef`] order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VisibleDiff {
    /// The units that become visible, nearest first.
    pub enter: Vec<UnitRef>,
    /// The units that stop being visible.
    pub leave: Vec<UnitRef>,
}

impl VisibleDiff {
    /// Whether nothing changes.
    pub fn is_empty(&self) -> bool {
        self.enter.is_empty() && self.leave.is_empty()
    }
}

/// One subject that stays or becomes visible, with its rank keys.
#[derive(Debug, Clone, Copy)]
struct Ranked {
    always_relevant: bool,
    /// Whether the viewer already sees it.
    visible: bool,
    distance_sq: f64,
    /// The squared distance the cap ranks by: the distance itself for a newcomer, shrunk by the
    /// hysteresis factor for a visible subject (cap stickiness).
    rank_sq: f64,
    unit: UnitRef,
}

/// Nearest first, ties by [`UnitRef`].
fn by_distance(a: &Ranked, b: &Ranked) -> Ordering {
    a.distance_sq
        .total_cmp(&b.distance_sq)
        .then_with(|| a.unit.cmp(&b.unit))
}

/// The update of the visible set of a viewer at `viewer` that currently sees `current`, given
/// `subjects` (each unit at most once; the viewer itself is not a subject).
///
/// - A subject that is not visible enters while its squared distance is below its enter radius
///   squared (the engine's `NetCullDistanceSquared` rule).
/// - A visible subject stays while its distance is at most its exit radius
///   ([`InterestRadius::exit_cm`] with [`InterestConfig::hysteresis_pct`]; an exit radius beyond
///   `u32` saturates). Between the two radii nothing changes, so walking along the edge does not
///   flap.
/// - An always-relevant subject enters at any distance and never leaves; it is not cut by the cap,
///   but it takes a place in it.
/// - When more subjects qualify than [`InterestConfig::max_visible`], the nearest win. A visible
///   subject ranks as if it stood nearer by the hysteresis factor (its distance × 100 / (100 +
///   `hysteresis_pct`)), and wins an exact tie against a newcomer; other ties go by [`UnitRef`].
///   So two subjects whose distances cross near the cap's last place do not swap at every update
///   (cap stickiness, the same band as the radius hysteresis).
/// - A visible unit absent from `subjects` leaves (the caller passes every candidate within the
///   largest exit radius, and every always-relevant subject).
pub fn update_visible(
    current: &VisibleSet,
    viewer: Vec3,
    subjects: &[Subject],
    cfg: &InterestConfig,
) -> VisibleDiff {
    // A visible subject keeps its place in the cap until a newcomer is nearer by the hysteresis
    // factor: its squared distance is ranked shrunk by (100 / (100 + hysteresis_pct))^2.
    let keep = f64::from(PERCENT) / (f64::from(PERCENT) + f64::from(cfg.hysteresis_pct));
    let keep_sq = keep * keep;
    let mut kept: Vec<Ranked> = Vec::with_capacity(subjects.len());
    for subject in subjects {
        let distance_sq = (subject.pos - viewer).as_dvec3().length_squared();
        let visible = current.contains(subject.unit);
        let qualifies = subject.always_relevant
            || if visible {
                let exit = subject
                    .radius
                    .exit_cm(cfg.hysteresis_pct)
                    .unwrap_or(u32::MAX);
                distance_sq <= squared(exit)
            } else {
                distance_sq < squared(subject.radius.enter_cm)
            };
        if qualifies {
            kept.push(Ranked {
                always_relevant: subject.always_relevant,
                visible,
                distance_sq,
                rank_sq: if visible {
                    distance_sq * keep_sq
                } else {
                    distance_sq
                },
                unit: subject.unit,
            });
        }
    }

    let cap = usize::from(cfg.max_visible);
    if kept.len() > cap {
        // Always-relevant subjects first, then the nearest by rank distance, visible ones first on
        // a tie, then by unit.
        kept.sort_unstable_by(|a, b| {
            b.always_relevant
                .cmp(&a.always_relevant)
                .then_with(|| a.rank_sq.total_cmp(&b.rank_sq))
                .then_with(|| b.visible.cmp(&a.visible))
                .then_with(|| a.unit.cmp(&b.unit))
        });
        let always = kept.iter().take_while(|r| r.always_relevant).count();
        kept.truncate(cap.max(always));
    }

    let mut entering: Vec<Ranked> = kept
        .iter()
        .copied()
        .filter(|r| !current.contains(r.unit))
        .collect();
    entering.sort_unstable_by(by_distance);

    let mut staying: Vec<UnitRef> = kept.iter().map(|r| r.unit).collect();
    staying.sort_unstable();
    let leave = current
        .iter()
        .filter(|unit| staying.binary_search(unit).is_err())
        .collect();

    VisibleDiff {
        enter: entering.into_iter().map(|r| r.unit).collect(),
        leave,
    }
}

fn squared(radius_cm: u32) -> f64 {
    let r = f64::from(radius_cm);
    r * r
}
