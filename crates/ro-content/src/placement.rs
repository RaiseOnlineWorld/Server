//! Placement at a start or teleport point (K98 O-3): a new character's first spawn, a respawn, a return
//! to town and every teleport to a point land at a random point within the point's `RandomRadius`
//! around its centre; where several points qualify, one is drawn first ([`choose_point`], K122 G1/G2).
//! The randomness is injected (R-ARCH-8), so tests fix it.
//!
//! How the point is drawn is guessed (`docs/phase-1/guessed-values.md`): uniformly over the disc of the
//! radius in the horizontal plane (UE X/Y), the height of the centre kept. The client does not show
//! the server's choice (character-values.md §3d).

use std::f32::consts::TAU;

use glam::Vec3;
use rand::RngExt;

/// A point uniformly distributed over the horizontal disc of `radius_cm` around `center` (the height
/// of `center` is kept). A radius that is not a positive finite number gives `center` itself.
pub fn random_point_within(center: Vec3, radius_cm: f32, rng: &mut impl rand::Rng) -> Vec3 {
    if !(radius_cm.is_finite() && radius_cm > 0.0) {
        return center;
    }
    // sqrt of a uniform fraction: equal area, equal chance (a uniform distance would crowd the centre).
    let distance = radius_cm * rng.random_range(0.0_f32..1.0).sqrt();
    let angle = rng.random_range(0.0_f32..TAU);
    Vec3::new(
        center.x + distance * angle.cos(),
        center.y + distance * angle.sin(),
        center.z,
    )
}

/// One of `points`, each with the same chance; `None` if there is none. Where a nation has several
/// town points in a level or a gate destination several arrival points (L_Dorion `OrcCamp`: six), the
/// server draws one this way and then a spot within its radius with [`random_point_within`] (K122
/// G1/G2, guessed: no capture shows which point the official server takes).
pub fn choose_point<T: Copy>(points: &[T], rng: &mut impl rand::Rng) -> Option<T> {
    if points.is_empty() {
        return None;
    }
    points.get(rng.random_range(0..points.len())).copied()
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::SmallRng;

    use super::*;

    const CENTER: Vec3 = Vec3::new(-103_610.45, -2891.3936, -56.871857);

    #[test]
    fn every_point_lies_within_the_radius_at_the_height_of_the_centre() {
        let mut rng = SmallRng::seed_from_u64(7);
        let radius = 1880.2515;
        // One f32 rounding of each coordinate sum: at most one unit in the last place of the centre's
        // largest coordinate per axis (spec 6.4: f32 inside the server).
        let rounding = 2.0 * CENTER.abs().max_element() * f32::EPSILON;
        let mut beyond_half = 0;
        for _ in 0..1000 {
            let p = random_point_within(CENTER, radius, &mut rng);
            let horizontal = (p - CENTER).truncate().length();
            assert!(horizontal <= radius + rounding, "{horizontal}");
            assert_eq!(p.z, CENTER.z);
            if horizontal > radius / 2.0 {
                beyond_half += 1;
            }
        }
        // Uniform over the area: 3/4 of the points lie beyond half the radius (750 of 1000, standard
        // deviation 14). A uniform distance would put only half there; 600 separates the two shapes by
        // more than ten deviations.
        assert!(beyond_half > 600, "{beyond_half}");
    }

    #[test]
    fn the_same_seed_gives_the_same_point() {
        let a = random_point_within(CENTER, 1236.185, &mut SmallRng::seed_from_u64(42));
        let b = random_point_within(CENTER, 1236.185, &mut SmallRng::seed_from_u64(42));
        assert_eq!(a, b);
        assert_ne!(a, CENTER);
    }

    #[test]
    fn every_point_can_be_chosen_and_none_is_chosen_from_nothing() {
        let mut rng = SmallRng::seed_from_u64(3);
        let points = ["LunaskarTown1", "LunaskarTown2", "LunaskarTown3"];
        let mut seen = [0_u32; 3];
        for _ in 0..300 {
            let chosen = choose_point(&points, &mut rng).unwrap();
            let index = points.iter().position(|p| *p == chosen).unwrap();
            seen[index] += 1;
        }
        // 100 expected each (standard deviation 8.2); 50 is more than six deviations below.
        assert!(seen.iter().all(|&n| n > 50), "{seen:?}");
        assert_eq!(choose_point::<&str>(&[], &mut rng), None);
    }

    #[test]
    fn no_radius_places_at_the_centre() {
        let mut rng = SmallRng::seed_from_u64(1);
        for radius in [0.0, -5.0, f32::NAN, f32::INFINITY] {
            assert_eq!(random_point_within(CENTER, radius, &mut rng), CENTER);
        }
    }
}
