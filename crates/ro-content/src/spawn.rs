//! Spawn points of the levels (`content.spawn_group`, `spawn_point`, `spawn_point_entry`,
//! `spawn_point_location`, `zone_spawn_group`; `docs/data/event-spawn-model.md`) and the Phase 3
//! selection of what spawns (D-10 as ruled 2026-12-12, [`SpawnTable::spawnable`]).
//!
//! A point stands in a level (its group's level); the zone and channel an instance serves pick its
//! groups through `zone_spawn_group` ("level groups", `spawn_select.rs`). Groups without such a row are
//! event groups (the time bosses and the hour-window bosses, switched on by events in Phase 7).
//!
//! Units are converted once, here (R-RUST-4): the entry times of the tables are seconds, the
//! definitions hold milliseconds. The respawn delay is one-sided (Rise `BP_NPC_Base` `LoadMonsterInfo`,
//! study S3): `respawn_max_ms` not above `respawn_min_ms` is a fixed delay, a larger one a uniform
//! range from the minimum; there is no symmetric spread.

use std::collections::BTreeMap;
use std::fmt;

use glam::Vec3;
use ro_util::NpcId;

use crate::Nation;
use crate::npc::Placement;
use crate::npc_stat::NpcStatTable;
use crate::spawn_report::{SpawnableReport, level_report};
use crate::spawn_select::SpawnRules;

/// A spawn point: its level and its actor name in the level (`spawn_point_pkey`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SpawnPointId {
    /// `level_path` (`/Game/Maps/Dorion/L_Dorion`).
    pub level_path: String,
    /// `slot_object_name` (`Azurak`).
    pub slot_object_name: String,
}

impl fmt::Display for SpawnPointId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.level_path, self.slot_object_name)
    }
}

/// `spawn_point.spawner_class`: the Rise Blueprint class that decides the spawn behaviour
/// (`event-spawn-model.md` §1.2, `spawn_point.md` §2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SpawnerClass {
    /// `BP_SpawnerSlot_C`: a field slot.
    FieldSlot,
    /// `bossSpawner_C`: a boss with random locations (and the time bosses, in their event groups).
    Boss,
    /// `bossTimeSpawner_C`: an hour-window boss (Phase 7).
    BossHourWindow,
    /// `dungeonSpawner_C`: a dungeon slot.
    Dungeon,
    /// `PortalTimeSpawner_C`: a portal (Phase 7).
    Portal,
    /// `monomentSpawner_C`: a monument (Phase 7).
    Monument,
    /// `BP_DeadSpawnerSlot_C`: a slot of the event rooms.
    DeadSlot,
    /// `EgyptionEventSpawner_C`: the wave spawner of the Kaleb arena.
    WaveEvent,
    /// `EvennRoomActorSpawner_C`: an event-room actor.
    EventRoomActor,
    /// `AICharacter_ChildKule_C`: a placed guard tower of a nation ([`GuardTower`]); it stands with its level
    /// ([`SpawnerClass::stands_with_its_level`], Phase 11 BATCH21-M).
    Tower,
    /// `BP_CastleDefenseWarCrystal_C`: the Hearth of the Castle, an attackable pawn placed in the castle war's level
    /// (K390 (3), `docs/phase-9/re-g5e-q1-castlewar-actors.md` on phase-4-item).
    CastleWarCrystal,
    /// `BP_CastleDefenseWarInteractableDoor_C`: a door of the castle, an attackable pawn with an open state.
    CastleWarDoor,
    /// `BP_SevenfoldMonument_C`: the Monument of Order whose last hit opens Sevenfold, an attackable pawn.
    SevenfoldMonument,
    /// `ATeam_Kristal_C`: a Five Clan crystal of Titan's Arena, placed hidden in front of a base (export v10); the
    /// mode spawns it, never the boot.
    FiveClanCrystal,
    /// `server`: an operator row: an NPC that stands in the level without being in the client's level file, such
    /// as the NPC of an event ([`SpawnTable::event_npcs`]).
    Operator,
}

