//! Where a pet goes next (plan Phase 4 Task 13): pure, from positions alone.
//!
//! **Measured on the official server** (194 pick-ups of the user's own pet, `docs/phase-4/re-mount-pet.md`
//! section 24): the pet goes for the box nearest to itself at 600 cm/s, takes it from about 350 cm after
//! 0.18 s, goes on to the next one from there, one after the other, and follows its owner at 750 cm/s,
//! faster when it is far behind. These are facts (`udp.pet.*`); the distances of the follow are guessed
//! (`docs/phase-3/guessed-values.md`). Not built: the short walk an official pet takes about every ten
//! seconds beside a standing owner.
//!
//! Distances are horizontal, so a step in the ground between the pet and its goal does not count.

use std::time::{Duration, Instant};

use glam::Vec3;
use ro_protocol::facts;

use crate::loot::LootBoxId;
use crate::zone::channel_info::fact_u32;

/// A distance fact as `f32`: whole centimetres, exact below 2^24; beyond fails the build.
const fn fact_cm(value: i64) -> f32 {
    assert!(value >= 0 && value < 1 << 24, "fact not exact in f32");
    #[expect(
        clippy::cast_precision_loss,
        reason = "exact below 2^24, checked by the assert above"
    )]
    let v = value as f32;
    v
}

/// The speed of a following pet, cm/s (`udp.pet.follow_speed_cm_s`).
pub const FOLLOW_SPEED_CM_S: u32 = fact_u32(facts::UDP_PET_FOLLOW_SPEED_CM_S);
/// The speed of a pet far behind its owner, cm/s (`udp.pet.catch_up_speed_cm_s`).
pub const CATCH_UP_SPEED_CM_S: u32 = fact_u32(facts::UDP_PET_CATCH_UP_SPEED_CM_S);
/// The speed toward a box, cm/s (`udp.pet.fetch_speed_cm_s`).
pub const FETCH_SPEED_CM_S: u32 = fact_u32(facts::UDP_PET_FETCH_SPEED_CM_S);
/// How far behind its owner a called pet comes out (`udp.pet.spawn_distance_cm`).
pub const SPAWN_DISTANCE_CM: f32 = fact_cm(facts::UDP_PET_SPAWN_DISTANCE_CM);
/// How near to its owner a pet stops (`udp.pet.follow_distance_cm`).
pub const FOLLOW_DISTANCE_CM: f32 = fact_cm(facts::UDP_PET_FOLLOW_DISTANCE_CM);
/// How far its owner goes before a resting pet follows (`udp.pet.follow_start_cm`).
pub const FOLLOW_START_CM: f32 = fact_cm(facts::UDP_PET_FOLLOW_START_CM);
/// Beyond it a following pet runs at the catch-up speed (`udp.pet.catch_up_distance_cm`).
pub const CATCH_UP_DISTANCE_CM: f32 = fact_cm(facts::UDP_PET_CATCH_UP_DISTANCE_CM);
/// Beyond it the pet is placed beside its owner (`udp.pet.leash_cm`).
pub const LEASH_CM: f32 = fact_cm(facts::UDP_PET_LEASH_CM);
/// How far from itself a pet goes for a box (`udp.pet.loot_range_cm`, K238 (4)).
pub const LOOT_RANGE_CM: f32 = fact_cm(facts::UDP_PET_LOOT_RANGE_CM);
/// How near to a box the pet takes it (`udp.pet.take_distance_cm`).
pub const TAKE_DISTANCE_CM: f32 = fact_cm(facts::UDP_PET_TAKE_DISTANCE_CM);
/// How long it stands there before (`udp.pet.take_delay_ms`).
pub const TAKE_DELAY: Duration =
    Duration::from_millis(fact_u32(facts::UDP_PET_TAKE_DELAY_MS) as u64);

