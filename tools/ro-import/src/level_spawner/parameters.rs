//! `spawn_point.parameters`: the class-specific properties of a spawner under English keys
//! (`spawn_point.md` 2c). Placement properties only, never NPC data (K62).

use serde_json::{Map, Value};

use super::export::SpawnerClass;
use super::props::{Props, object_name};
use crate::error::ImportError;

/// `spawn_point.parameters`: the class-specific keys of `spawn_point.md` 2c.
pub fn parameters(
    props: &Props<'_>,
    class: SpawnerClass,
) -> Result<Map<String, Value>, ImportError> {
    let mut map = Map::new();
    let mut put = |key: &str, value: Value| {
        map.insert(key.to_owned(), value);
    };
    match class {
        SpawnerClass::Monument => {
            put(
                "monument_type",
                props.member("Moniment Type", "RiseMonomentType")?.into(),
            );
            put("item_id", props.int("Item ID")?.into());
            put("give_radius", f64::from(props.real("Give Radius")?).into());
            put("maximum_give", props.int("Maxgive")?.into());
        }
        SpawnerClass::Portal => {
            put(
                "portal_class",
                object_name(props.required("PortalClass")?, props.at())?.into(),
            );
        }
        SpawnerClass::Wave => {
            put(
                "wave_interval_seconds",
                props.int("NewMonsterSpawnTime (SEC)")?.into(),
            );
            put(
                "wave_break_every_seconds",
                props.int("MolaEvery(SEC)")?.into(),
            );
            put("wave_break_seconds", props.int("MolaSuresi(SEC)")?.into());
            put(
                "door_open_after_seconds",
                f64::from(props.real("DoorOpenAfter(sec)")?).into(),
            );
        }
        SpawnerClass::EventRoomActor => {
            put("kill_point", props.int("KillPoint")?.into());
            put("nation", props.member("Nation", "Nation")?.into());
            put(
                "object_type",
                props.member("ObjeType", "EventObjeType")?.into(),
            );
            put("mage_npc_id", props.int("SpawnSId_Mage")?.into());
            put("is_team_mode", props.bool("IsTeamMode")?.into());
            put("team_id", props.int("TeamId")?.into());
        }
        SpawnerClass::FieldSlot | SpawnerClass::DeadFieldSlot => {
            if class == SpawnerClass::FieldSlot {
                let limits = props
                    .required("DropPremiumLimit")?
                    .items()?
                    .iter()
                    .map(|item| Props::scalar_member(item, "EPremiumType", props.at()))
                    .collect::<Result<Vec<_>, _>>()?;
                if !limits.is_empty() {
                    put("drop_premium_limit", limits.into());
                }
            }
            put(
                "navigation_filter_class",
                object_name(props.required("Filter Class")?, props.at())?.into(),
            );
        }
        SpawnerClass::Dungeon => {
            put(
                "navigation_filter_class",
                object_name(props.required("SpawnFilterClass")?, props.at())?.into(),
            );
        }
        SpawnerClass::Tower => {
            put("tower_nation", props.member("KuleNation", "Nation")?.into());
            put(
                "target_area_radius",
                f64::from(props.float_property("TargetAlan")?).into(),
            );
        }
        SpawnerClass::CastleWarCrystal
        | SpawnerClass::CastleWarDoor
        | SpawnerClass::SevenfoldMonument => {
            put(
                "spawn_nation",
                props.member("SpawnNation", "Nation")?.into(),
            );
        }
        SpawnerClass::FiveClanCrystal => {
            put(
                "spawn_nation",
                props.member("SpawnNation", "Nation")?.into(),
            );
            put("kill_points", props.int("KillPoint")?.into());
        }
        SpawnerClass::Boss | SpawnerClass::HourWindowBoss => {}
    }
    Ok(map)
}