impl SpawnerClass {
    const NAMES: [(Self, &'static str); 15] = [
        (Self::FieldSlot, "BP_SpawnerSlot_C"),
        (Self::Boss, "bossSpawner_C"),
        (Self::BossHourWindow, "bossTimeSpawner_C"),
        (Self::Dungeon, "dungeonSpawner_C"),
        (Self::Portal, "PortalTimeSpawner_C"),
        (Self::Monument, "monomentSpawner_C"),
        (Self::DeadSlot, "BP_DeadSpawnerSlot_C"),
        (Self::WaveEvent, "EgyptionEventSpawner_C"),
        (Self::EventRoomActor, "EvennRoomActorSpawner_C"),
        (Self::Tower, "AICharacter_ChildKule_C"),
        (Self::CastleWarCrystal, "BP_CastleDefenseWarCrystal_C"),
        (Self::CastleWarDoor, "BP_CastleDefenseWarInteractableDoor_C"),
        (Self::SevenfoldMonument, "BP_SevenfoldMonument_C"),
        (Self::FiveClanCrystal, "ATeam_Kristal_C"),
        (Self::Operator, "server"),
    ];

    /// The class of a stored `spawner_class` text.
    pub fn parse(text: &str) -> Option<Self> {
        Self::NAMES
            .iter()
            .find(|(_, name)| *name == text)
            .map(|(class, _)| *class)
    }

    /// The stored text (the Rise class name).
    pub fn rise_name(self) -> &'static str {
        Self::NAMES
            .iter()
            .find(|(class, _)| *class == self)
            .map_or("", |(_, name)| name)
    }

    /// Whether a point of this class is a placed pawn of a world event (K390 (3), RE G5E-Q1): the castle war's crystal
    /// and doors, the Sevenfold monument and the Five Clan crystals (K394, level export v10). Its level group spawns it like a field slot of one body, when its NPC can
    /// fight, though its class keeps its event verdict ([`SpawnerClass::phase3_verdict`]).
    pub const fn is_event_pawn(self) -> bool {
        matches!(
            self,
            Self::CastleWarCrystal
                | Self::CastleWarDoor
                | Self::SevenfoldMonument
                | Self::FiveClanCrystal
        )
    }

    /// Whether a point of this class stands with its level from the start and comes back after its entry's times, like a
    /// field slot of one body (K415 (10), user 2026-12-30): the Monument of Fate (`monomentSpawner_C`, Nation Crystal
    /// 65001 of Death Valley; Arden Valley's point is off, K423 (4): the seed and content 1047 switch every monument and
    /// portal outside the Death Valley zone off) and the portals (`PortalTimeSpawner_C`, Death Valley's Acid 65014, Lava
    /// 65015 and Void 65016), on their `bossPoint_C`. A point stands only where its NPC can fight (content 1032 gives
    /// the four their rows). `guessed`: RE A8 says the monument is present from the level's load and re-registered on
    /// its RegTime; the portals' time window comes from the official server at run time and is not known, so they keep
    /// their RegTime..MaxRegTime cycle only (Void every 7 to 8 hours, as the forum says). Their own rules (the boss by
    /// the last hit's nation, the portal waves) are not built.
    ///
    /// The guard towers (`AICharacter_ChildKule_C`, Phase 11 BATCH21-M, user report 2026-12-31) stand the same way:
    /// the official server sends them as monster entries of their nation (the 26 `Tower` entries of the Death Valley
    /// recording D6A-V, `docs/phase-3/observation-offline.md` section 3; RE 4f415f05c: an ordinary NPC body, no class
    /// of its own); their times are the character's `RespawnTime` and `OnDeathDisappearTime` (`guessed`, as a placed
    /// pawn's, K390 (3)). Their AI is `ro_game::ai::tower`.
    pub const fn stands_with_its_level(self) -> bool {
        matches!(self, Self::Monument | Self::Portal | Self::Tower)
    }

    /// What Phase 3 does with a point of this class in a level group (D-10 as ruled).
    pub fn phase3_verdict(self) -> ClassVerdict {
        match self {
            Self::FieldSlot | Self::Boss => ClassVerdict::Spawned,
            Self::Dungeon => ClassVerdict::ListedNotSpawned,
            Self::BossHourWindow
            | Self::Portal
            | Self::Monument
            | Self::Tower
            | Self::CastleWarCrystal
            | Self::CastleWarDoor
            | Self::SevenfoldMonument
            | Self::FiveClanCrystal => ClassVerdict::EventPhase7,
            Self::DeadSlot | Self::WaveEvent | Self::EventRoomActor => ClassVerdict::OutOfPhase3,
            Self::Operator => ClassVerdict::Stands,
        }
    }
}

impl fmt::Display for SpawnerClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.rise_name())
    }
}

