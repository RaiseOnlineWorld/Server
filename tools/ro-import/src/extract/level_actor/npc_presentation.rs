//! The `level_actor` part of what a placed NPC shows (`map_npc_presentation.md`): its window, nation,
//! description and tutorial flag. A row only for an `NPC_C` with one that is not the class default.

use super::{Actor, Level, Part};
use crate::error::ImportError;
use crate::extract::{ExtractContext, Node};
use crate::value::Scalar;

const NPC_CLASS: &str = "NPC_C";
const NATION: &str = "Nation";
/// `Nation::ALL`, the class default.
const NO_NATION: &str = "0";

/// Every property this part does not read.
const NOT_MAPPED: &str = "NPC setting that no column of content.map_npc_presentation maps: the place and the id are content.map_replicated_actor's, the sound is the class default on every placed NPC";
const REPEATED_TEXT: &str = "the same text in the exporter's language";

pub(super) const NPC_PRESENTATION: Part = Part {
    name: "npc_presentation",
    owns: |class| class == NPC_CLASS,
    run: presentations,
};

/// The property's object, or `None` when it is null or not in the export: the exporter leaves out a
/// soft class and a text that are empty after the resolution of the class defaults.
fn object(node: Option<&Node>) -> Option<&Node> {
    node.filter(|n| !matches!(n.scalar(), Ok(Scalar::Null)))
}

/// Refuses a part of a value that no column holds, unless it is empty.
fn must_be_empty(node: &Node, key: &str) -> Result<(), ImportError> {
    let field = node.field(key)?;
    match field.scalar()? {
        Scalar::Text(text) if text.is_empty() => Ok(()),
        _ => Err(field.error(format!(
            "`{key}` is not empty: map_npc_presentation has no column for it"
        ))),
    }
}

fn presentations(ctx: &mut ExtractContext<'_>, level: &Level<'_>) -> Result<(), ImportError> {
    for export in level.actors(&NPC_PRESENTATION) {
        let mut actor = Actor::new(level, export);
        let window = match object(actor.property(export, "NpcWidget")?) {
            Some(path) => {
                must_be_empty(path, "SubPathString")?;
                path.field("AssetPathName")?.scalar()?
            }
            None => Scalar::Null,
        };
        let (key, description) = match object(actor.property(export, "NpcDescriptionMsg")?) {
            Some(text) => {
                must_be_empty(text, "Namespace")?;
                if let Some(repeated) = text.get("LocalizedString")? {
                    repeated.drop_with(REPEATED_TEXT);
                }
                (
                    text.field("Key")?.scalar()?,
                    text.field("SourceString")?.scalar()?,
                )
            }
            None => (Scalar::Null, Scalar::Null),
        };
        let nation = match actor.enum_value("NpcNation", NATION)? {
            Scalar::Number(n) if &*n == NO_NATION => Scalar::Null,
            nation => nation,
        };
        // Empty on every placed NPC: another value needs a column first.
        if let Some(value) = object(actor.property(export, "NpcDescriptionEmptyMsg")?) {
            return Err(value.error(format!(
                "{}: `NpcDescriptionEmptyMsg` is set: map_npc_presentation has no column for it",
                actor.at()
            )));
        }
        let is_tutorial = actor.scalar("isTutorialNpc")?;
        actor.finish_all(NOT_MAPPED);
        let is_default = [&window, &key, &description, &nation]
            .into_iter()
            .all(|value| *value == Scalar::Null)
            && is_tutorial == Scalar::Bool(false);
        if is_default {
            continue;
        }
        ctx.emit(
            export.node.place(),
            vec![
                ("LevelPath", Scalar::Text(level.path.clone())),
                ("ActorName", Scalar::Text(export.name.clone())),
                ("NpcWidget", window),
                ("NpcNation", nation),
                ("NpcDescriptionMsg.Key", key),
                ("NpcDescriptionMsg.SourceString", description),
                ("isTutorialNpc", is_tutorial),
            ],
        )?;
    }
    Ok(())
}
