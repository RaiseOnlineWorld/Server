//! The `level_actor` parts of group 14f: start points, gates and their destinations, regions with
//! their outline points and skill rules (`map_start_point.md`, `map_gate.md`, `map_gate_destination.md`,
//! `map_region.md`, `map_region_point.md`, `map_region_skill_rule.md`).

use super::{Actor, Level, Part, text_value};
use crate::error::ImportError;
use crate::extract::ExtractContext;
use crate::value::Scalar;

const NATION: &str = "Nation";

// --- shared drop reasons ------------------------------------------------------------------------------

const COMPONENT_SETTINGS: &str = "component settings that no table maps (collision, navigation, attachment, rendering, presentation)";
const BLUEPRINT_COMPONENTS: &str =
    "list of the Blueprint's components; the mapped ones are read through their own references";
const UBERGRAPH: &str = "Blueprint script frame, no data";
const TICK: &str = "engine tick settings";
const PRESENTATION: &str = "client presentation (mesh, material, particles, widget, decal, sprite)";
const OVERLAP: &str = "overlap delegates (Blueprint event wiring)";
const SPLINE_WIRING: &str =
    "engine wiring of the spline area; the outline points are in content.map_region_point";

// --- start points -------------------------------------------------------------------------------------

pub(super) const START_POINT: Part = Part {
    name: "start_point",
    owns: |class| class == "PlayerTown_C",
    run: start_points,
};

/// Properties of PlayerTown_C that no column maps (`map_start_point.md` 2b).
const START_POINT_DROPS: &[(&str, &str)] = &[
    ("GoodSprite", "editor sprite"),
    ("BadSprite", "editor sprite"),
    (
        "CapsuleComponent",
        "reference to the collision capsule; the transform is read through RootComponent",
    ),
    ("SpawnCollisionHandlingMethod", "engine spawn flag"),
    ("Role", "engine network role"),
    (
        "FiveClanCrystal",
        "reference to a level actor (five clan crystal), resolved at run time",
    ),
    ("BlueprintCreatedComponents", BLUEPRINT_COMPONENTS),
    ("UberGraphFrame", UBERGRAPH),
    ("PrimaryActorTick", TICK),
];

fn start_points(ctx: &mut ExtractContext<'_>, level: &Level<'_>) -> Result<(), ImportError> {
    for export in level.actors(&START_POINT) {
        let mut actor = Actor::new(level, export);
        // MMOPlayerStart.ClanID is not a column of the approved design; every start point holds the
        // native default 0, and any other value stops the import instead of being lost
        let clan = actor.required(export, "ClanID")?;
        if clan.scalar()? != Scalar::integer(0) {
            return Err(clan.error(format!(
                "{}: ClanID is not 0; content.map_start_point has no column for it",
                actor.at()
            )));
        }
        let mut fields = vec![
            ("LevelPath", Scalar::Text(level.path.clone())),
            ("ActorName", Scalar::Text(export.name.clone())),
        ];
        fields.extend(actor.transform()?);
        fields.push(("TownNation", actor.enum_value("TownNation", NATION)?));
        for key in ["RandomRadius", "PlayerLevelCap", "IsZoneOwnerArea"] {
            fields.push((key, actor.scalar(key)?));
        }
        fields.push(("Nation", actor.enum_value("Nation", NATION)?));
        for key in ["LvlMin", "LvlMax", "LevelNumber", "GateName"] {
            fields.push((key, actor.scalar(key)?));
        }
        let sphere = actor.component(export, "Sphere")?;
        fields.push((
            "Sphere.SphereRadius",
            actor.required(sphere, "SphereRadius")?.scalar()?,
        ));
        actor.finish(START_POINT_DROPS, COMPONENT_SETTINGS);
        ctx.emit(export.node.place(), fields)?;
    }
    Ok(())
}

// --- gates --------------------------------------------------------------------------------------------

const GATE_CLASS_PREFIX: &str = "GateActor_";

pub(super) const GATE: Part = Part {
    name: "gate",
    owns: |class| class.starts_with(GATE_CLASS_PREFIX),
    run: gates,
};

pub(super) const GATE_DESTINATION: Part = Part {
    name: "gate_destination",
    owns: |class| class.starts_with(GATE_CLASS_PREFIX),
    run: gate_destinations,
};

