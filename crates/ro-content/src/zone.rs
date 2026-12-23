//! Zones (`content.zone_definition`), the levels they load (`content.zone_map`) and the player start
//! points placed in the levels (`content.map_start_point`).

use std::collections::BTreeMap;

use glam::Vec3;
use ro_protocol::enums::{EDungeonType, EevtRoomType, RoomType, ZoneAbilityType};
use ro_util::ZoneId;

use crate::{Nation, ValueStatus};

/// One zone (`content.zone_definition`, zone_definition.md). The values the zone info message 0x35
/// carries, plus the zone's purpose and capacity. `MainZoneNumber`, `MaxLogin`, `PremUsersPercent` and
/// `IsZoneLoad` are not loaded: their meaning is not traced (zone_definition.md 2a).
#[derive(Debug, Clone, PartialEq)]
pub struct ZoneDefinition {
    /// Zone number (`m_nZoneNumber`, the table key).
    pub zone_id: ZoneId,
    /// Base name without the channel suffix ("Dorion"); the suffix rule is guessed.
    pub zone_name: String,
    /// `ZoneNamePacket` (New_Dorion).
    pub zone_packet_name: String,
    /// Purpose of the zone (event, PvP, dungeon, none ...).
    pub room_type: RoomType,
    /// Event room type when the zone runs an event room.
    pub event_room_type: Option<EevtRoomType>,
    /// Dungeon type when the zone is a dungeon.
    pub dungeon_type: Option<EDungeonType>,
    /// `m_zoneType`, sent in 0x35.
    pub zone_type: ZoneAbilityType,
    /// `m_zoneFlags` bit field, sent as stored; its bit meanings are unresolved.
    pub zone_flags: i32,
    /// `m_byTariff`, trade tax (unit unresolved).
    pub tariff: i16,
    /// Lowest character level allowed.
    pub minimum_level: i16,
    /// Highest character level allowed.
    pub maximum_level: i16,
    /// General chat channel id.
    pub general_chat_id: i32,
    /// Trade chat channel id.
    pub trade_chat_id: i32,
    /// Loyalty gained by the killer of a player.
    pub loyalty_source: i64,
    /// Loyalty change of the killed player (negative = loss).
    pub loyalty_target: i64,
    /// Killed players drop coins.
    pub is_pvp_coin_drop: bool,
    /// PvP loyalty also counts as monthly loyalty.
    pub is_add_loyalty_monthly: bool,
    /// Trade with the other nation allowed.
    pub is_trade_other_nation: bool,
    /// Trade with the own nation allowed.
    pub is_trade_same_nation: bool,
    /// `ZF_TradePlayerMercant` byte, stored raw (guessed: 1 in every capture).
    pub trade_player_merchant: i16,
    /// Chat with the other nation allowed.
    pub is_talk_other_nation: bool,
    /// Chat with the own nation allowed.
    pub is_talk_same_nation: bool,
    /// Same-nation PvP allowed.
    pub is_attack_same_nation: bool,
    /// Cross-nation PvP allowed.
    pub is_attack_other_nation: bool,
    /// War zone.
    pub is_war_zone: bool,
    /// NPCs are friendly to both nations.
    pub is_friendly_npc: bool,
    /// Clan management allowed.
    pub is_clan_update: bool,
    /// Spawn protection blink after entry or respawn.
    pub is_blink_enabled: bool,
    /// Player kill zone.
    pub is_player_kill_zone: bool,
    /// Player kill event zone.
    pub is_player_kill_event_zone: bool,
    /// Event zone.
    pub is_event_zone: bool,
    /// Players block each other.
    pub is_block_pawn: bool,
    /// `MaxUser`: players per zone server.
    pub maximum_users: i32,
    /// Status of the row (observed, verified or guessed).
    pub row_status: ValueStatus,
}

/// How a zone uses one of its levels (`zone_map.level_selection`, guessed column).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LevelSelection {
    /// The single level of the zone.
    Only,
    /// The event run picks the level.
    Event,
    /// The server alternates levels.
    Rotation,
    /// Which of several levels is live is unresolved.
    Candidate,
}

