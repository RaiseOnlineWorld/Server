//! Reading the spawner actors of one level line of `data/levels/level-actors.jsonl`
//! (`docs/data/level-export.md`, `spawn_point.md` section 7). The export has already resolved every
//! property through the class defaults (level-export.md section 4), so a property the class declares
//! but the line lacks is an error naming the level, actor and property, never a default.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{Map, Value};

use super::dropped::{BOSS_POINT_DROPS, Drop, ROOT_DROPS, actor_drops};
use super::parameters::parameters;
use super::props::{Props, object_name};
use super::rooms::{EventRoom, is_room_class, read_room};
pub use super::slots::{SlotEntry, SlotSettings};
use super::slots::{slot_entry, slot_list, slot_settings};
use crate::error::ImportError;
use crate::extract::Node;
use crate::value::Scalar;

/// The level export file in the snapshot.
pub const LEVEL_EXPORT: &str = "data/levels/level-actors.jsonl";

const PACKAGE_PREFIX: &str = "RiseOnline/Content/";
const LEVEL_EXTENSION: &str = ".umap";
/// The outer class of a top-level actor.
const LEVEL_CLASS: &str = "Level";
/// The candidate positions the `pointList` of a spawner refers to.
const BOSS_POINT_CLASS: &str = "bossPoint_C";
/// Placed actors whose class name says "spawner" but that another group owns (`event-spawn-model.md`
/// section 7): `ObjectSpawner_C` spawns gathering objects (14i).
const OTHER_SPAWNER_CLASSES: [&str; 1] = ["ObjectSpawner_C"];

/// The actor classes the seed reads (`spawn_point.spawner_class`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SpawnerClass {
    FieldSlot,
    DeadFieldSlot,
    Boss,
    HourWindowBoss,
    Dungeon,
    Monument,
    Portal,
    Wave,
    EventRoomActor,
    Tower,
    /// K390 (3), RE G5E-Q1: the castle war's crystal (the Hearth of the Castle), an attackable placed pawn.
    CastleWarCrystal,
    /// A door of the castle, an attackable placed pawn.
    CastleWarDoor,
    /// The Sevenfold monument, an attackable placed pawn.
    SevenfoldMonument,
    /// A Five Clan crystal of Titan's Arena (export v10), placed hidden in front of a base.
    FiveClanCrystal,
}

impl SpawnerClass {
    pub const ALL: [Self; 14] = [
        Self::FieldSlot,
        Self::DeadFieldSlot,
        Self::Boss,
        Self::HourWindowBoss,
        Self::Dungeon,
        Self::Monument,
        Self::Portal,
        Self::Wave,
        Self::EventRoomActor,
        Self::Tower,
        Self::CastleWarCrystal,
        Self::CastleWarDoor,
        Self::SevenfoldMonument,
        Self::FiveClanCrystal,
    ];

    /// The Rise Blueprint class, verbatim.
    pub fn class_name(self) -> &'static str {
        match self {
            Self::FieldSlot => "BP_SpawnerSlot_C",
            Self::DeadFieldSlot => "BP_DeadSpawnerSlot_C",
            Self::Boss => "bossSpawner_C",
            Self::HourWindowBoss => "bossTimeSpawner_C",
            Self::Dungeon => "dungeonSpawner_C",
            Self::Monument => "monomentSpawner_C",
            Self::Portal => "PortalTimeSpawner_C",
            Self::Wave => "EgyptionEventSpawner_C",
            Self::EventRoomActor => "EvennRoomActorSpawner_C",
            Self::Tower => "AICharacter_ChildKule_C",
            Self::CastleWarCrystal => "BP_CastleDefenseWarCrystal_C",
            Self::CastleWarDoor => "BP_CastleDefenseWarInteractableDoor_C",
            Self::SevenfoldMonument => "BP_SevenfoldMonument_C",
            Self::FiveClanCrystal => "ATeam_Kristal_C",
        }
    }

    pub fn from_class_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.class_name() == name)
    }

    /// `SIDSlotAIList` is an array of SlotAIInfo (else one struct).
    fn has_slot_array(self) -> bool {
        matches!(
            self,
            Self::FieldSlot | Self::DeadFieldSlot | Self::Dungeon | Self::Wave
        )
    }

    /// The classes with `pointList` (boss, time-boss, portal and monument spawners).
    fn has_points(self) -> bool {
        matches!(
            self,
            Self::Boss | Self::HourWindowBoss | Self::Monument | Self::Portal
        )
    }
}

