//! Runes whose time has passed (Phase 4 Task 27, G-P4-25, P9-139): a timed rune (`RuinFlag` 1,
//! `Expirated`) whose `RuinExpirationTime` has come is refreshed in memory to the matching `(Expirated)`
//! record of its item's place ([`super::rune::ended_rune`]): on a weapon or a shield, whose tables hold
//! the bonus, it becomes `Reforgable` (2) and its type, value, limited slot and stamp stay; on any other
//! item, whose table holds no bonus, the socket is left empty. The sweep is the same for every place: a
//! timed rune is not a right-hand rune only (`docs/phase-9/re-r2-p9-139-expirated-runes.md` 3). The
//! character's next save writes the four flags of each such item
//! ([`crate::player::Player::changed_rune_flags`], K171); a socket left empty keeps its flag, so the save
//! keeps the old bonus, which ends again in memory at the next entry the same way.
//!
//! **Evidence.** The stamp is Unix seconds and the client labels flag 2 "Reforgeable"
//! (`docs/phase-4/re-sets-runes.md` B4, the tooltip's kismet). Every place has its `_Expirated` table and
//! an ended Arcstone's socket shows the record of that table (RE answer P9-139); what the server writes
//! into the socket is still not read. That the server writes 2 at the end of a
//! timed rune and keeps the rest of the socket where the record holds it, and empties the socket
//! elsewhere, is the user's decision (K329; first read from the tooltip only, B5). The client's item loop `0x1457BF640` tests neither the
//! flag nor the stamp, so what decides the bonus is the server's recalc, which leaves out a rune whose
//! time has passed whatever its flag ([`crate::player::stats`]).
//!
//! **Nothing is sent.** Which record the official server sends at a rune's end is not known (G-P4-25):
//! B5's "bump `SocketRepID`" names the pawn's `IRep` (its replication id, `OnRep_SocketRepID` is its
//! RepNotify), not a socket of an item. The client sees the new flag with the next record that carries
//! the item.
//!
//! A slot a pending exchange holds is left for a later sweep, as the item expiry does ([`super::expiry`]).

use ro_protocol::enums::ERuinFlagType;
use ro_util::{ItemId, ItemSerial};

use super::Inventory;
use crate::player::RuneSlot;

/// Whether `rune` is a timed rune whose time has passed at `now_unix_s` (the second its stamp names
/// counts).
pub fn has_ended(rune: &RuneSlot, now_unix_s: i64) -> bool {
    rune.flag == ERuinFlagType::Expirated
        && rune.expiration_time != 0
        && i64::from(rune.expiration_time) <= now_unix_s
}

impl Inventory {
    /// Whether an item in a slot no pending exchange holds has a rune that ended at `now_unix_s`.
    pub fn runes_ended(&self, now_unix_s: i64) -> bool {
        self.all().any(|entry| {
            !self.is_locked(entry.at) && entry.item.runes.iter().any(|r| has_ended(r, now_unix_s))
        })
    }

    /// Apply phase: every rune of [`Self::runes_ended`] becomes what `ended` makes of it for its item
    /// ([`super::rune::ended_rune`]); the serials of the items that changed.
    pub(crate) fn end_runes(
        &mut self,
        now_unix_s: i64,
        ended: impl Fn(ItemId, &RuneSlot) -> RuneSlot,
    ) -> Vec<ItemSerial> {
        let due: Vec<_> = self
            .all()
            .filter(|entry| !self.is_locked(entry.at))
            .filter(|entry| entry.item.runes.iter().any(|r| has_ended(r, now_unix_s)))
            .map(|entry| entry.at)
            .collect();
        let mut changed = Vec::with_capacity(due.len());
        for at in due {
            if let Some(held) = self.slots.get_mut(&at) {
                let item = held.instance.item;
                for rune in &mut held.instance.runes {
                    if has_ended(rune, now_unix_s) {
                        let refreshed = ended(item, &*rune);
                        *rune = refreshed;
                    }
                }
                changed.push(held.instance.serial);
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::{Container, ItemInstance, SlotRef};
    use ro_protocol::enums::{ERuinLimitedSlotType, ERuinType};
    use ro_util::ItemId;

    const NOW: i64 = 1_800_000_000;

    /// The record of a weapon's place: the rune stays, marked ended.
    fn kept(_: ItemId, rune: &RuneSlot) -> RuneSlot {
        RuneSlot {
            flag: ERuinFlagType::Reforgable,
            ..*rune
        }
    }

    fn timed(stamp: i32) -> RuneSlot {
        RuneSlot {
            is_empty: false,
            is_open: true,
            kind: ERuinType::Acbonus,
            value: 7,
            limited: ERuinLimitedSlotType::RightHand,
            flag: ERuinFlagType::Expirated,
            expiration_time: stamp,
        }
    }

    fn holding(runes: [RuneSlot; 4]) -> Inventory {
        let mut inventory = Inventory::default();
        let mut item = ItemInstance::plain(ItemSerial(5), ItemId(120_050_000), 1, 100);
        item.runes = runes;
        let at = SlotRef::new(Container::Inventory, 3).unwrap();
        inventory.place(at, item, false).unwrap();
        inventory
    }

    #[test]
    fn a_timed_rune_ends_at_its_second_and_keeps_everything_but_its_flag() {
        let stamp = i32::try_from(NOW).unwrap();
        let mut permanent = timed(0);
        permanent.flag = ERuinFlagType::None;
        let runes = [
            timed(stamp),
            timed(stamp + 1),
            permanent,
            RuneSlot::default(),
        ];
        let mut inventory = holding(runes);
        assert!(!inventory.runes_ended(NOW - 1), "one second early");
        assert!(inventory.runes_ended(NOW));
        assert_eq!(inventory.end_runes(NOW, kept), [ItemSerial(5)]);
        let after = inventory.all().next().unwrap().item.runes;
        assert_eq!(
            after[0],
            RuneSlot {
                flag: ERuinFlagType::Reforgable,
                ..runes[0]
            },
            "type, value, limited slot and stamp stay"
        );
        assert_eq!(after[1..], runes[1..], "the others are untouched");
        assert!(!inventory.runes_ended(NOW), "once only");
        assert!(inventory.end_runes(NOW, kept).is_empty());
    }

    #[test]
    fn only_a_timed_rune_with_a_stamp_ends() {
        let mut no_stamp = timed(0);
        no_stamp.flag = ERuinFlagType::Expirated;
        let mut permanent = timed(1);
        permanent.flag = ERuinFlagType::None;
        let mut reforgable = timed(1);
        reforgable.flag = ERuinFlagType::Reforgable;
        for rune in [no_stamp, permanent, reforgable] {
            assert!(!has_ended(&rune, NOW), "{rune:?}");
        }
        assert!(has_ended(&timed(1), NOW), "vacuum guard: a timed rune ends");
    }
}
