//! Fishing (group 14i, Phase 4 Task 32; `docs/phase-4/re-professions-server.md`): the fish
//! (`content.fish`), the rods (`content.fishing_rod`) and the fishing areas of the levels
//! (`content.map_fishing_area` with its fish, rods and spline). The official values the levels do not carry (the
//! Elite rod, the Haddar, Hagard and Death Valley weights, the Shrimp's experience) are laid over the imported rows
//! by [`official::apply`].

pub mod official;

use std::collections::BTreeMap;

use glam::{EulerRot, Quat, Vec3};
use ro_util::ItemId;

use crate::Rotation;
use crate::swept_area::SweptArea;

/// Points taken from the spline per segment.
const SAMPLES_PER_SEGMENT: u16 = 16;

/// One fish (`MMOFishInfo`).
#[derive(Debug, Clone, PartialEq)]
pub struct Fish {
    /// The object path of the asset, by which the client is told the fish.
    pub asset: String,
    /// `DropItem`: the item a catch gives.
    pub item: ItemId,
    /// `FishWeight`: the free weight a catch needs.
    pub weight: i32,
    /// `WatchMin`: seconds between the bite and the pull.
    pub pull_seconds: f32,
    /// `WatchRate`: the chance of the catch, percent.
    pub catch_percent: f32,
    /// `FishExp`.
    pub experience: f32,
}

/// One rod (`MMOFishEquip`).
#[derive(Debug, Clone, PartialEq)]
pub struct FishingRod {
    /// The object path of the asset.
    pub asset: String,
    /// `ItemId`.
    pub item: ItemId,
    /// `ItemLevel`: the fishing level it needs, and up to which tier it takes fish.
    pub level: i32,
    /// `MinWatchFishTime`, seconds.
    pub minimum_wait_s: f32,
    /// `MaxWatchFishTime`, seconds.
    pub maximum_wait_s: f32,
    /// `WachSpeedBonus`, percent.
    pub speed_percent: f32,
    /// `RateBonus`, percent points.
    pub catch_percent: f32,
    /// `XpBonus`, percent.
    pub experience_percent: f32,
}

/// One point of an area's spline, in the area's own space (`SplineCurves.Position`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplinePoint {
    /// `OutVal`.
    pub position: Vec3,
    /// `ArriveTangent`.
    pub arrive: Vec3,
    /// `LeaveTangent`.
    pub leave: Vec3,
}

/// The most often one fish lies in the draw of its tier.
const MAXIMUM_DROP_COUNT: u32 = 100;

/// The catch lists of an area: `Level1Drop` … `Level6Drop` (tiers 5 and 6 since build 2026-12-17, K264).
pub const FISH_TIERS: usize = 6;

/// The lowest rod `ItemLevel` of each tier above the first. Tiers 2 to 4 (10, 20, 30) are read from the
/// official tick (`0x145688E50`, `docs/phase-4/re-professions-server.md`). Tiers 5 and 6 (40, 50) are
/// `guessed` (P9-472, `docs/phase-8/guessed-values.md`): the 17.x client holds no draw (it is server-side,
/// `docs/phase-9/re-p9-472-fishing-tier-draw.md`), so the read steps of 10 go on. Every area of builds
/// 2026-12-23 and 17.0.1 has empty tiers 5 and 6, so the catch is the one of the read rule.
const TIER_FLOORS: [i32; FISH_TIERS - 1] = [10, 20, 30, 40, 50];

/// One fishing area of a level (`FishArea_C`).
#[derive(Debug, Clone, PartialEq)]
pub struct FishingArea {
    /// The actor name in the level.
    pub actor_name: String,
    /// `UseItem`: the bait; `None` = none is needed.
    pub bait: Option<ItemId>,
    /// `MaxPlayerPosses`.
    pub maximum_players: usize,
    /// The spline in the world, as a line of points.
    pub line: Vec<Vec3>,
    /// The area itself: the mesh `FishAreaSplineBox` swept along the spline (P9-087); `None` for a spline of
    /// fewer than two points.
    pub volume: Option<SweptArea>,
    /// `EquipItem`: the rods it takes, by asset, in order.
    pub rods: Vec<String>,
    /// `Level1Drop` … `Level6Drop`: fish assets with their `DropCount`.
    pub fish: [Vec<(String, u32)>; FISH_TIERS],
}