/// Phase 3's verdict on a spawner class (D-10 as ruled 2026-12-12).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClassVerdict {
    /// Field slots and boss points: spawned.
    Spawned,
    /// `dungeonSpawner_C` in a served level: listed, not spawned, reported to the controller.
    ListedNotSpawned,
    /// Towers, monuments, portals and hour-window bosses: event actors of Phase 7.
    EventPhase7,
    /// The event-room and wave classes: not spawned in Phase 3.
    OutOfPhase3,
    /// Operator rows: the NPC stands from the start of its zone on, outside the spawn schedule (Phase 5
    /// Task 15a).
    Stands,
}

/// One entry of a point: what it spawns and when (`spawn_point_entry`), with times in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpawnEntryDef {
    /// `npc_id` (`SSid`).
    pub npc: NpcId,
    /// `count`: how many are alive from this entry at the same time.
    pub count: u16,
    /// `respawn_time_seconds` (`RegTime`), in ms.
    pub respawn_min_ms: u32,
    /// `maximum_respawn_time_seconds` (`MaxRegTime`), in ms; not above `respawn_min_ms` = fixed delay.
    pub respawn_max_ms: u32,
    /// `disappear_time_seconds` (`DisappearTime`): how long the dead body stays, in ms.
    pub corpse_ms: u32,
}

impl SpawnEntryDef {
    /// Whether the delay is fixed (`MaxRegTime` not larger than `RegTime`).
    pub fn is_fixed_delay(&self) -> bool {
        self.respawn_max_ms <= self.respawn_min_ms
    }

    /// The respawn delay range, both ends included: `(RegTime, RegTime)` for a fixed delay, else
    /// `(RegTime, MaxRegTime)`. The lower bound is never below `RegTime`.
    pub fn delay_bounds_ms(&self) -> (u32, u32) {
        if self.is_fixed_delay() {
            (self.respawn_min_ms, self.respawn_min_ms)
        } else {
            (self.respawn_min_ms, self.respawn_max_ms)
        }
    }
}

/// A random location of a boss point (`spawn_point_location`, a `bossPoint_C` of the level).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpawnLocationDef {
    /// Position of the location; the rotation is zero (Rise draws a random yaw at the spawn).
    pub placement: Placement,
    /// `radius`: random radius around the location, cm; 0 = exactly there.
    pub radius_cm: f32,
}

/// The group a point belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpawnGroupRef {
    /// `spawn_group_code` (`L_Dorion/level`).
    pub code: String,
    /// `spawn_group.is_enabled`.
    pub is_enabled: bool,
    /// Whether a zone spawns the group by default (`zone_spawn_group` has a row): a level group.
    /// `false` for event groups.
    pub is_level_group: bool,
}

/// One spawn point and what it spawns.
#[derive(Debug, Clone, PartialEq)]
pub struct SpawnPointDef {
    /// The point's key.
    pub id: SpawnPointId,
    /// `spawner_class`.
    pub class: SpawnerClass,
    /// The point's group.
    pub group: SpawnGroupRef,
    /// Position and facing; a NULL `yaw` (the level does not rotate the actor) is 0.
    pub placement: Placement,
    /// `radius`: spawn radius around the position, cm; a NULL radius (event-room actors, towers:
    /// spawn on the point) is 0. Fractional values are kept (14 rows are not whole).
    pub radius_cm: f32,
    /// `is_enabled` (`EnableSlot`): false = the point never spawns.
    pub is_enabled: bool,
    /// `is_map_npc` (`Map Npc`): true = its monsters respawn; false = spawned once, never respawned.
    pub is_map_npc: bool,
    /// `is_dungeon` (`Is Dungeon`): a boss that never respawns.
    pub is_dungeon: bool,
    /// The entries with respawn and corpse times, in `entry_number` order.
    pub entries: Vec<SpawnEntryDef>,
    /// The entries whose times are NULL (time bosses, towers): never given a default time.
    pub untimed_entries: Vec<NpcId>,
    /// The boss locations, in `location_number` order.
    pub locations: Vec<SpawnLocationDef>,
}

/// A field slot by the name the quests use for it ([`crate::quest::KillTask::slot_names`]).
#[derive(Debug, Clone, PartialEq)]
pub struct NamedSlot {
    /// `slot_name` (`SlotName`); not unique, and not always the actor's name.
    pub name: String,
    /// The slot's own point, cm.
    pub location_cm: Vec3,
}

