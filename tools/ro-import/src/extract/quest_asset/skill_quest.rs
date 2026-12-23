//! A `SkillQuest` asset (`USkillQuest`): unlocking a skill against gold and items.

use super::Part;
use super::read::{
    Default, Fields, Kind, Property, Row, check_property_names, exact_keys, list, position,
    property, struct_fields,
};
use crate::error::ImportError;
use crate::extract::Node;
use crate::extract::catalog_enum::EnumCatalog;
use crate::value::Scalar;

/// Class default of `QuestPlayerLvl` (constructor `USkillQuest` 0x1455A74F0).
const QUEST_PLAYER_LEVEL_DEFAULT: i64 = 80;

/// The scalar properties of `USkillQuest`, in output order (after `AssetPath`, which the extractor
/// builds from the export). Defaults: constructor 0x1455A74F0 (`quest.md` section 7, rule 5).
const SCALARS: [Property; 6] = [
    // the class default -1 is no skill, so a missing SkillId is an error
    Property {
        name: "SkillId",
        kind: Kind::Int,
        default: Default::Required,
    },
    Property {
        name: "QuestNation",
        kind: Kind::Enum("Nation"),
        default: Default::Member("Nation::ALL"),
    },
    // the constructor stores 102
    Property {
        name: "QuestClassPlayer",
        kind: Kind::Enum("EPlayerClass"),
        default: Default::Member("EPlayerClass::LunaskarRogue"),
    },
    Property {
        name: "QuestPlayerLvl",
        kind: Kind::Int,
        default: Default::Int(QUEST_PLAYER_LEVEL_DEFAULT),
    },
    Property {
        name: "GoldReward",
        kind: Kind::Int,
        default: Default::Int(0),
    },
    Property {
        name: "SecondaryGoldReward",
        kind: Kind::Int,
        default: Default::Int(0),
    },
];

/// The two ways of paying, as the client sends them in `ItemGroup` of NativeServerPlayerSkillQuest
/// (client code 0x1455CF2F0): 1 = `RewardItem` with `GoldReward`, 2 = `SecondaryRewardItem` with
/// `SecondaryGoldReward`.
const ITEM_GROUPS: [(&str, i64); 2] = [("RewardItem", 1), ("SecondaryRewardItem", 2)];

/// `SkillQuestItemsReward`.
const COST_ITEM: [(&str, Kind); 2] = [("ItemId", Kind::Int), ("Amount", Kind::Int)];

/// The rows of `part` of the SkillQuest asset whose object path is `object_path`.
pub(super) fn rows(
    object_path: &str,
    properties: &Node,
    catalog: &EnumCatalog,
    part: Part,
) -> Result<Vec<Row>, ImportError> {
    check_property_names(properties, &SCALARS, &ITEM_GROUPS.map(|(name, _)| name))?;
    let mut fields: Fields = vec![("AssetPath", Scalar::Text(object_path.to_owned()))];
    for p in &SCALARS {
        fields.push((p.name, property(properties, p, catalog)?));
    }
    let skill_id = properties.field("SkillId")?.scalar()?;

    let mut rows = Vec::new();
    if part == Part::SkillQuest {
        rows.push(Row {
            place: properties.place(),
            fields,
        });
    }
    for (list_name, group) in ITEM_GROUPS {
        for (i, item) in list(properties, list_name)?.iter().enumerate() {
            exact_keys(item, &COST_ITEM.map(|(name, _)| name))?;
            let mut fields = vec![
                ("SkillId", skill_id.clone()),
                ("item_group", Scalar::integer(group)),
                ("item_number", position(i)),
            ];
            fields.extend(struct_fields(item, &COST_ITEM, catalog)?);
            if part == Part::SkillQuestCostItem {
                rows.push(Row {
                    place: item.place(),
                    fields,
                });
            }
        }
    }
    Ok(rows)
}
