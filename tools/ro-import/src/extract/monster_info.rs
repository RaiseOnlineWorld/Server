//! Extractor `monster_info` (group 14f): the MonsterInfoDb rows of `data/database/monster-info.jsonl`
//! split into the NPC template tables (`docs/data/tables/npc_template.md` section 7).
//!
//! Parameter `part` selects the output: `npc_template` (rows whose key has no suffix),
//! `npc_template_variant` (the suffixed rows, `8325_0`), `npc_ai_setting` (the AISetting scalars),
//! `npc_ai_behavior` (one row per behaviour config), `npc_ai_trigger` (one row per trigger of a config),
//! `npc_agree_mode` and `npc_agree_spawn` (the AgreeHpTurns lists). Rows keep the file order. Enum
//! members (`Enum_BehaviorType::NewEnumerator4`) become the integer of their catalog enum.

use std::collections::BTreeSet;

use super::catalog_enum::enum_scalar;
use super::pak_datatable::object_reference;
use super::{ExtractContext, Extractor, Node, ParamSpec};
use crate::error::ImportError;
use crate::value::Scalar;

/// The registered extractor.
pub(super) const EXTRACTOR: Extractor = Extractor {
    name: "monster_info",
    params: &[ParamSpec {
        name: "part",
        required: true,
    }],
    run,
};

const INPUT: &str = "data/database/monster-info.jsonl";

/// The keys of every line (`docs/tools/ro-uexport.md` section 4c).
const LINE_KEYS: [&str; 32] = [
    "agreeHpTurns",
    "ai",
    "aiSummary",
    "animInstance",
    "boxLife",
    "capsuleHeight",
    "capsuleRadius",
    "class",
    "decalSize",
    "duplicateRow",
    "familyType",
    "id",
    "isTargetSelectDisabled",
    "meleeSkillWaitDelay",
    "meshLocation",
    "meshMaterial",
    "meshRotation",
    "monsterFx",
    "name",
    "nation",
    "npcRank",
    "npcTitle",
    "pawnCapsuleHeight",
    "pawnCapsuleRadius",
    "rangeSkillDelay",
    "rowKey",
    "scale3D",
    "sItem",
    "skeletalMesh",
    "ssidColumn",
    "worldMapPlacements",
    "worldMaps",
];

/// Keys every part drops, with the reason (`npc_template.md` 2b and section 7).
const ALWAYS_DROPPED: &[(&str, &str)] = &[
    (
        "id",
        "derived by the exporter from the row key; the row key itself is output (RowName)",
    ),
    ("duplicateRow", "derived by the exporter from the row key"),
    (
        "worldMapPlacements",
        "joined in by the exporter from worldmap-pois.jsonl (= content.map_poi)",
    ),
    (
        "worldMaps",
        "joined in by the exporter from worldmap-pois.jsonl (= content.map_poi)",
    ),
    (
        "aiSummary",
        "summary of ai computed by the exporter; ai is extracted in full",
    ),
    (
        "monsterFx",
        "MonsterFx: particle systems per socket, client presentation only",
    ),
];

/// Template fields: output name (Rise property of MonsterStructe) and input key, for the plain keys.
const TEMPLATE_FIELDS: &[(&str, &str)] = &[
    ("Name", "name"),
    ("Nation", "nation"),
    ("SSID", "ssidColumn"),
    ("Class", "class"),
    ("SkeletonMesh", "skeletalMesh"),
    ("MeshMateryal", "meshMaterial"),
    ("AnimInstance", "animInstance"),
    ("CapsuleHeight", "capsuleHeight"),
    ("CapsuleRadius", "capsuleRadius"),
    ("PawnCapsuleHeight", "pawnCapsuleHeight"),
    ("PawnCapsuleRadius", "pawnCapsuleRadius"),
    ("SITEM", "sItem"),
    ("BoxLife", "boxLife"),
    ("FamilyType", "familyType"),
    ("NpcRank", "npcRank"),
    ("NpcTitle", "npcTitle"),
    ("IsTargetSlectDisabled", "isTargetSelectDisabled"),
];

