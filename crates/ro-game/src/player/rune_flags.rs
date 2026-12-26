//! The rune flags a player's runes change in memory and its saves write (Phase 4 Task 27,
//! [`crate::item::rune_expiry`]; K171: memory first, written with the save).

use ro_db::ItemRuneFlags;

use super::Player;

impl Player {
    /// Whether an item the player holds has a timed rune that ended at `now_unix_s` (compute phase).
    pub fn runes_ended(&self, now_unix_s: i64) -> bool {
        self.inventory.runes_ended(now_unix_s)
    }

    /// Apply phase: the timed runes that ended at `now_unix_s` are refreshed to the record of their
    /// item's place in `content` ([`crate::item::rune_expiry`], [`crate::item::rune::ended_rune`]); the
    /// items are noted for the saves. Returns how many items changed.
    pub fn end_runes(&mut self, now_unix_s: i64, content: &ro_content::Content) -> usize {
        let changed = self.inventory.end_runes(now_unix_s, |item, rune| {
            crate::item::rune::ended_rune(content, item, rune)
        });
        let count = changed.len();
        self.rune_flags_changed.extend(changed);
        count
    }

    /// The rune flags of the items whose flags changed in memory since the entry and that the character
    /// still holds (not in its account's bank: no save reaches the bank, and the bank's item ends again
    /// in memory at the next entry), for a save. Writing the same flags again is harmless, so the set is
    /// never emptied while the player stays: a save that was coalesced or dropped loses nothing.
    pub fn changed_rune_flags(&self) -> Vec<ItemRuneFlags> {
        self.inventory
            .all()
            .filter(|entry| !entry.at.container().is_account())
            .filter(|entry| self.rune_flags_changed.contains(&entry.item.serial))
            .map(|entry| ItemRuneFlags {
                serial: entry.item.serial.0,
                flags: entry.item.runes.map(|rune| i16::from(u8::from(rune.flag))),
            })
            .collect()
    }
}