/// Properties of the gate actors that no column maps (`map_gate.md` 2b).
const GATE_DROPS: &[(&str, &str)] = &[
    (
        "GateList",
        "embedded copies of DT_TeleportGateInfoDB rows (pak DataTable, group 14g); the destination names are in content.map_gate_destination",
    ),
    (
        "GateListName",
        "destinations of the gate: content.map_gate_destination (part gate_destination)",
    ),
    (
        "DefaultSceneRoot",
        "reference to the root component; the transform is read through RootComponent",
    ),
    (
        "Capsule",
        "reference to the use capsule; read for capsule_radius / capsule_half_height",
    ),
    (
        "CapsuleHeight",
        "construction-script input of the Capsule component; the resolved component values are mapped",
    ),
    (
        "CapsuleRadius",
        "construction-script input of the Capsule component; the resolved component values are mapped",
    ),
    (
        "CapsuleLocation",
        "construction-script input of the Capsule component; the resolved component values are mapped",
    ),
    ("Sphere", PRESENTATION),
    ("ParticleSystem", PRESENTATION),
    ("ParticleSystem1", PRESENTATION),
    ("ParticleSystem2", PRESENTATION),
    ("TextWidgetTriger", PRESENTATION),
    ("Widget", PRESENTATION),
    ("HelpMenuOverlap", PRESENTATION),
    ("Decal", PRESENTATION),
    ("GateMesh", PRESENTATION),
    ("PortalGateTexture", PRESENTATION),
    ("DecalMateryal", PRESENTATION),
    ("DecalSize", PRESENTATION),
    ("DecalLocation", PRESENTATION),
    ("StaticMesh", PRESENTATION),
    ("NS_ProteanGatePortal", PRESENTATION),
    ("Niagara", PRESENTATION),
    ("SkeletalMesh", PRESENTATION),
    (
        "GateTypeWidget",
        "type of the gate widget shown by the client (presentation)",
    ),
    (
        "IsShow",
        "client state of the gate widget (run-time flag, false in every level)",
    ),
    (
        "IsSlected",
        "client state of the gate widget (run-time flag, false in every level)",
    ),
    (
        "RebuilGate",
        "editor switch of the construction script (false in every level)",
    ),
    (
        "GateTimeCheck",
        "run-time flag of the gate Blueprint (false in every level)",
    ),
    ("Tags", "actor tags (GateActorObje), engine lookup"),
    ("bRelevantForLevelBounds", "engine level bounds flag"),
    ("BlueprintCreatedComponents", BLUEPRINT_COMPONENTS),
    ("UberGraphFrame", UBERGRAPH),
    ("PrimaryActorTick", TICK),
];

fn gates(ctx: &mut ExtractContext<'_>, level: &Level<'_>) -> Result<(), ImportError> {
    for export in level.actors(&GATE) {
        let mut actor = Actor::new(level, export);
        let mut fields = vec![
            ("LevelPath", Scalar::Text(level.path.clone())),
            ("ActorName", Scalar::Text(export.name.clone())),
            ("ActorClass", Scalar::Text(export.class.clone())),
        ];
        fields.extend(actor.transform()?);
        fields.push(("GateGUID", actor.scalar("GateGUID")?));
        fields.push(("GateLocationName", actor.scalar("GateLocationName")?));
        fields.push((
            "PortalName",
            text_value(actor.required(export, "PortalName")?)?,
        ));
        fields.push(("Nation", actor.enum_value("Nation", NATION)?));
        let capsule = actor.component(export, "Capsule")?;
        fields.push((
            "Capsule.CapsuleRadius",
            actor.required(capsule, "CapsuleRadius")?.scalar()?,
        ));
        fields.push((
            "Capsule.CapsuleHalfHeight",
            actor.required(capsule, "CapsuleHalfHeight")?.scalar()?,
        ));
        // K75: the distance at which the client lets a player use the gate
        fields.push(("ClickDistance", actor.scalar("ClickDistance")?));
        actor.finish(GATE_DROPS, COMPONENT_SETTINGS);
        ctx.emit(export.node.place(), fields)?;
    }
    Ok(())
}

fn gate_destinations(ctx: &mut ExtractContext<'_>, level: &Level<'_>) -> Result<(), ImportError> {
    for export in level.actors(&GATE_DESTINATION) {
        let mut actor = Actor::new(level, export);
        let list = actor.required(export, "GateListName")?;
        for (index, name) in list.items()?.iter().enumerate() {
            let index = i64::try_from(index).map_err(|e| name.error(e.to_string()))?;
            ctx.emit(
                name.place(),
                vec![
                    ("LevelPath", Scalar::Text(level.path.clone())),
                    ("ActorName", Scalar::Text(export.name.clone())),
                    ("GateListIndex", Scalar::integer(index)),
                    ("GateListName", name.scalar()?),
                ],
            )?;
        }
        actor.finish_all("gate value of content.map_gate (part gate)");
    }
    Ok(())
}

