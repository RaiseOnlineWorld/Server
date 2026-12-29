//! The `level_actor` parts of group 14i (`docs/data/profession-sources.md` section 4): the placed
//! gathering nodes with their tool and drop lists, the random gathering points, the pearl spawners and
//! the fishing areas with their catches, rods and outline (`map_gathering_node*.md`,
//! `map_gathering_point.md`, `map_gathering_spawner.md`, `map_fishing_area*.md`).

use super::{Actor, Export, Level, Part};
use crate::error::ImportError;
use crate::extract::catalog_enum::EnumCatalog;
use crate::extract::pak_data_asset::asset_reference;
use crate::extract::{ExtractContext, Node};
use crate::value::Scalar;

// --- shared ---------------------------------------------------------------------------------------------

const COMPONENT_SETTINGS: &str = "component settings that no table maps (collision, navigation, attachment, rendering, presentation)";
const COMPONENT_REFERENCE: &str = "reference to a component of the actor; the mapped components are read through their own references";
const BLUEPRINT_COMPONENTS: &str =
    "list of the Blueprint's components; the mapped ones are read through their own references";
const UBERGRAPH: &str = "Blueprint script frame, no data";
const TICK: &str = "engine tick settings";
const NETWORK: &str = "engine network settings";
const PRESENTATION: &str =
    "client presentation (mesh, material, particles, widget, colours, sounds, effects)";
const RUNTIME: &str = "runtime state of the live actor, not content";
const EDITOR: &str = "editor helper";
/// Reason of the null editor components of the node Blueprints (checked to be null).
const EDITOR_COMPONENT: &str =
    "editor helper component (arrow, billboard), null in the placed actor";
const DELEGATE: &str = "Blueprint event wiring (delegate)";

/// The catalog enums of the 14i parts (`catalog/enums/rise`; EInterpCurveMode in `engine`).
const CRAFT_TYPE: &str = "CraftSytemType";
const OBJECT_TYPE: &str = "MMOObjeType";
const OBJECT_SPAWN_TYPE: &str = "MMOObjeSpawnType";
const ANIMATION_TYPE: &str = "PlayerResHpType";
const ITEM_FLAG: &str = "ItemFlag";
const INTERP_MODE: &str = "EInterpCurveMode";

/// The value of a catalog enum member as the export writes it. Unreal tells members of the same base
/// name apart by their FName number (`Player_USER_IS_FARM_1` .. `_5` in the catalog); the export
/// drops that number, so such a name cannot be resolved to one value and stops the import.
fn member_value(
    catalog: &EnumCatalog,
    node: &Node,
    enum_name: &str,
) -> Result<Scalar, ImportError> {
    let Scalar::Text(member) = node.scalar()? else {
        return Err(node.error(format!("expected a member name of {enum_name}")));
    };
    match catalog.value(enum_name, &member) {
        Ok(value) => Ok(Scalar::integer(value)),
        Err(error) => {
            let numbered: Vec<i64> = (1..=MAX_FNAME_NUMBER)
                .filter_map(|n| catalog.value(enum_name, &format!("{member}_{n}")).ok())
                .collect();
            if numbered.is_empty() {
                Err(node.error(error))
            } else {
                Err(node.error(format!(
                    "`{member}` is ambiguous: the export drops the FName number that tells the catalog members `{member}_1` .. `_{}` (values {numbered:?}) apart",
                    numbered.len()
                )))
            }
        }
    }
}

/// The highest FName number looked for when a member name is ambiguous ([`member_value`]).
const MAX_FNAME_NUMBER: usize = 9;

