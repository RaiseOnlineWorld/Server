//! The loot box (plan Phase 3 Task 30; D-2, `fpl` §5.5; study S30): what a monster's death leaves
//! for its loot list, in instance memory only (a crash loses it, guessed as in KO), shown as a
//! `DropBox_C` dynamic actor (pre-flight M5, [`crate::zone::dynamic_actors`]).
//!
//! **Lean contents.** The box holds the drop list the generator rolled ([`super::DropEntry`]): the
//! item and its serial are created at the pick-up's commit, after the free-slot check (D-1 Exchange,
//! D-2). An entry keeps its index for the box's life (the client names it by its index,
//! `LootItem(slot)`): a taken entry stays in the list as taken (official session 2026-12-12: a box
//! opened again after its gold was taken still shows its entry, `official-session-mining.md` §12).
//!
//! **Rights and life** (the `DropBox_C` Blueprint is not in the executable, `fpl` §5.5, O6; K140
//! U-2, K146): the loot list (the owner; its party at the death is Phase 6) may take from a shared
//! box at once, anyone else once `LootOwnershipMs` has passed since the box appeared (guessed); a
//! per-player box gives each listed player its own entries only. The box lives the monster
//! template's `box_life` where it is set (seconds, registered), else `LootBoxLifeMs` (observed 30 s),
//! and its life restarts once, at the owner's first open of a box with content (observed, K146).
//! [`eligible`] is the one eligibility function, so that Phase 6 can replace it with the party rule.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use glam::Vec3;
use ro_net_ue::NetGuid;
use ro_util::NpcId;

use super::DropEntry;
use crate::npc::NpcKey;
use crate::unit::PlayerId;

/// Identity of a loot box inside its instance; never on the network.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LootBoxId(pub u64);

/// Where an entry of a box is in its pick-up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryState {
    /// It can be taken.
    Available,
    /// A pick-up's Exchange is pending for `player` (the entry is locked: nobody else takes it).
    Claimed {
        /// The player whose Exchange holds it.
        player: PlayerId,
    },
    /// It was taken (or its Exchange ended with an unknown outcome: it is never offered again).
    Taken,
}

/// One entry of a box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LootEntry {
    /// What it holds.
    pub drop: DropEntry,
    /// Its pick-up state.
    pub state: EntryState,
}

impl LootEntry {
    /// An entry that can be taken.
    pub fn available(drop: DropEntry) -> Self {
        Self {
            drop,
            state: EntryState::Available,
        }
    }
}

/// How a box was filled (`fpl` §5.1, `npc_stat.item`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoxContents {
    /// Box mode `Shared` (0): one roll for the owner, taken by the loot list.
    Shared(Vec<LootEntry>),
    /// Box mode `PerPlayer` (above 0): one roll per player around the corpse, each player's own
    /// (`PlayerSpecialItem`).
    PerPlayer(BTreeMap<PlayerId, Vec<LootEntry>>),
}

/// A loot box in instance memory.
#[derive(Debug, Clone, PartialEq)]
pub struct LootBox {
    /// Its identity.
    pub id: LootBoxId,
    /// Where it stands.
    pub position: Vec3,
    /// Where the monster died: the party's gold is shared by the members within 50 m of it (Phase 6
    /// Task 6, [`crate::party::share`]).
    pub victim_at: Vec3,
    /// The monster whose death left it.
    pub monster: NpcKey,
    /// The monster's actor NetGUID (`Instigator` on the wire).
    pub instigator: NetGuid,
    /// What the monster was.
    pub template: NpcId,
    /// The loot owner (`pBoxPlayer`, D-4).
    pub owner: Option<PlayerId>,
    /// The owner's character name (`OwnerID` on the wire).
    pub owner_name: String,
    /// The owner's party at the death, -1 without one (`OwnerParty`).
    pub owner_party: i32,
    /// `LootPlayerList`: who may take from a shared box at once: the owner, or the members of its party
    /// that played in the instance at the death (`fpl` §5.5).
    pub loot_list: Vec<PlayerId>,
    /// Its contents.
    pub contents: BoxContents,
    /// When it appeared.
    pub created_at: Instant,
    /// When the owner's exclusive right ends.
    pub owner_until: Instant,
    /// When it disappears.
    pub expires_at: Instant,
    /// Its life (restarted once at the owner's first open of a box with content).
    pub life: Duration,
    /// Whether the life was restarted.
    pub restarted: bool,
    /// Whether a magic loot was served from it (`MagicOpen`, [`crate::loot::magic`]).
    pub is_magic_opened: bool,
    /// `BoxType` (the box mode the death hands to the box; never sent by the official server).
    pub box_type: u8,
    /// Its actor's NetGUID (the entity's own; [`NetGuid::NULL`] when the box is not replicated).
    pub net_guid: NetGuid,
}

