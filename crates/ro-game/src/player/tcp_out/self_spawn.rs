//! The player's self spawn records (R-PROTO-6): its identity, its full state with the equipment,
//! and the inventory sync with the skill bar.

use super::{
    ID_NONE, ID_NONE_U32, INVENTORY_SYNC_GENDER, SELF_SPAWN_COMPACT, SELF_SPAWN_FULL, argb, ascii,
    bag_record, bank_record, fit, inventory_record, word,
};
use crate::item::Container;
use crate::player::shortcuts::EMPTY_SKILL_NO;
use crate::player::{ItemSlot, Player, PlayerError, RuneSlot, SkillShortcut};
use ro_db::{SKILLBAR_BARS, SKILLBAR_SLOTS};
use ro_protocol::enums::{Eclanyetki, RoomType, UnitType};
use ro_protocol::tcp;

impl Player {
    /// 0x03/0x01 compact: the player's own identity (reply to c2s 0x03/0x03), with its clan and
    /// its party.
    ///
    /// # Errors
    /// [`PlayerError`] when a value does not fit its field or the name is not ASCII.
    pub fn self_identity(&self) -> Result<tcp::ActorSpawnSelfCompact, PlayerError> {
        let clan = self.clan_identity();
        // The record's `u32` holds the bits of the client's `int32`.
        let bits = |id: i32| u32::from_le_bytes(id.to_le_bytes());
        Ok(tcp::ActorSpawnSelfCompact {
            op_kind: SELF_SPAWN_COMPACT,
            name: ascii(&self.name, "name")?,
            player_clan_id: bits(clan.id),
            clan_authority: clan.authority,
            clan_name: clan.ansi_name(),
            is_player_clan_leader: u8::from(clan.authority == Eclanyetki::Leader),
            is_player_vice_chief: u8::from(clan.authority == Eclanyetki::Assistant),
            player_party_id: self.party.map_or(ID_NONE_U32, |tag| bits(tag.id.0)),
            is_player_party_leader: u8::from(self.leads_party()),
            session_idx: self.session.session_idx,
            personal_rank: self.ranks.personal,
            knights_rank: self.ranks.knights,
            player_rank: self.ranks.player,
            from_previous_level: u8::from(self.session.from_previous_level),
            start_time: self.session.start_time_s,
            player_character_id: fit(self.character.0, "player_character_id")?,
            is_party_seeking: u8::from(self.seeking),
            player_clan_grade: clan.grade,
            player_cape_skin_id: clan.cape,
            player_king_title_id: self.ranks.king_title,
            verify_rank: fit(self.verify_rank, "verify_rank")?,
            clan_alliance_id: bits(clan.alliance),
            // Only client build 2026-12-17 has the field; its meaning is guessed (docs/phase-4/build-17-report.md
            // section 3), so 0 is sent until it is read.
            is_clan_premium: 0,
        })
    }