// --- regions ------------------------------------------------------------------------------------------

const REGION_C: &str = "Region_C";
const SAFE_TOWN: &str = "SafeTown_Base_C";
const AREA_EVENT: &str = "RegionAreaEvent_C";
const QUEST_AREA: &str = "QuestAreaRegion_C";
const SAFETY_AREA: &str = "SafetyAreaRegion_C";
const SPECIAL_REGION: &str = "BP_SpecialRegionArea_C";
const SPECIAL_SKILL: &str = "BP_SpecialSkillArea_C";
const ANTI_ALLIANCE: &str = "BP_AntiAllianceArea_C";

/// Region classes whose shape is a spline outline (the others are box volumes).
const SPLINE_REGIONS: [&str; 6] = [
    AREA_EVENT,
    QUEST_AREA,
    SAFETY_AREA,
    SPECIAL_REGION,
    SPECIAL_SKILL,
    ANTI_ALLIANCE,
];
const BOX_REGIONS: [&str; 2] = [REGION_C, SAFE_TOWN];

pub(super) const REGION: Part = Part {
    name: "region",
    owns: |class| BOX_REGIONS.contains(&class) || SPLINE_REGIONS.contains(&class),
    run: regions,
};

pub(super) const REGION_POINT: Part = Part {
    name: "region_point",
    owns: |class| SPLINE_REGIONS.contains(&class),
    run: region_points,
};

pub(super) const REGION_SKILL_RULE: Part = Part {
    name: "region_skill_rule",
    owns: |class| class == SPECIAL_SKILL,
    run: region_skill_rules,
};

/// Properties of the region actors that no column maps (`map_region.md` 2b).
const REGION_DROPS: &[(&str, &str)] = &[
    ("Components", SPLINE_WIRING),
    ("SplineComponent", SPLINE_WIRING),
    ("OnActorBeginOverlap", OVERLAP),
    ("OnActorEndOverlap", OVERLAP),
    ("mesh", PRESENTATION),
    ("Material", PRESENTATION),
    ("Billboard", PRESENTATION),
    ("Volume", "reference to the box volume; read for box_extent"),
    (
        "Sphere",
        "sphere component of the safe town Blueprint; the safe area is the Volume box",
    ),
    (
        "BlockVolumeRef",
        "references to blocking volumes (collision), presentation of the safe town edge",
    ),
    (
        "SegmentLength",
        "length of the mesh segments drawn along the spline (client presentation)",
    ),
    (
        "CheckRegion",
        "Blueprint switch of Region_C (true in every level); the region name is mapped",
    ),
    (
        "bGenerateOverlapEventsDuringLevelStreaming",
        "engine overlap flag",
    ),
    (
        "BlockedSkillList",
        "skill rules: content.map_region_skill_rule (part region_skill_rule)",
    ),
    (
        "EnabledSkillList",
        "skill rules: content.map_region_skill_rule (part region_skill_rule)",
    ),
    ("BlueprintCreatedComponents", BLUEPRINT_COMPONENTS),
    ("UberGraphFrame", UBERGRAPH),
    ("PrimaryActorTick", TICK),
];

/// The class-specific columns of `content.map_region`, in mapping order.
const REGION_COLUMNS: [&str; 22] = [
    "BoxExtent.X",
    "BoxExtent.Y",
    "BoxExtent.Z",
    "RegionName",
    "isFastRegion",
    "RegionInfo",
    "AreaInfoFlag",
    "AreaNation",
    "SafeNation",
    "TeamSafe",
    "TeamId",
    "SafeTeam",
    "AttackDisabled",
    "TeleportBase",
    "QuestAreaType",
    "AreaInMessage",
    "AreaOutMessage",
    "ProteanBasePoint",
    "LunaskarBasePoint",
    "ProteanBaseRadius",
    "LunaskarBaseRadius",
    "RoomNumber",
];