const _: () = assert!(
    SPAWN_DISTANCE_CM < FOLLOW_DISTANCE_CM
        && FOLLOW_DISTANCE_CM < FOLLOW_START_CM
        && FOLLOW_START_CM < CATCH_UP_DISTANCE_CM
        && CATCH_UP_DISTANCE_CM < LEASH_CM
        && LOOT_RANGE_CM + FOLLOW_START_CM < LEASH_CM,
    "the pet's distances are in order, and a box in the loot range lies inside the leash"
);

/// Whether a pet at `pet` is near enough to go for a box at `at`.
pub fn in_range(pet: Vec3, at: Vec3) -> bool {
    way_cm(pet, at) <= LOOT_RANGE_CM
}

/// What a pet is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Errand {
    /// It stands beside its owner.
    #[default]
    Rest,
    /// It walks after its owner.
    Follow,
    /// It walks to a box.
    Fetch(LootBoxId),
    /// It stands at a box and takes it at `due`.
    Take {
        /// The box.
        id: LootBoxId,
        /// When.
        due: Instant,
    },
}

/// A box the pet may fetch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Target {
    /// The box.
    pub id: LootBoxId,
    /// Where it stands.
    pub at: Vec3,
}

/// What a pet does in this tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Act {
    /// It stands.
    Stand,
    /// It walks toward `to` at `speed_cm_s`.
    Walk {
        /// The goal.
        to: Vec3,
        /// The speed, cm/s.
        speed_cm_s: u32,
    },
    /// It is placed beside its owner.
    Place,
    /// It takes the box.
    Take(LootBoxId),
}

/// The horizontal distance of two places, cm.
pub fn way_cm(a: Vec3, b: Vec3) -> f32 {
    (a - b).truncate().length()
}

/// The nearest of `boxes` to a pet at `pet`; the lower number of two as near (deterministic).
pub fn nearest(pet: Vec3, boxes: impl Iterator<Item = Target>) -> Option<Target> {
    boxes.min_by(|a, b| {
        way_cm(pet, a.at)
            .total_cmp(&way_cm(pet, b.at))
            .then(a.id.cmp(&b.id))
    })
}

/// The next step at `now` of a pet at `pet` on `errand` whose owner stands at `owner`. `boxes` are the
/// ones it may fetch now, none while its owner may not have it loot; a box that leaves the list on the
/// way (taken by hand, gone, out of range) ends the errand.
pub fn next(
    errand: Errand,
    pet: Vec3,
    owner: Vec3,
    mut boxes: impl Iterator<Item = Target>,
    now: Instant,
) -> (Errand, Act) {
    let behind = way_cm(pet, owner);
    // Not a number is no distance: the pet is put back.
    if behind.is_nan() || behind > LEASH_CM {
        return (Errand::Rest, Act::Place);
    }
    let target = match errand {
        Errand::Fetch(id) | Errand::Take { id, .. } => boxes.find(|b| b.id == id),
        Errand::Rest | Errand::Follow => nearest(pet, boxes),
    };
    if let Some(target) = target {
        return match errand {
            Errand::Take { due, .. } if now >= due => (Errand::Follow, Act::Take(target.id)),
            Errand::Take { .. } => (errand, Act::Stand),
            _ if way_cm(pet, target.at) <= TAKE_DISTANCE_CM => {
                let due = now.checked_add(TAKE_DELAY).unwrap_or(now);
                (Errand::Take { id: target.id, due }, Act::Stand)
            }
            _ => {
                let walk = Act::Walk {
                    to: target.at,
                    speed_cm_s: FETCH_SPEED_CM_S,
                };
                (Errand::Fetch(target.id), walk)
            }
        };
    }
    let rests =
        behind <= FOLLOW_DISTANCE_CM || (errand == Errand::Rest && behind <= FOLLOW_START_CM);
    if rests {
        return (Errand::Rest, Act::Stand);
    }
    let walk = Act::Walk {
        to: beside(pet, owner),
        speed_cm_s: if behind > CATCH_UP_DISTANCE_CM {
            CATCH_UP_SPEED_CM_S
        } else {
            FOLLOW_SPEED_CM_S
        },
    };
    (Errand::Follow, walk)
}

