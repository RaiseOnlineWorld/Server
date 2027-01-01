//! The player's zone TCP records (R-PROTO-6): login result, zone info, HP, MP and weight
//! updates, ability values and the position broadcast.

use super::{
    ANIM_BREAK_PERCENT, DEATH_MATCH_CLASS_RESTRICTION, DEATH_MATCH_PRESET_EVENT_ID, LOGIN_ACCEPTED,
    ServerEvents, SocialPorts, ascii, fit, int32,
};
use crate::movement::broadcast::{ACTOR_KIND_PLAYER, SyncParts, velocity_bytes, yaw_byte};
use crate::player::{Player, PlayerError};
use crate::world::{ChannelNo, wire_zone_number};
use ro_content::ZoneDefinition;
use ro_protocol::{facts, tcp};
use ro_util::ZoneId;
use ro_util::credential::GuidHash;

impl Player {
    /// s2c 0x24: this player's pawn's run cap (`MaxWalkSpeed`) is its speed modifiers' run cap now
    /// (Task 23, [`crate::movement::speed_push`]). The client also resets `SpeedPercend` to 1.0.
    pub fn max_walk_speed_set(&self) -> tcp::ActorMaxWalkSpeedSet {
        tcp::ActorMaxWalkSpeedSet {
            actor_id: self.actor_id.get(),
            max_walk_speed: self.unit.speed.max_walk_speed(),
        }
    }

    /// 0x01: the zone login is accepted; carries the credential of the UDP login.
    ///
    /// # Errors
    /// [`PlayerError::NotAscii`] if the credential is not ASCII.
    pub fn login_result_accepted(
        &self,
        guid_hash: &GuidHash,
    ) -> Result<tcp::LoginResult, PlayerError> {
        Ok(tcp::LoginResult {
            result_code: LOGIN_ACCEPTED,
            session_guid: ascii(guid_hash.as_str(), "session_guid")?,
        })
    }

