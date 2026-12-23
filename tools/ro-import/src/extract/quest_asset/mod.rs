//! Extractor `quest_asset` (group 14d, `docs/data/tables/quest.md` section 7): the Quest and SkillQuest
//! assets of `data/quests/pak_quest_assets.jsonl`, one output shape per `part`.
//!
//! Every quest asset is read completely in every part, so a value the extractor cannot handle fails
//! the import of every quest table alike. The file holds one record per pak path (the `uexport`
//! export, ruling P66); a path that occurs twice is an error, and assets are emitted in the byte order
//! of their paths.

mod quest;
mod read;
mod skill_quest;

use std::collections::{BTreeMap, BTreeSet};

use read::{Row, exact_keys, string};

use super::catalog_enum::EnumCatalog;
use super::{ExtractContext, Extractor, Node, ParamSpec};
use crate::error::ImportError;
use crate::value::Scalar;

/// The registered extractor.
pub(crate) const EXTRACTOR: Extractor = Extractor {
    name: "quest_asset",
    params: &[ParamSpec {
        name: "part",
        required: true,
    }],
    run,
};

const DROPPED_EXPORT: &str = "export of another type than Quest or SkillQuest: UI widgets, textures and \
                              functions matched by the export filter; the DataTables among them are \
                              read from pak_mmo_datatables.jsonl (group 14g)";
const LOADER_INFORMATION: &str = "loader information, the same for every asset";

/// The output shapes (`quest.md` section 7, table "Output").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    Quest,
    KillTask,
    KillTaskSlot,
    BringTask,
    BringTaskSlot,
    RewardItem,
    RequiredEquipment,
    RequiredPremium,
    RequiredZone,
    SkillQuest,
    SkillQuestCostItem,
}

impl Part {
    const ALL: [(Self, &'static str); 11] = [
        (Self::Quest, "quest"),
        (Self::KillTask, "kill_task"),
        (Self::KillTaskSlot, "kill_task_slot"),
        (Self::BringTask, "bring_task"),
        (Self::BringTaskSlot, "bring_task_slot"),
        (Self::RewardItem, "reward_item"),
        (Self::RequiredEquipment, "required_equipment"),
        (Self::RequiredPremium, "required_premium"),
        (Self::RequiredZone, "required_zone"),
        (Self::SkillQuest, "skill_quest"),
        (Self::SkillQuestCostItem, "skill_quest_cost_item"),
    ];

    fn parse(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, n)| *n == name).map(|(p, _)| *p)
    }
}

fn run(ctx: &mut ExtractContext<'_>) -> Result<(), ImportError> {
    let name = ctx.text_param("part")?;
    let part = Part::parse(&name).ok_or_else(|| {
        let known: Vec<&str> = Part::ALL.iter().map(|(_, n)| *n).collect();
        ctx.fail(format!(
            "unknown part `{name}`; known parts: {}",
            known.join(", ")
        ))
    })?;
    let catalog = EnumCatalog::get().map_err(|e| ctx.fail(e))?;
    let files = ctx.files();
    let [file] = files.as_slice() else {
        return Err(ctx.fail(format!(
            "needs exactly one input file (pak_quest_assets.jsonl), got {}",
            files.len()
        )));
    };

    let mut seen = BTreeSet::new();
    let mut assets: BTreeMap<String, Vec<Row>> = BTreeMap::new();
    ctx.for_each_line(file, &mut |_, record| {
        let path_node = record.field("path")?;
        let path = string(path_node)?;
        if !seen.insert(path.clone()) {
            return Err(path_node.error(format!(
                "the pak path `{path}` occurs twice; the file must hold one record per path"
            )));
        }
        if let Some(rows) = record_rows(record, catalog, part)? {
            assets.insert(path, rows);
        }
        Ok(())
    })?;
    for row in assets.into_values().flatten() {
        ctx.emit(row.place, row.fields)?;
    }
    Ok(())
}

/// The rows of a record of a quest package; `None` for any other package, whose exports are dropped.
fn record_rows(
    record: &Node,
    catalog: &EnumCatalog,
    part: Part,
) -> Result<Option<Vec<Row>>, ImportError> {
    let exports = record.field("exports")?.items()?;
    let mut quests = 0;
    for export in exports {
        if is_quest_type(&export.field("Type")?.scalar()?) {
            quests += 1;
        }
    }
    if quests == 0 {
        for export in exports {
            export.drop_with(DROPPED_EXPORT);
        }
        return Ok(None);
    }
    let [export] = exports else {
        return Err(record.error(format!(
            "a quest package has {} exports; exactly one is expected",
            exports.len()
        )));
    };
    exact_keys(
        export,
        &["Type", "Name", "Flags", "Class", "Package", "Properties"],
    )?;
    export.field("Flags")?.drop_with(LOADER_INFORMATION);
    export.field("Class")?.drop_with(LOADER_INFORMATION);
    let object_path = format!(
        "{}.{}",
        string(export.field("Package")?)?,
        string(export.field("Name")?)?
    );
    let properties = export.field("Properties")?;
    let rows = match string(export.field("Type")?)?.as_str() {
        "Quest" => quest::rows(&object_path, properties, catalog, part)?,
        _ => skill_quest::rows(&object_path, properties, catalog, part)?,
    };
    Ok(Some(rows))
}

fn is_quest_type(value: &Scalar) -> bool {
    matches!(value, Scalar::Text(t) if t == "Quest" || t == "SkillQuest")
}