fn regions(ctx: &mut ExtractContext<'_>, level: &Level<'_>) -> Result<(), ImportError> {
    for export in level.actors(&REGION) {
        let mut actor = Actor::new(level, export);
        let class = export.class.as_str();
        let mut fields = vec![
            ("LevelPath", Scalar::Text(level.path.clone())),
            ("ActorName", Scalar::Text(export.name.clone())),
            ("ActorClass", Scalar::Text(export.class.clone())),
        ];
        fields.extend(actor.transform()?);
        let mut values: Vec<(&str, Scalar)> =
            REGION_COLUMNS.iter().map(|c| (*c, Scalar::Null)).collect();
        let mut set = |name: &str, value: Scalar| {
            if let Some(slot) = values.iter_mut().find(|(n, _)| *n == name) {
                slot.1 = value;
            }
        };
        if BOX_REGIONS.contains(&class) {
            let volume = actor.component(export, "Volume")?;
            let extent = actor.members(volume, "BoxExtent", &["X", "Y", "Z"])?;
            for (axis, value) in ["BoxExtent.X", "BoxExtent.Y", "BoxExtent.Z"]
                .into_iter()
                .zip(extent)
            {
                set(axis, value);
            }
        }
        match class {
            REGION_C => {
                set("RegionName", actor.scalar("RegionName")?);
                set("isFastRegion", actor.scalar("isFastRegion")?);
            }
            SAFE_TOWN => {
                set("RegionName", actor.scalar("AreaName")?);
                set("SafeNation", actor.enum_value("SafeNation", NATION)?);
                set("TeamSafe", actor.scalar("TeamSafe")?);
                set("TeamId", actor.scalar("TeamId")?);
            }
            AREA_EVENT => set(
                "RegionInfo",
                actor.enum_value("RegionInfo", "SpecialRegionInfo")?,
            ),
            QUEST_AREA => set(
                "QuestAreaType",
                actor.enum_value("QuestAreaType", "EQuestAreaType")?,
            ),
            SAFETY_AREA => {
                set("SafeTeam", actor.scalar("SafeTeam")?);
                set("AttackDisabled", actor.scalar("AttackDisabled")?);
                set("TeleportBase", actor.scalar("TeleportBase")?);
            }
            _ => {
                // the special areas: name and messages
                set("RegionName", actor.scalar("AreaName")?);
                set("AreaInMessage", actor.scalar("AreaInMessage")?);
                set("AreaOutMessage", actor.scalar("AreaOutMessage")?);
            }
        }
        if class == SPECIAL_REGION {
            let list = actor.required(export, "RegionInfo")?;
            let items = list.items()?;
            let [info] = items else {
                return Err(list.error(format!(
                    "{}: RegionInfo has {} entries; exactly 1 is mapped",
                    actor.at(),
                    items.len()
                )));
            };
            set(
                "AreaInfoFlag",
                super::enum_scalar(info.field("AreaInfoFlag")?, "SpecialAreaInfo")?,
            );
            set(
                "AreaNation",
                super::enum_scalar(info.field("AreaNation")?, NATION)?,
            );
            set("ProteanBasePoint", actor.actor_name("ProteanBasePoint")?);
            set("LunaskarBasePoint", actor.actor_name("LunaskarBasePoint")?);
            set("ProteanBaseRadius", actor.scalar("ProteanBaseRadius")?);
            set("LunaskarBaseRadius", actor.scalar("LunaskarBaseRadius")?);
            set("RoomNumber", actor.scalar("RoomNumber")?);
        }
        if class == SPECIAL_SKILL {
            // not set in any level; an entry would be a rule no table maps, so it stops the import
            let list = actor.required(export, "OverrideSkillInfoList")?;
            if !list.items()?.is_empty() {
                return Err(list.error(format!(
                    "{}: OverrideSkillInfoList has entries; no table maps them",
                    actor.at()
                )));
            }
        }
        fields.extend(values);
        actor.finish(REGION_DROPS, COMPONENT_SETTINGS);
        ctx.emit(export.node.place(), fields)?;
    }
    Ok(())
}

/// The curves of a spline: key in `SplineCurves` (the export writes `position` in lower case) and
/// the curve name of the output.
const CURVES: [(&str, &str); 3] = [
    ("position", "Position"),
    ("Rotation", "Rotation"),
    ("Scale", "Scale"),
];
const VECTOR_MEMBERS: [&str; 3] = ["X", "Y", "Z"];
const QUATERNION_W: &str = "W";
const QUATERNION_HELPERS: [&str; 3] = ["IsNormalized", "Size", "SizeSquared"];