/// Template structs: input key, output prefix and members.
const TEMPLATE_STRUCTS: &[(&str, &str, [&str; 3])] = &[
    ("decalSize", "DecalSize", ["X", "Y", "Z"]),
    ("meshLocation", "MeshLocation", ["X", "Y", "Z"]),
    ("meshRotation", "MeshRotation", ["Pitch", "Yaw", "Roll"]),
    ("scale3D", "Scale3D", ["X", "Y", "Z"]),
];

/// Template delay pairs: input key and the two output names.
const TEMPLATE_PAIRS: &[(&str, [&str; 2])] = &[
    (
        "meleeSkillWaitDelay",
        ["MeleSkillWaitDelayMin", "MeleSkillWaitDelayMax"],
    ),
    (
        "rangeSkillDelay",
        ["RangeSkillDelayMin", "RangeSkillDelayMax"],
    ),
];

const BEHAVIOR: &str = "Enum_BehaviorType";
const SCAN: &str = "Enum_ScanType";

/// The scalar paths of `ai` for part `npc_ai_setting`, with the catalog enum of enum members.
const AI_SCALARS: &[(&str, Option<&str>)] = &[
    ("AgreeDelayTime", None),
    ("AgreeMaxHpDamege", None),
    ("AgreeMaxhpPercent", None),
    ("AgrryMode", None),
    ("InitialBehavior", Some(BEHAVIOR)),
    ("Tag", None),
    ("BehaviorTree.AssetPathName", None),
    ("AttackSetting.AtackStationDistance", None),
    ("AttackSetting.RequireLineOfSight", None),
    ("AttackSetting.TargetsConsiderationRadius", None),
    ("AttackSetting.Melee.AnimationWait", None),
    ("AttackSetting.Melee.AttackMeleeDistance", None),
    ("AttackSetting.Melee.AttackMeleeTransition", Some(BEHAVIOR)),
    ("AttackSetting.Ranged.AttackRangedDistance", None),
    (
        "AttackSetting.Ranged.AttackRangedTransition",
        Some(BEHAVIOR),
    ),
    ("AttackSetting.Ranged.AttackSpeed", None),
    ("AttackSetting.Ranged.NumAttacks", None),
    ("AttackSetting.Ranged.NumAttacksBeforeReload", None),
    ("DefendSetting.DefendTransition", Some(BEHAVIOR)),
    ("FleeSetting.FleeDistance", None),
    ("FleeSetting.FleeTransition", Some(BEHAVIOR)),
    ("FollowSetting.FollowDistance", None),
    ("FollowSetting.ShouldMatchSpeed", None),
    ("HitSetting.HitTransition", Some(BEHAVIOR)),
    ("IdleSetting.GroupFamily", None),
    ("IdleSetting.GroupMoveType", Some("TagTrigerMoveType")),
    ("IdleSetting.GroupRadius", None),
    ("IdleSetting.GroupType", Some("TagTrigerGroup")),
    ("IdleSetting.IdleType", Some("Enum_IdleType")),
    ("IdleSetting.MaxRandLocationDistance", None),
    ("IdleSetting.MaxSlotDistance", None),
    ("IdleSetting.MaxSlotSpeed", None),
    ("IdleSetting.RandLocationDelay", None),
    ("IdleSetting.TalkingInterval", None),
    ("Investigate.CurrentInvestigateCount", None),
    ("Investigate.InvestigateCount", None),
    ("Investigate.InvestigateDistance", None),
    ("Investigate.InvestigateInterval", None),
    ("Investigate.InvestigateTransition", Some(BEHAVIOR)),
    ("PatrolSetting.PatrolType", Some("Enum_PatrolType")),
    ("SeekSetting.SeekAcceptanceRadius", None),
    ("SeekSetting.SeekTransition", Some(BEHAVIOR)),
];

/// Paths of `ai` that no part imports (client presentation, `npc_template.md` section 7).
const AI_DROPPED: &[(&str, &str)] = &[
    (
        "AgrryAnim",
        "animation asset of the agree mode, client presentation",
    ),
    (
        "AttackSetting.Ranged.ReloadAnimation",
        "animation asset, client presentation",
    ),
    (
        "AttackSetting.Melee.MeleAtackSpeed",
        "new in client 17.0.0 (0.8 for 109 monsters, else 0; absent before): meaning unresolved (R-PROTO-1)",
    ),
    (
        "BehaviorTree.SubPathString",
        "sub-object path of the behaviour tree reference (empty soft path part)",
    ),
];

