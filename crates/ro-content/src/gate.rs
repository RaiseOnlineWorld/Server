//! Teleport gates placed in the levels (`content.map_gate`), their destination lists
//! (`content.map_gate_destination`) and the destination rows of `DT_TeleportGateInfoDB`
//! (`content.teleport_gate`): the chain of map_gate.md decision 1.
//!
//! The client asks for a gate with c2s 0x05/0x03 and the gate's GUID (`GateGUID`). The GUID is the one
//! of the gate the player clicked in the level the player is in: the two captured requests carry the
//! GUID of a gate of the level that was live (Lunaskar: `GateActor_Child3_2` of L_LunaskarKingdom;
//! Death Valley: `GateActor_Child2` of L_IsleOfConquest_Revize; poc
//! `tests/pcap-golden/test_tcp_teleport_request_pcap_exact.js:25-26`). A GUID is unique within a level
//! but repeats between the old and the new version of a level, so a gate is looked up by
//! (level, GUID).
//!
//! The floor gates of a level with floors ([`floor`]) are looked up the same way.

use std::collections::BTreeMap;

use glam::Vec3;
use ro_util::{Gold, ZoneId};

use crate::zone::{StartPoint, ZoneTable};
use crate::{ContentError, Nation};

pub(crate) mod floor;

/// `GateTeleportInfoDT.LevelNumber` of a destination inside the gate's own zone: the villages and
/// camps (teleport_gate.md, column `zone_id`: "0 for 15 villages and camps inside a zone").
pub const SAME_ZONE_LEVEL_NUMBER: i32 = 0;

/// A gate actor as the loader reads it: one `content.map_gate` row and its destination names
/// (`content.map_gate_destination`, in `list_index` order, spelled as in the level).
#[derive(Debug, Clone, PartialEq)]
pub struct GateActor {
    /// Package of the level the gate is placed in.
    pub level_path: String,
    /// Actor name in the level (unique per level).
    pub actor_name: String,
    /// `GateGUID`, the text the client sends in c2s 0x05/0x03.
    pub gate_guid: String,
    /// Location of the gate actor, UE units (cm); f32 inside the server (spec 6.4).
    pub position_cm: Vec3,
    /// `Nation`: the nation whose players use the gate (K122 G3: the other nation is refused).
    pub nation: Nation,
    /// `ClickDistance`, UE units (cm): the use range (K75; 2500 on every gate).
    pub click_distance_cm: f32,
    /// `GateListName`: the destination rows the gate offers, in menu order.
    pub destination_names: Vec<String>,
}

/// One row of `DT_TeleportGateInfoDB` (`content.teleport_gate`).
#[derive(Debug, Clone, PartialEq)]
pub struct TeleportGate {
    /// Row name (`Dorion`, `LunaskarKingdom`, `OrcCamp` ...).
    pub name: String,
    /// `MinLevel`: lowest character level allowed (K122 G6: the only level range a gate use checks).
    pub minimum_level: i32,
    /// `MaxLevel`: highest character level allowed.
    pub maximum_level: i32,
    /// `LevelNumber`: zone number of the destination, [`SAME_ZONE_LEVEL_NUMBER`] inside the gate's zone.
    pub level_number: i32,
    /// `TeleportCost`: gold the teleport costs (currency guessed, teleport_gate.md 2a; K122 G5: charged
    /// unchanged).
    pub cost: Gold,
}

/// Where a destination places the player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Arrival {
    /// Another zone: the town points of the player's nation in that zone's default level ("they lead to
    /// another zone, whose own start points apply", map_gate.md decision 1).
    ZoneStart,
    /// The gate's own zone: the points of the gate's level whose `gate_name` is the destination's name
    /// ([`ZoneTable::gate_arrival_points`]).
    InLevel {
        /// The gate's level.
        level_path: String,
    },
    /// A floor of the gate's own level: the one start point the floor gate names, for both nations
    /// ([`floor`]).
    Floor {
        /// The gate's level.
        level_path: String,
        /// The start point's actor name.
        actor_name: String,
    },
}

/// Index of a [`GateDestination`] in the [`GateTable`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GateDestinationId(usize);

/// A gate placed in a level, with its destinations resolved.
#[derive(Debug, Clone, PartialEq)]
pub struct Gate {
    /// Package of the level the gate is placed in.
    pub level_path: String,
    /// Actor name in the level.
    pub actor_name: String,
    /// `GateGUID`.
    pub gate_guid: String,
    /// Location of the gate actor, UE units (cm).
    pub position_cm: Vec3,
    /// The nation whose players use the gate.
    pub nation: Nation,
    /// The use range, UE units (cm).
    pub click_distance_cm: f32,
    /// The destinations the gate offers, in menu order.
    pub destinations: Vec<GateDestinationId>,
}