/// The place beside `owner` a pet at `pet` walks to: on the line between them, inside the follow
/// distance ([`crate::ai::stand_off`]).
fn beside(pet: Vec3, owner: Vec3) -> Vec3 {
    crate::ai::stand_off(pet, owner, FOLLOW_DISTANCE_CM)
}

/// Where a pet comes out or is put back: straight behind its owner, who faces `yaw_deg`, at
/// [`SPAWN_DISTANCE_CM`].
pub fn behind_owner(owner: Vec3, yaw_deg: f32) -> Vec3 {
    let (sin, cos) = yaw_deg.to_radians().sin_cos();
    owner - Vec3::new(cos, sin, 0.0) * SPAWN_DISTANCE_CM
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWNER: Vec3 = Vec3::new(-100_000.0, 2000.0, 95.0);
    const BOX: LootBoxId = LootBoxId(7);

    fn at(cm: f32) -> Vec3 {
        OWNER + Vec3::X * cm
    }

    fn target(id: u64, cm: f32) -> Target {
        Target {
            id: LootBoxId(id),
            at: at(cm),
        }
    }

    /// Every step of the tests at one time; the wait at a box takes its own.
    fn step(errand: Errand, pet_cm: f32, boxes: &[Target]) -> (Errand, Act) {
        step_at(errand, pet_cm, boxes, Instant::now())
    }

    fn step_at(errand: Errand, pet_cm: f32, boxes: &[Target], now: Instant) -> (Errand, Act) {
        next(errand, at(pet_cm), OWNER, boxes.iter().copied(), now)
    }

    fn speed(act: Act) -> Option<u32> {
        match act {
            Act::Walk { speed_cm_s, .. } => Some(speed_cm_s),
            _ => None,
        }
    }

    #[test]
    fn a_resting_pet_follows_only_once_its_owner_is_far_enough() {
        assert_eq!(step(Errand::Rest, 500.0, &[]), (Errand::Rest, Act::Stand));
        let (errand, act) = step(Errand::Rest, 501.0, &[]);
        assert_eq!((errand, speed(act)), (Errand::Follow, Some(750)));
        // On the way it goes on inside that distance, until it is beside its owner.
        let (errand, act) = step(Errand::Follow, 251.0, &[]);
        assert_eq!((errand, speed(act)), (Errand::Follow, Some(750)));
        assert_eq!(step(Errand::Follow, 250.0, &[]), (Errand::Rest, Act::Stand));
    }

    #[test]
    fn the_goal_of_a_follow_lies_inside_the_follow_distance() {
        let (_, act) = step(Errand::Follow, 1000.0, &[]);
        let Act::Walk { to, .. } = act else {
            panic!("walks");
        };
        assert_eq!(to, at(249.0));
        assert_eq!(
            next(
                Errand::Follow,
                to,
                OWNER,
                std::iter::empty(),
                Instant::now()
            ),
            (Errand::Rest, Act::Stand),
            "it rests where the walk ends"
        );
    }

    #[test]
    fn a_pet_far_behind_runs_and_one_beyond_the_leash_is_placed() {
        assert_eq!(speed(step(Errand::Follow, 1500.0, &[]).1), Some(750));
        assert_eq!(speed(step(Errand::Follow, 1501.0, &[]).1), Some(1182));
        assert_eq!(speed(step(Errand::Follow, 8000.0, &[]).1), Some(1182));
        for errand in [Errand::Rest, Errand::Follow, Errand::Fetch(BOX)] {
            assert_eq!(
                step(errand, 8001.0, &[target(7, 8001.0)]),
                (Errand::Rest, Act::Place)
            );
        }
        let lost = next(
            Errand::Rest,
            Vec3::NAN,
            OWNER,
            std::iter::empty(),
            Instant::now(),
        );
        assert_eq!(lost, (Errand::Rest, Act::Place));
    }

    #[test]
    fn it_walks_to_a_box_stands_there_and_takes_it() {
        let boxes = [target(7, 2000.0)];
        let (errand, act) = step(Errand::Rest, 200.0, &boxes);
        assert_eq!(errand, Errand::Fetch(BOX));
        assert_eq!(
            act,
            Act::Walk {
                to: at(2000.0),
                speed_cm_s: 600
            }
        );
        assert_eq!(step(errand, 1649.0, &boxes).0, errand, "not there yet");
        let now = Instant::now();
        let due = now + Duration::from_millis(180);
        let (errand, act) = step_at(errand, 1650.0, &boxes, now);
        assert_eq!((errand, act), (Errand::Take { id: BOX, due }, Act::Stand));
        let early = due - Duration::from_millis(1);
        assert_eq!(step_at(errand, 1650.0, &boxes, early), (errand, Act::Stand));
        assert_eq!(
            step_at(errand, 1650.0, &boxes, due),
            (Errand::Follow, Act::Take(BOX))
        );
        // One that a pet at rest stands beside needs no walk.
        assert!(matches!(
            step(Errand::Rest, 1700.0, &boxes),
            (Errand::Take { id: BOX, .. }, Act::Stand)
        ));
    }

    #[test]
    fn it_goes_on_from_box_to_box_and_then_back_to_its_owner() {
        // After a pick-up it does not come home first (194 official pick-ups).
        let next_box = [target(8, 3000.0)];
        assert_eq!(
            step(Errand::Follow, 1650.0, &next_box).0,
            Errand::Fetch(LootBoxId(8))
        );
        let (errand, act) = step(Errand::Follow, 1400.0, &[]);
        assert_eq!((errand, speed(act)), (Errand::Follow, Some(750)));
    }

    #[test]
    fn a_box_that_goes_ends_the_errand_and_another_does_not_divert_it() {
        let taking = Errand::Take {
            id: BOX,
            due: Instant::now(),
        };
        for errand in [Errand::Fetch(BOX), taking] {
            let (after, act) = step(errand, 1000.0, &[]);
            assert_eq!((after, speed(act)), (Errand::Follow, Some(750)));
        }
        let nearer = [target(8, 1500.0), target(7, 3000.0)];
        assert_eq!(
            step(Errand::Fetch(BOX), 1000.0, &nearer).0,
            Errand::Fetch(BOX)
        );
        assert_eq!(
            step(Errand::Fetch(BOX), 1000.0, &nearer[..1]).0,
            Errand::Follow
        );
    }

    #[test]
    fn it_goes_for_the_nearest_box_and_for_the_older_of_two() {
        let boxes = [target(9, 900.0), target(3, 600.0), target(5, -200.0)];
        assert_eq!(
            nearest(at(200.0), boxes.into_iter()),
            Some(target(3, 600.0))
        );
        assert_eq!(nearest(at(200.0), std::iter::empty()), None);
    }

    #[test]
    fn it_goes_for_a_box_within_60_m_of_itself() {
        assert!(in_range(at(200.0), at(6200.0)));
        assert!(!in_range(at(200.0), at(6201.0)));
        assert!(!in_range(Vec3::NAN, at(0.0)));
    }

    #[test]
    fn height_does_not_count() {
        let above = target(7, 50.0);
        let above = Target {
            at: above.at + Vec3::Z * 400.0,
            ..above
        };
        assert!(matches!(
            step(Errand::Fetch(BOX), 50.0, &[above]),
            (Errand::Take { id: BOX, .. }, Act::Stand)
        ));
    }

    #[test]
    fn it_comes_out_behind_its_owner_and_rests_there() {
        for yaw in [0.0, 90.0, -135.0] {
            let spot = behind_owner(OWNER, yaw);
            assert!((way_cm(spot, OWNER) - 200.0).abs() < 0.1, "{yaw}");
            assert_eq!(
                next(
                    Errand::Rest,
                    spot,
                    OWNER,
                    std::iter::empty(),
                    Instant::now()
                ),
                (Errand::Rest, Act::Stand)
            );
        }
        assert!(behind_owner(OWNER, 0.0).x < OWNER.x, "behind, not in front");
    }
}