    /// The wire zone number of the player's channel: `zone + channel - 1` (K113 Q2, K127).
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] for channel 0 or a number beyond `i32`.
    pub fn wire_zone(&self) -> Result<ZoneId, PlayerError> {
        ChannelNo::new(self.channel)
            .and_then(|channel| wire_zone_number(self.zone, channel))
            .ok_or(PlayerError::OutOfRange("zone"))
    }

    /// 0x35/0x01: the zone the player enters, its channel, the side-service URLs and the server's
    /// event state.
    ///
    /// # Errors
    /// [`PlayerError`] when a zone value does not fit its field or a text is not ASCII.
    pub fn zone_info(
        &self,
        zone: &ZoneDefinition,
        channel: u16,
        social: &SocialPorts,
        events: ServerEvents,
    ) -> Result<tcp::ZoneInfo, PlayerError> {
        // Channel n of zone M is announced as zone M + n - 1, "<Zone> n" (K113 Q2): the official
        // channel 2 of Dorion sends 7001 in all three zone fields, the zone number and both chat
        // ids, and "Dorion 2" (official session 2, byte-exact). The chat ids move with the
        // channel the same way (the official server sends the zone id in them).
        let channel = ChannelNo::new(channel).ok_or(PlayerError::OutOfRange("zone_number"))?;
        let zone_number = wire_zone_number(zone.zone_id, channel)
            .ok_or(PlayerError::OutOfRange("zone_number"))?;
        let general_chat_id = wire_zone_number(ZoneId(zone.general_chat_id), channel)
            .ok_or(PlayerError::OutOfRange("general_chat_id"))?;
        let trade_chat_id = wire_zone_number(ZoneId(zone.trade_chat_id), channel)
            .ok_or(PlayerError::OutOfRange("trade_chat_id"))?;
        // A room's server names itself "<Name>-<zone>" (K409 (11)).
        let name = self.wire_zone_name(&zone.zone_name, zone_number, u32::from(channel.get()));
        Ok(tcp::ZoneInfo {
            zone_type: zone.zone_type,
            zone_flags: zone.zone_flags,
            tariff_percent: fit(zone.tariff, "tariff_percent")?,
            min_level: fit(zone.minimum_level, "min_level")?,
            max_level: fit(zone.maximum_level, "max_level")?,
            zone_number: zone_number.0,
            general_chat_id: general_chat_id.0,
            trade_chat_id: trade_chat_id.0,
            zone_name: ascii(&name, "zone_name")?,
            loyalty_source: fit(zone.loyalty_source, "loyalty_source")?,
            loyalty_target: fit(zone.loyalty_target, "loyalty_target")?,
            pvp_coin_drop: zone.is_pvp_coin_drop,
            is_add_loyalty_monthly: zone.is_add_loyalty_monthly,
            trade_other_nation: zone.is_trade_other_nation,
            trade_same_nation: zone.is_trade_same_nation,
            trade_player_merchant: fit(zone.trade_player_merchant, "trade_player_merchant")?,
            talk_other_nation: zone.is_talk_other_nation,
            talk_same_nation: zone.is_talk_same_nation,
            attack_same_nation: zone.is_attack_same_nation,
            attack_other_nation: zone.is_attack_other_nation,
            war_zone: zone.is_war_zone,
            friendly_npc: zone.is_friendly_npc,
            clan_update: zone.is_clan_update,
            blink_enabled: zone.is_blink_enabled,
            pk_zone: zone.is_player_kill_zone,
            pk_event_zone: zone.is_player_kill_event_zone,
            event_zone: zone.is_event_zone,
            block_pawn: zone.is_block_pawn,
            social_socket_url: ascii(&social.chat_url, "social_socket_url")?,
            auction_socket_url: ascii(&social.auction_url, "auction_socket_url")?,
            clans_social_url: ascii(&social.clan_url, "clans_social_url")?,
            is_death_match_mode_active: events.death_match,
            death_match_preset_event_id: events
                .death_match_preset
                .unwrap_or(DEATH_MATCH_PRESET_EVENT_ID),
            is_global_server: events.global_server,
            is_castle_defense_war_active: events.castle_war,
            death_match_class_restriction: DEATH_MATCH_CLASS_RESTRICTION,
            npc_family180_hostile: facts::TCP_ZONE_INFO_NPC_FAMILY180_HOSTILE,
            anim_break_min_montage_percent: f32::from(ANIM_BREAK_PERCENT),
            castle_war_owner_alliance_only: facts::TCP_ZONE_INFO_CASTLE_WAR_OWNER_ALLIANCE_ONLY,
            is_snow_war_mode_active: events.snow_war,
        })
    }

    fn mana_message(&self, max_mp: i32) -> Result<tcp::PartyMemberMpUpdate, PlayerError> {
        Ok(tcp::PartyMemberMpUpdate {
            character_id: fit(self.character.0, "character_id")?,
            max_mp: fit(max_mp, "max_mp")?,
            mp: fit(self.unit.mana, "mp")?,
            need_equip_repair: u8::from(self.repair.equipment),
            need_weapon_repair: u8::from(self.repair.weapon),
        })
    }

    /// 0x08/0x01 with the maximum MP before the item bonuses (first MP update of the login burst).
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn mana_update_before_items(&self) -> Result<tcp::PartyMemberMpUpdate, PlayerError> {
        self.mana_message(self.base_max_mana)
    }

    /// 0x08/0x01: current and maximum MP and the repair warnings.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn mana_update(&self) -> Result<tcp::PartyMemberMpUpdate, PlayerError> {
        self.mana_message(self.unit.max_mana)
    }

    /// 0x08/0x00: current and maximum HP.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn health_update(&self) -> Result<tcp::PartyMemberHpUpdate, PlayerError> {
        Ok(tcp::PartyMemberHpUpdate {
            character_id: fit(self.character.0, "character_id")?,
            max_hp: fit(self.unit.max_health, "max_hp")?,
            hp: fit(self.unit.health, "hp")?,
        })
    }

    /// 0x12: carried and maximum weight (K99).
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn weight_update(&self) -> Result<tcp::ItemWeightUpdate, PlayerError> {
        Ok(tcp::ItemWeightUpdate {
            item_weight: fit(self.weight.carried, "item_weight")?,
            max_weight: fit(self.weight.maximum, "max_weight")?,
        })
    }

    /// 0x12 of an equip or an unequip as the official server writes it (official session
    /// 2026-12-12 stream 1, frames 16035–17660; D4-D frame 5601; `docs/phase-3/guessed-values.md`):
    /// the carried weight plus `counted_again` (an equip: the equipped item's weight a second
    /// time; an unequip: 0) and `maximum_before`, the maximum weight before the recalc of the
    /// change. Official behaviour copied (K33), possibly an official double count.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn equipment_weight_update(
        &self,
        counted_again: u32,
        maximum_before: i32,
    ) -> Result<tcp::ItemWeightUpdate, PlayerError> {
        let carried: u32 = fit(self.weight.carried, "item_weight")?;
        Ok(tcp::ItemWeightUpdate {
            item_weight: carried
                .checked_add(counted_again)
                .ok_or(PlayerError::OutOfRange("item_weight"))?,
            max_weight: fit(maximum_before, "max_weight")?,
        })
    }

    /// 0x13/0x02: stats with their bonuses, combat values, resistances, masteries and bonuses.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn ability_values(&self) -> Result<tcp::CharStateAttrDelta, PlayerError> {
        let c = &self.combat;
        let (r, m) = (&c.resistances, &c.masteries);
        let (a, d) = (&c.attack_against, &c.defense_against);
        Ok(tcp::CharStateAttrDelta {
            total_atack_power: int32(c.attack_power),
            total_defanse: int32(c.defense),
            max_weight: fit(self.weight.maximum, "max_weight")?,
            item_weight: fit(self.weight.carried, "item_weight")?,
            max_hp: fit(self.unit.max_health, "max_hp")?,
            max_mana: fit(self.unit.max_mana, "max_mana")?,
            str_stats: fit(self.stats.strength, "str_stats")?,
            str_stats_item_bonus: int32(c.item_bonus.strength),
            str_stats_skill_bonus: int32(c.skill_bonus.strength),
            sta_stats: fit(self.stats.stamina, "sta_stats")?,
            sta_stats_item_bonus: int32(c.item_bonus.stamina),
            sta_stats_skill_bonus: int32(c.skill_bonus.stamina),
            dex_stats: fit(self.stats.dexterity, "dex_stats")?,
            dex_stats_item_bonus: int32(c.item_bonus.dexterity),
            dex_stats_skill_bonus: int32(c.skill_bonus.dexterity),
            int_stats: fit(self.stats.intelligence, "int_stats")?,
            int_stats_item_bonus: int32(c.item_bonus.intelligence),
            int_stats_skill_bonus: int32(c.skill_bonus.intelligence),
            cha_stats: fit(self.stats.charisma, "cha_stats")?,
            cha_stats_item_bonus: int32(c.item_bonus.charisma),
            cha_stats_skill_bonus: int32(c.skill_bonus.charisma),
            total_fire_r: int32(r.fire),
            total_cold_r: int32(r.cold),
            total_lightning_r: int32(r.lightning),
            total_magic_r: int32(r.magic),
            total_disease_r: int32(r.disease),
            total_poison_r: int32(r.poison),
            dagger_r: int32(m.dagger),
            sword_r: int32(m.sword),
            mace_r: int32(m.mace),
            axe_r: int32(m.axe),
            spear_r: int32(m.spear),
            bow_r: int32(m.bow),
            jamadar_r: int32(m.jamadar),
            total_physical_attack_for_warrior: a.warrior,
            total_physical_attack_for_rogue: a.rogue,
            total_physical_attack_for_mage: a.mage,
            total_physical_attack_for_priest: a.priest,
            total_physical_attack_for_monster: a.monster,
            total_physical_attack_for_boss: a.boss,
            total_physical_defense_for_warrior: d.warrior,
            total_physical_defense_for_rogue: d.rogue,
            total_physical_defense_for_mage: d.mage,
            total_physical_defense_for_priest: d.priest,
            total_physical_defense_for_monster: d.monster,
            total_physical_defense_for_boss: d.boss,
            ap_bonus_amount: c.ap_bonus_amount,
            ac_amount: int32(c.ac_amount),
            total_max_hp_bonus: int32(c.max_hp_bonus),
            total_max_mp_bonus: int32(c.max_mp_bonus),
            item_exp_gain_amount: c.item_exp_gain,
            item_noah_gain_amount: c.item_noah_gain,
            item_np_bonus: c.item_np_bonus,
            max_weight_bonus: int32(c.max_weight_bonus),
            total_gear_score: int32(c.gear_score),
            attributes: c
                .abilities
                .iter()
                .map(|b| tcp::CharStateAttrDeltaAttributes {
                    ability_bonus_type: b.kind,
                    ability_bonus_value: b.value,
                })
                .collect(),
        })
    }

    /// s2c 0x02/0x02: the player's movement for the players that see it, written from its unit
    /// (Phase 2 Task 21, [`crate::movement::broadcast`]): actor kind player, its actor id, and a
    /// SmoothSync state with the `parts` of the accepted state: position and yaw of the unit, the
    /// velocity and movement mode the unit keeps, the rest flags, and the unit's last owner timestamp
    /// and world time. Never angular velocity or scale.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when the unit holds no timestamps yet, or a part the state
    /// announces (velocity, movement mode) is missing from the unit.
    pub fn position_broadcast(
        &self,
        parts: SyncParts,
    ) -> Result<tcp::PositionSmoothsyncBroadcast, PlayerError> {
        let unit = &self.unit;
        let motion = &unit.motion;
        let missing = |field| PlayerError::OutOfRange(field);
        let owner_timestamp = motion.owner_timestamp.ok_or(missing("owner_timestamp"))?;
        let world_time_seconds = motion.world_time_s.ok_or(missing("world_time_seconds"))?;
        let velocity = if parts.velocity {
            Some(velocity_bytes(motion.velocity.ok_or(missing("velocity"))?))
        } else {
            None
        };
        let movement_mode = if parts.movement_mode {
            Some(motion.movement_mode.ok_or(missing("movement_mode"))?)
        } else {
            None
        };
        let position = parts.position.then_some(unit.position);
        Ok(tcp::PositionSmoothsyncBroadcast {
            actor_kind: ACTOR_KIND_PLAYER,
            actor_id: self.actor_id.get(),
            smooth_sync_state: tcp::PositionSmoothsyncBroadcastSmoothSyncState {
                sync_flags: parts.flags(),
                owner_timestamp,
                world_time_seconds,
                movement_mode,
                position_x: position.map(|p| p.x),
                position_y: position.map(|p| p.y),
                position_z: position.map(|p| p.z),
                yaw_byte: parts.rotation.then(|| yaw_byte(unit.yaw_deg)),
                velocity_x_byte: velocity.map(|v| v[0]),
                velocity_y_byte: velocity.map(|v| v[1]),
                velocity_z_byte: velocity.map(|v| v[2]),
                angular_velocity_x: None,
                angular_velocity_y: None,
                angular_velocity_z: None,
            },
        })
    }
}
