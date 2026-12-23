//! A `Quest` asset (`UQuest`): its 43 scalar properties and the rows of its six lists.

use super::Part;
use super::read::{
    Default, Fields, Kind, Property, Row, check_property_names, exact_keys, list, position,
    property, struct_fields, value,
};
use crate::error::ImportError;
use crate::extract::Node;
use crate::extract::catalog_enum::EnumCatalog;
use crate::value::Scalar;

/// `game.quest_progress` counts kill tasks in `task1` .. `task5` only.
const MAXIMUM_KILL_TASKS: usize = 5;

const fn required(name: &'static str, kind: Kind) -> Property {
    Property {
        name,
        kind,
        default: Default::Required,
    }
}

const fn int(name: &'static str) -> Property {
    Property {
        name,
        kind: Kind::Int,
        default: Default::Int(0),
    }
}

const fn boolean(name: &'static str, default: bool) -> Property {
    Property {
        name,
        kind: Kind::Bool,
        default: Default::Bool(default),
    }
}

const fn text(name: &'static str, kind: Kind) -> Property {
    Property {
        name,
        kind,
        default: Default::EmptyText,
    }
}

/// The scalar properties of `UQuest` (SDK struct `Quest`), in output order. Defaults: constructor
/// `UQuest` 0x1455B1B60 (`quest.md` section 7, rule 5).
const SCALARS: [Property; 43] = [
    required("AssetPath", Kind::Str),
    required("Name", Kind::Text),
    text("TextOffered", Kind::Text),
    text("TextObjectives", Kind::Text),
    text("TextDialog", Kind::Text),
    text("TextRemind", Kind::Text),
    text("TextCompleted", Kind::Text),
    int("MinLevel"),
    int("MaxLevel"),
    text("QuestZones", Kind::Str),
    int("Hour"),
    int("exp"),
    int("ExpWithPremium"),
    int("Gold"),
    int("RP"),
    boolean("OtherNpc", false),
    text("OtherNpcName", Kind::Str),
    text("OwnerNpcName", Kind::Str),
    boolean("IsParty", true),
    boolean("IsOnlySolo", false),
    boolean("AllItemGive", true),
    Property {
        name: "LockQuest",
        kind: Kind::QuestReference,
        default: Default::Null,
    },
    // a ByteProperty without enum in the asset, so an integer
    int("QuestNation"),
    boolean("IsTutorial", false),
    boolean("IsAccountQuest", false),
    boolean("IsRandomizePoolQuest", false),
    Property {
        name: "RegionalLimit",
        kind: Kind::Enum("EQuestAreaType"),
        default: Default::Member("EQuestAreaType::None"),
    },
    Property {
        name: "QuestSystemType",
        kind: Kind::Enum("EQuestSystemType"),
        default: Default::Member("EQuestSystemType::DefaultNPCQuest"),
    },
    int("QuestExpirationMinute"),
    boolean("IsAutoCompleteQuest", false),
    int("MinGearScore"),
    int("MaxGearScore"),
    int("MinActionPoints"),
    int("MaxActionPoints"),
    int("MinMonthlyBattlePoints"),
    int("MaxMonthlyBattlePoints"),
    boolean("IsRepeatableQuest", false),
    boolean("IsTeleportableSlotQuest", false),
    int("SlotTeleportCostPrice"),
    int("SlotTeleportItemNum"),
    Property {
        name: "SlotTeleportAddCooldown",
        kind: Kind::Int,
        default: Default::Int(SLOT_TELEPORT_ADD_COOLDOWN_DEFAULT),
    },
    int("QuestHash"),
    int("FirendQuestHash"),
];

/// Class default of `SlotTeleportAddCooldown` (constructor 0x1455B1B60; unit unresolved).
const SLOT_TELEPORT_ADD_COOLDOWN_DEFAULT: i64 = 30;

const LISTS: [&str; 6] = [
    "KillTasks",
    "BringTasks",
    "RewardsItemList",
    "NeedPremiums",
    "NeedEquipments",
    "NeedZones",
];

/// `QuestTaskKill` without `SlotName`, in output order.
const KILL_TASK: [(&str, Kind); 16] = [
    ("CharacterToKillID", Kind::Int),
    ("SecondaryAlternativeCharacterToKillID", Kind::Int),
    ("TertiaryAlternativeCharacterToKillID", Kind::Int),
    ("QuaternaryAlternativeCharacterToKillID", Kind::Int),
    ("FifthAlternateCharacterToKillID", Kind::Int),
    ("SixthAlternateCharacterToKillID", Kind::Int),
    ("KillName", Kind::Text),
    ("NumberOfKills", Kind::Int),
    ("NumberOfKillsMageClassShield", Kind::Int),
    ("NumberOfKillsMageClassStaff", Kind::Int),
    ("NumberOfKillsRogueClassArcher", Kind::Int),
    ("NumberOfKillsRogueClassAssassin", Kind::Int),
    ("NpcName", Kind::Text),
    ("HourLimitlyTask", Kind::Bool),
    ("MinHourLimit", Kind::Int),
    ("MaxHourLimit", Kind::Int),
];

/// `QuestTaskBring` without `SlotName`.
const BRING_TASK: [(&str, Kind); 3] = [
    ("ItemToBringItemID", Kind::Int),
    ("AmountToBring", Kind::Int),
    ("NpcName", Kind::Text),
];