/// The ten behaviour configs of `ai`.
const CONFIGS: [&str; 10] = [
    "AttackSetting.Melee.AttackMeleeBehaviorConfig",
    "AttackSetting.Ranged.AttackRangedBehaviorConfig",
    "DefendSetting.DefendBehaviorConfig",
    "FleeSetting.FleeBehaviorConfig",
    "FollowSetting.FollowBehaviorConfig",
    "HitSetting.HitBehaviorConfig",
    "IdleSetting.IdleBehaviorConfig",
    "Investigate.InvestigateBehaviorConfig",
    "PatrolSetting.PatrolBehaviorConfig",
    "SeekSetting.SeekBehaviorConfig",
];

/// The keys of every config.
const CONFIG_KEYS: [&str; 16] = [
    "Animations",
    "AscendingOrderAnim",
    "Audio",
    "BehaviorType",
    "BeyondDistanceTriggers",
    "DelayTrigger",
    "HealthTriggers",
    "LoseSightTriggers",
    "MessageTriggers",
    "MovementSpeed",
    "OnSightTriggers",
    "PrioritizeList",
    "RandomAnim",
    "ScanType",
    "TargetTags",
    "WithinDistanceTriggers",
];

/// Trigger lists whose elements have distance fields.
const DISTANCE_TRIGGERS: [&str; 2] = ["WithinDistanceTriggers", "BeyondDistanceTriggers"];
const MESSAGE_TRIGGERS: &str = "MessageTriggers";
/// Trigger lists that are empty in this build; an element is an error until its fields are mapped.
const EMPTY_TRIGGERS: [&str; 3] = ["HealthTriggers", "LoseSightTriggers", "OnSightTriggers"];
const TRIGGER_LISTS: [&str; 6] = [
    "WithinDistanceTriggers",
    "BeyondDistanceTriggers",
    "MessageTriggers",
    "HealthTriggers",
    "LoseSightTriggers",
    "OnSightTriggers",
];

/// The most target tags a config may have (two columns).
const MAXIMUM_TARGET_TAGS: usize = 2;

/// Scalars of an agree mode, with the catalog enum of enum members.
const MODE_SCALARS: &[(&str, Option<&str>)] = &[
    ("DeBuffAgreeMode", None),
    ("HelpMonsterID", None),
    ("HpPercent", None),
    ("HpTringerMaxWaitSeconds", None),
    ("HpTringerMinWaitSeconds", None),
    ("HpTringerWaitSeconds", None),
    ("Info", Some("AgreeTringerInfo")),
    ("MaxTringerCount", None),
    ("MinHpPercent", None),
    ("Mode", Some("AIAgreeModeAtack")),
    ("ModeSkillId", None),
    ("RandomMaxPlayerAtack", None),
    ("RandomMaxWaitSeconds", None),
    ("RandomMinWaitSeconds", None),
    ("RangeAgreeDistance", None),
    ("RangeAgreeMaxWaitSeconds", None),
    ("RangeAgreeMinWaitSeconds", None),
    ("RangeAgreeTringerWaitSeconds", None),
    ("RegionSkillCount", None),
    ("SendNotityf", None),
    ("TringerRadius", None),
    ("TringerWaitSeconds", None),
    ("WaitAnim", None),
];

/// Why part npc_ai_behavior drops the elements of a montage list (it imports the list's length).
const MONTAGE_ASSET: &str =
    "AnimMontage reference, client presentation; part npc_ai_behavior imports the list's length";

