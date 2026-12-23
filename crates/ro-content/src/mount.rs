//! Mount speeds (`content.mount`, `docs/data/tables/mount.md`): the speed the pawn moves at while
//! riding a mount item. The client writes it into the movement component's `MaxWalkSpeed`, so it
//! replaces the run base (docs/phase-1/character-values.md §5b, verified); its unit, cm/s, is
//! guessed (K98 O-4, docs/phase-1/guessed-values.md).

use std::collections::BTreeMap;

use ro_util::ItemId;

/// One `content.mount` row.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mount {
    /// `item_id` (Rise `ItemNum`): the mount item.
    pub item_id: ItemId,
    /// `speed` (Rise `Speed`): movement speed while riding, in cm/s (unit guessed, K98 O-4).
    /// Finite and above zero (checked at load).
    pub speed_cm_per_s: f32,
}

/// The mount speeds by mount item.
#[derive(Debug, Clone, Default)]
pub struct MountTable {
    speeds: BTreeMap<ItemId, f32>,
}

impl MountTable {
    pub(crate) fn new(rows: Vec<Mount>) -> Self {
        Self {
            speeds: rows
                .into_iter()
                .map(|m| (m.item_id, m.speed_cm_per_s))
                .collect(),
        }
    }

    /// The speed in cm/s of mount item `item_id`, if it is a mount.
    pub fn speed(&self, item_id: ItemId) -> Option<f32> {
        self.speeds.get(&item_id).copied()
    }

    /// Number of mount rows.
    pub fn len(&self) -> usize {
        self.speeds.len()
    }

    /// `true` if no mount is loaded.
    pub fn is_empty(&self) -> bool {
        self.speeds.is_empty()
    }
}

/// Whether a stored mount speed can be a movement speed: finite and above zero.
pub(crate) fn valid_speed(speed: f32) -> bool {
    speed.is_finite() && speed > 0.0
}