/// The five lists of the wave spawner, in difficulty order 0..4 (`spawn_point.md` section 7).
const WAVE_LISTS: [&str; 5] = [
    "SIDSlotAIList",
    "SIDSlotAIList_Hard",
    "SIDSlotAIList_Hell",
    "SIDSlotAIList_Death",
    "SIDSlotAIList_Hero",
];

/// A `bossPoint_C` a spawner refers to.
#[derive(Debug, Clone, PartialEq)]
pub struct BossPoint {
    pub name: String,
    pub position: [f32; 3],
    pub radius: f64,
}

/// What a spawner spawns.
#[derive(Debug, Clone, PartialEq)]
pub enum Spawns {
    /// The SlotAIInfo lists; one list except for the wave spawner (five, by difficulty).
    Slots(Vec<Vec<SlotEntry>>),
    /// An event-room actor: `SpawnSId`, `ActorRespawnTime`, `ActorDisappearTime`.
    EventRoomActor {
        npc_id: i32,
        respawn_time_seconds: f32,
        disappear_time_seconds: f32,
    },
    /// A placed tower: `SSid`; its respawn, seconds: the character's `RespawnTime`; its corpse time
    /// `OnDeathDisappearTime` (Phase 11 BATCH21-M, read as a placed pawn's, K390 (3)).
    Tower {
        npc_id: i32,
        respawn_time_seconds: f32,
        disappear_time_seconds: f32,
    },
    /// A placed pawn of a world event (K390 (3)): `SpawnSSid` (equal to `SSid`); its respawn, seconds:
    /// `ActorRespawnTime`, or the character's `RespawnTime` where that is 0; its corpse time `OnDeathDisappearTime`.
    Pawn {
        npc_id: i32,
        respawn_time_seconds: f32,
        disappear_time_seconds: f32,
    },
}

/// One spawner or placed tower.
#[derive(Debug, Clone, PartialEq)]
pub struct Spawner {
    pub class: SpawnerClass,
    /// The actor name (`spawn_point.slot_object_name`).
    pub name: String,
    /// `L_Dorion:PersistentLevel.Azurak`.
    pub source_reference: String,
    pub position: [f32; 3],
    pub yaw: Option<f32>,
    /// `None` for event-room actors and towers.
    pub slot: Option<SlotSettings>,
    pub spawns: Spawns,
    /// The resolved `pointList`, in list order.
    pub points: Vec<BossPoint>,
    /// `spawn_point.parameters` (`spawn_point.md` 2c).
    pub parameters: Map<String, Value>,
    /// The members of the actor, its root component and its boss points that were not read.
    pub dropped: Vec<DroppedMember>,
}

/// A member the seed does not read, with its reason (`dropped.rs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DroppedMember {
    /// `bossSpawner_C`, `bossSpawner_C root component`, `bossPoint_C`, ...
    pub owner: String,
    pub member: String,
    pub reason: &'static str,
}