/// The assets of an agree mode the server names to the client, or `null`.
const MODE_ASSETS: [&str; 3] = ["TringerAnim", "TringerNotityfFx", "TringerNotityfNiagra"];
const SPAWN_SCALARS: [&str; 6] = [
    "Lifetime",
    "RandomPercent",
    "SpawnMonsterCount",
    "SpawnMonsterID",
    "SpawnRadius",
    "WaitTime",
];
const SPAWN_PRESENTATION: [&str; 2] = ["TringerNotityfFx", "TringerNotityfNiagra"];
const PRESENTATION: &str = "particle or animation asset of the trigger, client presentation";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Template,
    Variant,
    AiSetting,
    AiBehavior,
    AiTrigger,
    AgreeMode,
    AgreeSpawn,
}

impl Part {
    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "npc_template" => Self::Template,
            "npc_template_variant" => Self::Variant,
            "npc_ai_setting" => Self::AiSetting,
            "npc_ai_behavior" => Self::AiBehavior,
            "npc_ai_trigger" => Self::AiTrigger,
            "npc_agree_mode" => Self::AgreeMode,
            "npc_agree_spawn" => Self::AgreeSpawn,
            _ => return None,
        })
    }
}

/// A row key: `5605` or `5605_0`.
struct RowKey {
    text: String,
    number: i64,
    suffixed: bool,
}

impl RowKey {
    fn parse(node: &Node) -> Result<Self, ImportError> {
        let Scalar::Text(text) = node.scalar()? else {
            return Err(node.error("the row key is not a string"));
        };
        let (number, suffix) = match text.split_once('_') {
            Some((number, suffix)) => (number, Some(suffix)),
            None => (text.as_str(), None),
        };
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        if !digits(number) || suffix.is_some_and(|s| !digits(s)) {
            return Err(node.error(format!("row key `{text}` does not match ^\\d+(_\\d+)?$")));
        }
        let number = number
            .parse::<i64>()
            .map_err(|e| node.error(format!("row key `{text}`: {e}")))?;
        Ok(Self {
            suffixed: suffix.is_some(),
            text,
            number,
        })
    }
}

fn run(ctx: &mut ExtractContext<'_>) -> Result<(), ImportError> {
    let name = ctx.text_param("part")?;
    let Some(part) = Part::parse(&name) else {
        return Err(ctx.fail(format!("unknown part `{name}`")));
    };
    for (key, reason) in ALWAYS_DROPPED {
        ctx.drop_path(key, reason);
    }
    register_part_drops(ctx, part);
    ctx.for_each_line(INPUT, &mut |ctx, line| {
        check_keys(line, &LINE_KEYS, "line")?;
        let key = RowKey::parse(line.field("rowKey")?)?;
        match part {
            Part::Template | Part::Variant => {
                if key.suffixed != (part == Part::Variant) {
                    line.drop_with(if key.suffixed {
                        "row with a suffixed key: part npc_template_variant"
                    } else {
                        "row without a suffix: part npc_template"
                    });
                    return Ok(());
                }
                template(ctx, line, &key, part)
            }
            Part::AiSetting => ai_setting(ctx, line, &key),
            Part::AiBehavior | Part::AiTrigger => {
                let ai = line.field("ai")?;
                for config_path in CONFIGS {
                    let config = path(ai, config_path)?;
                    check_keys(config, &CONFIG_KEYS, "behaviour config")?;
                    if part == Part::AiBehavior {
                        behavior(ctx, config, &key, config_path)?;
                    } else {
                        triggers(ctx, config, &key, config_path)?;
                    }
                }
                Ok(())
            }
            Part::AgreeMode | Part::AgreeSpawn => agree(ctx, line, &key, part),
        }
    })
}