impl LevelSelection {
    /// Parses the stored text (`only`, `event`, `rotation`, `candidate`).
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "only" => Some(Self::Only),
            "event" => Some(Self::Event),
            "rotation" => Some(Self::Rotation),
            "candidate" => Some(Self::Candidate),
            _ => None,
        }
    }
}

/// A level a zone loads (`content.zone_map`).
#[derive(Debug, Clone, PartialEq)]
pub struct ZoneLevel {
    /// The zone that loads the level.
    pub zone_id: ZoneId,
    /// Level package the client loads (NMT_Welcome `LevelName`).
    pub level_path: String,
    /// World map of the level (`content.map`), if it has one.
    pub map_name: Option<String>,
    /// How the zone uses the level.
    pub level_selection: LevelSelection,
    /// The level used when nothing else selects one (at most one per zone, a unique index).
    pub is_default: bool,
    /// Status of the row (observed, verified or guessed).
    pub row_status: ValueStatus,
}

/// A player start, respawn or gate arrival point placed in a level (`content.map_start_point`,
/// `PlayerTown_C : MMOPlayerStart`). `PlayerLevelCap` and `IsZoneOwnerArea` are not loaded: their
/// meaning is inferred from the name only (map_start_point.md 2a).
#[derive(Debug, Clone, PartialEq)]
pub struct StartPoint {
    /// Package of the level the point is placed in.
    pub level_path: String,
    /// Actor name in the level (unique per level).
    pub actor_name: String,
    /// Location in the level, UE units (cm); f32 inside the server (spec 6.4).
    pub location_cm: Vec3,
    /// Rotation pitch, degrees.
    pub rotation_pitch_deg: f32,
    /// Rotation yaw, degrees.
    pub rotation_yaw_deg: f32,
    /// Rotation roll, degrees.
    pub rotation_roll_deg: f32,
    /// `MMOPlayerStart.TownNation`: nation whose players use the point.
    pub town_nation: Nation,
    /// Players are placed randomly within this radius, UE units (cm).
    pub random_radius_cm: f32,
    /// `PlayerTown_C.Nation`.
    pub nation: Nation,
    /// `PlayerTown_C.LvlMin`: lowest level allowed.
    pub minimum_level: i32,
    /// `PlayerTown_C.LvlMax`: highest level allowed.
    pub maximum_level: i32,
    /// `PlayerTown_C.LevelNumber`: the zone number the point belongs to (guessed meaning; 0 on the
    /// points that are not a zone's town).
    pub level_number: i32,
    /// Gate destination name that arrives here.
    pub gate_name: String,
}

/// The start points of one level and, per nation, the index of its start point there.
#[derive(Debug, Default)]
struct LevelStartPoints {
    points: Vec<StartPoint>,
    by_nation: Vec<(Nation, usize)>,
}

/// Zones, their levels and the start points of the levels.
#[derive(Debug, Default)]
pub struct ZoneTable {
    definitions: BTreeMap<ZoneId, ZoneDefinition>,
    levels: Vec<ZoneLevel>,
    default_levels: BTreeMap<ZoneId, usize>,
    start_points: BTreeMap<String, LevelStartPoints>,
}

impl ZoneTable {
    /// `start_points` must come ordered by level path and actor name.
    pub(crate) fn new(
        definitions: Vec<ZoneDefinition>,
        levels: Vec<ZoneLevel>,
        start_points: Vec<StartPoint>,
    ) -> Self {
        let default_levels = levels
            .iter()
            .enumerate()
            .filter(|(_, level)| level.is_default)
            .map(|(index, level)| (level.zone_id, index))
            .collect();
        let mut by_level: BTreeMap<String, LevelStartPoints> = BTreeMap::new();
        for point in start_points {
            by_level
                .entry(point.level_path.clone())
                .or_default()
                .points
                .push(point);
        }
        for (level_path, entry) in &mut by_level {
            let zones: Vec<ZoneId> = levels
                .iter()
                .filter(|level| &level.level_path == level_path)
                .map(|level| level.zone_id)
                .collect();
            entry.by_nation = nation_start_points(&entry.points, &zones);
        }
        Self {
            definitions: definitions.into_iter().map(|d| (d.zone_id, d)).collect(),
            levels,
            default_levels,
            start_points: by_level,
        }
    }