    /// 0x03/0x01 full: the player's own state (reply to c2s 0x03/0x01): vitals, identity,
    /// authority (K94 P4), appearance, the equipment records, weights and display options.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn self_state(&self) -> Result<tcp::ActorSpawnSelfFull, PlayerError> {
        self.self_state_with(&self.wire_equipment()?)
    }

    /// [`Self::self_state`] with the equipment records given instead of projected from the
    /// inventory. The capture goldens use it to re-encode a captured record with its alignment
    /// bytes, which no item of this server carries (R-TEST-4); production code calls
    /// [`Self::self_state`].
    ///
    /// # Errors
    /// As [`Self::self_state`].
    #[doc(hidden)]
    pub fn self_state_with(
        &self,
        equipment: &[ItemSlot],
    ) -> Result<tcp::ActorSpawnSelfFull, PlayerError> {
        let ap = &self.appearance;
        let display = &self.display;
        let equip_slots = equipment.iter().map(equipment_record).collect::<Vec<_>>();
        Ok(tcp::ActorSpawnSelfFull {
            op_kind: SELF_SPAWN_FULL,
            character: tcp::ActorSpawnSelfFullCharacter {
                max_hp: fit(self.unit.max_health, "max_hp")?,
                hp: fit(self.unit.health, "hp")?,
                mana: fit(self.unit.mana, "mana")?,
                max_mana: fit(self.unit.max_mana, "max_mana")?,
                nation: self.nation,
                unit_type: UnitType::UnitPlayer,
                player_class: self.class,
                level: fit(self.level, "level")?,
                race: self.race,
                authority: self.authority,
                gm_mode_type: display.gm_mode_type,
                res_hp_type: self.activity.posture,
                is_blinking: self.abnormal_type.wire(),
                invisibility_type: self.invisibility_type(),
                merchant_state: self.activity.merchant,
                team_id: self.activity.team,
                is_player_helper: u8::from(display.is_player_helper),
                skin_race: u8::from(self.race),
                skin_color_index: fit(ap.skin_color_index, "skin_color_index")?,
                eye_index: fit(ap.eye_index, "eye_index")?,
                hair_index: fit(ap.hair_index, "hair_index")?,
                hair_rgb: argb(ap.hair_color),
                lip_edge_rgb: argb(ap.lip_edge_color),
                lip_center_rgb: argb(ap.lip_center_color),
                eye_shadow_rgb: argb(ap.eye_shadow_color),
                eye_lash_rgb: argb(ap.eyelash_color),
                head_tattoo_image_index: fit(
                    ap.head_tattoo_image_index,
                    "head_tattoo_image_index",
                )?,
                tattoo_rgb: argb(ap.tattoo_color),
                eye_rgb: argb(ap.eye_color),
                mask_scalar: fit(ap.mask_scalar, "mask_scalar")?,
                fade_distance: fit(ap.fade_distance, "fade_distance")?,
                skin_morph_array: ap.morph_array.clone(),
                equip_slots,
                max_weight: fit(self.weight.maximum, "max_weight")?,
                item_weight: fit(self.weight.carried, "item_weight")?,
                mount_item_num: fit(self.activity.mount_item, "mount_item_num")?,
                is_helmet_hidden: u8::from(display.helmet_hidden),
                is_armor_hidden: u8::from(display.armor_hidden),
                is_wings_hidden: u8::from(display.wings_hidden),
                is_helmet_hidden_equip: u8::from(display.helmet_hidden_equip),
                anim_fx_id: display.anim_fx_id,
                awake_level: fit(self.awake_level, "awake_level")?,
            },
        })
    }

    /// 0x31/0x01: inventory, bags (Phase 4 Task 7), bank, skill bar, the `PlayerInfoDb` record
    /// (authority equal to the self state's, K94 P4) and the account's premiums. The skill bar is the
    /// official shape ([`full_skill_bar`]): all 80 slots.
    ///
    /// # Errors
    /// [`PlayerError`] when a value does not fit its field or a text is not ASCII.
    pub fn inventory_sync(&self) -> Result<tcp::InventoryFullSync, PlayerError> {
        // The bank: the client writes each record into BankaArray[SlotNumber]
        // (MMOMakeBankaInverntoryPlayer, docs/phase-4/re-bank.md).
        let mut sync = self.inventory_sync_with(
            &self.wire_items(Container::Inventory)?,
            &self.wire_items(Container::Bank)?,
        )?;
        // Phase 4 Task 7: every filled bag slot. The client writes each into
        // `BagsArray[SlotNumber]` (`MMOMakeBagsInverntoryPlayer`, docs/phase-4/re-bank.md).
        sync.bags_list = self
            .wire_items(Container::Bag)?
            .iter()
            .map(bag_record)
            .collect();
        Ok(sync)
    }

    /// [`Self::inventory_sync`] with the inventory and bank records given instead of projected from
    /// the items (for the capture goldens, as [`Self::self_state_with`]).
    ///
    /// # Errors
    /// As [`Self::inventory_sync`].
    #[doc(hidden)]
    pub fn inventory_sync_with(
        &self,
        inventory: &[ItemSlot],
        bank: &[ItemSlot],
    ) -> Result<tcp::InventoryFullSync, PlayerError> {
        let [pos_x, pos_y, pos_z] = self.whole_position()?;
        let [po0, po1, po2, po3, po4, po5, po6, po7, po8, po9, po10] = self.skill_points;
        Ok(tcp::InventoryFullSync {
            bags_list: Vec::new(),
            inventory_list: inventory.iter().map(inventory_record).collect(),
            bank_inventory_list: bank.iter().map(bank_record).collect(),
            skill_shortcuts: full_skill_bar(&self.skill_bar),
            character_id: fit(self.character.0, "character_id")?,
            user_id: fit(self.account.0, "user_id")?,
            session_key: ascii(self.session.session_key.as_str(), "session_key")?,
            player_name: ascii(&self.name, "player_name")?,
            player_class: i32::from(u8::from(self.class)),
            gender: INVENTORY_SYNC_GENDER,
            health: self.unit.health,
            mana: self.unit.mana,
            level: self.level,
            experience: ascii(&self.exp.0.to_string(), "experience")?,
            clan_id: self.clan_identity().id,
            pos_x,
            pos_y,
            pos_z,
            rotation_yaw: self.unit.yaw_deg,
            race: i32::from(u8::from(self.race)),
            nation: self.nation,
            skill_po10: po10,
            skill_po9: po9,
            skill_po8: po8,
            skill_po7: po7,
            skill_po6: po6,
            skill_po5: po5,
            skill_po4: po4,
            skill_po3: po3,
            skill_po2: po2,
            skill_po1: po1,
            skill_po0: po0,
            loyalty_monthly: fit(self.loyalty_monthly, "loyalty_monthly")?,
            charisma: self.stats.charisma,
            intelligence: self.stats.intelligence,
            dexterity: self.stats.dexterity,
            stamina: self.stats.stamina,
            strength: self.stats.strength,
            stat_points: self.stat_points,
            authority: self.authority,
            loyalty: ascii(&self.loyalty.to_string(), "loyalty")?,
            gold: ascii(&self.gold.0.to_string(), "gold")?,
            // the channel's wire zone number (K127; channel 1 = the main zone)
            zone: self.wire_zone()?.0,
            // The room the player is in (Phase 7 Task 4a); -1, -1, None on a channel.
            room_id: self.room.map_or(ID_NONE, |seat| seat.key.room),
            event_id: self.room.map_or(ID_NONE, |seat| seat.wire_event_id()),
            room_type: self
                .room
                .map_or(RoomType::None, |seat| seat.wire_room_type()),
            bank_money: ascii(&self.bank_money.0.to_string(), "bank_money")?,
            // The client's premium panel is built from these (Phase 4 Task 14).
            premium_type: self.premiums.wire_kind(),
            premium_time: self.premiums.wire_end(self.server_zone),
            premium_infos: self.premiums.login_infos(self.server_zone),
            action_points: self.action_points,
            awake_level: self.awake_level,
        })
    }
}

