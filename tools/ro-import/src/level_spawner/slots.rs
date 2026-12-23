//! Reading the slot of a spawner below TargetPoint: its switches and its SlotAIInfo lists
//! (`spawn_point.md` sections 2 and 7).

use std::collections::HashMap;

use super::export::SpawnerClass;
use super::props::Props;
use crate::error::ImportError;
use crate::extract::Node;

/// One SlotAIInfo element (`Name`, a copied editor label, is not read: spawn_point_entry.md 2b).
#[derive(Debug, Clone, PartialEq)]
pub struct SlotEntry {
    pub npc_id: i32,
    pub count: i32,
    pub respawn_time_seconds: f32,
    pub maximum_respawn_time_seconds: f32,
    pub disappear_time_seconds: f32,
}

/// The switches of a spawner slot (the classes below TargetPoint).
#[derive(Debug, Clone, PartialEq)]
pub struct SlotSettings {
    pub slot_name: String,
    /// `MapName`; the wave spawner has none.
    pub map_label: Option<String>,
    pub zone_id: i32,
    pub radius: f64,
    pub is_enabled: bool,
    /// `IsLoadDB`: the official server replaces monster, count and times from its own rows.
    pub is_load_db: bool,
    pub is_map_npc: bool,
    pub hide_on_world_map: bool,
    pub is_final_boss: bool,
    pub is_dungeon: bool,
    pub is_swamp_monster: bool,
    /// `TimeBos` (boss spawners only).
    pub is_time_boss: bool,
}

/// The slot switches of a spawner below TargetPoint; `SlotObjeName` must be the actor name.
pub fn slot_settings(
    props: &Props<'_>,
    class: SpawnerClass,
    name: &str,
) -> Result<SlotSettings, ImportError> {
    let object_name = props.text("SlotObjeName")?;
    if object_name != name {
        return Err(props.node().error(format!(
            "{}: SlotObjeName `{object_name}` differs from the actor name",
            props.at()
        )));
    }
    use SpawnerClass as C;
    let has = |classes: &[SpawnerClass]| classes.contains(&class);
    let flag = |key: &str, classes: &[SpawnerClass]| -> Result<bool, ImportError> {
        if has(classes) {
            props.bool(key)
        } else {
            Ok(false)
        }
    };
    let is_time_boss = flag("TimeBos", &[C::Boss, C::HourWindowBoss, C::Portal])?;
    if is_time_boss && class != C::Boss {
        return Err(props.node().error(format!(
            "{}: TimeBos is set on a {}; only boss spawners are time bosses",
            props.at(),
            class.class_name()
        )));
    }
    Ok(SlotSettings {
        slot_name: props.ftext("SlotName")?,
        map_label: if class == C::Wave {
            None
        } else {
            Some(props.ftext("MapName")?)
        },
        zone_id: props.i32("ZoneID")?,
        radius: props.double("Radius")?,
        is_enabled: props.bool("EnableSlot")?,
        is_load_db: props.bool("IsLoadDB")?,
        is_map_npc: if class == C::Dungeon {
            false
        } else {
            props.bool("Map Npc")?
        },
        hide_on_world_map: flag("BigMapHide", &[C::FieldSlot, C::DeadFieldSlot])?,
        is_final_boss: flag(
            "IsFinalBoss",
            &[
                C::Boss,
                C::HourWindowBoss,
                C::Dungeon,
                C::Monument,
                C::Portal,
            ],
        )?,
        is_dungeon: flag(
            "Is Dungeon",
            &[C::Boss, C::HourWindowBoss, C::Monument, C::Portal],
        )?,
        is_swamp_monster: flag("IsSwampMonster", &[C::Dungeon])?,
        is_time_boss,
    })
}

pub fn slot_list(props: &Props<'_>, key: &str) -> Result<Vec<SlotEntry>, ImportError> {
    props
        .required(key)?
        .items()?
        .iter()
        .map(|item| slot_entry(props, item))
        .collect()
}

/// One SlotAIInfo struct. Its member names carry Blueprint suffixes (`RegTime_10_A64A…`).
pub fn slot_entry(props: &Props<'_>, node: &Node) -> Result<SlotEntry, ImportError> {
    let mut members: HashMap<&str, &Node> = HashMap::new();
    for (key, value) in node.entries()? {
        let base = blueprint_member(key);
        if members.insert(base, value).is_some() {
            return Err(node.error(format!("{}: member {base} occurs twice", props.at())));
        }
    }
    let member = |name: &str| -> Result<&Node, ImportError> {
        members.get(name).copied().ok_or_else(|| {
            node.error(format!(
                "{}: SlotAIInfo member {name} is missing",
                props.at()
            ))
        })
    };
    let at = props.at();
    Ok(SlotEntry {
        npc_id: Props::scalar_i32(member("SSid")?, at)?,
        count: Props::scalar_i32(member("Count")?, at)?,
        respawn_time_seconds: Props::scalar_real(member("RegTime")?, at)?,
        maximum_respawn_time_seconds: Props::scalar_real(member("MaxRegTime")?, at)?,
        disappear_time_seconds: Props::scalar_real(member("DisappearTime")?, at)?,
    })
}

/// `RegTime` of `RegTime_10_A64A898E4A3C4610BEFB27A9FC7E804A`: the name before the first `_<digits>_`.
pub fn blueprint_member(key: &str) -> &str {
    let mut search = 0;
    while let Some(found) = key.get(search..).and_then(|rest| rest.find('_')) {
        let start = search + found;
        let rest = key.get(start + 1..).unwrap_or("");
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 && rest.as_bytes().get(digits) == Some(&b'_') {
            return key.get(..start).unwrap_or(key);
        }
        search = start + 1;
    }
    key
}