/// What destroying an event-room actor is worth (`EvennRoomActorSpawner_C`: `KillPoint` and `Nation`, verified;
/// `content.spawn_point.parameters.kill_point` and `.nation`): the crystals of Crystal Fortress War and the monuments
/// of Blood Valley.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoomObjective {
    /// The points its destroyer's team makes; above 0.
    pub kill_point: u32,
    /// The nation it belongs to, whose team makes nothing by it (Crystal Fortress War: the Crystal of Order of team A,
    /// the Crystal of Chaos of team B); `None` = nobody's (`NONE`, `ALL`).
    pub owner: Option<Nation>,
}

/// A guard tower of a nation (`AICharacter_ChildKule_C`; `content.spawn_point.parameters.tower_nation` and
/// `.target_area_radius`, the level's `KuleNation` and `TargetAlan`): it protects the players of its nation and
/// attacks the players of the other nation that come inside its area (RE 4f415f05c; `ro_game::ai::tower`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GuardTower {
    /// `KuleNation`: the nation it belongs to, `KARUS` or `ELMORAD` (verified, level export).
    pub nation: Nation,
    /// `TargetAlan`, cm: the radius inside which it takes a target (`guessed` from the name, Turkish `alan` = area;
    /// `spawn_point.md` 2b), above 0.
    pub target_area_radius_cm: f32,
}

/// Every spawn point by level.
#[derive(Debug, Clone, Default)]
pub struct SpawnTable {
    levels: BTreeMap<String, Vec<SpawnPointDef>>,
    /// Which zone and channel spawns which group (`spawn_select.rs`).
    pub(crate) rules: Option<SpawnRules>,
    named: BTreeMap<String, Vec<NamedSlot>>,
    /// The base each Five Clan crystal belongs to: its point and the base's `PlayerTown_C` actor
    /// (`content.spawn_point.parameters.base_actor`, level export v10).
    bases: BTreeMap<SpawnPointId, String>,
    /// The class of the actor a point spawns where the point names its own (a portal's `PortalClass`,
    /// `content.spawn_point.parameters.portal_class`, BATCH21-L): its point and the class name.
    actor_classes: BTreeMap<SpawnPointId, String>,
    /// The event-room actors that are worth points.
    objectives: BTreeMap<SpawnPointId, RoomObjective>,
    /// The guard towers, by their point.
    guards: BTreeMap<SpawnPointId, GuardTower>,
}

impl SpawnTable {
    /// The table of `points` (each level's points in the order given).
    pub fn new(points: impl IntoIterator<Item = SpawnPointDef>) -> Self {
        let mut levels: BTreeMap<String, Vec<SpawnPointDef>> = BTreeMap::new();
        for point in points {
            levels
                .entry(point.id.level_path.clone())
                .or_default()
                .push(point);
        }
        Self {
            levels,
            rules: None,
            named: BTreeMap::new(),
            bases: BTreeMap::new(),
            actor_classes: BTreeMap::new(),
            objectives: BTreeMap::new(),
            guards: BTreeMap::new(),
        }
    }

    /// The table with its guard towers, each by its point.
    #[must_use]
    pub fn with_guard_towers(
        mut self,
        guards: impl IntoIterator<Item = (SpawnPointId, GuardTower)>,
    ) -> Self {
        self.guards.extend(guards);
        self
    }

    /// The guard tower of the point `id`; `None` for a point that is no guard tower.
    pub fn guard_tower_of(&self, id: &SpawnPointId) -> Option<GuardTower> {
        self.guards.get(id).copied()
    }

    /// The table with what its event-room actors are worth, each by its point.
    #[must_use]
    pub fn with_objectives(
        mut self,
        objectives: impl IntoIterator<Item = (SpawnPointId, RoomObjective)>,
    ) -> Self {
        self.objectives.extend(objectives);
        self
    }

    /// What destroying the actor of the point `id` is worth; `None` for a point that is worth nothing.
    pub fn objective_of(&self, id: &SpawnPointId) -> Option<RoomObjective> {
        self.objectives.get(id).copied()
    }

    /// The table with the bases of its Five Clan crystals: each point and the `PlayerTown_C` actor of its base.
    #[must_use]
    pub fn with_base_actors(
        mut self,
        bases: impl IntoIterator<Item = (SpawnPointId, String)>,
    ) -> Self {
        self.bases.extend(bases);
        self
    }

    /// The `PlayerTown_C` actor of the base the point `id` stands for (a Five Clan crystal); `None` for another
    /// point.
    pub fn base_actor_of(&self, id: &SpawnPointId) -> Option<&str> {
        self.bases.get(id).map(String::as_str)
    }