/// The 0x31 skill bar as the official server sends it (K33): all 8 x 10 slots in bar-major order,
/// a stored entry in its place and `SkillNo` 0 with zero alignment bytes in an empty slot (the
/// reference capture's 0x31 holds 80 entries, 56 of them empty; prototype
/// `data/tcp-inventory-full-sync.json`, frame 1552). A stored entry outside the bars is not in the
/// player's bar ([`crate::player::skill_bar_from_rows`] drops it).
pub fn full_skill_bar(bar: &[SkillShortcut]) -> Vec<tcp::InventoryFullSyncSkillShortcuts> {
    let mut out = Vec::with_capacity(crate::player::SKILL_BAR_MAX);
    for column in (0..SKILLBAR_BARS).filter_map(|c| u8::try_from(c).ok()) {
        for slot in (0..SKILLBAR_SLOTS).filter_map(|s| u8::try_from(s).ok()) {
            let stored = bar.iter().find(|e| (e.column, e.slot) == (column, slot));
            out.push(tcp::InventoryFullSyncSkillShortcuts {
                colum: column,
                slot,
                align_hole_after_slot: stored.map_or([0, 0], |e| e.fill),
                skill_no: stored.map_or(EMPTY_SKILL_NO, |e| e.skill),
            });
        }
    }
    out
}

/// The packed `RuinSlotDetails` words of a 0x03 equipment record: flags (empty, open, kind, fill),
/// value, limit flags (limited, flag, two fill bytes), expiry.
fn rune_words(rune: &RuneSlot, after_kind: u8, after_flag: [u8; 2]) -> [i32; 4] {
    [
        word([
            u8::from(rune.is_empty),
            u8::from(rune.is_open),
            u8::from(rune.kind),
            after_kind,
        ]),
        rune.value,
        word([
            u8::from(rune.limited),
            u8::from(rune.flag),
            after_flag[0],
            after_flag[1],
        ]),
        rune.expiration_time,
    ]
}

fn equipment_record(slot: &ItemSlot) -> tcp::ActorSpawnSelfFullCharacterEquipSlots {
    let f = &slot.fill;
    let r = |i: usize| rune_words(&slot.runes[i], f.after_rune_kind[i], f.after_rune_flag[i]);
    let [r1, r2, r3, r4] = [r(0), r(1), r(2), r(3)];
    let serial = slot.serial.to_le_bytes();
    let t = f.tail;
    tcp::ActorSpawnSelfFullCharacterEquipSlots {
        item_num: slot.item_num,
        amount: slot.amount,
        slot_number: slot.slot_number,
        duration: slot.duration,
        remaining_rental_time: slot.remaining_rental_time,
        expiration_time: slot.expiration_time,
        ruin1_flags: r1[0],
        ruin1_slot_value: r1[1],
        ruin1_limit_flags: r1[2],
        ruin1_expire_time: r1[3],
        ruin2_flags: r2[0],
        ruin2_slot_value: r2[1],
        ruin2_limit_flags: r2[2],
        ruin2_expire_time: r2[3],
        ruin3_flags: r3[0],
        ruin3_slot_value: r3[1],
        ruin3_limit_flags: r3[2],
        ruin3_expire_time: r3[3],
        ruin4_flags: r4[0],
        ruin4_slot_value: r4[1],
        ruin4_limit_flags: r4[2],
        ruin4_expire_time: r4[3],
        serial_num_low: word([serial[0], serial[1], serial[2], serial[3]]),
        serial_num_high: word([serial[4], serial[5], serial[6], serial[7]]),
        flag_and_pad: word([slot.flag, t[0], t[1], t[2]]),
        tail_fill64: word([t[3], t[4], t[5], t[6]]),
    }
}