/// One destination one gate offers.
#[derive(Debug, Clone, PartialEq)]
pub struct GateDestination {
    /// The `DT_TeleportGateInfoDB` row name (its own spelling, not the level's).
    pub name: String,
    /// The zone the player lands in: the row's `LevelNumber`, or the gate's zone for
    /// [`SAME_ZONE_LEVEL_NUMBER`].
    pub zone: ZoneId,
    /// Where the player lands.
    pub arrival: Arrival,
    /// Lowest character level allowed.
    pub minimum_level: i32,
    /// Highest character level allowed.
    pub maximum_level: i32,
    /// Gold the teleport costs.
    pub cost: Gold,
}

/// Why a gate does not load (the server does not start; every case is a broken import).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GateProblem {
    /// A `GateListName` entry names no `DT_TeleportGateInfoDB` row, even ignoring case.
    #[error("destination {0:?} names no content.teleport_gate row")]
    UnknownDestination(String),
    /// A destination inside the gate's zone, but no zone loads the gate's level.
    #[error(
        "destination {0:?} lies in the gate's zone, but no content.zone_map row loads the level"
    )]
    LevelWithoutZone(String),
    /// A destination inside the gate's zone, but several zones load the gate's level, so the
    /// gate's zone is not one (G-Q-66; one zone per level in build 2026-12-04).
    #[error(
        "destination {0:?} lies in the gate's zone, but several content.zone_map rows load the level"
    )]
    LevelOfSeveralZones(String),
    /// A `content.map_gate_destination` row names no `content.map_gate` actor (the foreign key
    /// forbids it; G-Q-66: refused, not skipped).
    #[error("destination {0:?} belongs to no gate actor of the level")]
    DestinationWithoutGate(String),
    /// Two gates of one level carry the same GUID (`map_gate_level_path_gate_guid_key`).
    #[error("GateGUID {0} occurs twice in the level")]
    DuplicateGuid(String),
    /// A teleport cost below zero (`Gold` is never negative).
    #[error("destination {0:?} has a negative cost")]
    NegativeCost(String),
    /// A floor gate names no `content.map_start_point` row of its level.
    #[error("floor destination {0:?} names no content.map_start_point row of the level")]
    UnknownStartPoint(String),
}

/// Every gate of every level and the destinations they offer.
#[derive(Debug, Default)]
pub struct GateTable {
    gates: BTreeMap<(String, String), Gate>,
    destinations: Vec<GateDestination>,
    /// How many of `gates` and `destinations` are floor gates (`content.map_floor_gate`).
    floor_gates: usize,
    floor_destinations: usize,
    /// The levels with floors and the start points their floor gates lead to, one entry per floor
    /// destination, kept once at load: a client move asks for them (`floor::GateTable::floor_points`).
    floors: BTreeMap<String, Vec<StartPoint>>,
}

impl GateTable {
    /// Resolves each gate's destination names against the `DT_TeleportGateInfoDB` rows (ignoring
    /// case, map_gate.md decision 1) and the zone of a same-zone destination against the zones that
    /// load the gate's level.
    pub(crate) fn new(
        actors: Vec<GateActor>,
        rows: &[TeleportGate],
        zones: &ZoneTable,
    ) -> Result<Self, ContentError> {
        let mut table = Self::default();
        for actor in actors {
            let problem = |problem: GateProblem| ContentError::Gate {
                level_path: actor.level_path.clone(),
                actor_name: actor.actor_name.clone(),
                problem,
            };
            let key = (actor.level_path.clone(), actor.gate_guid.clone());
            if table.gates.contains_key(&key) {
                return Err(problem(GateProblem::DuplicateGuid(actor.gate_guid.clone())));
            }
            let mut destinations = Vec::with_capacity(actor.destination_names.len());
            for name in &actor.destination_names {
                let row = rows
                    .iter()
                    .find(|row| row.name.eq_ignore_ascii_case(name))
                    .ok_or_else(|| problem(GateProblem::UnknownDestination(name.clone())))?;
                if row.cost.0 < 0 {
                    return Err(problem(GateProblem::NegativeCost(row.name.clone())));
                }
                let (zone, arrival) = if row.level_number == SAME_ZONE_LEVEL_NUMBER {
                    let mut of_level = zones.zones_of_level(&actor.level_path);
                    let zone = match (of_level.next(), of_level.next()) {
                        (Some(zone), None) => zone,
                        (None, _) => {
                            return Err(problem(GateProblem::LevelWithoutZone(name.clone())));
                        }
                        (Some(_), Some(_)) => {
                            return Err(problem(GateProblem::LevelOfSeveralZones(name.clone())));
                        }
                    };
                    let arrival = Arrival::InLevel {
                        level_path: actor.level_path.clone(),
                    };
                    (zone, arrival)
                } else {
                    (ZoneId(row.level_number), Arrival::ZoneStart)
                };
                destinations.push(GateDestinationId(table.destinations.len()));
                table.destinations.push(GateDestination {
                    name: row.name.clone(),
                    zone,
                    arrival,
                    minimum_level: row.minimum_level,
                    maximum_level: row.maximum_level,
                    cost: row.cost,
                });
            }
            let gate = Gate {
                level_path: actor.level_path,
                actor_name: actor.actor_name,
                gate_guid: actor.gate_guid,
                position_cm: actor.position_cm,
                nation: actor.nation,
                click_distance_cm: actor.click_distance_cm,
                destinations,
            };
            table.gates.insert(key, gate);
        }
        Ok(table)
    }

