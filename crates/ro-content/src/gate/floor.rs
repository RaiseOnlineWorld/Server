//! The floor gates of a level with floors (Phase 5 Task 5c, K219 (2)): `content.map_floor_gate` and
//! `content.map_floor_gate_destination`. Narun Tower has 20 (`docs/phase-5/narun-tower.md`); client 17.0.1 gives
//! two of Blood Valley and two of Death Valley a GUID (content 0914, P9-539; Blood Valley's wait for the Five Clan
//! event, K397 (7)).
//!
//! **Levels of floors.** Only a gate whose row says `is_floor_level` makes its level one of floors
//! ([`GateTable::has_floors`]: landings kept to the ground, a fall caught; `ro_game::teleport::floor`): Narun Tower's.
//! The gates of an open map lead to their points without those rules (K397 (7)).
//!
//! A floor gate (`AbysActor_C`) answers the same request as an ordinary gate, c2s 0x05/0x03 with its
//! GUID and the menu index, but its menu names start points of its own level instead of
//! `DT_TeleportGateInfoDB` rows. What a destination is follows the Blueprint's `GetGateInfo`: the
//! point's location and radius, the point's `LvlMin` and `LvlMax`, the entry's zone number, cost 0.
//!
//! **Levels.** The lowest level is the point's. The highest is the larger of the point's and of the
//! highest level any gate lets into the level's zone (guessed): the points still say 70 and 71 while the
//! gates into the tower let in level 85. With the point's own number a player above it could enter and
//! then neither climb nor leave, for the way out carries such a number too.

use glam::Vec3;
use ro_util::{Gold, ZoneId};

use super::{
    Arrival, Gate, GateDestination, GateDestinationId, GateProblem, GateTable,
    SAME_ZONE_LEVEL_NUMBER, TeleportGate,
};
use crate::zone::{StartPoint, ZoneTable};
use crate::{ContentError, Nation};

/// A floor gate as the loader reads it: one `content.map_floor_gate` row with its menu.
#[derive(Debug, Clone, PartialEq)]
pub struct FloorGateActor {
    /// Package of the level the gate is placed in.
    pub level_path: String,
    /// Actor name in the level.
    pub actor_name: String,
    /// `GateGUID`, the text the client sends in c2s 0x05/0x03.
    pub gate_guid: String,
    /// Location of the gate actor, UE units (cm).
    pub position_cm: Vec3,
    /// `Nation`: the nation whose players use the gate.
    pub nation: Nation,
    /// `ClickDistance`, UE units (cm).
    pub click_distance_cm: f32,
    /// The gate's level is a level of floors (`is_floor_level`, K397 (7)): its landings keep to the ground and a fall
    /// below its lowest ground is caught. Narun Tower's gates; not those of an open map.
    pub is_floor_level: bool,
    /// `AbsList`, in menu order.
    pub targets: Vec<FloorTarget>,
}

/// One menu entry of a floor gate (`absStruct`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FloorTarget {
    /// `PlayerTown`: the actor name of a start point of the gate's level.
    pub start_point_name: String,
    /// `zoneNumber`: the zone the entry leads to, [`SAME_ZONE_LEVEL_NUMBER`] for a floor of the level.
    pub zone_number: i32,
}

/// The start point `actor_name` of the level.
pub(super) fn point<'z>(
    zones: &'z ZoneTable,
    level_path: &str,
    actor_name: &str,
) -> Option<&'z StartPoint> {
    zones
        .start_points(level_path)
        .iter()
        .find(|p| p.actor_name == actor_name)
}

impl GateTable {
    /// Adds the floor gates; `rows` are the `DT_TeleportGateInfoDB` rows (module documentation,
    /// "Levels").
    pub(crate) fn add_floor_gates(
        &mut self,
        actors: Vec<FloorGateActor>,
        rows: &[TeleportGate],
        zones: &ZoneTable,
    ) -> Result<(), ContentError> {
        for actor in actors {
            let problem = |problem: GateProblem| ContentError::Gate {
                level_path: actor.level_path.clone(),
                actor_name: actor.actor_name.clone(),
                problem,
            };
            let key = (actor.level_path.clone(), actor.gate_guid.clone());
            if self.gates.contains_key(&key) {
                return Err(problem(GateProblem::DuplicateGuid(actor.gate_guid.clone())));
            }
            let own_zone = zones
                .zones_of_level(&actor.level_path)
                .next()
                .ok_or_else(|| problem(GateProblem::LevelWithoutZone(actor.actor_name.clone())))?;
            let let_in = rows
                .iter()
                .filter(|row| row.level_number == own_zone.0)
                .map(|row| row.maximum_level)
                .max();
            let mut destinations = Vec::with_capacity(actor.targets.len());
            for target in &actor.targets {
                let name = &target.start_point_name;
                let point = point(zones, &actor.level_path, name)
                    .ok_or_else(|| problem(GateProblem::UnknownStartPoint(name.clone())))?;
                let (zone, arrival) = if target.zone_number == SAME_ZONE_LEVEL_NUMBER {
                    let arrival = Arrival::Floor {
                        level_path: actor.level_path.clone(),
                        actor_name: name.clone(),
                    };
                    if actor.is_floor_level {
                        self.floors
                            .entry(actor.level_path.clone())
                            .or_default()
                            .push(point.clone());
                    }
                    (own_zone, arrival)
                } else {
                    (ZoneId(target.zone_number), Arrival::ZoneStart)
                };
                destinations.push(GateDestinationId(self.destinations.len()));
                self.destinations.push(GateDestination {
                    name: name.clone(),
                    zone,
                    arrival,
                    minimum_level: point.minimum_level,
                    maximum_level: let_in.map_or(point.maximum_level, |highest| {
                        highest.max(point.maximum_level)
                    }),
                    cost: Gold(0),
                });
            }
            self.floor_gates += 1;
            self.floor_destinations += destinations.len();
            let gate = Gate {
                level_path: actor.level_path,
                actor_name: actor.actor_name,
                gate_guid: actor.gate_guid,
                position_cm: actor.position_cm,
                nation: actor.nation,
                click_distance_cm: actor.click_distance_cm,
                destinations,
            };
            self.gates.insert(key, gate);
        }
        Ok(())
    }