fn dropped(owner: &str, members: Vec<(String, &'static str)>) -> Vec<DroppedMember> {
    members
        .into_iter()
        .map(|(member, reason)| DroppedMember {
            owner: owner.to_owned(),
            member,
            reason,
        })
        .collect()
}

/// The spawners of one level line.
#[derive(Debug, Clone, PartialEq)]
pub struct LevelSpawners {
    /// `/Game/Maps/Dorion/L_Dorion`
    pub level_path: String,
    pub spawners: Vec<Spawner>,
    /// Classes of placed actors that look like spawners but are neither read nor owned elsewhere:
    /// `(actor, class)`. A seed error.
    pub unknown_classes: Vec<(String, String)>,
    /// The placed event rooms (`EventRoom*_C`).
    pub rooms: Vec<EventRoom>,
}

/// `L_Dorion` of `/Game/Maps/Dorion/L_Dorion`.
pub fn level_name(level_path: &str) -> &str {
    level_path.rsplit('/').next().unwrap_or(level_path)
}

/// One export of the line, by its index.
struct Exports<'a> {
    level_path: String,
    by_index: HashMap<i64, &'a Node>,
}

impl<'a> Exports<'a> {
    /// The export an object reference points to; it must be in this level.
    fn resolve(&self, reference: &Node) -> Result<&'a Node, ImportError> {
        let path = reference.field("ObjectPath")?;
        let Scalar::Text(target) = path.scalar()? else {
            return Err(path.error("expected an object path"));
        };
        let index = target
            .strip_prefix(self.level_path.as_str())
            .and_then(|rest| rest.strip_prefix('.'))
            .and_then(|i| i.parse::<i64>().ok())
            .ok_or_else(|| {
                path.error(format!(
                    "`{target}` is not an export of {}",
                    self.level_path
                ))
            })?;
        self.by_index
            .get(&index)
            .copied()
            .ok_or_else(|| path.error(format!("export {index} is not in the level line")))
    }
}

/// Reads one line of the level export. `None` for the class-default lines.
pub fn read_line(
    file: &Arc<str>,
    line: usize,
    text: &[u8],
) -> Result<Option<LevelSpawners>, ImportError> {
    let root = Node::root(file, line, text)?;
    if root.get("classDefaults")?.is_some() {
        return Ok(None);
    }
    let path_node = root.field("path")?;
    let Scalar::Text(package) = path_node.scalar()? else {
        return Err(path_node.error("the level path is not a string"));
    };
    let level_path = package
        .strip_prefix(PACKAGE_PREFIX)
        .and_then(|p| p.strip_suffix(LEVEL_EXTENSION))
        .map(|p| format!("/Game/{p}"))
        .ok_or_else(|| path_node.error(format!("`{package}` is no level package path")))?;
    let items = root.field("exports")?.items()?;
    let mut by_index = HashMap::with_capacity(items.len());
    for export in items {
        let index = Props::new(export, "export").int("index")?;
        if by_index.insert(index, export).is_some() {
            return Err(export.error(format!("export index {index} occurs twice")));
        }
    }
    let exports = Exports {
        level_path: level_path.clone(),
        by_index,
    };
    let bases = crystal_bases(items, &level_path)?;
    let mut spawners = Vec::new();
    let mut unknown_classes = Vec::new();
    let mut rooms = Vec::new();
    for export in items {
        let head = Props::new(export, "export");
        if head.text("outerClass")? != LEVEL_CLASS {
            continue;
        }
        let class = head.text("class")?;
        let name = head.text("name")?;
        match SpawnerClass::from_class_name(&class) {
            Some(class) => {
                let outer = head.text("outer")?;
                let source_reference = format!("{}:{outer}.{name}", level_name(&level_path));
                spawners.push(read_spawner(
                    &exports,
                    export,
                    class,
                    name,
                    source_reference,
                )?);
            }
            None if is_room_class(&class) => {
                let at = format!("{level_path}:{name}");
                rooms.push(read_room(export, class, name, &at)?);
            }
            None if class.to_ascii_lowercase().contains("spawner")
                && !OTHER_SPAWNER_CLASSES.contains(&class.as_str()) =>
            {
                unknown_classes.push((name, class));
            }
            None => {}
        }
    }
    // K390 (3): a Five Clan crystal belongs to the base that names it (`PlayerTown_C.FiveClanCrystal`).
    for spawner in &mut spawners {
        if spawner.class == SpawnerClass::FiveClanCrystal
            && let Some(base) = bases.get(&spawner.name)
        {
            spawner
                .parameters
                .insert("base_actor".to_owned(), Value::String(base.clone()));
        }
    }
    Ok(Some(LevelSpawners {
        level_path,
        spawners,
        unknown_classes,
        rooms,
    }))
}