/// The input paths a part does not read at all.
fn register_part_drops(ctx: &mut ExtractContext<'_>, part: Part) {
    const TEMPLATE: &str = "template field: parts npc_template / npc_template_variant";
    if !matches!(part, Part::Template | Part::Variant) {
        for (_, key) in TEMPLATE_FIELDS {
            ctx.drop_path(key, TEMPLATE);
        }
        for (key, _, _) in TEMPLATE_STRUCTS {
            ctx.drop_path(key, TEMPLATE);
        }
        for (key, _) in TEMPLATE_PAIRS {
            ctx.drop_path(key, TEMPLATE);
        }
    }
    if !matches!(part, Part::AgreeMode | Part::AgreeSpawn) {
        ctx.drop_path(
            "agreeHpTurns",
            "AgreeHpTurns: parts npc_agree_mode / npc_agree_spawn",
        );
    }
    let reads_ai = matches!(part, Part::AiSetting | Part::AiBehavior | Part::AiTrigger);
    if !reads_ai {
        ctx.drop_path(
            "ai",
            "AISetting: parts npc_ai_setting / npc_ai_behavior / npc_ai_trigger",
        );
        return;
    }
    for (p, reason) in AI_DROPPED {
        ctx.drop_path(&format!("ai.{p}"), reason);
    }
    if part != Part::AiSetting {
        for (p, _) in AI_SCALARS {
            ctx.drop_path(&format!("ai.{p}"), "AISetting scalar: part npc_ai_setting");
        }
    }
    let config_member = |member: &str| {
        CONFIGS
            .iter()
            .map(move |c| format!("ai.{c}.{member}"))
            .collect::<Vec<_>>()
    };
    match part {
        Part::AiSetting => {
            for c in CONFIGS {
                ctx.drop_path(
                    &format!("ai.{c}"),
                    "behaviour config: parts npc_ai_behavior / npc_ai_trigger",
                );
            }
        }
        Part::AiBehavior => {
            for list in TRIGGER_LISTS {
                for p in config_member(list) {
                    ctx.drop_path(&p, "trigger list: part npc_ai_trigger");
                }
            }
        }
        _ => {
            for member in CONFIG_KEYS
                .iter()
                .filter(|k| !TRIGGER_LISTS.contains(k) && !matches!(**k, "Animations" | "Audio"))
            {
                for p in config_member(member) {
                    ctx.drop_path(&p, "config scalar: part npc_ai_behavior");
                }
            }
        }
    }
    if part != Part::AiSetting {
        // Part npc_ai_behavior reads the length of each montage list (its assets are dropped one
        // by one in `behavior`); the other parts drop the whole list.
        let members: &[&str] = if part == Part::AiBehavior {
            &["Audio"]
        } else {
            &["Animations", "Audio"]
        };
        for member in members {
            for p in config_member(member) {
                ctx.drop_path(&p, "animation and sound assets, client presentation");
            }
        }
    }
}

/// The key set of an object must be exactly `keys`.
fn check_keys(node: &Node, keys: &[&str], what: &str) -> Result<(), ImportError> {
    let found: BTreeSet<&str> = node.entries()?.iter().map(|(k, _)| k.as_str()).collect();
    let expected: BTreeSet<&str> = keys.iter().copied().collect();
    if found == expected {
        return Ok(());
    }
    let missing: Vec<_> = expected.difference(&found).collect();
    let unknown: Vec<_> = found.difference(&expected).collect();
    Err(node.error(format!(
        "the keys of the {what} differ from the known keys: missing {missing:?}, unknown {unknown:?}"
    )))
}

/// The value at a `.`-separated path.
fn path<'a>(node: &'a Node, path: &str) -> Result<&'a Node, ImportError> {
    path.split('.').try_fold(node, |node, key| node.field(key))
}

/// The scalar at `path`, converted with the catalog enum if one is given.
fn value(node: &Node, enum_name: Option<&str>) -> Result<Scalar, ImportError> {
    match enum_name {
        Some(e) => enum_scalar(node, e),
        None => node.scalar(),
    }
}

fn template(
    ctx: &mut ExtractContext<'_>,
    line: &Node,
    key: &RowKey,
    part: Part,
) -> Result<(), ImportError> {
    let mut fields: Vec<(&str, Scalar)> = if part == Part::Variant {
        vec![
            ("RowName", Scalar::Text(key.text.clone())),
            ("RowNameNumber", Scalar::integer(key.number)),
        ]
    } else {
        vec![("RowName", Scalar::integer(key.number))]
    };
    for (out, input) in TEMPLATE_FIELDS {
        fields.push((out, line.field(input)?.scalar()?));
    }
    let mut struct_names = Vec::new();
    for (input, prefix, members) in TEMPLATE_STRUCTS {
        let node = line.field(input)?;
        for member in members {
            struct_names.push((format!("{prefix}.{member}"), node.field(member)?.scalar()?));
        }
    }
    for (input, names) in TEMPLATE_PAIRS {
        let node = line.field(input)?;
        let items = node.items()?;
        let [first, second] = items else {
            return Err(node.error(format!(
                "a delay pair must have 2 values, found {}",
                items.len()
            )));
        };
        fields.push((names[0], first.scalar()?));
        fields.push((names[1], second.scalar()?));
    }
    fields.extend(struct_names.iter().map(|(n, v)| (n.as_str(), v.clone())));
    ctx.emit(line.place(), fields)
}

