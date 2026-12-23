//! Server-side position sets (K94 P7, G-P2-11 c): the server places a unit (a correction, a town
//! return, a gate, a GM move, a channel or zone arrival). The client's next moves are measured from
//! the destination at the time of the set, never from where the unit was: the speed check's anchor
//! is re-seeded there and its move history restarts there ([`crate::movement::history`]), so the set
//! never counts as travel. Every server-side position set of Phase 2 goes through
//! [`server_set_position`].

use crate::effect::Effect;
use crate::movement::correction::CORRECTION_SELECTOR;
use crate::movement::{AcceptedMove, AnchorKind};
use crate::unit::UnitRef;
use glam::Vec3;
use std::time::Instant;

/// Where the server places a unit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    /// The destination.
    pub position: Vec3,
    /// The facing yaw in degrees; `None` keeps the unit's yaw.
    pub yaw_deg: Option<f32>,
}

impl Placement {
    /// The destination `position`, keeping the unit's yaw.
    pub const fn at(position: Vec3) -> Self {
        Self {
            position,
            yaw_deg: None,
        }
    }
}

/// Why the server places a unit, and the s2c 0x05 selector its message carries: the placement's
/// `debug` line names both (Task 26 diagnostics). Each path makes its own:
/// [`PlacementKind::CORRECTION`], [`PlacementKind::dev`], and
/// [`crate::teleport::TeleportKind::placement`] for a town return, a same-zone gate or a GM move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlacementKind {
    name: &'static str,
    selector: u8,
}

impl PlacementKind {
    /// The correction of a refused move ([`crate::movement::correction`]).
    pub const CORRECTION: Self = Self::new("correction", CORRECTION_SELECTOR);

    /// A placement named `name` whose message carries `selector`.
    pub const fn new(name: &'static str, selector: u8) -> Self {
        Self { name, selector }
    }

    /// The development command `dev_send_position` (Task 37), with the selector it chose.
    pub const fn dev(selector: u8) -> Self {
        Self::new("dev", selector)
    }

    /// The kind's name for logs.
    pub const fn as_str(self) -> &'static str {
        self.name
    }

    /// The s2c 0x05 selector the placement's message carries.
    pub const fn selector(self) -> u8 {
        self.selector
    }
}

/// The effects of placing `unit` at `to` at `now` (the tick's time): [`Effect::Placing`] (the
/// placement's `debug` line, from where the unit is to `to`), [`Effect::MoveTo`], then
/// [`Effect::SpeedAnchor`] with the destination at `now` as a placement: the anchor and the move
/// history restart there (K94 P7), client-move effects computed before it in the same tick are
/// dropped (the placement epoch) and the motion baseline resets (Task 21). The message that tells the client is the caller's: each path has
/// its own (the correction's s2c 0x05, a gate's teleport, a zone change's reconnect).
pub fn server_set_position(
    unit: UnitRef,
    to: Placement,
    kind: PlacementKind,
    now: Instant,
) -> [Effect; 3] {
    [
        Effect::Placing {
            unit,
            kind,
            to: to.position,
        },
        Effect::MoveTo {
            unit,
            position: to.position,
            yaw_deg: to.yaw_deg,
        },
        Effect::SpeedAnchor {
            unit,
            anchor: AcceptedMove {
                position: to.position,
                at: now,
            },
            kind: AnchorKind::Placement,
            epoch: None,
        },
    ]
}