impl FishingArea {
    /// The horizontal distance of `at` from the area's spline; `None` without one.
    pub fn distance(&self, at: Vec3) -> Option<f32> {
        let flat = |v: Vec3| v.truncate();
        let at = flat(at);
        let point = self.line.first().map(|only| flat(*only).distance(at));
        self.line
            .windows(2)
            .filter_map(|pair| {
                let [from, to] = pair else { return None };
                let (from, to) = (flat(*from), flat(*to));
                let along = to - from;
                let length = along.length_squared();
                let share = if length > 0.0 {
                    ((at - from).dot(along) / length).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                Some((from + along * share).distance(at))
            })
            .chain(point)
            .min_by(f32::total_cmp)
    }

    /// The fish a rod of `level` may catch, with how often each lies in the draw. The tick picks the
    /// list of the rod's tier (`TIER_FLOORS`: below 10, 20, 30, 40, 50, above), and `BeginPlay`
    /// (`0x1456734D0`) fills the list of each tier with its own fish, `DropCount` (1 ..= 100) times each,
    /// and all of the tier below. (`LevelNShuffle` repeats a tier's own fish; every area has its default, 1.)
    pub fn catchable(&self, level: i32) -> impl Iterator<Item = (&str, u32)> {
        let tiers = 1 + TIER_FLOORS.iter().filter(|floor| level >= **floor).count();
        self.fish
            .iter()
            .take(tiers)
            .flatten()
            .map(|(fish, count)| (fish.as_str(), (*count).clamp(1, MAXIMUM_DROP_COUNT)))
    }
}

/// The turn of an `FRotator`: roll about X, pitch about Y, yaw about Z; UE's pitch and roll turn the other way
/// round than the right-handed angles.
pub(crate) fn turn_of(rotation: Rotation) -> Quat {
    Quat::from_euler(
        EulerRot::ZYX,
        rotation.yaw_deg.to_radians(),
        -rotation.pitch_deg.to_radians(),
        -rotation.roll_deg.to_radians(),
    )
}

/// The world points of a spline placed at `location` with `rotation` and `scale`.
pub fn spline_line(
    points: &[SplinePoint],
    location: Vec3,
    rotation: Rotation,
    scale: Vec3,
) -> Vec<Vec3> {
    let turn = turn_of(rotation);
    let world = |local: Vec3| location + turn * (local * scale);
    let mut line: Vec<Vec3> = points
        .first()
        .map(|p| world(p.position))
        .into_iter()
        .collect();
    for pair in points.windows(2) {
        let [from, to] = pair else { continue };
        for step in 1..=SAMPLES_PER_SEGMENT {
            let t = f32::from(step) / f32::from(SAMPLES_PER_SEGMENT);
            line.push(world(from.position.hermite_to(
                from.leave,
                to.position,
                to.arrive,
                t,
            )));
        }
    }
    line
}

/// The cubic Hermite curve of `FMath::CubicInterp`.
trait Hermite {
    fn hermite_to(self, leave: Self, to: Self, arrive: Self, t: f32) -> Self;
}

impl Hermite for Vec3 {
    fn hermite_to(self, leave: Self, to: Self, arrive: Self, t: f32) -> Self {
        let (t2, t3) = (t * t, t * t * t);
        self * (2.0 * t3 - 3.0 * t2 + 1.0)
            + leave * (t3 - 2.0 * t2 + t)
            + arrive * (t3 - t2)
            + to * (3.0 * t2 - 2.0 * t3)
    }
}

/// The fish, the rods and the areas.
#[derive(Debug, Default)]
pub struct FishingTable {
    fish: BTreeMap<String, Fish>,
    rods: BTreeMap<String, FishingRod>,
    areas: BTreeMap<String, Vec<FishingArea>>,
}

impl FishingTable {
    /// The table of the rows; `areas` are `(level_path, area)`.
    pub fn new(
        fish: impl IntoIterator<Item = Fish>,
        rods: impl IntoIterator<Item = FishingRod>,
        areas: impl IntoIterator<Item = (String, FishingArea)>,
    ) -> Self {
        let mut by_level: BTreeMap<String, Vec<FishingArea>> = BTreeMap::new();
        for (level, area) in areas {
            by_level.entry(level).or_default().push(area);
        }
        Self {
            fish: fish.into_iter().map(|f| (f.asset.clone(), f)).collect(),
            rods: rods.into_iter().map(|r| (r.asset.clone(), r)).collect(),
            areas: by_level,
        }
    }

    /// The fish of the asset `asset`.
    pub fn fish(&self, asset: &str) -> Option<&Fish> {
        self.fish.get(asset)
    }

