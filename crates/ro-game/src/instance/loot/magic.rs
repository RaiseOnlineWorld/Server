//! `TyLooatMagic(TargetBox)` (plan Phase 4 Task 31; `docs/phase-4/re-mount-pet.md` §17): the client
//! of a player who wears the Magical Looter sends it once per box that appears within its reach (the
//! `DropBox_C` Blueprint's `Is Magic Hand` / `MagicOpen` latch; the two live calls of 2026-12-21 were
//! 29 s apart, one per kill), and the server picks up the whole box: every entry of the player's list
//! that can be taken now, each through the pick-up of `LootItem` ([`Instance::pick_up_entry`]). So
//! the claims, the Exchanges and their answers are a manual pick-up's (`ClientReceiveLoot` or
//! `ChangeGoldClinetSend`, then `DropItemSucces(slot)`; the client sets `CurrentOpenLootBox` to the
//! box it names, live read): no entry is taken twice, whether a second magic loot or a manual
//! pick-up asks for it at once, and a refused entry (no room, the gold cap) stays in the box.
//!
//! A refusal (no looter worn, the box unknown or gone, past the magic range, no right to the box) is
//! answered with nothing, as a manual pick-up's (G-P3-35). What the official server answers a magic
//! loot with was not observed (our server left the two live calls unserved): the pick-up's answers
//! are `guessed` (`docs/phase-3/guessed-values.md`). The box stays until its life ends, as after
//! manual pick-ups (no removal record was observed).
//!
//! **The player's auto-loot filter** decides per entry ([`crate::loot::filter`]): the server body asks
//! `CheckLootOptions` for each item of the box and takes only what it lets through (cooked
//! `MMOPlayerCharacter`, ubergraph 0xA17 to 0xC4D).

use jiff::Timestamp;
use ro_protocol::ue::ObjectRef;

use super::super::Instance;
use crate::loot::container::EntryState;
use crate::loot::filter::takes;
use crate::loot::magic::{wears_magic_looter, within_magic_range};
use crate::loot::pickup::LootRefusal;
use crate::loot::{LootBoxId, eligible};
use crate::npc::NpcLife;
use crate::unit::PlayerId;

impl Instance {
    /// `TyLooatMagic(TargetBox)` of the player `id`: see the module documentation.
    pub(super) fn magic_loot(
        &mut self,
        id: PlayerId,
        target: &ObjectRef,
    ) -> Result<(), LootRefusal> {
        let now = self.tick_at;
        let placed = self.players.get(id).ok_or(LootRefusal::Dead)?;
        let player = &placed.player;
        if player.is_dead() {
            return Err(LootRefusal::Dead);
        }
        if !wears_magic_looter(player, &self.session.content.items) {
            return Err(LootRefusal::NoMagicLooter);
        }
        let box_id = self.box_named(target).ok_or(LootRefusal::UnknownBox)?;
        let bx = self
            .loot
            .boxes
            .get(&box_id)
            .ok_or(LootRefusal::UnknownBox)?;
        if bx.is_magic_opened {
            return Err(LootRefusal::MagicOpened);
        }
        let body = self
            .npc(bx.monster)
            .filter(|npc| matches!(npc.life, NpcLife::Corpse { .. }))
            .map(|npc| npc.unit.position);
        if !within_magic_range(player, bx.position, body) {
            return Err(LootRefusal::BeyondMagicRange);
        }
        if !eligible(bx, id, now) {
            return Err(LootRefusal::NotEligible);
        }
        if let Some(bx) = self.loot.boxes.get_mut(&box_id) {
            bx.is_magic_opened = true;
        }
        self.pick_up_box(id, box_id, "magic loot")
    }

    /// The player `id` picks up every entry of its list in `box_id` that can be taken now and that its
    /// auto-loot filter lets through (the magic loot, and the pet: `instance::pets`), each through the
    /// pick-up of `LootItem`; a refused entry stays in the box. The caller checked the reach; `by` names
    /// it in the log.
    ///
    /// # Errors
    /// [`LootRefusal`] when the player, the box or its right to it is gone; nothing is taken then.
    pub(in crate::instance) fn pick_up_box(
        &mut self,
        id: PlayerId,
        box_id: LootBoxId,
        by: &'static str,
    ) -> Result<(), LootRefusal> {
        let now = self.tick_at;
        let at = Timestamp::from_millisecond(self.clock.unix_millis())
            .map_err(|_| LootRefusal::NoOpenBox)?;
        let player = &self.players.get(id).ok_or(LootRefusal::Dead)?.player;
        if player.is_dead() {
            return Err(LootRefusal::Dead);
        }
        let bx = self
            .loot
            .boxes
            .get(&box_id)
            .ok_or(LootRefusal::UnknownBox)?;
        if !eligible(bx, id, now) {
            return Err(LootRefusal::NotEligible);
        }
        let character = player.character.0;
        let slots: Vec<usize> = bx
            .entries_for(id)
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.state == EntryState::Available)
            .filter(|(_, entry)| takes(player, entry.drop.item, &self.session.content))
            .map(|(slot, _)| slot)
            .collect();
        tracing::debug!(
            character_id = character,
            box_id = box_id.0,
            entries = slots.len(),
            by,
            "whole box picked up"
        );
        for slot in slots {
            if let Err(refusal) = self.pick_up_entry(id, box_id, slot, at, now) {
                tracing::debug!(
                    character_id = character,
                    slot,
                    %refusal,
                    code = ?refusal.code(),
                    by,
                    "whole box: entry refused"
                );
            }
        }
        Ok(())
    }
}