fn catalog(ctx: &ExtractContext<'_>) -> Result<&'static EnumCatalog, ImportError> {
    EnumCatalog::get().map_err(|e| ctx.fail(e))
}

/// A list position as an output value.
fn position(node: &Node, index: usize) -> Result<Scalar, ImportError> {
    i64::try_from(index)
        .map(Scalar::integer)
        .map_err(|e| node.error(e.to_string()))
}

/// `0` (no item) as NULL, so that the item foreign key holds.
fn zero_as_null(value: Scalar) -> Scalar {
    match &value {
        Scalar::Number(n) if n.as_ref() == "0" => Scalar::Null,
        _ => value,
    }
}

/// Fails unless the property `key` of `export` (the actor or one of its components) holds `expected`:
/// for values no column maps because they are the same everywhere.
fn expect_value<'l, 'a>(
    actor: &mut Actor<'l, 'a>,
    export: &'l Export<'a>,
    key: &str,
    expected: &Scalar,
) -> Result<(), ImportError> {
    let at = actor.at();
    let node = actor.required(export, key)?;
    let value = node.scalar()?;
    if value != *expected {
        return Err(node.error(format!(
            "{at}: `{key}` is {value:?}, not {expected:?}; no column maps it"
        )));
    }
    Ok(())
}

/// Drops the actor property `key` with `reason` if it is null, and fails naming the actor and the
/// member if it holds a value. An absent property is fine (not every class has the member).
fn drop_null(
    actor: &mut Actor<'_, '_>,
    key: &str,
    reason: &'static str,
) -> Result<(), ImportError> {
    let at = actor.at();
    let Some(node) = actor.property(actor.export, key)? else {
        return Ok(());
    };
    if node.scalar().ok() != Some(Scalar::Null) {
        return Err(node.error(format!(
            "{at}: `{key}` is not null; it is dropped as {reason:?} only while null"
        )));
    }
    node.drop_with(reason);
    Ok(())
}

/// The level and actor columns every 14i row starts with.
fn head(level: &Level<'_>, export: &Export<'_>) -> Vec<(&'static str, Scalar)> {
    vec![
        ("LevelPath", Scalar::Text(level.path.clone())),
        ("ActorName", Scalar::Text(export.name.clone())),
    ]
}

/// `Location.*` of the actor's root component.
fn location(actor: &mut Actor<'_, '_>) -> Result<Vec<(&'static str, Scalar)>, ImportError> {
    let root = actor.component(actor.export, "RootComponent")?;
    let values = actor.members(root, "RelativeLocation", &["X", "Y", "Z"])?;
    Ok(["Location.X", "Location.Y", "Location.Z"]
        .into_iter()
        .zip(values)
        .collect())
}

/// Drops every actor property that is a reference to one of the actor's own components (the node
/// Blueprints name different components per class: `Crystal1`, `Biber2`, `Sage_FX`, ...). A
/// subobject of the actor has the object name `<Class>'<level>:PersistentLevel.<actor>.<name>'`.
fn drop_component_references(actor: &Actor<'_, '_>) -> Result<(), ImportError> {
    let own = format!(":PersistentLevel.{}.", actor.export.name);
    for (_, value) in actor.export.properties.entries()? {
        let Ok(Some(name)) = value.get("ObjectName") else {
            continue;
        };
        if matches!(name.scalar(), Ok(Scalar::Text(t)) if t.contains(&own)) {
            value.drop_with(COMPONENT_REFERENCE);
        }
    }
    Ok(())
}

// --- gathering nodes ---------------------------------------------------------------------------------

/// The Blueprint subclasses of `NativeObjectBaseActor_C` (`/Game/MMO/MMOObje/MineObjects`): 94 placed
/// classes and the two bases. A placed subclass that is not listed stops the import ([`nodes`]).
const NODE_CLASSES: [&str; 97] = [
    "Agac_BOSS_C",
    "Agac_Ozel_Lv2_C",
    "Agac_Ozel_Lv3_C",
    "Agac_Ozel_Lv4_C",
    "BP_AgacBase_C",
    "BP_Craft50Lvl_Avocado_C",
    "BP_Craft50Lvl_Eggplant_C",
    "BP_Craft50Lvl_Lettuce_C",
    "BP_Craft50Lvl_Mammoth_C",
    "BP_Craft50Lvl_Persley_C",
    "BP_Craft50Lvl_Rhino_C",
    "BP_Craft50Lvl_Rosemary_C",
    "BP_Craft50Lvl_Thyme_C",
    "BP_Lvl50Craft_DreamTree_C",
    "BP_Lvl50Craft_Excavation_C",
    "BP_Lvl50Craft_GoldenRainTree_C",
    "BP_Lvl50Craft_MytrillMine_C",
    "BP_Lvl50Craft_OnyxStone_C",
    "BP_ToplamaBase_C",
    "CopperMine1_C",
    "Excavation_Site2_C",
    "Excavation_Site3_C",
    "Excavation_Site4_C",
    "Excavation_Site_BOSS_C",
    "Excavation_Site_C",
    "GoldMine4_C",
    "GoldMine5_C",
    "Gold_C",
    "Herbalism_BOSS_C",
    "Herbalism_Lv1_DesertMarigold3_C",
    "Herbalism_Lv1_LiverWort3_5_C",
    "Herbalism_Lv1_Peppermint3_3_C",
    "Herbalism_Lv1_Rosehip_C",
    "Herbalism_Lv1_SeaMoss3_7_C",
    "Herbalism_Lv1_SeaShell3_4_C",
    "Herbalism_Lv1_SnailShell3_6_C",
    "Herbalism_Lv1_Thyme3_1_C",
    "Herbalism_Lv1_Turmeric3_2_C",
    "Herbalism_Lv1_Wormwood_C",
    "Herbalism_Lv2_Dill_C",
    "Herbalism_Lv2_RosePetals_C",
    "Herbalism_Lv3_Cranberry2_C",
    "Herbalism_Lv3_Cranberry_C",
    "Herbalism_Lv3_Sage3_2_C",
    "Herbalism_Lv3_Sage_C",
    "Herbalism_Lv4_Valerian2_C",
    "Herbalism_Lv4_Valerian_C",
    "Herbalism_Lv4_Vervain2_C",
    "Herbalism_Lv4_Vervain_C",
    "IronMine2_C",
    "Lv_1_Agac_1_C",
    "Lv_1_XmasTree_C",
    "Lv_2_Agac_1_C",
    "Lv_3_Agac_1_C",
    "Lv_3_Agac_3_C",
    "Lv_4_Agac_1_C",
    "Lv_4_Agac_3_C",
    "Mine_BOSS_C",
    "Mythril_C",
    "SandStone1_C",
    "SandStone2_C",
    "SandStone3_C",
    "SandStone4_2_C",
    "SandStone4_C",
    "Silver_C",
    "Skin_Ayi_C",
    "Skin_BOSS_C",
    "Skin_Domuz_C",
    "Skin_Fil_C",
    "Skin_Geyik_C",
    "Skin_Kaplan_C",
    "Skin_Kurt_C",
    "Skin_Leopar_C",
    "Skin_Zebra_C",
    "Stone_BOSS_C",
    "TitaniumMine3_C",
    "TitaniumMine4_C",
    "Toplama_BOSS_C",
    "Toplama_Biber_Lv4_2_C",
    "Toplama_Biber_Lv4_C",
    "Toplama_ChanterelleMushroom_Lv1_1_C",
    "Toplama_Domates_Lv1_2_C",
    "Toplama_Domates_Lv1_C",
    "Toplama_Havuc_Lv1_C",
    "Toplama_Kabak_Lv4_2_C",
    "Toplama_Kabak_Lv4_C",
    "Toplama_Kuskonmaz_Lv2_C",
    "Toplama_Limon_Lv3_C",
    "Toplama_Mantar_Lv2_C",
    "Toplama_Misir_Lv1_C",
    "Toplama_Pamuk_Lv1_C",
    "Toplama_Patates_Lv1_2_C",
    "Toplama_Patates_Lv1_C",
    "Toplama_Sarimsak_Lv3_C",
    "Toplama_Sogan_Lv2_2_C",
    "Toplama_Sogan_Lv2_C",
    "Toplama_Uzum_Lv2__C",
];
/// The native base of the node Blueprints, as it appears in the class chain of the export.
const NODE_BASE: &str = "NativeObjectBaseActor_C";

fn is_node(class: &str) -> bool {
    NODE_CLASSES.contains(&class)
}

pub(super) const GATHERING_NODE: Part = Part {
    name: "gathering_node",
    owns: is_node,
    run: nodes,
};

pub(super) const GATHERING_NODE_TOOL: Part = Part {
    name: "gathering_node_tool",
    owns: is_node,
    run: node_tools,
};

pub(super) const GATHERING_NODE_DROP: Part = Part {
    name: "gathering_node_drop",
    owns: is_node,
    run: node_drops,
};

/// Scalar properties of a node mapped as they are, in mapping order after the enums.
const NODE_SCALARS: [&str; 10] = [
    "IsReSpawn",
    "SpawnTime",
    "TurnItemMaxCount",
    "MaxPlayerPosses",
    "MinGearScoreForPosses",
    "MaxGearScoreForPosses",
    "MinActionPointsForPosses",
    "MaxActionPointsForPosses",
    "MinGrandMasterLevelForPosses",
    "MaxGrandMasterLevelForPosses",
];
/// Node properties whose value must come from the instance or the Blueprint class chain, never from
/// the native default (`map_gathering_node.md` section 3, import check node_object_profession).
const NODE_IDENTITY: [&str; 2] = ["ObjectDropID", "CraftingType"];
/// The origin prefixes of a value the export took from a native or type default.
const DEFAULT_ORIGINS: [&str; 2] = ["native:", "type-default:"];

/// Node members that some node classes have and that are null in every placed node: editor helper
/// components and a material created at run time. They are read and must be null ([`drop_null`]); a
/// value there stops the import instead of being dropped unseen.
const NODE_NULL_MEMBERS: [(&str, &str); 7] = [
    ("Arrow", EDITOR_COMPONENT),
    ("Arrow1", EDITOR_COMPONENT),
    ("Arrow2", EDITOR_COMPONENT),
    ("Billboard", EDITOR_COMPONENT),
    ("Billboard1", EDITOR_COMPONENT),
    ("Billboard2", EDITOR_COMPONENT),
    (
        "CrystalDynMatNoDissolve",
        "dynamic material created at run time (null in every placed node; checked)",
    ),
];

/// Properties of the node actors that no column of `content.map_gathering_node` maps (section 2b).
const NODE_DROPS: &[(&str, &str)] = &[
    (
        "PlayerEquipItems",
        "tools and drop lists: content.map_gathering_node_tool and content.map_gathering_node_drop",
    ),
    ("IsServer", RUNTIME),
    ("ObjeStatus", RUNTIME),
    ("TurnItemCurrentCount", RUNTIME),
    ("CurrentMeshState", RUNTIME),
    ("MaxMeshState", RUNTIME),
    ("CurrentReSpawnTime", RUNTIME),
    ("PossesPlayerArrary", RUNTIME),
    ("PlayerChar", RUNTIME),
    ("PossesPlayer", RUNTIME),
    ("IsPosses", RUNTIME),
    ("GatherSeen", RUNTIME),
    ("FHiddenTime", RUNTIME),
    ("TickCount", RUNTIME),
    ("RandomPoint", RUNTIME),
    ("SpawnPoint", RUNTIME),
    ("WidgetComp", RUNTIME),
    ("PlayerAnimBp", RUNTIME),
    (
        "Name",
        "client display name of the object (the object row has its name)",
    ),
    ("MeshStatements", PRESENTATION),
    ("SmartScaleAfterDrop", PRESENTATION),
    ("SmartMeshChangeAfterDrop", PRESENTATION),
    ("SurfaceTolarence", PRESENTATION),
    ("SoundFx", PRESENTATION),
    ("ShapeColor", PRESENTATION),
    ("ProcesBarColor", PRESENTATION),
    ("PossesPlayerRot", PRESENTATION),
    ("Impact Point", PRESENTATION),
    ("Effect Color", PRESENTATION),
    ("Max Distance Widget", PRESENTATION),
    ("Min Distance Widget", PRESENTATION),
    ("SpawmRadius", PRESENTATION),
    ("Damage Radius", PRESENTATION),
    ("Life Time", PRESENTATION),
    ("Kuvvet", PRESENTATION),
    ("Damage Amount", PRESENTATION),
    ("DMesh", PRESENTATION),
    ("TickRate", TICK),
    ("PrimaryActorTick", TICK),
    ("bReplicateMovement", NETWORK),
    ("NetCullDistanceSquared", NETWORK),
    (
        "bNetLoadOnClient",
        "false on every node since build 2026-12-17: the client no longer loads nodes from its level, the server opens them as dynamic actors; a rule of the class, not of a row",
    ),
    ("OnStatusUpdated", DELEGATE),
    ("BlueprintCreatedComponents", BLUEPRINT_COMPONENTS),
    ("UberGraphFrame", UBERGRAPH),
];

fn nodes(ctx: &mut ExtractContext<'_>, level: &Level<'_>) -> Result<(), ImportError> {
    // a placed node class that is not listed would be dropped as another part's actor: stop instead
    for export in &level.exports {
        let top = matches!(
            export.node.get("outerClass")?.map(Node::scalar),
            Some(Ok(Scalar::Text(ref t))) if t == "Level"
        );
        if !top {
            continue;
        }
        let chain = export.node.get("classChain")?;
        let is_node_chain = match chain {
            Some(chain) => chain
                .items()?
                .iter()
                .any(|c| matches!(c.scalar(), Ok(Scalar::Text(t)) if t == NODE_BASE)),
            None => false,
        };
        if is_node_chain && !is_node(&export.class) {
            return Err(export.node.error(format!(
                "{}:{}: the gathering node class `{}` is not in NODE_CLASSES",
                level.path, export.name, export.class
            )));
        }
    }
    let catalog = catalog(ctx)?;
    for export in level.actors(&GATHERING_NODE) {
        let mut actor = Actor::new(level, export);
        let origins = export.node.get("origins")?;
        for key in NODE_IDENTITY {
            let first = origins
                .and_then(|o| o.get(key).ok().flatten())
                .and_then(|list| list.items().ok())
                .and_then(|items| items.first())
                .map(|origin| origin.scalar());
            if let Some(Ok(Scalar::Text(origin))) = first
                && DEFAULT_ORIGINS.iter().any(|p| origin.starts_with(p))
            {
                return Err(export.node.error(format!(
                    "{}: `{key}` comes from the native default ({origin}); the object id or profession of a node must come from its instance or class (map_gathering_node.md section 3)",
                    actor.at()
                )));
            }
        }
        let drops = actor.required(export, "ActorDropData")?;
        if !drops.items()?.is_empty() {
            return Err(drops.error(format!(
                "{}: ActorDropData has entries; no table maps them",
                actor.at()
            )));
        }
        // IsEquipItem: meaning unresolved (R-PROTO-1), so no column; every node holds the native
        // default true, and any other value stops the import instead of being lost
        expect_value(&mut actor, export, "IsEquipItem", &Scalar::Bool(true))?;
        let mut fields = head(level, export);
        fields.push(("ActorClass", Scalar::Text(export.class.clone())));
        let root = actor.component(export, "RootComponent")?;
        let place = actor.members(root, "RelativeLocation", &["X", "Y", "Z"])?;
        let turn = actor.members(root, "RelativeRotation", &["Pitch", "Yaw", "Roll"])?;
        fields.extend(
            [
                "Location.X",
                "Location.Y",
                "Location.Z",
                "Rotation.Pitch",
                "Rotation.Yaw",
                "Rotation.Roll",
            ]
            .into_iter()
            .zip(place.into_iter().chain(turn)),
        );
        fields.push(("ObjectDropID", actor.scalar("ObjectDropID")?));
        fields.push(("ObjectDropZone", actor.scalar("ObjectDropZone")?));
        let craft = actor.required(export, "CraftingType")?;
        fields.push(("CraftingType", member_value(catalog, craft, CRAFT_TYPE)?));
        fields.push((
            "CraftLevelInfo",
            asset_reference(actor.required(export, "CraftLevelInfo")?)?,
        ));
        fields.push(("ObjectLevel", actor.scalar("ObjectLevel")?));
        for (key, enum_name) in [
            ("GameObjectType", OBJECT_TYPE),
            ("GameObjectSpawnType", OBJECT_SPAWN_TYPE),
            ("AnimType", ANIMATION_TYPE),
        ] {
            let node = actor.required(export, key)?;
            fields.push((key, member_value(catalog, node, enum_name)?));
        }
        for key in NODE_SCALARS {
            fields.push((key, actor.scalar(key)?));
        }
        drop_component_references(&actor)?;
        for (key, reason) in NODE_NULL_MEMBERS {
            drop_null(&mut actor, key, reason)?;
        }
        actor.finish(NODE_DROPS, COMPONENT_SETTINGS);
        ctx.emit(export.node.place(), fields)?;
    }
    Ok(())
}

const NODE_ITSELF: &str =
    "value of the node itself: content.map_gathering_node (part gathering_node)";
const TOOL_KEYS: [&str; 5] = ["EquipItemID", "UseItemID", "GainXP", "DropItem", "DropTime"];
const DROP_KEYS: [&str; 5] = [
    "ItemId",
    "FlagItem",
    "Duration",
    "ExpirationTime",
    "RentalTime",
];

/// Fails unless the struct has exactly the keys `expected`.
fn exact_keys(node: &Node, expected: &[&str]) -> Result<(), ImportError> {
    let keys: Vec<&str> = node.entries()?.iter().map(|(k, _)| k.as_str()).collect();
    if keys.len() == expected.len() && expected.iter().all(|k| keys.contains(k)) {
        return Ok(());
    }
    Err(node.error(format!("expected the keys {expected:?}, found {keys:?}")))
}

fn node_tools(ctx: &mut ExtractContext<'_>, level: &Level<'_>) -> Result<(), ImportError> {
    for export in level.actors(&GATHERING_NODE_TOOL) {
        let mut actor = Actor::new(level, export);
        let tools = actor.required(export, "PlayerEquipItems")?;
        for (index, tool) in tools.items()?.iter().enumerate() {
            exact_keys(tool, &TOOL_KEYS)?;
            tool.field("DropItem")?
                .drop_with("drop list of the tool: content.map_gathering_node_drop");
            let mut fields = head(level, export);
            fields.push(("_index", position(tool, index)?));
            fields.push(("EquipItemID", asset_reference(tool.field("EquipItemID")?)?));
            fields.push((
                "UseItemID",
                zero_as_null(tool.field("UseItemID")?.scalar()?),
            ));
            fields.push(("GainXP", tool.field("GainXP")?.scalar()?));
            fields.push(("DropTime", tool.field("DropTime")?.scalar()?));
            ctx.emit(tool.place(), fields)?;
        }
        actor.finish_all(NODE_ITSELF);
    }
    Ok(())
}

fn node_drops(ctx: &mut ExtractContext<'_>, level: &Level<'_>) -> Result<(), ImportError> {
    let catalog = catalog(ctx)?;
    for export in level.actors(&GATHERING_NODE_DROP) {
        let mut actor = Actor::new(level, export);
        let tools = actor.required(export, "PlayerEquipItems")?;
        for (tool_index, tool) in tools.items()?.iter().enumerate() {
            exact_keys(tool, &TOOL_KEYS)?;
            for key in ["EquipItemID", "UseItemID", "GainXP", "DropTime"] {
                tool.field(key)?
                    .drop_with("value of the tool: content.map_gathering_node_tool");
            }
            for (index, drop) in tool.field("DropItem")?.items()?.iter().enumerate() {
                exact_keys(drop, &DROP_KEYS)?;
                let mut fields = head(level, export);
                fields.push(("_tool_index", position(tool, tool_index)?));
                fields.push(("_index", position(drop, index)?));
                fields.push(("ItemId", zero_as_null(drop.field("ItemId")?.scalar()?)));
                fields.push((
                    "FlagItem",
                    member_value(catalog, drop.field("FlagItem")?, ITEM_FLAG)?,
                ));
                for key in ["Duration", "ExpirationTime", "RentalTime"] {
                    fields.push((key, drop.field(key)?.scalar()?));
                }
                ctx.emit(drop.place(), fields)?;
            }
        }
        actor.finish_all(NODE_ITSELF);
    }
    Ok(())
}

// --- random points and spawners ------------------------------------------------------------------------

pub(super) const GATHERING_POINT: Part = Part {
    name: "gathering_point",
    owns: |class| class == "ObjetRandomPoint_C",
    run: points,
};

/// The radius of the editor sphere of `ObjetRandomPoint_C` (Blueprint component template).
const POINT_SPHERE_RADIUS: &str = "1000.0";

const POINT_DROPS: &[(&str, &str)] = &[
    ("Billboard", EDITOR),
    (
        "Sphere",
        "reference to the editor sphere; its radius is checked to be the Blueprint value",
    ),
    (
        "DefaultSceneRoot",
        "reference to the root component; the location is read through RootComponent",
    ),
    ("bHidden", EDITOR),
    (
        "Tags",
        "actor tag ObjetRandomPoint on every point since build 2026-12-17, engine lookup",
    ),
    ("BlueprintCreatedComponents", BLUEPRINT_COMPONENTS),
    ("UberGraphFrame", UBERGRAPH),
];

fn points(ctx: &mut ExtractContext<'_>, level: &Level<'_>) -> Result<(), ImportError> {
    let catalog = catalog(ctx)?;
    for export in level.actors(&GATHERING_POINT) {
        let mut actor = Actor::new(level, export);
        let list = actor.required(export, "ObjeList")?;
        if !list.items()?.is_empty() {
            return Err(list.error(format!(
                "{}: ObjeList has entries; no table maps them",
                actor.at()
            )));
        }
        let mut fields = head(level, export);
        fields.extend(location(&mut actor)?);
        let kind = actor.required(export, "ObjeType")?;
        fields.push(("ObjeType", member_value(catalog, kind, OBJECT_TYPE)?));
        let spawn = actor.required(export, "ObjeSpawnType")?;
        fields.push((
            "ObjeSpawnType",
            member_value(catalog, spawn, OBJECT_SPAWN_TYPE)?,
        ));
        fields.push(("MaxObjeSpawn", actor.scalar("MaxObjeSpawn")?));
        // the editor sphere: no instance sets its radius (Blueprint value in all 4,593), so no column
        let sphere = actor.component(export, "Sphere")?;
        expect_value(
            &mut actor,
            sphere,
            "SphereRadius",
            &Scalar::Number(POINT_SPHERE_RADIUS.into()),
        )?;
        // the key holds the package: build 2026-12-23 has two points of one name in two cells (P9-460)
        fields.push(("Package", Scalar::Text(export.package(&level.path))));
        actor.finish(POINT_DROPS, COMPONENT_SETTINGS);
        ctx.emit(export.node.place(), fields)?;
    }
    Ok(())
}

pub(super) const GATHERING_SPAWNER: Part = Part {
    name: "gathering_spawner",
    owns: |class| class == "ObjectSpawner_C",
    run: spawners,
};

const SPAWNER_DROPS: &[(&str, &str)] = &[
    ("Billboard", EDITOR),
    (
        "Sphere",
        "reference to the spawn sphere; read for SphereRadius",
    ),
    (
        "DefaultSceneRoot",
        "reference to the root component; the location is read through RootComponent",
    ),
    ("ForceCount", RUNTIME),
    ("spawnedActor", RUNTIME),
    ("NetCullDistanceSquared", NETWORK),
    ("PrimaryActorTick", TICK),
    ("BlueprintCreatedComponents", BLUEPRINT_COMPONENTS),
    ("UberGraphFrame", UBERGRAPH),
];

fn spawners(ctx: &mut ExtractContext<'_>, level: &Level<'_>) -> Result<(), ImportError> {
    for export in level.actors(&GATHERING_SPAWNER) {
        let mut actor = Actor::new(level, export);
        let mut fields = head(level, export);
        fields.extend(location(&mut actor)?);
        fields.push((
            "ObjectType",
            asset_reference(actor.required(export, "ObjectType")?)?,
        ));
        for key in ["SpawnCount", "SpawnAddZ", "ForceSpawn", "ObjectZoneID"] {
            fields.push((key, actor.scalar(key)?));
        }
        let sphere = actor.component(export, "Sphere")?;
        fields.push((
            "SphereRadius",
            actor.required(sphere, "SphereRadius")?.scalar()?,
        ));
        actor.finish(SPAWNER_DROPS, COMPONENT_SETTINGS);
        ctx.emit(export.node.place(), fields)?;
    }
    Ok(())
}

// --- fishing areas -------------------------------------------------------------------------------------

const FISH_AREA: &str = "FishArea_C";

pub(super) const FISHING_AREA: Part = Part {
    name: "fishing_area",
    owns: |class| class == FISH_AREA,
    run: fishing_areas,
};

pub(super) const FISHING_AREA_FISH: Part = Part {
    name: "fishing_area_fish",
    owns: |class| class == FISH_AREA,
    run: fishing_area_fish,
};

pub(super) const FISHING_AREA_ROD: Part = Part {
    name: "fishing_area_rod",
    owns: |class| class == FISH_AREA,
    run: fishing_area_rods,
};

pub(super) const FISHING_AREA_SPLINE_POINT: Part = Part {
    name: "fishing_area_spline_point",
    owns: |class| class == FISH_AREA,
    run: fishing_area_spline_points,
};

/// The catch lists of a fishing area: property and tier number.
const CATCH_LISTS: [(&str, i64); 4] = [
    ("Level1Drop", 1),
    ("Level2Drop", 2),
    ("Level3Drop", 3),
    ("Level4Drop", 4),
];
/// The catch lists of the tiers 5 and 6, since build 2026-12-17 (K264); an older build has none.
const LATER_CATCH_LISTS: [(&str, i64); 2] = [("Level5Drop", 5), ("Level6Drop", 6)];
/// The shuffle flags of the catch lists (native default true in all 148 areas; meaning unresolved).
const SHUFFLES: [&str; 4] = [
    "Level1Shuffle",
    "Level2Shuffle",
    "Level3Shuffle",
    "Level4Shuffle",
];
/// The shuffle flags of the tiers 5 and 6 (since build 2026-12-17; native default 1, memory dump).
const LATER_SHUFFLES: [&str; 2] = ["Level5Shuffle", "Level6Shuffle"];
/// The career of every fishing area (Blueprint default of FishArea_C).
const FISH_CAREER: &str = "/Game/MMO/MMOObje/FishSystem/FishAsset/FishCrafting.FishCrafting";
const LEVEL_FISH: &str =
    "LevelN_Fish: set in 14 areas only; meaning next to LevelNDrop unresolved (R-PROTO-1)";

/// Properties of FishArea_C that no column of `content.map_fishing_area` maps (section 2b).
const AREA_DROPS: &[(&str, &str)] = &[
    ("Level1Drop", "catch lists: content.map_fishing_area_fish"),
    ("Level2Drop", "catch lists: content.map_fishing_area_fish"),
    ("Level3Drop", "catch lists: content.map_fishing_area_fish"),
    ("Level4Drop", "catch lists: content.map_fishing_area_fish"),
    ("EquipItem", "allowed rods: content.map_fishing_area_rod"),
    (
        "SplineComponent",
        "reference to the outline spline: content.map_fishing_area_spline_point",
    ),
    ("Level1_Fish", LEVEL_FISH),
    ("Level2_Fish", LEVEL_FISH),
    ("Level3_Fish", LEVEL_FISH),
    ("Level4_Fish", LEVEL_FISH),
    ("Level5Drop", "catch lists: content.map_fishing_area_fish"),
    ("Level6Drop", "catch lists: content.map_fishing_area_fish"),
    ("Level5_Fish", LEVEL_FISH),
    ("Level6_Fish", LEVEL_FISH),
    ("FishRegion", PRESENTATION),
    ("mesh", PRESENTATION),
    ("Material", PRESENTATION),
    ("ShowMesh", PRESENTATION),
    ("HideMesh", PRESENTATION),
    ("ForwardAxis", PRESENTATION),
    (
        "Components",
        "list of the spline mesh components created at run time (all null)",
    ),
    ("PossesPlayerArrary", RUNTIME),
    ("OnActorBeginOverlap", DELEGATE),
    ("OnActorEndOverlap", DELEGATE),
    (
        "bGenerateOverlapEventsDuringLevelStreaming",
        "engine overlap flag",
    ),
    ("UberGraphFrame", UBERGRAPH),
    // Build 2026-12-23 (P9-460): the class of the area's info widget (WBP_FishAreaInfo) and the
    // local player it shows to (null in every level line).
    ("InfoWidgetClass", PRESENTATION),
    ("InfoLocalPlayer", RUNTIME),
];

const AREA_ITSELF: &str =
    "value of the fishing area itself: content.map_fishing_area (part fishing_area)";

fn fishing_areas(ctx: &mut ExtractContext<'_>, level: &Level<'_>) -> Result<(), ImportError> {
    for export in level.actors(&FISHING_AREA) {
        let mut actor = Actor::new(level, export);
        let mut fields = head(level, export);
        for (name, value) in actor.transform()? {
            let name = match name {
                "Scale3D.X" => "Scale.X",
                "Scale3D.Y" => "Scale.Y",
                "Scale3D.Z" => "Scale.Z",
                other => other,
            };
            fields.push((name, value));
        }
        fields.push(("SegmentLength", actor.scalar("SegmentLength")?));
        fields.push(("UseItem", actor.scalar("UseItem")?));
        let point = actor.required(export, "FishPoint")?;
        let fish_point = if matches!(point.scalar(), Ok(Scalar::Null)) {
            Scalar::Null
        } else {
            fish_point_name(level, point)?
        };
        fields.push(("FishPoint", fish_point));
        fields.push(("MaxPlayerPosses", actor.scalar("MaxPlayerPosses")?));
        // FISH_AREA.TypeIdentity (K264); a build without the field gives NULL
        let area_type = match actor.property(export, "AreaTypeIdentity")? {
            Some(node) => node.scalar()?,
            None => Scalar::Null,
        };
        fields.push(("AreaTypeIdentity", area_type));
        // not mapped, so checked: the shuffle flags keep the native default (meaning unresolved,
        // R-PROTO-1) and the career is the Blueprint's FishCrafting in every area
        let later = LATER_SHUFFLES
            .into_iter()
            .filter_map(|key| {
                actor
                    .property(export, key)
                    .transpose()
                    .map(|flag| flag.map(|flag| (key, flag)))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let earlier = SHUFFLES
            .into_iter()
            .map(|key| actor.required(export, key).map(|flag| (key, flag)))
            .collect::<Result<Vec<_>, _>>()?;
        for (key, flag) in earlier.into_iter().chain(later) {
            if !matches!(flag.scalar()?, Scalar::Bool(true)) && flag.scalar()? != Scalar::integer(1)
            {
                return Err(flag.error(format!(
                    "{}: `{key}` differs from the native default true; its meaning is unresolved and no column maps it",
                    actor.at()
                )));
            }
        }
        let career = asset_reference(actor.required(export, "CraftLevelInfo")?)?;
        if career != Scalar::Text(FISH_CAREER.to_owned()) {
            return Err(export.node.error(format!(
                "{}: CraftLevelInfo is {career:?}, not {FISH_CAREER}; no column maps the career of an area",
                actor.at()
            )));
        }
        actor.finish(AREA_DROPS, COMPONENT_SETTINGS);
        ctx.emit(export.node.place(), fields)?;
    }
    Ok(())
}

/// The name of the FishPoint_C actor an object reference names, read from the reference itself
/// (`FishPoint_C'L_65LVLMap:PersistentLevel.FishPoint2'`, path `/Game/Maps/.../L_65LVLMap.10782`): the
/// export holds only the actors of mapped classes, so a FishPoint_C is not in the level line. The path
/// must be an export of this level and the name a top-level actor of its persistent level.
fn fish_point_name(level: &Level<'_>, reference: &Node) -> Result<Scalar, ImportError> {
    let path_node = reference.field("ObjectPath")?;
    let name_node = reference.field("ObjectName")?;
    let (Scalar::Text(path), Scalar::Text(name)) = (path_node.scalar()?, name_node.scalar()?)
    else {
        return Err(reference.error("expected an object reference"));
    };
    let in_level = path
        .strip_prefix(level.path.as_str())
        .and_then(|rest| rest.strip_prefix('.'))
        .is_some_and(|index| !index.is_empty() && index.bytes().all(|b| b.is_ascii_digit()));
    if !in_level {
        return Err(path_node.error(format!("`{path}` is not an export of {}", level.path)));
    }
    if !name.starts_with(FISH_POINT_REFERENCE) {
        return Err(name_node.error(format!("`{name}` is no reference to a FishPoint_C actor")));
    }
    let actor = name
        .split_once(PERSISTENT_LEVEL)
        .and_then(|(_, rest)| rest.strip_suffix('\''))
        .filter(|actor| !actor.is_empty() && !actor.contains('.'))
        .ok_or_else(|| {
            name_node.error(format!(
                "`{name}` does not name a top-level actor of the persistent level"
            ))
        })?;
    Ok(Scalar::Text(actor.to_owned()))
}

/// The start of the object name of a reference to a FishPoint_C actor.
const FISH_POINT_REFERENCE: &str = "FishPoint_C'";

/// The part of an object name before the actor name of a top-level level actor.
const PERSISTENT_LEVEL: &str = ":PersistentLevel.";

fn fishing_area_fish(ctx: &mut ExtractContext<'_>, level: &Level<'_>) -> Result<(), ImportError> {
    for export in level.actors(&FISHING_AREA_FISH) {
        let mut actor = Actor::new(level, export);
        let mut lists = Vec::new();
        for (key, tier) in CATCH_LISTS {
            lists.push((key, tier, actor.required(export, key)?));
        }
        for (key, tier) in LATER_CATCH_LISTS {
            if let Some(list) = actor.property(export, key)? {
                lists.push((key, tier, list));
            }
        }
        for (_, tier, list) in lists {
            for (index, slot) in list.items()?.iter().enumerate() {
                exact_keys(slot, &["FishInfo", "DropCount"])?;
                let fish = asset_reference(slot.field("FishInfo")?)?;
                let count = slot.field("DropCount")?.scalar()?;
                if fish == Scalar::Null {
                    if count != Scalar::integer(0) {
                        return Err(slot.error(format!(
                            "{}: a catch without fish has the weight {count:?}",
                            actor.at()
                        )));
                    }
                    slot.drop_with("empty catch slot (FishInfo null, DropCount 0)");
                    continue;
                }
                let mut fields = head(level, export);
                fields.push(("_level_number", Scalar::integer(tier)));
                fields.push(("_index", position(slot, index)?));
                fields.push(("FishInfo", fish));
                fields.push(("DropCount", count));
                ctx.emit(slot.place(), fields)?;
            }
        }
        actor.finish_all(AREA_ITSELF);
    }
    Ok(())
}

fn fishing_area_rods(ctx: &mut ExtractContext<'_>, level: &Level<'_>) -> Result<(), ImportError> {
    for export in level.actors(&FISHING_AREA_ROD) {
        let mut actor = Actor::new(level, export);
        let list = actor.required(export, "EquipItem")?;
        for (index, rod) in list.items()?.iter().enumerate() {
            let value = asset_reference(rod)?;
            if value == Scalar::Null {
                return Err(rod.error(format!("{}: a null rod in EquipItem", actor.at())));
            }
            let mut fields = head(level, export);
            fields.push(("_index", position(rod, index)?));
            fields.push(("EquipItem", value));
            ctx.emit(rod.place(), fields)?;
        }
        actor.finish_all(AREA_ITSELF);
    }
    Ok(())
}

/// The vector members of a spline point that are mapped.
const POINT_VECTORS: [(&str, [&str; 3]); 3] = [
    ("OutVal", ["OutVal.X", "OutVal.Y", "OutVal.Z"]),
    (
        "ArriveTangent",
        ["ArriveTangent.X", "ArriveTangent.Y", "ArriveTangent.Z"],
    ),
    (
        "LeaveTangent",
        ["LeaveTangent.X", "LeaveTangent.Y", "LeaveTangent.Z"],
    ),
];

fn fishing_area_spline_points(
    ctx: &mut ExtractContext<'_>,
    level: &Level<'_>,
) -> Result<(), ImportError> {
    let catalog = catalog(ctx)?;
    for export in level.actors(&FISHING_AREA_SPLINE_POINT) {
        let mut actor = Actor::new(level, export);
        let spline = actor.component(export, "SplineComponent")?;
        let curves = actor.required(spline, "SplineCurves")?;
        for (key, curve) in curves.entries()? {
            match key.as_str() {
                // the export writes the position curve in lower case
                "position" => {}
                "ReparamTable" => curve.drop_with(
                    "reparameterisation table computed by the engine from the position points (cache)",
                ),
                "Rotation" | "Scale" => curve.drop_with(
                    "rotation and scale curves of the outline spline: they turn and scale the spline meshes (display); the outline is the position curve",
                ),
                other => {
                    return Err(curve.error(format!(
                        "{}: unknown spline curve `{other}`",
                        actor.at()
                    )));
                }
            }
        }
        let points = curves.field("position")?.field("Points")?.items()?;
        for (index, point) in points.iter().enumerate() {
            exact_keys(
                point,
                &[
                    "InVal",
                    "OutVal",
                    "ArriveTangent",
                    "LeaveTangent",
                    "InterpMode",
                ],
            )?;
            let mut fields = head(level, export);
            fields.push(("_index", position(point, index)?));
            fields.push(("InVal", point.field("InVal")?.scalar()?));
            for (member, names) in POINT_VECTORS {
                let value = point.field(member)?;
                exact_keys(value, &["X", "Y", "Z"])?;
                for (axis, name) in ["X", "Y", "Z"].into_iter().zip(names) {
                    fields.push((name, value.field(axis)?.scalar()?));
                }
            }
            fields.push((
                "InterpMode",
                member_value(catalog, point.field("InterpMode")?, INTERP_MODE)?,
            ));
            ctx.emit(point.place(), fields)?;
        }
        actor.finish_all(AREA_ITSELF);
    }
    Ok(())
}
