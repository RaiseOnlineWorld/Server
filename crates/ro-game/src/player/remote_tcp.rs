//! What a player writes about itself for the other players that see it, on zone TCP (Phase 2 Task 20;
//! R-PROTO-6).
//!
//! **Spawn records.** The official server sends a remote player's records only as the answer to the
//! viewer's c2s 0x03/0x05 (Phase 2 RE closure C-3: request, full list and compact list counts are
//! equal in every capture, and no unrequested push exists). The answer is an s2c 0x03/0x05 list (the
//! requested players and level NPCs, in request order) followed by an s2c 0x03/0x06 list with the
//! same players in the same order (capture `zone-20261204-141121-multi`, 72 player entries). The
//! player writes both entries:
//! - [`Player::remote_full_entry`]: selector `tcp.actor.player_list_selector`, its actor id, the
//!   character record of its self state (`CharacterFullStruct` with the full body: vitals, nation,
//!   class, appearance, the equipment records, weights), then the name tail with an empty name
//!   (`tcp.actor.player_list_tail_kind`) or, while it blinks, no tail
//!   (`tcp.actor.player_list_tail_kind_blinking`); the post-spawn state tail (inner_sub 1) is never
//!   sent (its fields have no resolved meaning, G-P2-19).
//! - [`Player::remote_spawn_entry`]: the identity record of its self identity (name, clan, party,
//!   session index, rankings, start time, character id): the same values as its own 0x03/0x01
//!   compact, so the clan and party fields carry the catalog's "none" until Phase 6.
//!
//! **Equipment visual.** [`Player::equipment_visual`] writes s2c 0x29/0x02 for one equipment slot:
//! the item the slot holds (an empty record's item and duration when nothing is equipped). The
//! instance sends it to the player and every observer when the slot's item changes
//! ([`crate::effect::Effect::EquipmentChanged`]). The capture shows the owner's 0x29/0x02 answers to
//! its own c2s 0x29/0x00 and 0x29/0x01 (frames 5096 -> 5107 ... 5899 -> 5910); the observers' part
//! is R-02 #4 (guessed, `docs/phase-2/guessed-values.md`). The cape-slot 0x29/0x02 the official server
//! sends after a player arrives (item 0, no equip request) is not sent: its trigger is unknown (gap
//! list G-P2-29, R-PROTO-1).
//!
//! **Blink to observers** (G-P2-16, K111). [`TcpObservers`] is the TCP side of interest management:
//! when a blinking player appears to a viewer, the viewer gets the player's s2c 0x09 abnormal type
//! (blinking) before it can ask for the spawn records (capture frames 6739 -> 6752 -> 6756); the clear
//! goes to the player and every observer when the protection ends (the instance's
//! `EndSpawnProtection`). A player that does not blink sends no 0x09 on appear: its records carry
//! `abnormal_type_normal`. A disappear has no TCP message (Phase 2 RE closure R-02 #3: removal is the
//! UDP channel close).

use ro_protocol::enums::EquipmentType;
use ro_protocol::tcp::{
    ActorSpawnCompactRemoteListEntries, ActorSpawnFullListEntries,
    ActorSpawnFullListEntriesCharacter, ActorSpawnFullListEntriesCharacterFullBody,
    ActorSpawnFullListEntriesCharacterFullBodyEquipSlots, ActorSpawnSelfFullCharacterEquipSlots,
    EquipItemVisualMulticast,
};
use ro_protocol::{TcpMessage, facts};

use super::tcp_out::{CAPE_SKIN_NONE, fact_u8};
use super::{AbnormalType, ItemSlot, Player, PlayerError};
use crate::instance::{AppearSink, DisappearReason, Instance};
use crate::item::{Container, SlotRef};
use crate::unit::{PlayerId, UnitRef};

/// Entry selector of a player in s2c 0x03/0x05 and 0x03/0x06 (`tcp.actor.player_list_selector`).
const PLAYER_LIST_SELECTOR: u8 = fact_u8(facts::TCP_ACTOR_PLAYER_LIST_SELECTOR);
/// Tail kind of the entry of a player that does not blink: the name tail
/// (`tcp.actor.player_list_tail_kind`).
const TAIL_KIND: u8 = fact_u8(facts::TCP_ACTOR_PLAYER_LIST_TAIL_KIND);
/// Tail kind of the entry of a blinking player: no tail (`tcp.actor.player_list_tail_kind_blinking`).
const TAIL_KIND_BLINKING: u8 = fact_u8(facts::TCP_ACTOR_PLAYER_LIST_TAIL_KIND_BLINKING);