    /// Appends the destination `name` of a `content.map_gate_destination` row to the gate actor
    /// `actor_name` of `level_path`; rows come in `list_index` order. A row of no actor is refused
    /// (G-Q-66).
    pub(crate) fn add_destination(
        actors: &mut [GateActor],
        level_path: &str,
        actor_name: &str,
        name: String,
    ) -> Result<(), ContentError> {
        match actors
            .iter_mut()
            .find(|a| a.level_path == level_path && a.actor_name == actor_name)
        {
            Some(actor) => {
                actor.destination_names.push(name);
                Ok(())
            }
            None => Err(ContentError::Gate {
                level_path: level_path.to_owned(),
                actor_name: actor_name.to_owned(),
                problem: GateProblem::DestinationWithoutGate(name),
            }),
        }
    }

    /// The gate of the level whose `GateGUID` is `gate_guid` (exact text, as the client sends it).
    pub fn gate(&self, level_path: &str, gate_guid: &str) -> Option<&Gate> {
        self.gates
            .get(&(level_path.to_owned(), gate_guid.to_owned()))
    }

    /// Every gate of the level, ordered by GUID.
    pub fn gates_of_level<'t>(
        &'t self,
        level_path: &'t str,
    ) -> impl Iterator<Item = &'t Gate> + 't {
        self.gates
            .range((level_path.to_owned(), String::new())..)
            .take_while(move |((level, _), _)| level == level_path)
            .map(|(_, gate)| gate)
    }

    /// The destination `id`.
    pub fn destination(&self, id: GateDestinationId) -> Option<&GateDestination> {
        self.destinations.get(id.0)
    }

    /// The points a player of `nation` may land on through the destination, ordered by actor name; the
    /// caller draws one with [`crate::placement::choose_point`] (K122 G1/G2). Empty if the destination
    /// zone has no default level or no point for the nation.
    pub fn arrival_points<'z>(
        &self,
        zones: &'z ZoneTable,
        id: GateDestinationId,
        nation: Nation,
    ) -> Vec<&'z StartPoint> {
        let Some(destination) = self.destination(id) else {
            return Vec::new();
        };
        match &destination.arrival {
            Arrival::ZoneStart => zones
                .default_level(destination.zone)
                .map(|level| zones.town_points(&level.level_path, nation))
                .unwrap_or_default(),
            Arrival::InLevel { level_path } => {
                zones.gate_arrival_points(level_path, nation, &destination.name)
            }
            Arrival::Floor {
                level_path,
                actor_name,
            } => floor::point(zones, level_path, actor_name)
                .into_iter()
                .collect(),
        }
    }

    /// Number of `content.map_gate` gates over all levels (without the floor gates).
    pub fn gate_count(&self) -> usize {
        self.gates.len().saturating_sub(self.floor_gates)
    }

    /// Number of destinations over those gates.
    pub fn destination_count(&self) -> usize {
        self.destinations
            .len()
            .saturating_sub(self.floor_destinations)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ValueStatus;
    use crate::zone::{LevelSelection, ZoneLevel, same_name};

    const DORION: &str = "/Game/Maps/Dorion/L_Dorion";
    /// The level zone 2000 loads from client build 2026-12-17 on (content 0171); its two town points have the
    /// names and the `LevelNumber` used below.
    const LUNASKAR: &str = "/Game/Maps/REMAKE/LunaskarKingdom/L_LunaskarKingdomNew";

    fn level(zone: i32, path: &str) -> ZoneLevel {
        ZoneLevel {
            zone_id: ZoneId(zone),
            level_path: path.to_owned(),
            map_name: None,
            level_selection: LevelSelection::Only,
            is_default: true,
            landing_level_number: None,
            row_status: ValueStatus::Observed,
        }
    }

    fn town(path: &str, actor: &str, nation: Nation, level_number: i32, gate: &str) -> StartPoint {
        StartPoint {
            level_path: path.to_owned(),
            actor_name: actor.to_owned(),
            location_cm: Vec3::ZERO,
            rotation_pitch_deg: 0.0,
            rotation_yaw_deg: 0.0,
            rotation_roll_deg: 0.0,
            town_nation: nation,
            random_radius_cm: 1000.0,
            nation,
            minimum_level: 1,
            maximum_level: 83,
            level_number,
            gate_name: gate.to_owned(),
            player_level_cap: 0,
        }
    }

    fn row(name: &str, level_number: i32, cost: i64) -> TeleportGate {
        TeleportGate {
            name: name.to_owned(),
            minimum_level: 25,
            maximum_level: 85,
            level_number,
            cost: Gold(cost),
        }
    }

    fn actor(path: &str, guid: &str, names: &[&str]) -> GateActor {
        GateActor {
            level_path: path.to_owned(),
            actor_name: format!("Gate_{guid}"),
            gate_guid: guid.to_owned(),
            position_cm: Vec3::new(1.0, 2.0, 3.0),
            nation: Nation::Karus,
            click_distance_cm: 2500.0,
            destination_names: names.iter().map(|n| (*n).to_owned()).collect(),
        }
    }

    fn zones() -> ZoneTable {
        ZoneTable::new(
            vec![],
            vec![level(7000, DORION), level(2000, LUNASKAR)],
            vec![
                town(DORION, "LunaskarTown1", Nation::Karus, 0, "OrcCamp"),
                town(DORION, "LunaskarTown2", Nation::Karus, 0, "OrcCamp"),
                town(DORION, "ProteanTown1", Nation::Elmorad, 0, "HumanCamp"),
                town(LUNASKAR, "LunarValleyHumanTown", Nation::Elmorad, 2000, ""),
                town(LUNASKAR, "LunaskarTown", Nation::Karus, 2000, ""),
            ],
        )
    }

    #[test]
    fn destinations_resolve_ignoring_case_into_another_zone_or_the_gates_own() {
        let zones = zones();
        let rows = [row("LunaskarKingdom", 2000, 7000), row("OrcCamp", 0, 0)];
        let table = GateTable::new(
            vec![actor(DORION, "G1", &["LunaskarKingdom", "orccamp"])],
            &rows,
            &zones,
        )
        .unwrap();
        let gate = table.gate(DORION, "G1").unwrap();
        assert_eq!(gate.destinations.len(), 2);
        let kingdom = table.destination(gate.destinations[0]).unwrap();
        assert_eq!(
            (
                kingdom.name.as_str(),
                kingdom.zone,
                &kingdom.arrival,
                kingdom.cost
            ),
            (
                "LunaskarKingdom",
                ZoneId(2000),
                &Arrival::ZoneStart,
                Gold(7000)
            )
        );
        let camp = table.destination(gate.destinations[1]).unwrap();
        assert_eq!(camp.name, "OrcCamp");
        assert_eq!(camp.zone, ZoneId(7000));
        assert_eq!(
            camp.arrival,
            Arrival::InLevel {
                level_path: DORION.to_owned()
            }
        );
        let names = |points: Vec<&StartPoint>| -> Vec<String> {
            points.into_iter().map(|p| p.actor_name.clone()).collect()
        };
        assert_eq!(
            names(table.arrival_points(&zones, gate.destinations[0], Nation::Karus)),
            ["LunaskarTown"]
        );
        assert_eq!(
            names(table.arrival_points(&zones, gate.destinations[0], Nation::Elmorad)),
            ["LunarValleyHumanTown"]
        );
        assert_eq!(
            names(table.arrival_points(&zones, gate.destinations[1], Nation::Karus)),
            ["LunaskarTown1", "LunaskarTown2"]
        );
        assert!(
            table
                .arrival_points(&zones, gate.destinations[1], Nation::Elmorad)
                .is_empty()
        );
        assert_eq!((table.gate_count(), table.destination_count()), (1, 2));
    }

    #[test]
    fn a_gate_is_found_by_level_and_guid_only() {
        let zones = zones();
        let rows = [row("Dorion", 7000, 10000)];
        let table = GateTable::new(
            vec![
                actor(DORION, "SAME", &[]),
                actor(LUNASKAR, "SAME", &["Dorion"]),
            ],
            &rows,
            &zones,
        )
        .unwrap();
        assert_eq!(table.gate(DORION, "SAME").unwrap().destinations.len(), 0);
        assert_eq!(table.gate(LUNASKAR, "SAME").unwrap().destinations.len(), 1);
        assert!(table.gate(DORION, "same").is_none());
        assert!(table.gate("/Game/Maps/Other", "SAME").is_none());
        assert_eq!(table.gates_of_level(DORION).count(), 1);
        assert_eq!(table.gates_of_level(LUNASKAR).count(), 1);
    }

    #[test]
    fn broken_rows_are_refused() {
        let zones = zones();
        let refused = |actors: Vec<GateActor>, rows: &[TeleportGate]| match GateTable::new(
            actors, rows, &zones,
        ) {
            Err(ContentError::Gate { problem, .. }) => problem,
            other => panic!("{other:?}"),
        };
        assert_eq!(
            refused(vec![actor(DORION, "G", &["Nowhere"])], &[]),
            GateProblem::UnknownDestination("Nowhere".to_owned())
        );
        assert_eq!(
            refused(
                vec![actor("/Game/Maps/Other", "G", &["OrcCamp"])],
                &[row("OrcCamp", 0, 0)]
            ),
            GateProblem::LevelWithoutZone("OrcCamp".to_owned())
        );
        assert_eq!(
            refused(vec![actor(DORION, "G", &[]), actor(DORION, "G", &[])], &[]),
            GateProblem::DuplicateGuid("G".to_owned())
        );
        assert_eq!(
            refused(
                vec![actor(DORION, "G", &["Dorion"])],
                &[row("Dorion", 7000, -1)]
            ),
            GateProblem::NegativeCost("Dorion".to_owned())
        );
        assert!(same_name("Dark Valley2", "darkvalley2"));
    }

    /// G-Q-66: a same-zone destination of a level that several zones load has no one zone; it is
    /// refused instead of taking the first.
    #[test]
    fn a_same_zone_destination_of_a_level_of_several_zones_is_refused() {
        let rows = [row("OrcCamp", 0, 0)];
        let shared = ZoneTable::new(
            vec![],
            vec![level(7000, DORION), level(7001, DORION)],
            vec![],
        );
        assert_eq!(shared.zones_of_level(DORION).count(), 2, "vacuum guard");
        match GateTable::new(vec![actor(DORION, "G", &["OrcCamp"])], &rows, &shared) {
            Err(ContentError::Gate {
                level_path,
                actor_name,
                problem,
            }) => {
                assert_eq!(
                    (level_path.as_str(), actor_name.as_str(), problem),
                    (
                        DORION,
                        "Gate_G",
                        GateProblem::LevelOfSeveralZones("OrcCamp".to_owned())
                    )
                );
            }
            other => panic!("{other:?}"),
        }
        // Another zone's destination does not need the gate's zone.
        let rows = [row("Dorion", 7000, 0)];
        let table = GateTable::new(vec![actor(DORION, "G", &["Dorion"])], &rows, &shared).unwrap();
        assert_eq!(table.destination_count(), 1);
    }

    /// G-Q-66: destination rows attach to their actor in order; a row of no actor is refused, not
    /// skipped.
    #[test]
    fn a_destination_row_without_its_gate_actor_is_refused() {
        let mut actors = vec![actor(DORION, "G1", &[]), actor(LUNASKAR, "G1", &[])];
        GateTable::add_destination(&mut actors, LUNASKAR, "Gate_G1", "Dorion".to_owned()).unwrap();
        GateTable::add_destination(&mut actors, LUNASKAR, "Gate_G1", "OrcCamp".to_owned()).unwrap();
        assert!(actors[0].destination_names.is_empty());
        assert_eq!(actors[1].destination_names, ["Dorion", "OrcCamp"]);
        match GateTable::add_destination(&mut actors, DORION, "Gate_G2", "Dorion".to_owned()) {
            Err(ContentError::Gate {
                level_path,
                actor_name,
                problem,
            }) => assert_eq!(
                (level_path.as_str(), actor_name.as_str(), problem),
                (
                    DORION,
                    "Gate_G2",
                    GateProblem::DestinationWithoutGate("Dorion".to_owned())
                )
            ),
            other => panic!("{other:?}"),
        }
        assert_eq!(
            actors[1].destination_names.len(),
            2,
            "nothing more attached"
        );
    }
}