/// The pick-up an Exchange holds: the box, the slot of the player's list and the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LootClaim {
    /// The box.
    pub box_id: LootBoxId,
    /// The slot (`LootItem`'s index).
    pub slot: usize,
    /// The looter.
    pub player: PlayerId,
}

/// `now + by`, or `fallback` when no `Instant` holds it (logged; never a panic in the apply phase).
pub fn deadline(now: Instant, by: Duration, fallback: Instant) -> Instant {
    now.checked_add(by).unwrap_or_else(|| {
        tracing::error!(
            ?by,
            "a loot deadline no Instant holds: the fallback is used"
        );
        fallback
    })
}

/// Why a box refused a take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TakeRefusal {
    /// The player may not loot this box (yet).
    #[error("the player may not loot the box")]
    NotEligible,
    /// The slot names no entry of the player's list.
    #[error("no entry at the slot")]
    NoSuchSlot,
    /// The entry was taken or another pick-up holds it.
    #[error("the entry is taken or held by another pick-up")]
    Taken,
}

impl LootBox {
    /// The entries `player` sees: the shared list, or its own list of a per-player box (empty for
    /// another player).
    pub fn entries_for(&self, player: PlayerId) -> &[LootEntry] {
        match &self.contents {
            BoxContents::Shared(entries) => entries,
            BoxContents::PerPlayer(lists) => lists.get(&player).map_or(&[], Vec::as_slice),
        }
    }

    fn entries_mut(&mut self, player: PlayerId) -> Option<&mut Vec<LootEntry>> {
        match &mut self.contents {
            BoxContents::Shared(entries) => Some(entries),
            BoxContents::PerPlayer(lists) => lists.get_mut(&player),
        }
    }

    /// Whether `player` still has an entry to take.
    pub fn has_content_for(&self, player: PlayerId) -> bool {
        self.entries_for(player)
            .iter()
            .any(|e| e.state == EntryState::Available)
    }

    /// Whether the box's life has ended at `now`.
    pub fn is_expired(&self, now: Instant) -> bool {
        now >= self.expires_at
    }

    /// `player` opened the box at `now` (an accepted `TryToLootBox`): the owner's first open of a
    /// box with content restarts the box's life (observed, K146).
    pub fn opened(&mut self, player: PlayerId, now: Instant) {
        if !self.restarted && self.owner == Some(player) && self.has_content_for(player) {
            self.expires_at = deadline(now, self.life, self.expires_at);
            self.restarted = true;
        }
    }

    /// Claims the entry `slot` of `player`'s list for a pick-up at `now`: the entry is held until
    /// the Exchange settles ([`Self::settle`]).
    ///
    /// # Errors
    /// [`TakeRefusal`].
    pub fn claim(
        &mut self,
        player: PlayerId,
        slot: usize,
        now: Instant,
    ) -> Result<DropEntry, TakeRefusal> {
        if !eligible(self, player, now) {
            return Err(TakeRefusal::NotEligible);
        }
        let entry = self
            .entries_mut(player)
            .and_then(|entries| entries.get_mut(slot))
            .ok_or(TakeRefusal::NoSuchSlot)?;
        if entry.state != EntryState::Available {
            return Err(TakeRefusal::Taken);
        }
        entry.state = EntryState::Claimed { player };
        Ok(entry.drop)
    }

    /// The pick-up of `slot` by `player` settled: `taken` (committed, or an unknown outcome) marks
    /// the entry taken for good; otherwise it is offered again. An entry another player holds is
    /// left alone.
    pub fn settle(&mut self, player: PlayerId, slot: usize, taken: bool) {
        if let Some(entry) = self
            .entries_mut(player)
            .and_then(|entries| entries.get_mut(slot))
            && entry.state == (EntryState::Claimed { player })
        {
            entry.state = if taken {
                EntryState::Taken
            } else {
                EntryState::Available
            };
        }
    }
}

/// Whether `player` may take from `bx` at `now` (the one eligibility function; the owner's
/// party is in the list): a listed player of a shared box at once and anyone after the owner's window; a player
/// with its own list of a per-player box.
pub fn eligible(bx: &LootBox, player: PlayerId, now: Instant) -> bool {
    match &bx.contents {
        BoxContents::Shared(_) => bx.loot_list.contains(&player) || now >= bx.owner_until,
        BoxContents::PerPlayer(lists) => lists.contains_key(&player),
    }
}