    /// The table with the actor classes its points name: each point and the class of the actor it spawns.
    #[must_use]
    pub fn with_actor_classes(
        mut self,
        classes: impl IntoIterator<Item = (SpawnPointId, String)>,
    ) -> Self {
        self.actor_classes.extend(classes);
        self
    }

    /// The class of the actor the point `id` spawns when the point names one (a portal: `BP_PortalGate_Void_C`);
    /// `None` for a point whose body is a plain spawned NPC (`BP_NPC_Base_C`).
    pub fn actor_class_of(&self, id: &SpawnPointId) -> Option<&str> {
        self.actor_classes.get(id).map(String::as_str)
    }

    /// The table with the names of its field slots, each with its level.
    #[must_use]
    pub fn with_named_slots(
        mut self,
        slots: impl IntoIterator<Item = (String, NamedSlot)>,
    ) -> Self {
        for (level, slot) in slots {
            self.named.entry(level).or_default().push(slot);
        }
        self
    }

    /// The field slots of `level_path` by name, those that never spawn included: the client looks at the
    /// same actors (`GetMonsterSlotLocation`: every `BP_SpawnerSlot_C` of the level).
    pub fn named_slots(&self, level_path: &str) -> &[NamedSlot] {
        self.named.get(level_path).map_or(&[], Vec::as_slice)
    }

    /// The points of `level_path`, every group and class; empty for an unknown level.
    pub fn for_level(&self, level_path: &str) -> &[SpawnPointDef] {
        self.levels.get(level_path).map_or(&[], Vec::as_slice)
    }

    /// The levels that hold points.
    pub fn level_paths(&self) -> impl Iterator<Item = &str> {
        self.levels.keys().map(String::as_str)
    }

    /// The NPCs that stand in `level_path` by an operator row, each with its point: the row, its group and the
    /// group's link to a zone are switched on. An entry with respawn times is a monster's and is not one.
    /// Whether an event NPC is in the game is this switch alone (`content.spawn_point.is_enabled`, K219 (4)).
    pub fn event_npcs(&self, level_path: &str) -> impl Iterator<Item = (&SpawnPointDef, NpcId)> {
        self.for_level(level_path)
            .iter()
            .filter(|point| {
                point.class == SpawnerClass::Operator
                    && point.is_enabled
                    && point.group.is_enabled
                    && point.group.is_level_group
            })
            .filter_map(|point| Some((point, *point.untimed_entries.first()?)))
    }

    /// Number of points.
    pub fn point_count(&self) -> usize {
        self.levels.values().map(Vec::len).sum()
    }

    /// Number of entries, timed and untimed.
    pub fn entry_count(&self) -> usize {
        self.points()
            .map(|p| p.entries.len() + p.untimed_entries.len())
            .sum()
    }

    /// Number of boss locations.
    pub fn location_count(&self) -> usize {
        self.points().map(|p| p.locations.len()).sum()
    }

    fn points(&self) -> impl Iterator<Item = &SpawnPointDef> {
        self.levels.values().flatten()
    }

