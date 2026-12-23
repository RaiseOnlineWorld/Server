//! The class network checksum of a class, from the archetype exports of the channel map and the
//! static actor table.

use std::collections::BTreeMap;

use super::{STATIC, StaticClasses, convert};
use crate::legacy::LegacyError;
use crate::legacy::channels::{CHANNEL_MAP, ChannelMap};

/// The class network checksum from the archetype exports and the static actor table; both must
/// agree.
pub(super) fn checksum(
    class: &str,
    statics: &StaticClasses,
    map: Option<&ChannelMap>,
) -> Result<Option<(u32, String)>, LegacyError> {
    let mut found: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    if let Some(sums) = map.and_then(|m| m.archetype_checksums.get(class)) {
        for s in sums {
            found
                .entry(*s)
                .or_default()
                .push(format!("{CHANNEL_MAP}, export of Default__{class}"));
        }
    }
    for (text, entry) in &statics.by_checksum {
        if entry.class_name == class && entry.kind == "actor" {
            let value = text
                .parse::<u32>()
                .map_err(|_| convert(STATIC, &format!("checksum {text} is not a 32-bit number")))?;
            found
                .entry(value)
                .or_default()
                .push(format!("{STATIC}, exports of level actors of the class"));
        }
    }
    match found.len() {
        0 => Ok(None),
        1 => Ok(found
            .into_iter()
            .next()
            .map(|(value, from)| (value, from.join(" and ")))),
        _ => Err(convert(
            class,
            "the sources give different class network checksums",
        )),
    }
}
