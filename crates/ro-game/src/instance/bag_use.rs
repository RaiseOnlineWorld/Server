//! The right-click of an item that is not worn (K287 (1), play test 2026-12-23): the 17.0.0 client
//! sends it as an equip, c2s 0x29 ([`crate::equipment::rules::NOT_WORN_SLOT_CODES`]). Apply routes it
//! by the item to the use the item has, and records no violation:
//!
//! | Item | Use |
//! |---|---|
//! | a skill book ([`SKILL_BOOKS`]) | nothing: a skill is opened from the skill window, whose request is `NativeServerPlayerSkillQuest` (Phase 5 Task 16, `skill_quest.rs`), as on the official server (K293 (2)) |
//! | the Skill Recovery Scroll ([`SKILL_RECOVERY_SCROLL`]) | nothing: the skill transfer after a change of nation spends it (`Server_CharacterSkillTransferRequest`, K232 (1)) |
//! | a Fortune Teller chest (in the client's wheel list, whatever its kind: K313 (2); [`ro_content::ChestTable::is_wheel`]) | nothing (K313): it opens only at the Fortune Teller's window (`Server_ExchangeItemRun`); the official server refuses the equip, commits nothing and sends nothing (RE 79d247862), so no answer is sent |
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
use crate::effect::Effect;
use crate::item::SlotRef;
use crate::unit::PlayerId;

/// The skill books: the two items `content.skill_quest_cost_item` names (`Skill book` 389044000 and
/// 389045000, `docs/data/tables/skill_quest_cost_item.md` §3).
const SKILL_BOOKS: [ItemId; 2] = [ItemId(389_044_000), ItemId(389_045_000)];

/// The Skill Recovery Scroll (389046000, kind 97 as the skill books, `ITEMEXT_22` of build 2026-12-17):
/// not a skill book. It is spent by the skill transfer after a change of nation
/// (`Server_CharacterSkillTransferRequest`, K232 (1), [`crate::character_service`]), so its right-click
/// does nothing.
const SKILL_RECOVERY_SCROLL: ItemId = crate::character_service::SKILL_SCROLL;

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
            tracing::debug!(
                character_id = character.0,
                item_id = item.0,
                "right-click of a skill book: the skill window opens skills"
            );
            return;
        }
        if item == SKILL_RECOVERY_SCROLL {
            tracing::debug!(
                character_id = character.0,
                item_id = item.0,
                "right-click of the Skill Recovery Scroll: the skill transfer spends it (K232 (1))"
            );
            return;
        }
        // K313 (2): every chest with wheel rows (`RATE_INFO_EXCHANGE`), whatever its kind.
        if content.chests.is_wheel(item) {
            // K313: the official server refuses this equip and sends nothing; the chest stays closed.
            tracing::info!(
                character_id = character.0,
                item_id = item.0,
                "right-click of a Fortune Teller chest: it opens only at the Fortune Teller (K313)"
            );
            return;
        }
        // K412 (3): the Christmas present box has no lots and no wheel rows; its right-click opens it like a chest.
        if item == crate::broken_pool::PRESENT_BOX || content.chests.lots(item).is_some() {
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
