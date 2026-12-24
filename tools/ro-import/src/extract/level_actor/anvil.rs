//! The `level_actor` part of the upgrade anvils (Phase 4 Task 26, K197; `map_anvil.md`): every placed
//! `Bp_Anvil_C` and Blueprint subclass of it, with the world location of its root component and the
//! World Partition cell it is stored in (K297: client 17.0.0 puts L_Dorion's anvil into a cell).

use super::replicated::root_transform;
use super::{Actor, Level, Part};
use crate::error::ImportError;
use crate::extract::ExtractContext;
use crate::value::Scalar;

/// The anvil classes the level export holds for build 2026-12-04: the Blueprint and its one placed
/// subclass. The export maps every subclass (`Bp_Anvil_C` in the class chain); `group_14j` compares
/// the rows with the export's chains, so a new subclass fails the test instead of being left out.
pub(super) const ANVIL_CLASSES: [&str; 2] = ["Bp_Anvil_C", "DorionAnvil_C"];

/// Every property this part does not read.
const NOT_MAPPED: &str = "anvil setting that no column of content.map_anvil maps: the effects, the decal and the selection are the client's; the server needs the place alone";

pub(super) const ANVIL: Part = Part {
    name: "anvil",
    owns: |class| ANVIL_CLASSES.contains(&class),
    run: anvils,
};

fn anvils(ctx: &mut ExtractContext<'_>, level: &Level<'_>) -> Result<(), ImportError> {
    for export in level.actors(&ANVIL) {
        let mut actor = Actor::new(level, export);
        let mut fields = vec![
            ("LevelPath", Scalar::Text(level.path.clone())),
            ("ActorName", Scalar::Text(export.name.clone())),
            (
                "Cell",
                export.cell.clone().map_or(Scalar::Null, Scalar::Text),
            ),
        ];
        // The location; the rotation of the transform is read and not stored.
        fields.extend(
            root_transform(&mut actor)?
                .into_iter()
                .filter(|(name, _)| name.starts_with("Location.")),
        );
        actor.finish_all(NOT_MAPPED);
        ctx.emit(export.node.place(), fields)?;
    }
    Ok(())
}