    /// The definition of the zone, if it exists.
    pub fn definition(&self, zone_id: ZoneId) -> Option<&ZoneDefinition> {
        self.definitions.get(&zone_id)
    }

    /// The level the zone loads when nothing else selects one (`zone_map.is_default`).
    pub fn default_level(&self, zone_id: ZoneId) -> Option<&ZoneLevel> {
        self.default_levels
            .get(&zone_id)
            .and_then(|&index| self.levels.get(index))
    }

    /// Every level of the zone.
    pub fn levels(&self, zone_id: ZoneId) -> impl Iterator<Item = &ZoneLevel> {
        self.levels
            .iter()
            .filter(move |level| level.zone_id == zone_id)
    }

    /// The point where players of `nation` start in the level (guessed rule, see
    /// [`nation_start_points`]); `None` if the level has none for the nation.
    pub fn start_point(&self, level_path: &str, nation: Nation) -> Option<&StartPoint> {
        let entry = self.start_points.get(level_path)?;
        entry
            .by_nation
            .iter()
            .find(|(n, _)| *n == nation)
            .and_then(|&(_, index)| entry.points.get(index))
    }

    /// Every town point of `nation` in the level: the points whose `town_nation` is the nation and whose
    /// `level_number` is a zone that loads the level, ordered by actor name. [`ZoneTable::start_point`]
    /// is the first of them; where there are several (L_IsleOfConquest_Revize: `CzKarusTown` and
    /// `CzKarusTown2`), the caller draws one at random with [`crate::placement::choose_point`] (K122 G2,
    /// guessed).
    pub fn town_points(&self, level_path: &str, nation: Nation) -> Vec<&StartPoint> {
        let zones: Vec<ZoneId> = self.zones_of_level(level_path).collect();
        self.start_points(level_path)
            .iter()
            .filter(|p| p.town_nation == nation && zones.contains(&ZoneId(p.level_number)))
            .collect()
    }

    /// The arrival points of a gate destination inside the level's own zone (`teleport_gate.zone_id`
    /// 0): the points of the level whose `gate_name` equals `destination` ignoring case and spaces
    /// (map_gate.md decision 1: "OrcCamp" arrives at the points named `OrcCamp`, "DarkValley2" at
    /// `Dark Valley2`) and whose `town_nation` is the nation, ordered by actor name. The caller draws
    /// one at random (K122 G1, guessed).
    pub fn gate_arrival_points(
        &self,
        level_path: &str,
        nation: Nation,
        destination: &str,
    ) -> Vec<&StartPoint> {
        self.start_points(level_path)
            .iter()
            .filter(|p| p.town_nation == nation && same_name(&p.gate_name, destination))
            .collect()
    }

    /// The zones that load the level (`content.zone_map`; one per level in build 2026-12-04).
    pub fn zones_of_level<'t>(&'t self, level_path: &'t str) -> impl Iterator<Item = ZoneId> + 't {
        self.levels
            .iter()
            .filter(move |level| level.level_path == level_path)
            .map(|level| level.zone_id)
    }

    /// Every start point of the level, ordered by actor name.
    pub fn start_points(&self, level_path: &str) -> &[StartPoint] {
        self.start_points
            .get(level_path)
            .map_or(&[], |entry| entry.points.as_slice())
    }

    /// Number of zone definitions.
    pub fn definition_count(&self) -> usize {
        self.definitions.len()
    }

    /// Number of zone levels over all zones.
    pub fn level_count(&self) -> usize {
        self.levels.len()
    }

    /// Number of start points over all levels.
    pub fn start_point_count(&self) -> usize {
        self.start_points.values().map(|e| e.points.len()).sum()
    }
}

/// `true` if the two names are equal ignoring case and white space: the level spells a gate
/// destination differently from the DataTable row and the arrival point ("dorioncastle",
/// "DorionCastle"; "Dark Valley2", "DarkValley2"; map_gate.md decision 1, map_gate_destination.md).
pub(crate) fn same_name(a: &str, b: &str) -> bool {
    let fold = |s: &str| -> Vec<char> {
        s.chars()
            .filter(|c| !c.is_whitespace())
            .flat_map(char::to_lowercase)
            .collect()
    };
    fold(a) == fold(b)
}