/// `QuestRewardsItem`.
const REWARD_ITEM: [(&str, Kind); 7] = [
    ("ItemId", Kind::Int),
    ("Amount", Kind::Int),
    ("Duration", Kind::Int),
    ("PlayerClassType", Kind::Int),
    ("GiveFlag", Kind::Int),
    ("GiveHours", Kind::Int),
    ("ExpirationTime", Kind::Int),
];

const SLOT_NAME: &str = "SlotName";

/// The rows of `part` of the Quest asset whose object path is `object_path`.
pub(super) fn rows(
    object_path: &str,
    properties: &Node,
    catalog: &EnumCatalog,
    part: Part,
) -> Result<Vec<Row>, ImportError> {
    check_property_names(properties, &SCALARS, &LISTS)?;
    let mut rows = Rows {
        part,
        rows: Vec::new(),
    };

    let mut scalars = Fields::with_capacity(SCALARS.len());
    for p in &SCALARS {
        scalars.push((p.name, property(properties, p, catalog)?));
    }
    if !scalars.contains(&("AssetPath", Scalar::Text(object_path.to_owned()))) {
        return Err(properties.error(format!(
            "AssetPath differs from the object path `{object_path}`"
        )));
    }
    rows.push(Part::Quest, properties, scalars);
    let asset = || ("AssetPath", Scalar::Text(object_path.to_owned()));

    let kill_tasks = list(properties, "KillTasks")?;
    if kill_tasks.len() > MAXIMUM_KILL_TASKS {
        return Err(properties.error(format!(
            "{} kill tasks; the progress record counts at most {MAXIMUM_KILL_TASKS}",
            kill_tasks.len()
        )));
    }
    tasks(
        &mut rows,
        kill_tasks,
        &KILL_TASK,
        [Part::KillTask, Part::KillTaskSlot],
        &asset,
        catalog,
    )?;
    let bring_tasks = list(properties, "BringTasks")?;
    tasks(
        &mut rows,
        bring_tasks,
        &BRING_TASK,
        [Part::BringTask, Part::BringTaskSlot],
        &asset,
        catalog,
    )?;

    for (i, reward) in list(properties, "RewardsItemList")?.iter().enumerate() {
        exact_keys(reward, &REWARD_ITEM.map(|(name, _)| name))?;
        let mut fields = vec![asset(), ("reward_number", position(i))];
        fields.extend(struct_fields(reward, &REWARD_ITEM, catalog)?);
        rows.push(Part::RewardItem, reward, fields);
    }
    for (i, requirement) in list(properties, "NeedEquipments")?.iter().enumerate() {
        exact_keys(requirement, &["EquipmentSlots", "ItemIDs"])?;
        let slots = requirement.field("EquipmentSlots")?.items()?;
        let items = requirement.field("ItemIDs")?.items()?;
        if slots.is_empty() || items.is_empty() {
            return Err(requirement.error(
                "an empty slot or item list counts as fulfilled in the client, which no row can express",
            ));
        }
        for slot in slots {
            let slot_value = value(slot, Kind::Int, catalog)?;
            for item in items {
                let fields = vec![
                    asset(),
                    ("requirement_number", position(i)),
                    ("EquipmentSlots", slot_value.clone()),
                    ("ItemIDs", value(item, Kind::Int, catalog)?),
                ];
                rows.push(Part::RequiredEquipment, item, fields);
            }
        }
    }
    for premium in list(properties, "NeedPremiums")? {
        let fields = vec![
            asset(),
            (
                "NeedPremiums",
                value(premium, Kind::Enum("EPremiumType"), catalog)?,
            ),
        ];
        rows.push(Part::RequiredPremium, premium, fields);
    }
    for zone in list(properties, "NeedZones")? {
        let fields = vec![asset(), ("NeedZones", value(zone, Kind::Int, catalog)?)];
        rows.push(Part::RequiredZone, zone, fields);
    }
    Ok(rows.rows)
}

/// Collects the rows of one part; the values of the other parts are read (and so checked) all the same.
struct Rows {
    part: Part,
    rows: Vec<Row>,
}

impl Rows {
    fn push(&mut self, part: Part, node: &Node, fields: Fields) {
        if part == self.part {
            self.rows.push(Row {
                place: node.place(),
                fields,
            });
        }
    }
}

/// The rows of a task list and of the slot names of its tasks.
fn tasks(
    rows: &mut Rows,
    tasks: &[Node],
    spec: &[(&'static str, Kind)],
    [task_part, slot_part]: [Part; 2],
    asset: &dyn Fn() -> (&'static str, Scalar),
    catalog: &EnumCatalog,
) -> Result<(), ImportError> {
    let mut keys: Vec<&str> = spec.iter().map(|(name, _)| *name).collect();
    keys.push(SLOT_NAME);
    for (i, task) in tasks.iter().enumerate() {
        exact_keys(task, &keys)?;
        let mut fields = vec![asset(), ("task_number", position(i))];
        fields.extend(struct_fields(task, spec, catalog)?);
        rows.push(task_part, task, fields);
        for (j, slot) in task.field(SLOT_NAME)?.items()?.iter().enumerate() {
            let fields = vec![
                asset(),
                ("task_number", position(i)),
                ("slot_number", position(j)),
                (SLOT_NAME, value(slot, Kind::Text, catalog)?),
            ];
            rows.push(slot_part, slot, fields);
        }
    }
    Ok(())
}
