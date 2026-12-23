//! Extractor `worldmap_maps` (group 14f): the world maps of `data/worldmap/worldmap-maps.json`, one
//! JSON document keyed by map id (`docs/data/tables/map.md`).
//!
//! One row per map in document order: `MapId` (the document key), the scalar keys unchanged, and the
//! world bounds flattened to `worldBoundsMin.X` ... `worldBoundsMax.Z`. `poiCounts` is dropped: it is
//! counted from the POI rows of the same export (`content.map_poi`).

use super::{ExtractContext, Extractor};
use crate::error::ImportError;
use crate::value::Scalar;

/// The registered extractor.
pub(super) const EXTRACTOR: Extractor = Extractor {
    name: "worldmap_maps",
    params: &[],
    run,
};

const INPUT: &str = "data/worldmap/worldmap-maps.json";

/// Scalar keys of a map, output unchanged.
const SCALARS: [&str; 8] = [
    "asset",
    "displayName",
    "mapPackage",
    "northRotation",
    "tilePixelSize",
    "tileWorldSize",
    "tilesX",
    "tilesY",
];
const BOUNDS: [&str; 2] = ["worldBoundsMin", "worldBoundsMax"];
const AXES: [&str; 3] = ["X", "Y", "Z"];

fn run(ctx: &mut ExtractContext<'_>) -> Result<(), ImportError> {
    ctx.drop_path(
        "*.poiCounts",
        "POI count per layer: counted from content.map_poi (the same export), not Rise data of its own",
    );
    let document = ctx.document(INPUT)?;
    for (map_id, map) in document.entries()? {
        let mut names = Vec::new();
        for bound in BOUNDS {
            let node = map.field(bound)?;
            for axis in AXES {
                names.push((format!("{bound}.{axis}"), node.field(axis)?.scalar()?));
            }
        }
        let mut fields = vec![("MapId", Scalar::Text(map_id.clone()))];
        for key in SCALARS {
            fields.push((key, map.field(key)?.scalar()?));
        }
        fields.extend(names.iter().map(|(n, v)| (n.as_str(), v.clone())));
        ctx.emit(map.place(), fields)?;
    }
    Ok(())
}