impl Player {
    /// The player's entry of s2c 0x03/0x05 for another viewer (see the module docs).
    ///
    /// # Errors
    /// [`PlayerError`] when a value does not fit its field.
    pub fn remote_full_entry(&self) -> Result<ActorSpawnFullListEntries, PlayerError> {
        self.remote_full_entry_with(&self.wire_equipment()?)
    }

    /// [`Self::remote_full_entry`] with the equipment records given instead of projected from the
    /// inventory (for the capture goldens, as [`Self::self_state_with`]).
    ///
    /// # Errors
    /// As [`Self::remote_full_entry`].
    #[doc(hidden)]
    pub fn remote_full_entry_with(
        &self,
        equipment: &[ItemSlot],
    ) -> Result<ActorSpawnFullListEntries, PlayerError> {
        let c = self.self_state_with(equipment)?.character;
        let blinking = self.abnormal_type == AbnormalType::Blinking;
        Ok(ActorSpawnFullListEntries {
            selector: PLAYER_LIST_SELECTOR,
            actor_id: self.actor_id.get(),
            character: ActorSpawnFullListEntriesCharacter {
                max_hp: c.max_hp,
                hp: c.hp,
                mana: c.mana,
                max_mana: c.max_mana,
                nation: c.nation,
                unit_type: c.unit_type,
                full_body: Some(ActorSpawnFullListEntriesCharacterFullBody {
                    player_class: c.player_class,
                    level: c.level,
                    race: c.race,
                    authority: c.authority,
                    gm_mode_type: c.gm_mode_type,
                    res_hp_type: c.res_hp_type,
                    is_blinking: c.is_blinking,
                    invisibility_type: c.invisibility_type,
                    merchant_state: c.merchant_state,
                    team_id: c.team_id,
                    is_player_helper: c.is_player_helper,
                    skin_race: c.skin_race,
                    skin_color_index: c.skin_color_index,
                    eye_index: c.eye_index,
                    hair_index: c.hair_index,
                    hair_rgb: c.hair_rgb,
                    lip_edge_rgb: c.lip_edge_rgb,
                    lip_center_rgb: c.lip_center_rgb,
                    eye_shadow_rgb: c.eye_shadow_rgb,
                    eye_lash_rgb: c.eye_lash_rgb,
                    head_tattoo_image_index: c.head_tattoo_image_index,
                    tattoo_rgb: c.tattoo_rgb,
                    eye_rgb: c.eye_rgb,
                    mask_scalar: c.mask_scalar,
                    fade_distance: c.fade_distance,
                    skin_morph_array: c.skin_morph_array,
                    equip_slots: c.equip_slots.into_iter().map(list_equipment).collect(),
                    max_weight: c.max_weight,
                    item_weight: c.item_weight,
                    mount_item_num: c.mount_item_num,
                    is_helmet_hidden: c.is_helmet_hidden,
                    is_armor_hidden: c.is_armor_hidden,
                    is_wings_hidden: c.is_wings_hidden,
                    is_helmet_hidden_equip: c.is_helmet_hidden_equip,
                    anim_fx_id: c.anim_fx_id,
                    awake_level: c.awake_level,
                }),
                short_body: None,
            },
            inner_sub: if blinking {
                TAIL_KIND_BLINKING
            } else {
                TAIL_KIND
            },
            post_state_value: None,
            post_state_byte: None,
            actor_name: (!blinking).then(Vec::new),
        })
    }

    /// The player's entry of s2c 0x03/0x06 for another viewer (see the module docs).
    ///
    /// # Errors
    /// [`PlayerError`] when a value does not fit its field or the name is not ASCII.
    pub fn remote_spawn_entry(&self) -> Result<ActorSpawnCompactRemoteListEntries, PlayerError> {
        let me = self.self_identity()?;
        Ok(ActorSpawnCompactRemoteListEntries {
            selector: PLAYER_LIST_SELECTOR,
            actor_id: self.actor_id.get(),
            name: me.name,
            player_clan_id: me.player_clan_id,
            clan_authority: me.clan_authority,
            clan_name: me.clan_name,
            is_player_clan_leader: me.is_player_clan_leader,
            is_player_vice_chief: me.is_player_vice_chief,
            player_party_id: me.player_party_id,
            is_player_party_leader: me.is_player_party_leader,
            session_idx: me.session_idx,
            personal_rank: me.personal_rank,
            knights_rank: me.knights_rank,
            player_rank: me.player_rank,
            from_previous_level: me.from_previous_level,
            start_time: me.start_time,
            player_character_id: me.player_character_id,
            is_party_seeking: me.is_party_seeking,
            player_clan_grade: me.player_clan_grade,
            player_cape_skin_id: me.player_cape_skin_id,
            player_king_title_id: me.player_king_title_id,
            verify_rank: me.verify_rank,
            clan_alliance_id: me.clan_alliance_id,
            is_clan_premium: me.is_clan_premium,
        })
    }

