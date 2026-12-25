//! Where the nodes stand (`RandomRadius` and `GetSpawnList` of the server's `NativeObjectBaseActor`,
//! `docs/phase-5/re-gathering.md` section 3): each at a random point of its kind that still has room, and at
//! a new one whenever it comes back. The level's own place of a node is only where its designers left it.

use std::collections::BTreeMap;

use glam::Vec3;
use rand::RngExt;
use ro_content::gathering::{GatheringNode, GatheringPoint};
use ro_content::placement::random_point_within;

/// How far from its point a node may stand, cm: the upper bound of the body's 500 ..= 1,000. Observed: up to
/// 955 for 120 places in Dorion.
pub const SPREAD_CM: f32 = 1_000.0;

/// Which point each node stands at, and where.
#[derive(Debug, Default)]
pub struct Places {
    /// By actor name: the index of the point, if it stands at one, and the location.
    stands: BTreeMap<String, (Option<usize>, Vec3)>,
}

impl Places {
    /// Where `node` stands.
    pub fn of(&self, node: &GatheringNode) -> Vec3 {
        self.stands
            .get(&node.actor_name)
            .map_or(node.placement.location_cm, |(_, at)| *at)
    }

    /// `node` stands nowhere: its point has room again.
    pub fn leave(&mut self, node: &GatheringNode) {
        self.stands.remove(&node.actor_name);
    }

    /// Moves `node` to a random spot at one of `points` that has room, else at any of its kind; it leaves its
    /// old point first. `ground` puts a spot, drawn around a point, on the ground. A node without a point
    /// goes to its place in the level. Where it stands then.
    pub fn settle(
        &mut self,
        node: &GatheringNode,
        points: &[GatheringPoint],
        rng: &mut impl rand::Rng,
        ground: impl Fn(Vec3, Vec3) -> Vec3,
    ) -> Vec3 {
        self.stands.remove(&node.actor_name);
        let mut taken: BTreeMap<usize, u32> = BTreeMap::new();
        for index in self.stands.values().filter_map(|(point, _)| *point) {
            let count = taken.entry(index).or_default();
            *count = count.saturating_add(1);
        }
        let of_kind = || {
            points
                .iter()
                .enumerate()
                .filter(|(_, point)| point.spawn_type == node.spawn_type)
        };
        let mut open: Vec<(usize, Vec3)> = of_kind()
            .filter(|(index, point)| taken.get(index).copied().unwrap_or(0) < point.capacity)
            .map(|(index, point)| (index, point.location))
            .collect();
        if open.is_empty() {
            open = of_kind()
                .map(|(index, point)| (index, point.location))
                .collect();
        }
        let chosen = if open.is_empty() {
            None
        } else {
            open.get(rng.random_range(0..open.len())).copied()
        };
        let stand = match chosen {
            Some((index, center)) => {
                let spot = random_point_within(center, SPREAD_CM, rng);
                (Some(index), ground(center, spot))
            }
            None => (None, node.placement.location_cm),
        };
        self.stands.insert(node.actor_name.clone(), stand);
        stand.1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use ro_protocol::enums::CraftSytemType;

    const KIND: i16 = 9;

    fn node(name: &str) -> GatheringNode {
        GatheringNode {
            spawn_type: KIND,
            ..GatheringNode::bare(name, CraftSytemType::Harvesting, Vec3::splat(-1.0))
        }
    }

    fn point(x: f32, spawn_type: i16, capacity: u32) -> GatheringPoint {
        GatheringPoint {
            location: Vec3::new(x, 0.0, 50.0),
            spawn_type,
            capacity,
        }
    }

    fn near(at: Vec3, x: f32) -> bool {
        at.truncate().distance(Vec3::new(x, 0.0, 0.0).truncate()) <= SPREAD_CM
    }

    #[test]
    fn nodes_fill_the_points_of_their_kind_up_to_their_room() {
        let points = [
            point(0.0, KIND, 1),
            point(100_000.0, KIND, 2),
            point(200_000.0, KIND + 1, 9),
        ];
        let mut rng = rand::rngs::StdRng::seed_from_u64(7);
        for _ in 0..50 {
            let mut places = Places::default();
            let at: Vec<Vec3> = ["a", "b", "c"]
                .iter()
                .map(|name| places.settle(&node(name), &points, &mut rng, |_, spot| spot))
                .collect();
            let count = |x| at.iter().filter(|at| near(**at, x)).count();
            assert_eq!((count(0.0), count(100_000.0)), (1, 2), "{at:?}");
            // Every point is full: a fourth node still finds one of its kind.
            let fourth = places.settle(&node("d"), &points, &mut rng, |_, spot| spot);
            assert!(near(fourth, 0.0) || near(fourth, 100_000.0), "{fourth}");
        }
    }

    #[test]
    fn a_node_that_comes_back_leaves_its_point_and_takes_the_ground() {
        let points = [point(0.0, KIND, 1)];
        let mut rng = rand::rngs::StdRng::seed_from_u64(7);
        let mut places = Places::default();
        let first = places.settle(&node("a"), &points, &mut rng, |_, spot| spot);
        let again = places.settle(&node("a"), &points, &mut rng, |center, spot| {
            spot.with_z(center.z + 5.0)
        });
        assert_ne!(first.truncate(), again.truncate());
        assert_eq!((first.z, again.z), (50.0, 55.0));
        assert_eq!(places.of(&node("a")), again);
    }

    #[test]
    fn a_node_without_a_point_stays_where_the_level_has_it() {
        let mut rng = rand::rngs::StdRng::seed_from_u64(7);
        let points = [point(0.0, KIND + 1, 1)];
        let mut places = Places::default();
        let at = places.settle(&node("a"), &points, &mut rng, |_, spot| spot);
        assert_eq!(at, Vec3::splat(-1.0));
        assert_eq!(places.of(&node("b")), Vec3::splat(-1.0));
    }
}