    /// The rod of the asset `asset`.
    pub fn rod(&self, asset: &str) -> Option<&FishingRod> {
        self.rods.get(asset)
    }

    /// The area `actor_name` of the level `level_path`.
    pub fn area(&self, level_path: &str, actor_name: &str) -> Option<&FishingArea> {
        self.areas
            .get(level_path)?
            .iter()
            .find(|area| area.actor_name == actor_name)
    }

    /// Every area with its level.
    pub fn areas(&self) -> impl Iterator<Item = (&str, &FishingArea)> {
        self.areas
            .iter()
            .flat_map(|(level, areas)| areas.iter().map(move |area| (level.as_str(), area)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn straight(rotation: Rotation, scale: Vec3) -> Vec<Vec3> {
        let along = Vec3::new(1_000.0, 0.0, 0.0);
        let point = |position| SplinePoint {
            position,
            arrive: along,
            leave: along,
        };
        spline_line(
            &[point(Vec3::ZERO), point(along)],
            Vec3::new(500.0, 0.0, 10.0),
            rotation,
            scale,
        )
    }

    fn area(line: Vec<Vec3>) -> FishingArea {
        let tier = |name: &str| vec![(name.to_owned(), 1)];
        FishingArea {
            actor_name: "FishArea1".to_owned(),
            bait: None,
            maximum_players: 100,
            line,
            volume: None,
            rods: Vec::new(),
            fish: [
                tier("1"),
                tier("2"),
                tier("3"),
                tier("4"),
                Vec::new(),
                Vec::new(),
            ],
        }
    }

    #[test]
    fn the_spline_is_placed_by_the_actors_transform() {
        let turned = Rotation {
            pitch_deg: 0.0,
            yaw_deg: 90.0,
            roll_deg: 0.0,
        };
        let line = straight(turned, Vec3::new(2.0, 1.0, 1.0));
        assert_eq!(line.len(), 17);
        assert!(line[0].distance(Vec3::new(500.0, 0.0, 10.0)) < 0.01);
        assert!(line[16].distance(Vec3::new(500.0, 2_000.0, 10.0)) < 0.01);
    }

    #[test]
    fn the_distance_is_measured_to_the_line_and_not_to_its_height() {
        let none = Rotation {
            pitch_deg: 0.0,
            yaw_deg: 0.0,
            roll_deg: 0.0,
        };
        let area = area(straight(none, Vec3::ONE));
        for (at, distance) in [
            (Vec3::new(900.0, 300.0, 5_000.0), 300.0),
            (Vec3::new(1_900.0, 0.0, 0.0), 400.0),
            (Vec3::new(500.0, 0.0, 0.0), 0.0),
        ] {
            let measured = area.distance(at).unwrap();
            assert!((measured - distance).abs() < 0.01, "{at}: {measured}");
        }
        assert_eq!(self::area(Vec::new()).distance(Vec3::ZERO), None);
    }

    #[test]
    fn a_rod_catches_the_fish_of_its_tier_and_of_every_tier_below() {
        let mut area = area(Vec::new());
        for (level, fish) in [
            (1, "1"),
            (9, "1"),
            (10, "12"),
            (20, "123"),
            (29, "123"),
            (30, "1234"),
            (50, "1234"),
        ] {
            let caught: String = area.catchable(level).map(|(name, _)| name).collect();
            assert_eq!(caught, fish, "{level}");
        }
        // The Protean Kingdom: no fish of the fourth tier, yet its rods catch the others.
        area.fish[3].clear();
        assert_eq!(area.catchable(40).count(), 3);
        // Tiers 5 and 6 (guessed floors 40 and 50, P9-472): empty in every shipped area, so a rod above
        // the fourth tier catches what the read rule gives; a fish there joins from its floor on.
        area.fish[3] = vec![("4".to_owned(), 1)];
        area.fish[4] = vec![("5".to_owned(), 1)];
        area.fish[5] = vec![("6".to_owned(), 1)];
        for (level, fish) in [(39, "1234"), (40, "12345"), (49, "12345"), (50, "123456")] {
            let caught: String = area.catchable(level).map(|(name, _)| name).collect();
            assert_eq!(caught, fish, "{level}");
        }
        area.fish[0] = vec![("rare".to_owned(), 0), ("common".to_owned(), 250)];
        let counts: Vec<u32> = area.catchable(1).map(|(_, count)| count).collect();
        assert_eq!(counts, [1, 100]);
    }
}
