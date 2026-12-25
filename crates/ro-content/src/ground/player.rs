//! Where the server puts a player (K306: "take the ground heights from the maps, so that a town
//! return, gate, revive or teleport never leaves a character floating or below the ground";
//! `docs/phase-4/ground-height.md` section 9).
//!
//! A player's location is its capsule's centre, [`PLAYER_HALF_HEIGHT_CM`] above the surface it
//! stands on. Every position the server chooses for a player goes through one of three rules,
//! each built on the two rules of section 7c:
//!
//! - **A point** ([`GroundGrids::player_placed`]): a GM's position, a skill's destination. The
//!   placement rule at the point's own height: the highest layer at or below it plus the level's
//!   step, else the nearest. A point's height is a location (a player's, the 95 cm above its
//!   surface) or a level marker: every `PlayerTown_C` of build 2026-12-17 with ground lies -4 to
//!   799 cm above the layer this rule picks (section 9a), so the point's own height, not a feet
//!   height below it, is the reference.
//! - **A spot drawn in a point's `RandomRadius`** ([`GroundGrids::player_landing`]; K122 G1/G2):
//!   a town return, a gate, a town revive, a zone arrival, a new character. The point's own ground
//!   by the placement rule, then the layer under the spot nearest to that ground (as a spawn's spot,
//!   section 7c). The point's area is its `Sphere` component of radius `RandomRadius` (the level
//!   export): a layer farther than the radius above or below the point's ground is not in it, and
//!   a spot without a layer in it lands on the point's own ground instead. In the 2026-12-17 grids
//!   that is only the deep floor 193 m below the Dorion castle towns (two cells inside each of the
//!   four castle town points hold no other layer; section 9a); no other spot of any town point lies
//!   farther than 548 cm from its point's ground.
//! - **A step** ([`GroundGrids::player_stepped`]): a dash or a step back of a skill. The layer
//!   nearest to the feet at the new place (the movement rule), within the step's own reach.
//!
//! **No ground data.** A level without a grid keeps every position as given (guessed, registered:
//! every level a town point lies in has a grid in build 2026-12-17). The boot checks that guess
//! ([`GroundGrids::player_levels_without_ground`], P9-311): a level a zone loads that holds start
//! points without a loaded grid refuses a production boot. In a level with a grid a point outside it
//! or over a cell without a layer has no ground: the rules answer `None`, and the caller refuses the
//! move or draws among the other points. A player is never put in the air.

use glam::Vec3;

use super::GroundGrids;
use crate::zone::ZoneTable;

/// A level players land in without ground data (K306, P9-311): a zone loads it and it holds start
/// points (town, revive or gate arrival points), but no grid of it was loaded, so every position the
/// server chooses there keeps its point's height.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelWithoutGround {
    /// The level path.
    pub level: String,
    /// How many start points it holds.
    pub points: usize,
}

/// A player's location above the surface it stands on, cm. Observed: the median of the 375 walking
/// player states of the 2026-12-04 capture (`tests/golden/2026-12-04/tcp-frames.jsonl`, s2c
/// 0x02/0x02 of kind 0) above the layer of `L_Dorion.rozh` under them is 94.9 cm; the login point of
/// the same capture (-104668.70, -3132.21, -197.79) lies 94.2 cm above its terrain.
pub const PLAYER_HALF_HEIGHT_CM: f32 = 95.0;

impl GroundGrids {
    /// The levels of `zones` that players land in without ground data (P9-311): a zone loads the level,
    /// it holds start points, and no grid of it is loaded. In level path order.
    pub fn player_levels_without_ground(&self, zones: &ZoneTable) -> Vec<LevelWithoutGround> {
        zones
            .start_point_levels()
            .filter(|(level, points)| {
                !points.is_empty()
                    && zones.zones_of_level(level).next().is_some()
                    && self.level(level).is_none()
            })
            .map(|(level, points)| LevelWithoutGround {
                level: level.to_owned(),
                points: points.len(),
            })
            .collect()
    }

    /// The location of a player the server puts at the point `at` of `level` (K306): the placement
    /// rule at `at`'s own height, the player's half height above the layer. `at` itself when
    /// `level` is `None` or has no ground data; `None` outside the level's grid or over a cell
    /// without a layer.
    pub fn player_placed(&self, level: Option<&str>, at: Vec3) -> Option<Vec3> {
        let Some(ground) = level.and_then(|level| self.level(level)) else {
            return Some(at);
        };
        let surface = ground.ground_at(f64::from(at.x), f64::from(at.y), f64::from(at.z))?;
        standing(at, surface)
    }

    /// The location of a player that lands on `spot`, drawn within `radius_cm` of the point
    /// `center` of `level` (K122, K306): on the layer under `spot` nearest to the point's own ground
    /// (the placement rule at `center`), or on the point's own ground at `center` when the spot has
    /// no layer within `radius_cm` of that ground. `spot` itself when `level` is `None` or has no
    /// ground data; `None` when the point has no ground.
    pub fn player_landing(
        &self,
        level: Option<&str>,
        center: Vec3,
        radius_cm: f32,
        spot: Vec3,
    ) -> Option<Vec3> {
        let Some(ground) = level.and_then(|level| self.level(level)) else {
            return Some(spot);
        };
        let own = ground.ground_at(
            f64::from(center.x),
            f64::from(center.y),
            f64::from(center.z),
        )?;
        let at_spot = ground
            .step_at(f64::from(spot.x), f64::from(spot.y), f64::from(own))
            .filter(|&surface| f64::from(surface.abs_diff(own)) <= f64::from(radius_cm));
        match at_spot {
            Some(surface) => standing(spot, surface),
            None => standing(center, own),
        }
    }

    /// The location of a player that a step puts at `at` of `level` with its feet at `feet_z`: the
    /// layer under `at` nearest to the feet (the movement rule), the player's half height above it.
    /// `at` itself when `level` is `None` or has no ground data; `None` outside the grid, over a
    /// cell without a layer, or when that layer lies farther than `reach_cm` from the feet.
    pub fn player_stepped(
        &self,
        level: Option<&str>,
        at: Vec3,
        feet_z: f32,
        reach_cm: f32,
    ) -> Option<Vec3> {
        let Some(ground) = level.and_then(|level| self.level(level)) else {
            return Some(at);
        };
        let surface = ground.step_at(f64::from(at.x), f64::from(at.y), f64::from(feet_z))?;
        let rise = (f64::from(surface) - f64::from(feet_z)).abs();
        if rise <= f64::from(reach_cm) {
            standing(at, surface)
        } else {
            None
        }
    }
}

/// `at` with its height [`PLAYER_HALF_HEIGHT_CM`] above `surface`; `None` for a surface of 2^24 cm
/// or more in magnitude (in no grid), which `f32` would round.
fn standing(at: Vec3, surface: i32) -> Option<Vec3> {
    #[expect(
        clippy::cast_precision_loss,
        reason = "below 2^24 in magnitude, exact in f32"
    )]
    let surface =
        (surface.unsigned_abs() < (1 << f32::MANTISSA_DIGITS)).then_some(surface as f32)?;
    Some(at.with_z(surface + PLAYER_HALF_HEIGHT_CM))
}