    /// The start points the level's floor gates lead to; a floor two gates lead to comes twice. Empty for
    /// a level without floors. Kept at load, so a lookup per client move scans nothing (R-RUST-7).
    pub fn floor_points(&self, level_path: &str) -> impl Iterator<Item = &StartPoint> {
        self.floors.get(level_path).into_iter().flatten()
    }

    /// Whether the level has floors (a floor gate leads to one).
    pub fn has_floors(&self, level_path: &str) -> bool {
        self.floors.contains_key(level_path)
    }

    /// Number of floor gates (`content.map_floor_gate`).
    pub fn floor_gate_count(&self) -> usize {
        self.floor_gates
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ValueStatus;
    use crate::zone::{LevelSelection, ZoneLevel};

    const TOWER: &str = "/Game/Maps/NarunTower/L_NarunTower";

    fn point_at(actor: &str, nation: Nation, levels: (i32, i32), level_number: i32) -> StartPoint {
        StartPoint {
            level_path: TOWER.to_owned(),
            actor_name: actor.to_owned(),
            location_cm: Vec3::ZERO,
            rotation_pitch_deg: 0.0,
            rotation_yaw_deg: 0.0,
            rotation_roll_deg: 0.0,
            town_nation: nation,
            random_radius_cm: 1000.0,
            nation,
            minimum_level: levels.0,
            maximum_level: levels.1,
            level_number,
            gate_name: String::new(),
            player_level_cap: 0,
        }
    }

    fn zones() -> ZoneTable {
        ZoneTable::new(
            vec![],
            vec![ZoneLevel {
                zone_id: ZoneId(19000),
                level_path: TOWER.to_owned(),
                map_name: None,
                level_selection: LevelSelection::Only,
                is_default: true,
                landing_level_number: None,
                row_status: ValueStatus::Verified,
            }],
            vec![
                point_at("Floor2", Nation::Karus, (30, 70), 0),
                point_at("HumanTown", Nation::Elmorad, (30, 70), 19000),
                point_at("PlayerTown_2", Nation::Karus, (1, 71), 0),
            ],
        )
    }

    fn way_in(maximum_level: i32) -> TeleportGate {
        TeleportGate {
            name: "NarunDungeons".to_owned(),
            minimum_level: 1,
            maximum_level,
            level_number: 19000,
            cost: Gold(10_000),
        }
    }

    fn gate(name: &str, targets: &[(&str, i32)]) -> FloorGateActor {
        FloorGateActor {
            level_path: TOWER.to_owned(),
            actor_name: name.to_owned(),
            gate_guid: format!("GUID-{name}"),
            position_cm: Vec3::new(1.0, 2.0, 3.0),
            nation: Nation::All,
            click_distance_cm: 2000.0,
            is_floor_level: true,
            targets: targets
                .iter()
                .map(|(point, zone)| FloorTarget {
                    start_point_name: (*point).to_owned(),
                    zone_number: *zone,
                })
                .collect(),
        }
    }

    #[test]
    fn a_floor_gate_leads_both_nations_to_the_point_it_names() {
        let zones = zones();
        let mut table = GateTable::default();
        table
            .add_floor_gates(
                vec![
                    gate("Gate1", &[("Floor2", 0), ("PlayerTown_2", 7000)]),
                    gate("Gate2", &[("HumanTown", 0)]),
                ],
                &[way_in(85)],
                &zones,
            )
            .unwrap();
        let gate1 = table.gate(TOWER, "GUID-Gate1").unwrap();
        let up = table.destination(gate1.destinations[0]).unwrap();
        assert_eq!(
            (up.zone, up.minimum_level, up.maximum_level, up.cost),
            (ZoneId(19000), 30, 85, Gold(0))
        );
        for nation in [Nation::Karus, Nation::Elmorad] {
            let points = table.arrival_points(&zones, gate1.destinations[0], nation);
            assert_eq!(points.len(), 1, "{nation:?}");
            assert_eq!(points[0].actor_name, "Floor2");
            // Down to floor 1: the point of one nation serves both.
            let gate2 = table.gate(TOWER, "GUID-Gate2").unwrap();
            let points = table.arrival_points(&zones, gate2.destinations[0], nation);
            assert_eq!(points[0].actor_name, "HumanTown");
        }
        let out = table.destination(gate1.destinations[1]).unwrap();
        assert_eq!(
            (out.zone, &out.arrival),
            (ZoneId(7000), &Arrival::ZoneStart)
        );
        assert_eq!((out.minimum_level, out.maximum_level), (1, 85));
        assert!(table.has_floors(TOWER));
        assert!(!table.has_floors("/Game/Maps/Dorion/L_Dorion"));
        assert_eq!(table.floor_points(TOWER).count(), 2);
        // The counts of content.map_gate stay its own.
        assert_eq!(
            (
                table.gate_count(),
                table.destination_count(),
                table.floor_gate_count()
            ),
            (0, 0, 2)
        );
    }

    /// K397 (7), P9-539: a floor gate of an open map (`is_floor_level` false) leads both nations to the point it
    /// names, but its level does not become one of floors: no landing clip, no fall catch.
    #[test]
    fn a_gate_of_an_open_map_leads_to_its_point_without_the_floor_rules() {
        let zones = zones();
        let mut table = GateTable::default();
        let open_map = FloorGateActor {
            is_floor_level: false,
            ..gate("Gate3_0", &[("Floor2", 0)])
        };
        table.add_floor_gates(vec![open_map], &[], &zones).unwrap();
        let gate = table.gate(TOWER, "GUID-Gate3_0").unwrap();
        for nation in [Nation::Karus, Nation::Elmorad] {
            let points = table.arrival_points(&zones, gate.destinations[0], nation);
            assert_eq!(points.len(), 1, "{nation:?}");
            assert_eq!(points[0].actor_name, "Floor2");
        }
        assert!(!table.has_floors(TOWER));
        assert_eq!(table.floor_points(TOWER).count(), 0);
        assert_eq!(table.floor_gate_count(), 1, "vacuum guard");
    }

    /// The Phase 5 close audit B-11: a client move asks for the floors of its level, so the floor levels
    /// and their points are kept once at load and looked up, not searched in every gate destination of
    /// every level. The points outlive the zone table they were read from.
    #[test]
    fn the_floor_points_are_kept_at_load() {
        let mut table = GateTable::default();
        {
            let zones = zones();
            table
                .add_floor_gates(
                    vec![
                        gate("Gate1", &[("Floor2", 0), ("PlayerTown_2", 7000)]),
                        gate("Gate2", &[("HumanTown", 0), ("Floor2", 0)]),
                    ],
                    &[way_in(85)],
                    &zones,
                )
                .unwrap();
        }
        let names: Vec<&str> = table
            .floor_points(TOWER)
            .map(|p| p.actor_name.as_str())
            .collect();
        // One entry per floor destination, as before: a floor two gates lead to comes twice.
        assert_eq!(names, ["Floor2", "HumanTown", "Floor2"]);
        assert!(table.has_floors(TOWER));
        assert!(!table.has_floors("/Game/Maps/Dorion/L_Dorion"));
        assert_eq!(table.floor_points("/Game/Maps/Dorion/L_Dorion").count(), 0);
    }

    #[test]
    fn the_highest_level_is_never_below_the_points_own() {
        let zones = zones();
        for (rows, expected) in [(vec![way_in(60)], 70), (vec![], 70), (vec![way_in(85)], 85)] {
            let mut table = GateTable::default();
            table
                .add_floor_gates(vec![gate("Gate1", &[("Floor2", 0)])], &rows, &zones)
                .unwrap();
            let gate = table.gate(TOWER, "GUID-Gate1").unwrap();
            let floor = table.destination(gate.destinations[0]).unwrap();
            assert_eq!(floor.maximum_level, expected, "{rows:?}");
        }
    }

    #[test]
    fn a_gate_without_its_point_or_zone_or_with_a_taken_guid_is_refused() {
        let refused = |actors: Vec<FloorGateActor>, zones: &ZoneTable| match GateTable::default()
            .add_floor_gates(actors, &[], zones)
        {
            Err(ContentError::Gate { problem, .. }) => problem,
            other => panic!("{other:?}"),
        };
        assert_eq!(
            refused(vec![gate("Gate1", &[("Floor9", 0)])], &zones()),
            GateProblem::UnknownStartPoint("Floor9".to_owned())
        );
        assert_eq!(
            refused(vec![gate("Gate1", &[]), gate("Gate1", &[])], &zones()),
            GateProblem::DuplicateGuid("GUID-Gate1".to_owned())
        );
        assert_eq!(
            refused(
                vec![gate("Gate1", &[])],
                &ZoneTable::new(vec![], vec![], vec![])
            ),
            GateProblem::LevelWithoutZone("Gate1".to_owned())
        );
    }
}