fn ai_setting(ctx: &mut ExtractContext<'_>, line: &Node, key: &RowKey) -> Result<(), ImportError> {
    let ai = line.field("ai")?;
    let mut fields = vec![
        ("RowName", Scalar::Text(key.text.clone())),
        ("NpcId", Scalar::integer(key.number)),
    ];
    for (p, enum_name) in AI_SCALARS {
        fields.push((p, value(path(ai, p)?, *enum_name)?));
    }
    ctx.emit(ai.place(), fields)
}

fn behavior(
    ctx: &mut ExtractContext<'_>,
    config: &Node,
    key: &RowKey,
    config_path: &str,
) -> Result<(), ImportError> {
    let delay = config.field("DelayTrigger")?;
    let tags = config.field("TargetTags")?;
    let tag_items = tags.items()?;
    if tag_items.len() > MAXIMUM_TARGET_TAGS {
        return Err(tags.error(format!(
            "{} target tags; at most {MAXIMUM_TARGET_TAGS} are mapped",
            tag_items.len()
        )));
    }
    let tag = |i: usize| tag_items.get(i).map_or(Ok(Scalar::Null), Node::scalar);
    // The montage list: its length is imported (the s2c 0x26 index selects into the AttackMelee
    // list, G-P3-70), its AnimMontage references are client presentation.
    let animations = config.field("Animations")?;
    let montages = animations.items()?;
    for montage in montages {
        montage.drop_with(MONTAGE_ASSET);
    }
    let montage_count =
        i64::try_from(montages.len()).map_err(|e| animations.error(e.to_string()))?;
    let fields = vec![
        ("RowName", Scalar::Text(key.text.clone())),
        ("NpcId", Scalar::integer(key.number)),
        ("Config", Scalar::Text(config_path.to_owned())),
        (
            "BehaviorType",
            enum_scalar(config.field("BehaviorType")?, BEHAVIOR)?,
        ),
        (
            "AscendingOrderAnim",
            config.field("AscendingOrderAnim")?.scalar()?,
        ),
        (
            "DelayTrigger.BehaviorTo",
            enum_scalar(delay.field("BehaviorTo")?, BEHAVIOR)?,
        ),
        ("DelayTrigger.Delay", delay.field("Delay")?.scalar()?),
        (
            "DelayTrigger.RandomDeviation",
            delay.field("RandomDeviation")?.scalar()?,
        ),
        ("MovementSpeed", config.field("MovementSpeed")?.scalar()?),
        ("PrioritizeList", config.field("PrioritizeList")?.scalar()?),
        ("RandomAnim", config.field("RandomAnim")?.scalar()?),
        ("ScanType", enum_scalar(config.field("ScanType")?, SCAN)?),
        ("TargetTags.0", tag(0)?),
        ("TargetTags.1", tag(1)?),
        ("Animations.Num", Scalar::integer(montage_count)),
    ];
    ctx.emit(config.place(), fields)
}

