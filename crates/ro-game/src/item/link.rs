//! An item shown in the chat (Phase 4 Task 35, K210 (3); cooked `ChatInput`): the client sends
//! `Server_UserItemShowWithRegion` with its line, the item and the channel it is in; the players of the
//! channel get s2c 0x27/0x29 `chat_item_link`.
//!
//! **Nothing about the item is taken from the client:** the request names the item number, and the
//! record is written from the item the player holds. When it holds several of them, the one with the
//! duration, times and flag the client named is shown, else the first. Without one nothing is sent.
//!
//! **Who gets it** (`guessed`, rows "P4 T35"): the rules of our chat (K126). Say: the player and those
//! that see it; Yell: every player of the instance; party, clan and alliance: the members wherever they
//! play ([`crate::social::ShowPort`]). The other channels name no region (the client sends 0) and get
//! nothing.
//!
//! **The limits** are the official body's (`Server_UserItemShowWithRegion_Implementation` 0x1456D6580):
//! a line of at most 100 characters, nothing from a muted player, and one item in 20 seconds (also the
//! official patch notes 1.3.0, "Added 20 second cooldown for the item link system on chat"; P9-189); an
//! earlier one is answered with the text and the seconds left. The body also asks the player's chat
//! punishments, which come with the moderation (phase 6).

use std::time::Duration;

use ro_protocol::enums::{AuthorityTypes as Authority, ERuinType};
use ro_protocol::facts;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::structs::{ItemRuinSlot, RuinSlotDetails};
use ro_protocol::tcp::{
    ChatItemLink, ChatItemLinkRuneSlot1, ChatItemLinkRuneSlot2, ChatItemLinkRuneSlot3,
    ChatItemLinkRuneSlot4,
};
use ro_util::ItemId;

use super::Container;
use super::wire::runes_of;
use crate::player::{ItemSlot, Player, PlayerError};
use crate::social::GroupScope;
use crate::zone::channel_info::fact_u32;

/// The least time between two shown items of one player (`tcp.chat_item_link.interval_s`).
pub const INTERVAL: Duration =
    Duration::from_secs(fact_u32(facts::TCP_CHAT_ITEM_LINK_INTERVAL_S) as u64);
/// The longest line in characters (`tcp.chat_item_link.longest_text`).
const LONGEST_TEXT: i64 = facts::TCP_CHAT_ITEM_LINK_LONGEST_TEXT;

/// The official text of an item shown too soon, with the seconds left (rounded up; how the client's
/// `{0}` is written is not read).
pub fn too_soon_text(left: Duration) -> String {
    let seconds = left.as_millis().div_ceil(1000);
    facts::TCP_CHAT_ITEM_LINK_TEXT_TOO_SOON.replace("{0}", &seconds.to_string())
}

/// Who gets a shown item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Audience {
    /// The player and those that see it.
    Nearby,
    /// Every player of the instance.
    Instance,
    /// The members of a group of the player, in every instance.
    Group(GroupScope),
}

/// Why an item is not shown. Nothing is sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkRefusal {
    /// The channel has no audience here (module documentation).
    Channel,
    /// The player is muted.
    Muted,
    /// The line is too long or is no text.
    Text,
    /// The player does not hold the item.
    NoItem,
    /// A value of the item does not fit the record.
    Record,
}

/// The audience of the channel byte `chat_type`.
fn audience(chat_type: u8) -> Option<Audience> {
    match i64::from(chat_type) {
        facts::TCP_CHAT_ITEM_LINK_CHANNEL_SAY => Some(Audience::Nearby),
        facts::TCP_CHAT_ITEM_LINK_CHANNEL_YELL => Some(Audience::Instance),
        facts::TCP_CHAT_ITEM_LINK_CHANNEL_PARTY => Some(Audience::Group(GroupScope::Party)),
        facts::TCP_CHAT_ITEM_LINK_CHANNEL_CLAN => Some(Audience::Group(GroupScope::Clan)),
        facts::TCP_CHAT_ITEM_LINK_CHANNEL_ALLIANCE => Some(Audience::Group(GroupScope::Alliance)),
        _ => None,
    }
}

/// The containers a player shows an item from.
const SHOWN: [Container; 3] = [Container::Inventory, Container::Equipment, Container::Bag];