/// The class of the placed bases of Titan's Arena, whose `FiveClanCrystal` names their crystal.
const BASE_CLASS: &str = "PlayerTown_C";

/// The crystal actor each base of the level names (`PlayerTown_C.FiveClanCrystal`), by crystal name: the crystal
/// `ATeam_Kristal_C_1` of `ATeam_Kristal_C'L_ClanBoss_5v5:PersistentLevel.ATeam_Kristal_C_1'` belongs to that base.
fn crystal_bases(items: &[Node], level_path: &str) -> Result<HashMap<String, String>, ImportError> {
    let mut bases = HashMap::new();
    for export in items {
        let head = Props::new(export, "export");
        if head.text("outerClass")? != LEVEL_CLASS || head.text("class")? != BASE_CLASS {
            continue;
        }
        let base = head.text("name")?;
        let Some(reference) = export.field("properties")?.get("FiveClanCrystal")? else {
            continue;
        };
        if matches!(reference.scalar(), Ok(Scalar::Null)) {
            continue;
        }
        let at = format!("{level_path}:{base}");
        let named = object_name(reference, &at)?;
        let crystal = named.rsplit('.').next().unwrap_or(&named).to_owned();
        bases.insert(crystal, base);
    }
    Ok(bases)
}

fn read_spawner(
    exports: &Exports<'_>,
    export: &Node,
    class: SpawnerClass,
    name: String,
    source_reference: String,
) -> Result<Spawner, ImportError> {
    let at = format!("{}:{name}", exports.level_path);
    let props = Props::new(export.field("properties")?, &at);
    let mut dropped_members = Vec::new();
    let (position, yaw) = root_location(
        exports,
        &props,
        true,
        class.class_name(),
        &mut dropped_members,
    )?;
    let slot = match class {
        SpawnerClass::EventRoomActor
        | SpawnerClass::Tower
        | SpawnerClass::CastleWarCrystal
        | SpawnerClass::CastleWarDoor
        | SpawnerClass::SevenfoldMonument
        | SpawnerClass::FiveClanCrystal => None,
        _ => Some(slot_settings(&props, class, &name)?),
    };
    let spawns = match class {
        SpawnerClass::EventRoomActor => Spawns::EventRoomActor {
            npc_id: props.i32("SpawnSId")?,
            respawn_time_seconds: props.real("ActorRespawnTime")?,
            disappear_time_seconds: props.real("ActorDisappearTime")?,
        },
        SpawnerClass::Tower => {
            let npc_id = props.i32("SSid")?;
            let copy = props.i32("Kulessid")?;
            if copy != npc_id {
                return Err(props.node().error(format!(
                    "{at}: Kulessid {copy} differs from SSid {npc_id}; which one the tower spawns is unresolved"
                )));
            }
            Spawns::Tower {
                npc_id,
                respawn_time_seconds: props.real("RespawnTime")?,
                disappear_time_seconds: props.real("OnDeathDisappearTime")?,
            }
        }
        SpawnerClass::CastleWarCrystal
        | SpawnerClass::CastleWarDoor
        | SpawnerClass::SevenfoldMonument
        | SpawnerClass::FiveClanCrystal => {
            let npc_id = props.i32("SpawnSSid")?;
            let copy = props.i32("SSid")?;
            if copy != npc_id {
                return Err(props.node().error(format!(
                    "{at}: SSid {copy} differs from SpawnSSid {npc_id}; which one the pawn spawns is unresolved"
                )));
            }
            let own = props.real("ActorRespawnTime")?;
            let character = props.real("RespawnTime")?;
            Spawns::Pawn {
                npc_id,
                respawn_time_seconds: if own > 0.0 { own } else { character },
                disappear_time_seconds: props.real("OnDeathDisappearTime")?,
            }
        }
        SpawnerClass::Wave => Spawns::Slots(
            WAVE_LISTS
                .iter()
                .map(|key| slot_list(&props, key))
                .collect::<Result<_, _>>()?,
        ),
        _ if class.has_slot_array() => Spawns::Slots(vec![slot_list(&props, "SIDSlotAIList")?]),
        _ => Spawns::Slots(vec![vec![slot_entry(
            &props,
            props.required("SIDSlotAIList")?,
        )?]]),
    };
    let points = if class.has_points() {
        props
            .required("pointList")?
            .items()?
            .iter()
            .map(|reference| boss_point(exports, reference, &at, &mut dropped_members))
            .collect::<Result<_, _>>()?
    } else {
        Vec::new()
    };
    let parameters = parameters(&props, class)?;
    dropped_members.extend(dropped(
        class.class_name(),
        props.finish(actor_drops(class))?,
    ));
    Ok(Spawner {
        class,
        parameters,
        dropped: dropped_members,
        name,
        source_reference,
        position,
        yaw,
        slot,
        spawns,
        points,
    })
}