    /// s2c 0x29/0x02 for the equipment slot `slot`: the item and durability of the record of that
    /// slot, those of an empty record when the slot holds none. The cape skin is the player's (the
    /// client reads it only for the cape slot; none until clans, Phase 6).
    pub fn equipment_visual(&self, slot: EquipmentType) -> EquipItemVisualMulticast {
        let empty = ItemSlot::default();
        let worn = SlotRef::new(Container::Equipment, u16::from(u8::from(slot)))
            .and_then(|at| self.inventory.get(at));
        let (item_id, duration) = worn.map_or((empty.item_num, empty.duration), |item| {
            (item.item.0, item.duration)
        });
        EquipItemVisualMulticast {
            actor_id: self.actor_id.get(),
            item_id,
            duration,
            equip_slot_type: slot,
            cape_skin_id: CAPE_SKIN_NONE,
        }
    }

    /// Whether the player blinks (its spawn protection).
    pub fn is_blinking(&self) -> bool {
        self.abnormal_type == AbnormalType::Blinking
    }
}

/// An equipment record of the self state as the record of a 0x03/0x05 entry (the same
/// `InventorySlotInfo` layout).
fn list_equipment(
    r: ActorSpawnSelfFullCharacterEquipSlots,
) -> ActorSpawnFullListEntriesCharacterFullBodyEquipSlots {
    ActorSpawnFullListEntriesCharacterFullBodyEquipSlots {
        item_num: r.item_num,
        amount: r.amount,
        slot_number: r.slot_number,
        duration: r.duration,
        remaining_rental_time: r.remaining_rental_time,
        expiration_time: r.expiration_time,
        ruin1_flags: r.ruin1_flags,
        ruin1_slot_value: r.ruin1_slot_value,
        ruin1_limit_flags: r.ruin1_limit_flags,
        ruin1_expire_time: r.ruin1_expire_time,
        ruin2_flags: r.ruin2_flags,
        ruin2_slot_value: r.ruin2_slot_value,
        ruin2_limit_flags: r.ruin2_limit_flags,
        ruin2_expire_time: r.ruin2_expire_time,
        ruin3_flags: r.ruin3_flags,
        ruin3_slot_value: r.ruin3_slot_value,
        ruin3_limit_flags: r.ruin3_limit_flags,
        ruin3_expire_time: r.ruin3_expire_time,
        ruin4_flags: r.ruin4_flags,
        ruin4_slot_value: r.ruin4_slot_value,
        ruin4_limit_flags: r.ruin4_limit_flags,
        ruin4_expire_time: r.ruin4_expire_time,
        serial_num_low: r.serial_num_low,
        serial_num_high: r.serial_num_high,
        flag_and_pad: r.flag_and_pad,
        tail_fill64: r.tail_fill64,
    }
}

/// The TCP side of interest management (an [`AppearSink`], see the module docs): the blink of an
/// appearing player.
#[derive(Debug, Default)]
pub(crate) struct TcpObservers;

impl AppearSink for TcpObservers {
    fn appear(&mut self, viewer: PlayerId, subject: UnitRef, ctx: &mut Instance) {
        let UnitRef::Player(id) = subject else {
            return;
        };
        let delta = ctx
            .player(id)
            .map(|p| &p.player)
            .filter(|p| p.is_blinking())
            .map(Player::abnormal_type_delta);
        if let Some(delta) = delta {
            ctx.queue_tcp(viewer, TcpMessage::ActorStateDelta(delta));
        }
    }

    fn disappear(
        &mut self,
        _viewer: PlayerId,
        _subject: UnitRef,
        _reason: DisappearReason,
        _ctx: &mut Instance,
    ) {
    }
}