/// One rune slot of the record (the record has a type of its own for each).
macro_rules! rune {
    ($ty:ident, $rune:expr) => {{
        let rune: RuinSlotDetails = $rune;
        $ty {
            is_slot_empty: rune.is_slot_empty,
            is_slot_open: rune.is_slot_open,
            slot_type: kind_byte(rune.slot_type),
            slot_value: rune.slot_value,
            limited_slot: rune.limited_slot.into(),
            ruin_flag: rune.ruin_flag.into(),
            ruin_expiration_time: rune.ruin_expiration_time,
        }
    }};
}

fn kind_byte(kind: ERuinType) -> u8 {
    kind.into()
}

impl Player {
    /// The held item the request names (module documentation).
    fn shown_item(
        &self,
        asked: &social::ServerUserItemShowWithRegionParams,
    ) -> Result<ItemSlot, LinkRefusal> {
        let item = ItemId(asked.item_id.unwrap_or(0));
        let named = (
            asked.item_duration.unwrap_or(0),
            asked.item_rental_time.unwrap_or(0),
            asked.item_expiration_time.unwrap_or(0),
            asked.item_flag.unwrap_or(0),
        );
        let mut first = None;
        for entry in SHOWN
            .into_iter()
            .flat_map(|container| self.inventory.entries(container))
            .filter(|entry| entry.item.item == item)
        {
            let slot = crate::player::wire_slot(entry, self.server_zone)
                .map_err(|_| LinkRefusal::Record)?;
            let values = (
                slot.duration,
                slot.remaining_rental_time,
                slot.expiration_time,
                slot.flag,
            );
            if values == named {
                return Ok(slot);
            }
            first.get_or_insert(slot);
        }
        first.ok_or(LinkRefusal::NoItem)
    }

    /// The record of the item `asked` names and who gets it (read-only).
    ///
    /// # Errors
    /// [`LinkRefusal`], the first check that fails.
    pub fn item_link(
        &self,
        asked: &social::ServerUserItemShowWithRegionParams,
    ) -> Result<(Audience, ChatItemLink), LinkRefusal> {
        if self.authority == Authority::AuthorityMuted {
            return Err(LinkRefusal::Muted);
        }
        let channel = asked.i_chat_type.unwrap_or(0);
        let audience = audience(channel).ok_or(LinkRefusal::Channel)?;
        let text = match &asked.message {
            Some(message) => message.to_text().map_err(|_| LinkRefusal::Text)?,
            None => String::new(),
        };
        if i64::try_from(text.chars().count()).is_ok_and(|n| n > LONGEST_TEXT) {
            return Err(LinkRefusal::Text);
        }
        let slot = self.shown_item(asked)?;
        self.item_link_record(&slot, channel, &text)
            .map(|record| (audience, record))
            .map_err(|_| LinkRefusal::Record)
    }

    fn item_link_record(
        &self,
        slot: &ItemSlot,
        channel: u8,
        text: &str,
    ) -> Result<ChatItemLink, PlayerError> {
        let ItemRuinSlot {
            slot1,
            slot2,
            slot3,
            slot4,
        } = runes_of(&slot.runes);
        Ok(ChatItemLink {
            sender_actor_id_discarded: self.actor_id.get(),
            sender_name: self.name.as_str().into(),
            my_player_id: i32::try_from(self.character.0)
                .map_err(|_| PlayerError::OutOfRange("character id"))?,
            item_id: slot.item_num,
            item_count: 1,
            item_duration: slot.duration,
            item_rental_time: slot.remaining_rental_time,
            item_expiration_time: slot.expiration_time,
            item_flag: slot.flag,
            item_type: u8::try_from(facts::TCP_CHAT_ITEM_LINK_ITEM_TYPE)
                .map_err(|_| PlayerError::OutOfRange("item link type"))?,
            chat_type: channel,
            rune_slot1: rune!(ChatItemLinkRuneSlot1, slot1),
            rune_slot2: rune!(ChatItemLinkRuneSlot2, slot2),
            rune_slot3: rune!(ChatItemLinkRuneSlot3, slot3),
            rune_slot4: rune!(ChatItemLinkRuneSlot4, slot4),
            message_text: text.into(),
            sender_nation: self.nation.into(),
            verify_rank: u8::try_from(self.verify_rank)
                .map_err(|_| PlayerError::OutOfRange("verify_rank"))?,
        })
    }
}
