//! What the log tells about a refused cast (Phase 4 Task 23, round 2): how far the target was, how far
//! the caster came since it opened the cast and how long that was, so that a player's "the server refused
//! my shot" can be read from the `debug` log.

use std::time::Instant;

use super::cast::{CastTarget, Caster};
use crate::combat::validate::distance_m;
use crate::instance::InstanceView;

/// The numbers of one refusal; a number that does not exist is not written.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RefusalReport {
    /// To the named unit or ground point, m.
    pub distance_m: Option<f32>,
    /// From where the caster opened its cast, cm.
    pub way_cm: Option<f32>,
    /// Since the caster opened its cast.
    pub since_open_ms: Option<u64>,
}

impl RefusalReport {
    /// The numbers of a cast of `caster` at `target` refused at `now`.
    pub fn of(
        view: &InstanceView<'_>,
        caster: &Caster<'_>,
        target: CastTarget,
        now: Instant,
    ) -> Self {
        let at = caster.unit.position;
        let to = match target {
            CastTarget::Unit(unit) => view.unit(unit).map(|u| u.position),
            CastTarget::Ground(point) => Some(point),
            CastTarget::Caster | CastTarget::Unknown | CastTarget::Aimless => None,
        };
        let open = caster.unit.combat.open_cast;
        Self {
            distance_m: to.map(|to| distance_m(at, to)),
            way_cm: open.map(|cast| cast.rest.way_cm(at)),
            since_open_ms: open.map(|cast| {
                let since = now.saturating_duration_since(cast.opened_at);
                u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
            }),
        }
    }
}
