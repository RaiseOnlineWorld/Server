//! The right-click of an item that is not worn (K287 (1), play test 2026-12-23): the 17.0.0 client
//! sends it as an equip, c2s 0x29 ([`crate::equipment::rules::NOT_WORN_SLOT_CODES`]). Apply routes it
//! by the item to the use the item has, and records no violation:
//!
//! | Item | Use |
//! |---|---|
//! | a skill book ([`super::skill_quest::SKILL_BOOKS`]) | the skill quest's refusal line until Phase 5 Task 16 |
//! | a chest (`content.chests` has its lots) | the opening of `Server_ExchangeItemRun` without an NPC ([`crate::loot::chest`]) |
//! | an item whose own magic uses it up (a scroll, a potion: [`crate::buff::saved::item_buff`]) | the bag use, the cast of that magic naming the stack ([`crate::item::consume::use_item`]); the cast's gates (cooldown, a buff that runs) refuse a second one |
//! | anything else (a material, a coupon) | nothing, logged at `info` |
//!
//! A pet, a mount, an emote and a bag keep their own requests (`ServerPlayerAnimalExchange`,
//! `ServerBagProcess`, …); a right-click of one of them over c2s 0x29 changes nothing.

use std::sync::Arc;

use ro_protocol::ue::ObjectRef;
use ro_util::ItemId;

use super::Instance;
use super::skill_quest::{NOT_OPEN_TEXT, SKILL_BOOKS};
use crate::effect::Effect;
use crate::item::SlotRef;
use crate::unit::PlayerId;

/// An NPC reference that names no NPC: the chest is opened from the bag (`Server_ExchangeItemRun`'s
/// `pTargetNpc` 0).
const NO_NPC: u64 = 0;

impl Instance {
    /// Apply of [`Effect::BagUse`] (module documentation).
    pub(super) fn bag_use(&mut self, id: PlayerId, at: SlotRef, item: ItemId) {
        let content = Arc::clone(&self.session.content);
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let character = placed.player.character;
        if placed
            .player
            .inventory
            .get(at)
            .is_none_or(|held| held.item != item)
        {
            return;
        }
        if SKILL_BOOKS.contains(&item) {
            self.service_line(id, NOT_OPEN_TEXT, false);
            return;
        }
        if content.chests.lots(item).is_some() {
            let Ok(slot) = u8::try_from(at.index()) else {
                return;
            };
            self.open_chest(id, &ObjectRef::new(NO_NPC), item.0, slot, false);
            return;
        }
        let own_magic = content
            .magic
            .using_item(item)
            .find(|def| crate::buff::saved::item_buff(&def.base));
        let Some(def) = own_magic else {
            tracing::info!(
                character_id = character.0,
                item_id = item.0,
                "right-click of an item without a use over c2s 0x29: nothing"
            );
            return;
        };
        let Ok(now) = jiff::Timestamp::from_millisecond(self.clock.unix_millis()) else {
            return;
        };
        let used = crate::item::use_item(&placed.player, id, at, &def.base, &content.items, now);
        match used {
            Ok(effects) => {
                for effect in effects {
                    self.apply_effect(effect);
                }
            }
            Err(error) => {
                tracing::debug!(
                    character_id = character.0,
                    item_id = item.0,
                    %error,
                    "bag use over c2s 0x29 refused"
                );
                self.apply_effect(Effect::SendItemRpc {
                    player: id,
                    call: error.reply(),
                });
            }
        }
    }
}