fn region_points(ctx: &mut ExtractContext<'_>, level: &Level<'_>) -> Result<(), ImportError> {
    for export in level.actors(&REGION_POINT) {
        let mut actor = Actor::new(level, export);
        let spline = actor.component(export, "SplineComponent")?;
        let curves = actor.required(spline, "SplineCurves")?;
        if let Some(table) = curves.get("ReparamTable")? {
            table.drop_with(
                "reparameterisation table computed by the engine from the position points (cache)",
            );
        }
        for (key, curve) in CURVES {
            let node = curves.get(key)?.ok_or_else(|| {
                curves.error(format!(
                    "{}: the {curve} curve of the spline is unresolved: absent after the resolution of the export (level-export.md section 4)",
                    actor.at()
                ))
            })?;
            for (index, point) in node.field("Points")?.items()?.iter().enumerate() {
                let index = i64::try_from(index).map_err(|e| point.error(e.to_string()))?;
                let mut fields = vec![
                    ("LevelPath", Scalar::Text(level.path.clone())),
                    ("ActorName", Scalar::Text(export.name.clone())),
                    ("Curve", Scalar::Text(curve.to_owned())),
                    ("PointIndex", Scalar::integer(index)),
                    ("InVal", point.field("InVal")?.scalar()?),
                    (
                        "InterpMode",
                        super::enum_scalar(point.field("InterpMode")?, "EInterpCurveMode")?,
                    ),
                ];
                let quaternion = curve == "Rotation";
                for (member, names) in [
                    ("OutVal", ["OutVal.X", "OutVal.Y", "OutVal.Z", "OutVal.W"]),
                    (
                        "ArriveTangent",
                        [
                            "ArriveTangent.X",
                            "ArriveTangent.Y",
                            "ArriveTangent.Z",
                            "ArriveTangent.W",
                        ],
                    ),
                    (
                        "LeaveTangent",
                        [
                            "LeaveTangent.X",
                            "LeaveTangent.Y",
                            "LeaveTangent.Z",
                            "LeaveTangent.W",
                        ],
                    ),
                ] {
                    let value = point.field(member)?;
                    for (axis, name) in VECTOR_MEMBERS.iter().zip(names) {
                        fields.push((name, value.field(axis)?.scalar()?));
                    }
                    let w = if quaternion {
                        for helper in QUATERNION_HELPERS {
                            if let Some(h) = value.get(helper)? {
                                h.drop_with("derived by the exporter from X, Y, Z, W");
                            }
                        }
                        value.field(QUATERNION_W)?.scalar()?
                    } else {
                        Scalar::Null
                    };
                    fields.push((names[3], w));
                }
                ctx.emit(point.place(), fields)?;
            }
        }
        actor.finish_all("value of the region itself: content.map_region (part region)");
    }
    Ok(())
}

/// The skill lists of a special skill area (struct SkillDataWithClasses).
const SKILL_LISTS: [&str; 2] = ["BlockedSkillList", "EnabledSkillList"];
/// The members of the SDK struct `SkillDataWithClasses`, one list per class family.
const CLASS_LISTS: [&str; 4] = [
    "WarriorSkillList",
    "RogueSkillList",
    "MageSkillList",
    "PriestSkillList",
];

fn region_skill_rules(ctx: &mut ExtractContext<'_>, level: &Level<'_>) -> Result<(), ImportError> {
    for export in level.actors(&REGION_SKILL_RULE) {
        let mut actor = Actor::new(level, export);
        for rule in SKILL_LISTS {
            let lists = actor.required(export, rule)?;
            // a member the struct does not store is unresolved, never an empty list; a member that
            // is not in the SDK struct stays unread and fails the import
            for class_list in CLASS_LISTS {
                let skills = lists.get(class_list)?.ok_or_else(|| {
                    lists.error(format!(
                        "{}: `{rule}.{class_list}` is unresolved: absent after the resolution of the export (level-export.md section 4)",
                        actor.at()
                    ))
                })?;
                for (index, skill) in skills.items()?.iter().enumerate() {
                    let index = i64::try_from(index).map_err(|e| skill.error(e.to_string()))?;
                    ctx.emit(
                        skill.place(),
                        vec![
                            ("LevelPath", Scalar::Text(level.path.clone())),
                            ("ActorName", Scalar::Text(export.name.clone())),
                            ("RuleList", Scalar::Text(rule.to_owned())),
                            ("ClassList", Scalar::Text(class_list.to_owned())),
                            ("ListIndex", Scalar::integer(index)),
                            ("MagicId", skill.scalar()?),
                        ],
                    )?;
                }
            }
        }
        actor.finish_all("value of the region itself: content.map_region (part region)");
    }
    Ok(())
}
