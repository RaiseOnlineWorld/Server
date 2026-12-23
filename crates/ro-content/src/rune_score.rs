//! The gear score a rune adds (`content.item_rune_gear_score`, Rise `ITEM_RUNEGEARSCORE`), as the
//! client's `0x14574E8F0` looks it up (Phase 4 Task 12): by the quality of the item that holds the
//! rune, then by the rune's type, then by the wearer's class.

use std::collections::BTreeMap;

use ro_protocol::enums::ERuinType;

/// The qualities (`EItemClassQuality` 37, 40) whose runes the client keeps in the array of quality 34
/// (its loader and the jump table of `0x14574E8F0`).
const SHARED_WITH_UNIQUE: [i32; 2] = [37, 40];
/// The quality whose array [`SHARED_WITH_UNIQUE`] reads.
const SHARED_QUALITY: i32 = 34;

/// One `content.item_rune_gear_score` row.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RuneScore {
    /// `rune_type`.
    pub rune: ERuinType,
    /// `item_class` (`EItemClassQuality`): the quality of the item that holds the rune.
    pub quality: i32,
    /// The score per point of rune value for a warrior, a rogue, a mage and a priest.
    pub multipliers: [f32; 4],
}

/// The rune scores by quality and rune type.
#[derive(Debug, Clone, Default)]
pub struct RuneScoreTable {
    rows: BTreeMap<(i32, u8), [f32; 4]>,
}

impl RuneScoreTable {
    /// The table of `rows`.
    pub fn new(rows: impl IntoIterator<Item = RuneScore>) -> Self {
        Self {
            rows: rows
                .into_iter()
                .map(|r| ((array_of(r.quality), u8::from(r.rune)), r.multipliers))
                .collect(),
        }
    }

    /// The score per point of `rune` in an item of `quality` for the class `base_class` (0 warrior,
    /// 1 rogue, 2 mage, 3 priest); `None` where the client adds nothing (no row, no such class).
    pub fn multiplier(&self, rune: ERuinType, quality: i32, base_class: usize) -> Option<f32> {
        self.rows
            .get(&(array_of(quality), u8::from(rune)))?
            .get(base_class)
            .copied()
    }

    /// Number of rows.
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// `true` if no row is loaded.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

/// The quality whose array holds the runes of an item of `quality`.
fn array_of(quality: i32) -> i32 {
    if SHARED_WITH_UNIQUE.contains(&quality) {
        SHARED_QUALITY
    } else {
        quality
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_score_is_looked_up_by_quality_type_and_class() {
        let table = RuneScoreTable::new([
            RuneScore {
                rune: ERuinType::Strstat,
                quality: 5,
                multipliers: [1.5, 0.5, 0.0, 2.0],
            },
            RuneScore {
                rune: ERuinType::Strstat,
                quality: 34,
                multipliers: [3.0, 0.0, 0.0, 0.0],
            },
        ]);
        assert_eq!(table.len(), 2);
        assert_eq!(table.multiplier(ERuinType::Strstat, 5, 0), Some(1.5));
        assert_eq!(table.multiplier(ERuinType::Strstat, 5, 3), Some(2.0));
        assert_eq!(table.multiplier(ERuinType::Strstat, 5, 4), None);
        assert_eq!(table.multiplier(ERuinType::Dexstat, 5, 0), None);
        assert_eq!(table.multiplier(ERuinType::Strstat, 3, 0), None);
        for quality in [34, 37, 40] {
            assert_eq!(table.multiplier(ERuinType::Strstat, quality, 0), Some(3.0));
        }
    }
}
