//! Extractor `worldmap_pois` (group 14f): the points of interest of the world maps
//! (`data/worldmap/worldmap-pois.jsonl`, `docs/data/tables/map_poi.md`).
//!
//! One row per line in file order. The 11 keys are passed on unchanged, except `layer`: the exporter
//! writes the `EWorldMapPoiLayer` member name without the enum prefix (`Mob`), which becomes the value
//! of the catalog enum.

use std::collections::BTreeSet;

use super::catalog_enum::EnumCatalog;
use super::{ExtractContext, Extractor};
use crate::error::ImportError;
use crate::value::Scalar;

/// The registered extractor.
pub(super) const EXTRACTOR: Extractor = Extractor {
    name: "worldmap_pois",
    params: &[],
    run,
};

const INPUT: &str = "data/worldmap/worldmap-pois.jsonl";
const LAYER_ENUM: &str = "EWorldMapPoiLayer";
const LAYER: &str = "layer";

/// The keys of every line (`docs/tools/ro-uexport.md` section 4b).
const KEYS: [&str; 11] = [
    "identifier",
    "label",
    "layer",
    "map",
    "mapPackage",
    "sourceCount",
    "sourceId",
    "subtype",
    "x",
    "y",
    "z",
];

fn run(ctx: &mut ExtractContext<'_>) -> Result<(), ImportError> {
    ctx.for_each_line(INPUT, &mut |ctx, line| {
        let found: BTreeSet<&str> = line.entries()?.iter().map(|(k, _)| k.as_str()).collect();
        if found != KEYS.into_iter().collect() {
            return Err(line.error(format!(
                "the keys {found:?} differ from the 11 keys of a POI line"
            )));
        }
        let mut fields = Vec::with_capacity(KEYS.len());
        for key in KEYS {
            let node = line.field(key)?;
            let value = if key == LAYER {
                let Scalar::Text(name) = node.scalar()? else {
                    return Err(node.error("the layer is not a string"));
                };
                let catalog = EnumCatalog::get().map_err(|e| node.error(e))?;
                catalog
                    .value(LAYER_ENUM, &format!("{LAYER_ENUM}::{name}"))
                    .map(Scalar::integer)
                    .map_err(|e| node.error(e))?
            } else {
                node.scalar()?
            };
            fields.push((key, value));
        }
        ctx.emit(line.place(), fields)
    })
}