/// Picks the start point of each nation in one level (guessed, `docs/phase-1/guessed-values.md`): the
/// first point by actor name whose `town_nation` is the nation and whose `level_number` is a zone that
/// loads the level. In L_Dorion these are the two `PlayerTown_C` actors with `LevelNumber` 7000
/// (LunaskarCastleTown1_0 for Karus, ProteanCastleTown1_1 for Elmorad), the start locations of the
/// creation rules (`data/character-creation-rules.json` `startLocation`); the other town points there
/// have `LevelNumber` 0 and name a gate (`DorionCastle`, `OrcCamp`, `HumanCamp`). Which point the
/// official server picks on login or death is open (map_start_point.md section 5, question 2).
fn nation_start_points(points: &[StartPoint], zones: &[ZoneId]) -> Vec<(Nation, usize)> {
    let mut by_nation: Vec<(Nation, usize)> = Vec::new();
    for (index, point) in points.iter().enumerate() {
        let is_zone_town = zones.contains(&ZoneId(point.level_number));
        let nation_taken = by_nation.iter().any(|(n, _)| *n == point.town_nation);
        if is_zone_town && !nation_taken {
            by_nation.push((point.town_nation, index));
        }
    }
    by_nation
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEVEL: &str = "/Game/Maps/Dorion/L_Dorion";

    fn point(actor: &str, town_nation: Nation, level_number: i32) -> StartPoint {
        StartPoint {
            level_path: LEVEL.to_owned(),
            actor_name: actor.to_owned(),
            location_cm: Vec3::new(1.0, 2.0, 3.0),
            rotation_pitch_deg: 0.0,
            rotation_yaw_deg: 0.0,
            rotation_roll_deg: 0.0,
            town_nation,
            random_radius_cm: 100.0,
            nation: town_nation,
            minimum_level: 1,
            maximum_level: 83,
            level_number,
            gate_name: "Dorion".to_owned(),
        }
    }

    fn level(zone: i32, is_default: bool) -> ZoneLevel {
        ZoneLevel {
            zone_id: ZoneId(zone),
            level_path: LEVEL.to_owned(),
            map_name: Some("Dorion".to_owned()),
            level_selection: LevelSelection::Only,
            is_default,
            row_status: ValueStatus::Observed,
        }
    }

    #[test]
    fn the_start_point_is_the_nations_town_of_the_zone_that_loads_the_level() {
        let table = ZoneTable::new(
            vec![],
            vec![level(7000, true)],
            vec![
                point("LunaskarCastleTown1", Nation::Karus, 0),
                point("LunaskarCastleTown1_0", Nation::Karus, 7000),
                point("LunaskarTown1", Nation::Karus, 0),
                point("ProteanCastleTown1_1", Nation::Elmorad, 7000),
                point("ProteanTown1", Nation::Elmorad, 0),
            ],
        );
        assert_eq!(
            table.start_point(LEVEL, Nation::Karus).unwrap().actor_name,
            "LunaskarCastleTown1_0"
        );
        assert_eq!(
            table
                .start_point(LEVEL, Nation::Elmorad)
                .unwrap()
                .actor_name,
            "ProteanCastleTown1_1"
        );
        assert!(table.start_point(LEVEL, Nation::All).is_none());
        assert!(
            table
                .start_point("/Game/Maps/Other", Nation::Karus)
                .is_none()
        );
        assert_eq!(table.start_points(LEVEL).len(), 5);
        assert_eq!(table.start_point_count(), 5);
    }

    #[test]
    fn a_level_no_zone_loads_has_no_start_point() {
        let table = ZoneTable::new(
            vec![],
            vec![],
            vec![point("LunaskarCastleTown1_0", Nation::Karus, 7000)],
        );
        assert!(table.start_point(LEVEL, Nation::Karus).is_none());
        assert_eq!(table.start_points(LEVEL).len(), 1);
    }

    #[test]
    fn of_two_towns_of_one_nation_the_first_by_actor_name_is_taken() {
        let table = ZoneTable::new(
            vec![],
            vec![level(7000, true)],
            vec![
                point("A_Town", Nation::Karus, 7000),
                point("B_Town", Nation::Karus, 7000),
            ],
        );
        assert_eq!(
            table.start_point(LEVEL, Nation::Karus).unwrap().actor_name,
            "A_Town"
        );
    }

    #[test]
    fn town_points_are_every_town_of_the_nation_in_actor_name_order() {
        let table = ZoneTable::new(
            vec![],
            vec![level(6000, true)],
            vec![
                point("CzHumanGate", Nation::Elmorad, 6000),
                point("CzKarusTown", Nation::Karus, 6000),
                point("CzKarusTown2", Nation::Karus, 6000),
                point("EdinVillageTown_0", Nation::Karus, 0),
            ],
        );
        let names = |points: Vec<&StartPoint>| -> Vec<String> {
            points.into_iter().map(|p| p.actor_name.clone()).collect()
        };
        assert_eq!(
            names(table.town_points(LEVEL, Nation::Karus)),
            ["CzKarusTown", "CzKarusTown2"]
        );
        assert_eq!(
            names(table.town_points(LEVEL, Nation::Elmorad)),
            ["CzHumanGate"]
        );
        assert!(table.town_points(LEVEL, Nation::All).is_empty());
        assert_eq!(
            table.start_point(LEVEL, Nation::Karus).unwrap().actor_name,
            "CzKarusTown"
        );
    }

    #[test]
    fn gate_arrival_points_match_the_name_ignoring_case_and_spaces_and_the_nation() {
        let mut camp = point("LunaskarTown1", Nation::Karus, 0);
        camp.gate_name = "OrcCamp".to_owned();
        let mut valley = point("DarkValleyTown", Nation::Karus, 0);
        valley.gate_name = "Dark Valley2".to_owned();
        let mut human = point("ProteanTown1", Nation::Elmorad, 0);
        human.gate_name = "OrcCamp".to_owned();
        let table = ZoneTable::new(vec![], vec![level(7000, true)], vec![valley, camp, human]);
        let names = |points: Vec<&StartPoint>| -> Vec<String> {
            points.into_iter().map(|p| p.actor_name.clone()).collect()
        };
        assert_eq!(
            names(table.gate_arrival_points(LEVEL, Nation::Karus, "orccamp")),
            ["LunaskarTown1"]
        );
        assert_eq!(
            names(table.gate_arrival_points(LEVEL, Nation::Karus, "DarkValley2")),
            ["DarkValleyTown"]
        );
        assert!(
            table
                .gate_arrival_points(LEVEL, Nation::Karus, "DarkValley")
                .is_empty()
        );
        assert_eq!(
            table.zones_of_level(LEVEL).collect::<Vec<_>>(),
            [ZoneId(7000)]
        );
        assert_eq!(table.zones_of_level("/Game/Maps/Other").count(), 0);
    }

    #[test]
    fn default_level_is_the_row_marked_default() {
        let mut candidate = level(2000, false);
        candidate.level_path = "/Game/Maps/A".to_owned();
        let table = ZoneTable::new(vec![], vec![candidate, level(7000, true)], vec![]);
        assert_eq!(table.default_level(ZoneId(7000)).unwrap().level_path, LEVEL);
        assert!(table.default_level(ZoneId(2000)).is_none());
        assert_eq!(table.levels(ZoneId(2000)).count(), 1);
    }

    #[test]
    fn level_selection_texts_parse_and_others_are_refused() {
        assert_eq!(LevelSelection::parse("only"), Some(LevelSelection::Only));
        assert_eq!(LevelSelection::parse("event"), Some(LevelSelection::Event));
        assert_eq!(
            LevelSelection::parse("rotation"),
            Some(LevelSelection::Rotation)
        );
        assert_eq!(
            LevelSelection::parse("candidate"),
            Some(LevelSelection::Candidate)
        );
        assert_eq!(LevelSelection::parse("Only"), None);
    }
}