fn triggers(
    ctx: &mut ExtractContext<'_>,
    config: &Node,
    key: &RowKey,
    config_path: &str,
) -> Result<(), ImportError> {
    for list in EMPTY_TRIGGERS {
        let node = config.field(list)?;
        if !node.items()?.is_empty() {
            return Err(node.error(format!(
                "{list} has elements; its fields are not mapped yet"
            )));
        }
    }
    for list in DISTANCE_TRIGGERS.into_iter().chain([MESSAGE_TRIGGERS]) {
        for (index, trigger) in config.field(list)?.items()?.iter().enumerate() {
            let index = i64::try_from(index).map_err(|e| trigger.error(e.to_string()))?;
            let mut fields = vec![
                ("RowName", Scalar::Text(key.text.clone())),
                ("NpcId", Scalar::integer(key.number)),
                ("Config", Scalar::Text(config_path.to_owned())),
                ("TriggerList", Scalar::Text(list.to_owned())),
                ("TriggerIndex", Scalar::integer(index)),
                (
                    "BehaviorTo",
                    enum_scalar(trigger.field("BehaviorTo")?, BEHAVIOR)?,
                ),
            ];
            if list == MESSAGE_TRIGGERS {
                check_keys(trigger, &["BehaviorTo", "MessageTag"], list)?;
                fields.extend([
                    ("ActorTag", Scalar::Null),
                    ("Distance", Scalar::Null),
                    ("LineOfSight", Scalar::Null),
                    ("ScanType", Scalar::Null),
                    (
                        "MessageTag",
                        enum_scalar(trigger.field("MessageTag")?, "Enum_MessageTag")?,
                    ),
                ]);
            } else {
                check_keys(
                    trigger,
                    &[
                        "ActorTag",
                        "BehaviorTo",
                        "Distance",
                        "LineOfSight",
                        "ScanType",
                    ],
                    list,
                )?;
                fields.extend([
                    ("ActorTag", trigger.field("ActorTag")?.scalar()?),
                    ("Distance", trigger.field("Distance")?.scalar()?),
                    ("LineOfSight", trigger.field("LineOfSight")?.scalar()?),
                    ("ScanType", enum_scalar(trigger.field("ScanType")?, SCAN)?),
                    ("MessageTag", Scalar::Null),
                ]);
            }
            ctx.emit(trigger.place(), fields)?;
        }
    }
    Ok(())
}

fn agree(
    ctx: &mut ExtractContext<'_>,
    line: &Node,
    key: &RowKey,
    part: Part,
) -> Result<(), ImportError> {
    let index = |i: usize, node: &Node| i64::try_from(i).map_err(|e| node.error(e.to_string()));
    for (t, turn) in line.field("agreeHpTurns")?.items()?.iter().enumerate() {
        check_keys(turn, &["AgreeModeList"], "agree turn")?;
        for (m, mode) in turn.field("AgreeModeList")?.items()?.iter().enumerate() {
            let head = vec![
                ("RowName", Scalar::Text(key.text.clone())),
                ("NpcId", Scalar::integer(key.number)),
                ("TurnIndex", Scalar::integer(index(t, turn)?)),
                ("ModeIndex", Scalar::integer(index(m, mode)?)),
            ];
            let spawns = mode.field("SpawnAIList")?;
            if part == Part::AgreeMode {
                spawns.drop_with("SpawnAIList: part npc_agree_spawn");
                let mut fields = head;
                for (name, enum_name) in MODE_SCALARS {
                    fields.push((name, value(mode.field(name)?, *enum_name)?));
                }
                for name in MODE_ASSETS {
                    let asset = mode.field(name)?;
                    let path = if matches!(asset.scalar(), Ok(Scalar::Null)) {
                        Scalar::Null
                    } else {
                        object_reference(asset)?
                    };
                    fields.push((name, path));
                }
                ctx.emit(mode.place(), fields)?;
                continue;
            }
            for (name, _) in MODE_SCALARS {
                mode.field(name)?
                    .drop_with("agree mode scalar: part npc_agree_mode");
            }
            for name in MODE_ASSETS {
                mode.field(name)?
                    .drop_with("agree mode asset: part npc_agree_mode");
            }
            for (s, spawn) in spawns.items()?.iter().enumerate() {
                let mut fields = head.clone();
                fields.push(("SpawnIndex", Scalar::integer(index(s, spawn)?)));
                for name in SPAWN_SCALARS {
                    fields.push((name, spawn.field(name)?.scalar()?));
                }
                for name in SPAWN_PRESENTATION {
                    spawn.field(name)?.drop_with(PRESENTATION);
                }
                ctx.emit(spawn.place(), fields)?;
            }
        }
    }
    Ok(())
}