/// The location of the actor's RootComponent and its yaw, if the level rotates it. A root attached
/// to another component would make the relative location no world position: an error.
/// `with_yaw` false: the rotation is not read (a boss point's facing). The members of the root that are
/// not read are added to `dropped` (owner `<owner> root component`).
fn root_location(
    exports: &Exports<'_>,
    props: &Props<'_>,
    with_yaw: bool,
    owner: &str,
    dropped_members: &mut Vec<DroppedMember>,
) -> Result<([f32; 3], Option<f32>), ImportError> {
    let root = exports.resolve(props.required("RootComponent")?)?;
    let root_props = Props::new(root.field("properties")?, props.at());
    if root_props.optional("AttachParent")?.is_some() {
        return Err(root.error(format!(
            "{}: the root component is attached to another component",
            props.at()
        )));
    }
    let location = root_props.required("RelativeLocation")?;
    let position = vector(location, props.at())?;
    let yaw = if with_yaw {
        match root_props.optional("RelativeRotation")? {
            Some(rotation) => Some(Props::new(rotation, props.at()).real("Yaw")?),
            None => None,
        }
    } else {
        None
    };
    let drops: Vec<Drop> = ROOT_DROPS
        .iter()
        .chain(if with_yaw { &[][..] } else { BOSS_POINT_DROPS })
        .copied()
        .collect();
    dropped_members.extend(dropped(
        &format!("{owner} root component"),
        root_props.finish(&drops)?,
    ));
    Ok((position, yaw))
}

fn vector(node: &Node, at: &str) -> Result<[f32; 3], ImportError> {
    let v = Props::new(node, at);
    Ok([v.real("X")?, v.real("Y")?, v.real("Z")?])
}

fn boss_point(
    exports: &Exports<'_>,
    reference: &Node,
    at: &str,
    dropped_members: &mut Vec<DroppedMember>,
) -> Result<BossPoint, ImportError> {
    let point = exports.resolve(reference)?;
    let head = Props::new(point, at);
    let class = head.text("class")?;
    if class != BOSS_POINT_CLASS {
        return Err(reference.error(format!(
            "{at}: pointList refers to a {class}, not a {BOSS_POINT_CLASS}"
        )));
    }
    let name = head.text("name")?;
    let point_at = format!("{at} -> {name}");
    let props = Props::new(point.field("properties")?, &point_at);
    let (position, _) = root_location(exports, &props, false, BOSS_POINT_CLASS, dropped_members)?;
    let radius = props.double("Radius")?;
    dropped_members.extend(dropped(BOSS_POINT_CLASS, props.finish(BOSS_POINT_DROPS)?));
    Ok(BossPoint {
        radius,
        name,
        position,
    })
}