    /// What Phase 3 spawns (D-10 as ruled): the enabled `BP_SpawnerSlot_C` and `bossSpawner_C`
    /// points of the enabled level groups, each with the entries whose monster has a combat-ready
    /// `npc_stat` row and whose times are set. Everything else is a report line: the event groups
    /// (time bosses, hour-window bosses), the classes of later phases, the listed dungeon slots, the
    /// disabled points and groups, the untimed entries and the monsters without combat values.
    pub fn spawnable(&self, stats: &NpcStatTable) -> SpawnableReport {
        let mut report = SpawnableReport::default();
        for (level, points) in &self.levels {
            report
                .levels
                .insert(level.clone(), level_report(points, stats));
        }
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(min: u32, max: u32) -> SpawnEntryDef {
        SpawnEntryDef {
            npc: NpcId(1),
            count: 1,
            respawn_min_ms: min,
            respawn_max_ms: max,
            corpse_ms: 60_000,
        }
    }

    #[test]
    fn a_maximum_not_above_the_minimum_is_a_fixed_delay() {
        assert_eq!(entry(20_000, 0).delay_bounds_ms(), (20_000, 20_000));
        assert_eq!(entry(20_000, 20_000).delay_bounds_ms(), (20_000, 20_000));
        assert_eq!(entry(20_000, 10_000).delay_bounds_ms(), (20_000, 20_000));
        assert_eq!(
            entry(3_600_000, 14_400_000).delay_bounds_ms(),
            (3_600_000, 14_400_000)
        );
        assert!(!entry(1, 2).is_fixed_delay());
    }

    /// Export v10: a Five Clan crystal's point names its base; another point names none.
    #[test]
    fn a_crystal_point_names_its_base() {
        let id = |name: &str| SpawnPointId {
            level_path: "/Game/Maps/ClanBoss5v5/L_ClanBoss_5v5".to_owned(),
            slot_object_name: name.to_owned(),
        };
        let table = SpawnTable::new([]).with_base_actors([
            (id("ATeam_Kristal_C_1"), "PlayerTown_C_1".to_owned()),
            (id("ATeam_Kristal_C_7"), "PlayerTown_C_9".to_owned()),
        ]);
        assert_eq!(
            table.base_actor_of(&id("ATeam_Kristal_C_7")),
            Some("PlayerTown_C_9")
        );
        assert_eq!(table.base_actor_of(&id("BossRazorclaw_0")), None);
    }

    /// BATCH21-L: a portal's point names the class of its actor (`PortalClass`); another point names none.
    #[test]
    fn a_portal_point_names_its_actor_class() {
        let id = |name: &str| SpawnPointId {
            level_path: "/Game/Maps/DeathValley/L_IsleOfConquest_Revize".to_owned(),
            slot_object_name: name.to_owned(),
        };
        let table = SpawnTable::new([]).with_actor_classes([
            (
                id("PortalTimeSpawner_C_2"),
                "BP_PortalGate_Void_C".to_owned(),
            ),
            (
                id("PortalTimeSpawner_C_3"),
                "BP_PortalGate_Toxic_C".to_owned(),
            ),
        ]);
        assert_eq!(
            table.actor_class_of(&id("PortalTimeSpawner_C_2")),
            Some("BP_PortalGate_Void_C")
        );
        assert_eq!(
            table.actor_class_of(&id("PortalTimeSpawner_C_3")),
            Some("BP_PortalGate_Toxic_C")
        );
        assert_eq!(table.actor_class_of(&id("monomentSpawner_C_0")), None);
    }

    /// K415 (10): only the monuments and the portals stand with their level beside the field slots, bosses and pawns.
    #[test]
    fn the_monuments_portals_and_towers_stand_with_their_level() {
        // K415 (10) the monuments and portals; Phase 11 BATCH21-M the guard towers.
        for (class, _) in SpawnerClass::NAMES {
            assert_eq!(
                class.stands_with_its_level(),
                matches!(
                    class,
                    SpawnerClass::Monument | SpawnerClass::Portal | SpawnerClass::Tower
                ),
                "{class}"
            );
        }
        // vacuum guard
        assert!(SpawnerClass::NAMES.len() > 2);
    }

    #[test]
    fn every_class_name_round_trips() {
        for (class, name) in SpawnerClass::NAMES {
            assert_eq!(SpawnerClass::parse(name), Some(class));
            assert_eq!(class.rise_name(), name);
        }
        assert_eq!(SpawnerClass::parse("bossspawner_c"), None);
    }

    #[test]
    fn d10_verdicts() {
        assert_eq!(
            SpawnerClass::FieldSlot.phase3_verdict(),
            ClassVerdict::Spawned
        );
        assert_eq!(SpawnerClass::Boss.phase3_verdict(), ClassVerdict::Spawned);
        assert_eq!(
            SpawnerClass::Dungeon.phase3_verdict(),
            ClassVerdict::ListedNotSpawned
        );
        for class in [
            SpawnerClass::Tower,
            SpawnerClass::Monument,
            SpawnerClass::Portal,
            SpawnerClass::BossHourWindow,
            SpawnerClass::CastleWarCrystal,
            SpawnerClass::CastleWarDoor,
            SpawnerClass::SevenfoldMonument,
            SpawnerClass::FiveClanCrystal,
        ] {
            assert_eq!(class.phase3_verdict(), ClassVerdict::EventPhase7, "{class}");
            // K390 (3): only the castle war's and Sevenfold's placed pawns stand with their level.
            assert_eq!(
                class.is_event_pawn(),
                matches!(
                    class,
                    SpawnerClass::CastleWarCrystal
                        | SpawnerClass::CastleWarDoor
                        | SpawnerClass::SevenfoldMonument
                        | SpawnerClass::FiveClanCrystal
                ),
                "{class}"
            );
            assert_eq!(
                SpawnerClass::parse(class.rise_name()),
                Some(class),
                "{class}"
            );
        }
    }
}
