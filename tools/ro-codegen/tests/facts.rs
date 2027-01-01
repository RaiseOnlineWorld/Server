//! The protocol facts of the real catalog (spec 0.9c): presence, provenance, types and vocabulary.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    reason = "test helpers outside #[test] functions"
)]

mod common;

use std::collections::BTreeSet;
use std::path::Path;

use common::b;
use ro_codegen::model::{Fact, Status};
use ro_codegen::{Catalog, load};
use toml::Value;

/// What a value must look like, so that a constant can be generated from it.
enum Rule {
    /// Exactly this value. For constants of the protocol: a typo must not pass.
    Is(Value),
    /// An integer in this range, for measured values.
    Int(std::ops::RangeInclusive<i64>),
    /// `true` or `false`.
    Bool,
    /// One of these strings. The TOML files explain them.
    OneOf(&'static [&'static str]),
    /// A name that is neither empty nor has surrounding white space.
    Name,
}

impl Rule {
    fn accepts(&self, value: &Value) -> bool {
        match (self, value) {
            (Self::Is(expected), v) => expected == v,
            (Self::Int(range), Value::Integer(i)) => range.contains(i),
            (Self::Bool, Value::Boolean(_)) => true,
            (Self::OneOf(words), Value::String(s)) => words.contains(&s.as_str()),
            (Self::Name, Value::String(s)) => !s.is_empty() && s.trim() == s,
            _ => false,
        }
    }
}

fn is(value: impl Into<Value>) -> Rule {
    Rule::Is(value.into())
}

/// Every fact of the catalog. A fact without a rule fails `every_fact_has_a_rule`.
fn rules() -> Vec<(&'static str, Rule)> {
    vec![
        ("tcp.port_offset", is(20_000)),
        ("inventory.stack_maximum", is(9999)),
        ("tcp.frame.stx", is(0x7419)),
        ("tcp.frame.etx", is(0x1974)),
        ("tcp.frame.marker_byte_order", Rule::OneOf(&["be", "le"])),
        ("tcp.frame.len", Rule::OneOf(&["u16le"])),
        ("tcp.frame.len_scope", Rule::OneOf(&["payload"])),
        ("tcp.frame.type_cipher", is(0)),
        ("tcp.frame.type_plain", is(1)),
        ("tcp.zlib.opcode", is(0x04)),
        ("tcp.zlib.mode", Rule::OneOf(&["compress2-oneshot"])),
        ("tcp.zlib.level", Rule::Int(0..=9)),
        ("tcp.zlib.deflate_window_bits", Rule::Int(9..=15)),
        ("tcp.zlib.inflate_window_bits", Rule::Int(9..=15)),
        ("tcp.zlib.mem_level", Rule::Int(1..=9)),
        (
            "tcp.zlib.strategy",
            Rule::OneOf(&["default", "filtered", "huffman-only", "rle", "fixed"]),
        ),
        ("tcp.zlib.preset_dictionary", Rule::Bool),
        ("tcp.zlib.persistent_stream", Rule::Bool),
        ("tcp.zlib.byte_exact_required", Rule::Bool),
        ("tcp.zlib.messages_per_frame", is(1)),
        ("tcp.zlib.max_uncompressed_len", is(0xffff)),
        ("tcp.zlib.client_send_min_body", is(101)),
        ("tcp.zlib.client_compresses", Rule::Bool),
        ("tcp.zlib.server_send_min_body", Rule::Int(91..=121)),
        ("tcp.zlib.server_compressed_opcode_actor_spawn", is(0x03)),
        ("tcp.zlib.server_compressed_opcode_inventory_sync", is(0x31)),
        ("tcp.cipher.key_md5_input", is("Getlasterror() = 1042019")),
        (
            "tcp.cipher.key_form",
            Rule::OneOf(&["md5-lowercase-hex-ascii"]),
        ),
        ("tcp.cipher.key_len", is(32)),
        ("tcp.cipher.nonce_opcode", is(0x78)),
        ("tcp.cipher.nonce_len", is(8)),
        (
            "tcp.cipher.nonce_charset",
            Rule::OneOf(&["upper-alphanumeric"]),
        ),
        ("tcp.cipher.table_len", is(256)),
        ("tcp.cipher.mixer_seed", is(0x1d9f)),
        ("tcp.cipher.mixer_multiplier", is(0x11a9)),
        ("tcp.cipher.length_multiplier", is(0x7d)),
        (
            "tcp.cipher.mixer_len",
            Rule::OneOf(&["payload", "payload-without-opcode"]),
        ),
        (
            "tcp.cipher.nonce_frame_key",
            is("ED987A79DBDF035B4B242336D58F9794"),
        ),
        ("tcp.cipher.nonce_frame_nonce", is("ED987A79")),
        (
            "tcp.cipher.nonce_frame_mixer_len",
            Rule::OneOf(&["payload", "payload-without-opcode"]),
        ),
        ("tcp.cipher.nonce_frame_inner_opcode", is(0x79)),
        ("tcp.cipher.nonce_frame_reserved_1", Rule::Int(0..=255)),
        (
            "tcp.cipher.nonce_frame_layout",
            Rule::OneOf(&["opcode-reserved-u16le-len-nonce"]),
        ),
        ("tcp.cipher.nonce_frame_before_start", Rule::Bool),
        ("tcp.cipher.start", Rule::OneOf(&["after-nonce-frame"])),
        (
            "tcp.cipher.state_scope",
            Rule::OneOf(&["frame", "connection"]),
        ),
        ("tcp.cipher.shared_by_directions", Rule::Bool),
        ("tcp.login.first_login_type", is(1)),
        ("tcp.login.first_login_credential_option", is("SessionKey")),
        (
            "tcp.login.first_login_character_option",
            is("MyCharacterId"),
        ),
        ("tcp.login.login_type_option", is("LoginType")),
        // The login tail of client 17.0.0 (docs/phase-4/re-c3-recordings.md section 3).
        ("tcp.login.tail_len", is(4)),
        ("tcp.login.user_id_option", is("MyUserId")),
        ("tcp.login.account_name_option", is("MyAccountName")),
        ("tcp.login.duplicate_kick_login_type", is(3)),
        ("tcp.login.hash_option", is("MyHash")),
        ("tcp.login.secondary_hash_option", is("MySecondaryHash")),
        ("tcp.login.clan_id_option", is("MyClanId")),
        ("tcp.login.result_accepted", Rule::Int(0..=255)),
        ("tcp.login.result_refused", Rule::Int(0..=255)),
        ("tcp.login.refusal_teleport_wait", Rule::Name),
        ("tcp.login.refusal_rejected", Rule::Name),
        (
            "tcp.teleport_token.wire",
            Rule::OneOf(&["login-url-option"]),
        ),
        ("tcp.teleport_token.login_option", is("TeleportHash")),
        ("tcp.teleport_token.login_type", is(2)),
        ("tcp.teleport_token.issued_by_rpc", Rule::Name),
        (
            "tcp.teleport_token.format",
            Rule::OneOf(&["fguid-unique-object-guid"]),
        ),
        ("tcp.teleport_token.survives_refused_login", Rule::Bool),
        (
            "tcp.teleport_token.seen_valid_after_ms",
            Rule::Int(1..=3_600_000),
        ),
        (
            "tcp.teleport_request.string_kind",
            Rule::OneOf(&["static-gate-guid", "teleport-token"]),
        ),
        ("tcp.teleport.server_actor_selector", is(100)),
        ("tcp.actor.self_spawn_kind_full", is(1)),
        ("tcp.actor.self_spawn_kind_compact", is(2)),
        ("tcp.actor.npc_list_selector", is(1)),
        ("tcp.actor.npc_list_tail_kind", is(3)),
        ("tcp.actor.npc_nation", Rule::Int(0..=3)),
        // Phase 3 Task 20: the monster entry of s2c 0x03/0x05 (734 captured entries).
        ("tcp.actor.monster_list_selector", is(1)),
        ("tcp.actor.monster_list_tail_kind", is(3)),
        ("tcp.actor.monster_nation", Rule::Int(0..=3)),
        ("tcp.actor.monster_clan_id", is(-1)),
        ("tcp.actor.monster_ai_hp_turn", is(0)),
        ("tcp.actor.monster_box_drop_type_unset", is(0)),
        // Phase 4 Task 13: the pet entry (40 captured entries, re-mount-pet.md section 24).
        ("tcp.actor.pet_nation", is(0)),
        ("tcp.actor.pet_level", is(50)),
        ("tcp.actor.pet_max_hp", is(6)),
        ("tcp.actor.pet_max_mana", is(2000)),
        ("tcp.player.id_none", is(-1)),
        ("tcp.player.equipment_record_count", is(40)),
        ("tcp.player.empty_equipment_slot_number", is(-1)),
        ("tcp.inventory.empty_slot_number", is(-1)),
        ("tcp.actor_state.tag_abnormal_type", is(3)),
        ("tcp.actor_state.tag_invisibility", is(7)),
        ("tcp.actor_state.table_selector_zone", is(0)),
        ("tcp.actor_state.abnormal_type_normal", is(1)),
        ("tcp.actor_state.abnormal_type_blinking", is(4)),
        ("tcp.player.spawn_protection_ms", Rule::Int(1..=60_000)),
        ("tcp.player.inventory_sync_gender", is(0)),
        ("tcp.player.clan_grade_none", is(0)),
        ("tcp.player.cape_skin_none", is(0)),
        ("tcp.player.premium_type_none", is(0)),
        ("tcp.player.premium_time_none", is(0)),
        ("tcp.player.team_none", is(0)),
        ("tcp.player.mount_none", is(0)),
        (
            "tcp.zone_info.anim_break_min_montage_percent",
            Rule::Int(0..=100),
        ),
        (
            "tcp.zone_info.death_match_preset_event_id",
            Rule::Int(0..=i64::from(i32::MAX)),
        ),
        (
            "tcp.zone_info.death_match_class_restriction",
            Rule::Int(i64::from(i32::MIN)..=i64::from(i32::MAX)),
        ),
        ("tcp.zone_info.castle_war_owner_alliance_only", Rule::Bool),
        ("tcp.zone_info.npc_family180_hostile", Rule::Bool),
        (
            "lz4.usage",
            Rule::OneOf(&["none", "tcp-s2c", "tcp-c2s", "tcp-both", "udp"]),
        ),
        ("http.jwt.byte_exact_required", Rule::Bool),
        ("http.login.password_form", Rule::OneOf(&["raw", "derived"])),
        ("http.jwt.alg", Rule::OneOf(&["HS256"])),
        ("http.jwt.sign_key", Rule::Name),
        // `lastVersion` of /login: an i32 on the wire, set per build by the build layer.
        ("http.login.last_version", Rule::Int(1..=2_147_483_647)),
        (
            "http.response.content_type",
            Rule::OneOf(&["application/json; charset=utf-8"]),
        ),
        ("http.outcome.success", Rule::OneOf(&["success"])),
        ("http.outcome.error", Rule::OneOf(&["error"])),
        ("http.login.redirect", Rule::OneOf(&["authorized"])),
        // K414 (4): the login's two-factor step.
        ("http.login.redirect_security", Rule::OneOf(&["security"])),
        ("http.login.message_security", Rule::Name),
        ("http.security.message", Rule::Name),
        ("http.refusal.two_factor_wrong", Rule::Name),
        ("http.refusal.two_factor_wait", Rule::Name),
        ("http.refusal.two_factor_expired", Rule::Name),
        ("http.refusal.two_factor_not_asked", Rule::Name),
        // K414 (4): the one settled literal of the login's 2FA step (RE A2); the route and the other keys are open.
        (
            "http.two_factor.send_mail_action",
            Rule::OneOf(&["send_mail"]),
        ),
        ("http.login.nation", is(0)),
        ("http.login.message", Rule::Name),
        ("http.pre_login.api_version", is(0.1)),
        ("http.servers.load_level", Rule::Int(0..=2_147_483_647)),
        ("http.characters.no_clan", is(-1)),
        ("http.refusal.ticket_invalid", Rule::Name),
        ("http.refusal.credentials", Rule::Name),
        ("http.refusal.not_logged_in", Rule::Name),
        ("http.refusal.not_found", Rule::Name),
        ("http.refusal.bad_request", Rule::Name),
        ("http.refusal.server_error", Rule::Name),
        ("http.logout.message", Rule::Name),
        ("http.create_character.message", Rule::Name),
        // The official message around the zone name; the spaces belong to it.
        (
            "http.select_character.message_prefix",
            is("Lütfen bekleyiniz, "),
        ),
        (
            "http.select_character.message_suffix",
            is(" giriş yapılıyor.."),
        ),
        ("http.refusal.character_name_invalid", Rule::Name),
        ("http.refusal.character_name_taken", Rule::Name),
        ("http.refusal.character_slots_full", Rule::Name),
        ("http.refusal.character_nation_mismatch", Rule::Name),
        ("http.refusal.character_not_creatable", Rule::Name),
        ("http.refusal.character_not_found", Rule::Name),
        ("http.refusal.zone_unavailable", Rule::Name),
        ("http.refusal.zone_full", Rule::Name),
        // Phase 6 Task 19: a punished account or character.
        ("http.refusal.punished", Rule::Name),
        ("http.refusal.select_too_soon", Rule::Name),
        ("http.refusal.login_wait", Rule::Name),
        // K391 (2), K392: logins pause while the account's clan changes its nation.
        ("http.refusal.login_paused", Rule::Name),
        // K123: the official claim values and the size of the stored world route
        ("http.token.is_login", Rule::Bool),
        ("http.token.mobile_login", is(0)),
        ("http.token.security", is("")),
        ("http.token.world_route_bytes", is(32)),
        ("udp.netguid.scope", Rule::OneOf(&["session", "instance"])),
        ("udp.netguid.values_session_dependent", Rule::Bool),
        ("udp.token.wire", Rule::OneOf(&["nmt-login-url-option"])),
        ("udp.token.login_option", is("GuidHash")),
        ("udp.token.issued_by_tcp_opcode", is(0x01)),
        (
            "udp.token.format",
            Rule::OneOf(&["fguid-unique-object-guid"]),
        ),
        ("udp.nmt.challenge_format", Rule::OneOf(&["upper-hex-u32"])),
        (
            "udp.net_driver.initial_connect_timeout_ms",
            Rule::Int(1..=600_000),
        ),
        (
            "udp.net_driver.connection_timeout_ms",
            Rule::Int(1..=600_000),
        ),
        (
            "udp.net_driver.recently_disconnected_tracking_ms",
            Rule::Int(1..=600_000),
        ),
        ("udp.net_update_hz", Rule::Int(1..=100)),
        // every official ClientReceiveLocalizedMessage carries Switch 4 (P9-509)
        ("udp.localized_message.switch", is(4)),
        ("udp.server_tick_hz", Rule::Int(1..=120)),
        ("udp.packet.magic_header_bits", is(0)),
        ("udp.packet.internal_ack", is(false)),
        ("udp.packet.server_sends_frame_time", Rule::Bool),
        ("udp.packet.connection_termination_bits", is(2)),
        ("udp.packet.handshake_termination_bits", is(1)),
        ("udp.packet.keep_alive_ms", Rule::Int(1..=10_000)),
        ("udp.packet.reset_history_words", is(8)),
        ("udp.packet.server_session_id", is(0)),
        // The UDP join (Task 33).
        ("udp.net_driver.min_client_rate", is(1800)),
        (
            "udp.net_driver.max_client_rate",
            Rule::Int(1800..=10_000_000),
        ),
        (
            "udp.date_time.unix_epoch_ticks",
            is(621_355_968_000_000_000_i64),
        ),
        ("udp.date_time.ticks_per_ms", is(10_000)),
        ("udp.level.persistent_level_name", is("PersistentLevel")),
        ("udp.netguid.default_object_prefix", is("Default__")),
        ("udp.join.hud_class", Rule::Name),
        ("udp.game_state.game_mode_class", Rule::Name),
        ("udp.game_state.spectator_class", Rule::Name),
        ("udp.game_state.match_state_in_progress", is("InProgress")),
        ("udp.world_settings.world_gravity_z", is(-980.0)),
        // Level NPCs (Phase 1 Task 35).
        ("udp.npc.placed_is_spawned", is(false)),
        // Gathering nodes (Phase 5 Task 1c): placed in this build, spawned from 2026-12-17 on.
        ("udp.gathering_node.placed_is_spawned", is(false)),
        (
            "udp.gathering_node.class_package_dir",
            is("/Game/MMO/MMOObje/MineObjects"),
        ),
        ("udp.npc.behavior_component_name", is("BehaviorComponent")),
        ("udp.npc.behavior_component_class", Rule::Name),
        // Phase 3 Task 1 (K136): the PlayerController's social component and the zone-entry text.
        ("udp.pc.social_component_name", is("SocialSystemComponent")),
        ("udp.zone_entry_message_prefix", is("You have entered ")),
        ("tcp.actor.player_list_selector", is(0)),
        // Phase 2 Task 25: the s2c 0x05 selectors of a town return and an in-zone gate (observed).
        ("tcp.teleport.town_selector", is(3)),
        ("tcp.teleport.gate_selector", is(1)),
        // Phase 5 Task 18: the quest window's teleport (observed 2026-12-22).
        ("tcp.teleport.quest_slot_selector", is(1)),
        // The level-range gate refusal's text (observed, official session 2 frame 20903).
        (
            "tcp.write_log.gate_level_text",
            is("You are not allowed to enter this gate at your current level Min=%d / Max=%d"),
        ),
        // The line of a cast whose buff kind already runs (observed, recordings of 2026-12-12 and 2026-12-22).
        (
            "tcp.write_log.buff_active_text",
            is("The skill is already in the active."),
        ),
        // The refusal line of an item outside its levels (the client's own locres text; that the server sends it
        // is guessed).
        (
            "tcp.write_log.item_level_text",
            is("Your level= %d must be Minimum =%d  Maximum= %d !!"),
        ),
        // The town return's re-use window (observed, session-3 proxy capture 2026-12-10 22:05).
        ("tcp.teleport.town_return_window_ms", is(3000)),
        // Phase 2 Task 29: the s2c 0x05 selector of a GM move inside the zone (guessed).
        ("tcp.teleport.gm_selector", is(1)),
        ("tcp.position_broadcast.actor_kind_player", is(0)),
        ("tcp.position_broadcast.actor_kind_monster", is(1)),
        // Phase 3 Task 24: the combat records (s2c 0x15/0x02, s2c 0x06).
        ("tcp.name_message.scope_self", is(0)),
        ("tcp.name_message.scope_actor", is(1)),
        ("tcp.name_message.registry_monster", is(0)),
        ("tcp.name_message.registry_player", is(1)),
        ("tcp.name_message.float_text_normal", is(0)),
        ("tcp.attack_event.kind_melee", is(1)),
        ("tcp.attack_event.unlock_value", is(1)),
        ("tcp.basic_attack.request_flag_captured", is(1)),
        ("tcp.skill_cast_phase.secondary_target_present", is(1)),
        ("tcp.skill_cast_phase.secondary_target_self", is(2)),
        ("tcp.bp_update.slot_flag_buff_end", is(4)),
        ("tcp.bp_update.slot_flag_over_time_end", is(3)),
        ("tcp.magic_type4.stun_captured", is(1)),
        ("tcp.ai_play_montage.actor_realm_monster", is(1)),
        ("tcp.ai_play_montage.type_basic_attack", is(5)),
        // An item shown in the chat (Phase 4 Task 35): docs/phase-4 G-P4-172.
        ("tcp.chat_item_link.item_type", is(17)),
        ("tcp.chat_item_link.channel_say", is(16)),
        ("tcp.chat_item_link.channel_yell", is(17)),
        ("tcp.client_report.nothing_found", is("CLEAN")),
        // Phase 6 Task 5: the item shown to a party, a clan and an alliance.
        ("tcp.chat_item_link.channel_party", is(18)),
        ("tcp.chat_item_link.channel_clan", is(19)),
        ("tcp.chat_item_link.channel_alliance", is(9)),
        ("tcp.chat_item_link.longest_text", is(100)),
        ("tcp.chat_item_link.interval_s", is(20)),
        (
            "tcp.chat_item_link.text.too_soon",
            is("You tried to item share system within 20 sec. Wait for {0} sec."),
        ),
        ("tcp.smoothsync.flag_position", is(1)),
        ("tcp.smoothsync.flag_rotation", is(2)),
        ("tcp.smoothsync.flag_velocity", is(8)),
        ("tcp.smoothsync.flag_movement_mode", is(32)),
        ("tcp.smoothsync.flag_at_position_rest", is(64)),
        ("tcp.smoothsync.flag_at_rotation_rest", is(128)),
        ("tcp.smoothsync.velocity_byte_zero", is(128)),
        ("tcp.smoothsync.velocity_step_cm_s", is(19.68504)),
        ("tcp.smoothsync.velocity_max_cm_s", is(2500)),
        ("tcp.actor.player_list_tail_kind", is(3)),
        ("tcp.actor.player_list_tail_kind_blinking", is(0)),
        ("udp.npc.character_movement_active", is(true)),
        ("udp.pawn.character_movement_active", is(true)),
        ("udp.pawn.movement_mode", Rule::OneOf(&["MOVE_Walking"])),
        ("udp.npc.movement_mode", Rule::OneOf(&["MOVE_Walking"])),
        ("udp.join.network_voice_enabled", Rule::Bool),
        ("udp.join.restart_rotation", Rule::OneOf(&["zero"])),
        ("udp.join.restart_reset_camera", is(true)),
        ("udp.view_target.blend_time_s", is(0.0)),
        ("udp.view_target.blend_function", is("VTBlend_Cubic")),
        ("udp.view_target.blend_exp", is(2.0)),
        ("udp.view_target.lock_outgoing", is(false)),
        // Relevancy of the class default objects (Phase 2 Task 16, R-01); a typo must not pass.
        (
            "udp.relevancy.modular_player_character_c.net_cull_distance_sq",
            is(64000000),
        ),
        (
            "udp.relevancy.modular_player_character_c.always_relevant",
            is(false),
        ),
        (
            "udp.relevancy.modular_player_character_c.only_relevant_to_owner",
            is(false),
        ),
        (
            "udp.relevancy.modular_player_character_c.net_update_frequency",
            is(5.0),
        ),
        (
            "udp.relevancy.modular_player_character_c.net_priority",
            is(3.0),
        ),
        (
            "udp.relevancy.mmo_player_state_c.net_cull_distance_sq",
            is(64000000),
        ),
        (
            "udp.relevancy.mmo_player_state_c.always_relevant",
            is(false),
        ),
        (
            "udp.relevancy.mmo_player_state_c.only_relevant_to_owner",
            is(true),
        ),
        (
            "udp.relevancy.mmo_player_state_c.net_update_frequency",
            is(2.0),
        ),
        ("udp.relevancy.mmo_player_state_c.net_priority", is(3.0)),
        ("udp.relevancy.npc_c.net_cull_distance_sq", is(64000000)),
        ("udp.relevancy.npc_c.always_relevant", is(false)),
        ("udp.relevancy.npc_c.only_relevant_to_owner", is(false)),
        ("udp.relevancy.npc_c.net_update_frequency", is(5.0)),
        ("udp.relevancy.npc_c.net_priority", is(3.0)),
        // The spawned NPCs' archetype (Phase 3 Task 17, R3-05).
        (
            "udp.relevancy.bp_npc_base_c.net_cull_distance_sq",
            is(64000000),
        ),
        ("udp.relevancy.bp_npc_base_c.net_update_frequency", is(5.0)),
        (
            "udp.relevancy.bp_npc_base_c.min_net_update_frequency",
            is(2.0),
        ),
        ("udp.relevancy.bp_npc_base_c.net_priority", is(3.0)),
        ("udp.relevancy.bp_npc_base_c.net_load_on_client", is(false)),
        ("udp.relevancy.bp_npc_base_c.always_relevant", is(false)),
        (
            "udp.relevancy.bp_npc_base_c.only_relevant_to_owner",
            is(false),
        ),
        // The loot box (Phase 3 Task 30): read live from Default__DropBox_C on 17.0.0, equal to the
        // AActor defaults (RE-live-results A2, G-P3-37, P9-118).
        (
            "udp.relevancy.drop_box_c.net_cull_distance_sq",
            is(225000000),
        ),
        ("udp.relevancy.drop_box_c.net_update_frequency", is(100.0)),
        ("udp.relevancy.drop_box_c.always_relevant", is(false)),
        ("udp.relevancy.drop_box_c.only_relevant_to_owner", is(false)),
        // The gathering nodes (Phase 5 Task 15b): 60 m observed, the rate the AActor default.
        (
            "udp.relevancy.native_object_base_actor_c.net_cull_distance_sq",
            is(36000000),
        ),
        (
            "udp.relevancy.native_object_base_actor_c.net_update_frequency",
            is(100.0),
        ),
        (
            "udp.relevancy.native_object_base_actor_c.always_relevant",
            is(false),
        ),
        (
            "udp.relevancy.native_object_base_actor_c.only_relevant_to_owner",
            is(false),
        ),
        // The bases of Titan's Arena (RE-TA-1, RE-TA-6): the AActor defaults until a live read.
        (
            "udp.relevancy.five_clans_town_arena_c.net_cull_distance_sq",
            is(225000000),
        ),
        (
            "udp.relevancy.five_clans_town_arena_c.net_update_frequency",
            is(100.0),
        ),
        (
            "udp.relevancy.five_clans_town_arena_c.always_relevant",
            is(false),
        ),
        (
            "udp.relevancy.five_clans_town_arena_c.only_relevant_to_owner",
            is(false),
        ),
        // The castle war's doors (CW-DOOR): BP_NPC_Base_C's values, their sibling's, until a live read.
        (
            "udp.relevancy.bp_castle_defense_war_interactable_door_c.net_cull_distance_sq",
            is(64000000),
        ),
        (
            "udp.relevancy.bp_castle_defense_war_interactable_door_c.net_update_frequency",
            is(5.0),
        ),
        (
            "udp.relevancy.bp_castle_defense_war_interactable_door_c.always_relevant",
            is(false),
        ),
        (
            "udp.relevancy.bp_castle_defense_war_interactable_door_c.only_relevant_to_owner",
            is(false),
        ),
        // The Death Valley portal gates and the monument (Phase 11 BATCH21-L, read live in 17.0.1).
        (
            "udp.relevancy.bp_portal_gate_c.net_cull_distance_sq",
            is(144000000),
        ),
        (
            "udp.relevancy.bp_portal_gate_c.net_update_frequency",
            is(5.0),
        ),
        (
            "udp.relevancy.bp_portal_gate_c.net_load_on_client",
            is(false),
        ),
        ("udp.relevancy.bp_portal_gate_c.always_relevant", is(false)),
        (
            "udp.relevancy.bp_portal_gate_c.only_relevant_to_owner",
            is(false),
        ),
        (
            "udp.relevancy.roco_moniment_base_c.net_cull_distance_sq",
            is(64000000),
        ),
        (
            "udp.relevancy.roco_moniment_base_c.net_update_frequency",
            is(5.0),
        ),
        (
            "udp.relevancy.roco_moniment_base_c.always_relevant",
            is(false),
        ),
        (
            "udp.relevancy.roco_moniment_base_c.only_relevant_to_owner",
            is(false),
        ),
        // The pet (Phase 4 Task 13): its super class's values until a live read.
        ("udp.relevancy.pet_c.net_cull_distance_sq", is(64000000)),
        ("udp.relevancy.pet_c.net_update_frequency", is(5.0)),
        ("udp.relevancy.pet_c.always_relevant", is(false)),
        ("udp.relevancy.pet_c.only_relevant_to_owner", is(false)),
        (
            "udp.relevancy.merchant_proxy_lite_c.net_cull_distance_sq",
            is(225000000),
        ),
        (
            "udp.relevancy.merchant_proxy_lite_c.always_relevant",
            is(false),
        ),
        (
            "udp.relevancy.merchant_proxy_lite_c.only_relevant_to_owner",
            is(false),
        ),
        (
            "udp.relevancy.merchant_proxy_lite_c.net_update_frequency",
            is(100.0),
        ),
        ("udp.relevancy.merchant_proxy_lite_c.net_priority", is(1.0)),
        // The hired merchant (Phase 6 Task 16): its super class BP_NPC_Base_C's values.
        (
            "udp.relevancy.merchant_proxy_c.net_cull_distance_sq",
            is(64000000),
        ),
        (
            "udp.relevancy.merchant_proxy_c.net_update_frequency",
            is(5.0),
        ),
        (
            "udp.relevancy.merchant_proxy_c.min_net_update_frequency",
            is(2.0),
        ),
        ("udp.relevancy.merchant_proxy_c.net_priority", is(3.0)),
        (
            "udp.relevancy.merchant_proxy_c.net_load_on_client",
            is(false),
        ),
        ("udp.relevancy.merchant_proxy_c.always_relevant", is(false)),
        (
            "udp.relevancy.merchant_proxy_c.only_relevant_to_owner",
            is(false),
        ),
        (
            "udp.relevancy.social_game_state_c.always_relevant",
            is(true),
        ),
        ("udp.relevancy.world_settings.always_relevant", is(true)),
        // ChannelSpesificRulesData.ChannelId as officially sent (official-align, R-06 #2).
        ("udp.channel_rules.channel_id", is(1)),
        // BeaconTeleportUser.ZoneKanalID as officially sent (Task 27, R-05 #3).
        ("udp.teleport.zone_kanal_id", is(1)),
        ("udp.gold_change.type_spent", is(1)),
        ("udp.gold_change.type_sale", is(2)),
        // The loot answers of the official session 2026-12-12 (Phase 3 Task 30).
        ("udp.gold_change.type_loot", is(3)),
        ("udp.loot.offered_entry_slot_number", is(-1)),
        ("udp.loot.picket_of_a_pick_up", is(true)),
        // Bags (Phase 4 Task 7): constants and texts of ServerBagProcess_Impl 0x1457B52A0.
        ("udp.bag.tab_slots", is(25)),
        ("udp.bag.last_tab", is(3)),
        ("udp.bag.expansion_item", is(700_011_001)),
        ("udp.bag.material_expansion_item", is(700_012_001)),
        ("udp.bag.crafted_expansion_item", is(700_013_001)),
        ("udp.bag.expansion_seconds_per_duration", is(3_600)),
        ("udp.bag.remove_target_slot", is(-1)),
        // Phase 6 Task 5: the answer to a whisper to a player that is not in the game.
        ("udp.whisper.text.not_online", is("Player is not online")),
        ("udp.bag.text.item_not_found", is("Item number not found!")),
        ("udp.bag.text.amount_not_equal", is("Amount not equal!")),
        ("udp.bag.text.too_heavy", is("Item weight is too much!")),
        ("udp.bag.text.item_not_equal", is("Item number not equal!")),
        ("udp.bag.text.max_amount", is("Max Amount!")),
        ("udp.bag.text.only_empty_slot", is("Item only empty slot!")),
        ("udp.bag.text.slot_error", is("Slot Error!")),
        (
            "udp.bag.text.index_not_correct",
            is("Your  item's index is not correct #1"),
        ),
        (
            "udp.bag.text.stackable_only",
            is("You can put only stackable items in this bag."),
        ),
        (
            "udp.bag.text.expansion_full",
            is("Couldn't use Bag Expansion! Slot's are full. #1"),
        ),
        (
            "udp.bag.text.material_expansion_full",
            is("Couldn't use Material Bag Expansion! Slot's are full. #2"),
        ),
        (
            "udp.bag.text.crafted_expansion_full",
            is("Couldn't use Crafted Bag Expansion! Slot's are full. #3"),
        ),
        (
            "udp.bag.text.unknown_expansion",
            is("Unknown Bag Expansion init error! #1"),
        ),
        ("udp.bag.text.bad_item", is("Bad Item #1")),
        (
            "udp.bag.text.invalid_item_slot",
            is("Invalid Item Slot! #3"),
        ),
        ("udp.npc_type.merchant", is(22)),
        ("udp.npc_type.potion_merchant", is(21)),
        ("udp.npc_type.banker", is(31)),
        ("udp.bank.range_cm", is(1_000)),
        ("udp.bank.page_slots", is(32)),
        ("udp.bank.timed_item_kind", is(252)),
        ("udp.bank.gold.refused", is(0)),
        ("udp.bank.gold.withdraw", is(1)),
        ("udp.bank.gold.deposit", is(2)),
        ("udp.bank.text.far_npc", is("Far NPC")),
        // The server's local time on the wire: docs/phase-4/wire-times.md.
        ("udp.date_time.server_local_offset_s", is(10_800)),
        ("udp.bank.text.busy", is("You are busy right now!")),
        (
            "udp.bank.text.bank_index",
            is("Your bank item's index is not correct"),
        ),
        (
            "udp.bank.text.bag_index",
            is("Your bag item's index is not correct"),
        ),
        (
            "udp.bank.text.count",
            is("Your inventory item count is not correct"),
        ),
        ("udp.bank.text.item_not_found", is("Item number not found!")),
        ("udp.bank.text.too_heavy", is("Item weight is too much!")),
        ("udp.bank.text.max_limit", is("Item Max Limit!")),
        ("udp.bank.text.inventory_full", is("Your Inventory is full")),
        ("udp.bank.text.bad_slot", is("Item Bad slot!")),
        ("udp.bank.text.bank_full", is("Your Bank is full")),
        // Cross exchange (Phase 4 Task 11c): docs/phase-4/re-item-services.md.
        // RE8-14: the four texts of WBP_ExchangeItem.ExchangeResult (Client_ExchangeItemRunResult).
        ("udp.exchange_item.result.done", is(0)),
        ("udp.exchange_item.result.busy_or_dead", is(1)),
        ("udp.exchange_item.result.bag_full_or_weight", is(2)),
        ("udp.exchange_item.result.materials_mismatch", is(3)),
        // P11-053: the official server answers 4 to a run on an item without an exchange group.
        ("udp.exchange_item.result.not_a_chest", is(4)),
        ("udp.cross_exchange.result.done", is(0)),
        ("udp.cross_exchange.result.too_soon", is(1)),
        ("udp.cross_exchange.result.unsuccessful", is(2)),
        ("udp.cross_exchange.result.busy", is(4)),
        ("udp.cross_exchange.result.not_equipable", is(5)),
        ("udp.cross_exchange.result.not_enough_gold", is(10)),
        // The answer to a web shop send (Phase 4 Task 31): docs/phase-4/web-shop.md section 8.
        ("udp.web_shop.send_result.sent", is(0)),
        ("udp.web_shop.send_result.not_in_game", is(11)),
        ("udp.web_shop.send_result.no_room", is(12)),
        ("udp.web_shop.send_result.too_heavy", is(13)),
        // Mounts and pets (Phase 4 Task 13): docs/phase-4/re-mount-pet.md.
        // Phase 4 Task 33: the player helper.
        (
            "udp.pc.helper_component_name",
            is("CharacterHelperComponent"),
        ),
        ("udp.helper.magic_puppet_item", is(810_413_000)),
        ("udp.helper.power_up_item", is(810_411_000)),
        ("udp.helper.seconds_per_duration", is(3_600)),
        ("udp.helper.magic_puppet_daily_s", is(64_800)),
        ("udp.helper.power_up_daily_s", is(21_600)),
        // BATCH22-N: the Death Valley centre where the assistant cannot start (K421 (2): the Nation Crystal 65001 and a
        // guessed 100 m radius) and the GM panel's reward buttons.
        ("udp.helper.centre_npc", is(65_001)),
        ("udp.helper.centre_radius_cm", is(10_000)),
        ("udp.gm.reward_type.experience", is(1)),
        ("udp.gm.reward_type.gold", is(2)),
        ("udp.gm.reward_type.battle_points", is(3)),
        ("udp.gm.reward_type.action_points", is(4)),
        ("udp.helper.reset_local_s", is(79_200)),
        ("udp.helper.server_utc_offset_s", is(10_800)),
        (
            "tcp.player_helper.text_no_premium",
            is("ROWA is unavailable for non-Premium and Elite Premium users."),
        ),
        ("tcp.player_helper.text_channel", is("Auto Attack Disabled")),
        (
            "tcp.player_helper.text_no_time",
            is("Auto Attack Wait Minutes"),
        ),
        ("udp.animal.pet_item_kind", is(221)),
        ("udp.animal.mount_item_kind", is(222)),
        ("udp.item.uses_kind", is(255)),
        ("udp.animal.other_item_kind", is(223)),
        ("udp.animal.seconds_per_duration", is(3_600)),
        ("udp.pet.loot_range_cm", is(6_000)),
        // How a pet moves: docs/phase-4/re-mount-pet.md section 24.
        ("udp.pet.follow_speed_cm_s", is(750)),
        ("udp.pet.catch_up_speed_cm_s", is(1_182)),
        ("udp.pet.fetch_speed_cm_s", is(600)),
        ("udp.pet.follow_distance_cm", is(250)),
        ("udp.pet.follow_start_cm", is(500)),
        ("udp.pet.catch_up_distance_cm", is(1_500)),
        ("udp.pet.leash_cm", is(8_000)),
        ("udp.pet.spawn_distance_cm", is(200)),
        ("udp.pet.take_distance_cm", is(350)),
        ("udp.pet.take_delay_ms", is(180)),
        // The Magical Looter (Phase 4 Task 31): docs/phase-4/re-mount-pet.md section 17.
        ("udp.magic_loot.item_slot_code", is(13)),
        ("udp.magic_loot.range_cm", is(3_300)),
        ("udp.crafting.result.done", is(0)),
        ("udp.crafting.result.busy", is(1)),
        ("udp.crafting.result.weight", is(2)),
        ("udp.crafting.result.gold", is(3)),
        ("udp.crafting.result.lost_experience", is(4)),
        ("udp.crafting.result.not_enough_material", is(5)),
        ("udp.crafting.result.missing_material", is(6)),
        ("udp.crafting.result.exchange_failed", is(7)),
        ("udp.crafting.result.profession", is(8)),
        ("udp.crafting.result.inventory_full", is(9)),
        ("udp.crafting.result.gathering", is(10)),
        ("udp.crafting.result.mounted", is(11)),
        ("udp.crafting.result.not_started", is(12)),
        ("udp.crafting.result.too_early", is(13)),
        ("udp.crafting.result.cooldown", is(14)),
        ("udp.crafting.result.character_level", is(15)),
        ("udp.crafting.xp_manipulation.set", is(1)),
        ("udp.crafting.xp_manipulation.change", is(2)),
        ("udp.crafting.start_time_percent", is(75)),
        ("udp.dismantle.result.done", is(0)),
        ("udp.dismantle.result.bad_request", is(1)),
        ("udp.dismantle.result.rule_off", is(2)),
        ("udp.dismantle.result.not_allowed", is(5)),
        ("udp.dismantle.result.other_quality", is(6)),
        ("udp.dismantle.result.gold", is(7)),
        ("udp.dismantle.result.weight", is(8)),
        ("udp.dismantle.result.inventory_full", is(9)),
        ("udp.dismantle.result.not_removed", is(10)),
        ("udp.dismantle.result.busy", is(13)),
        // Player trade (Phase 4 Task 10): docs/phase-4/re-player-trade.md.
        ("udp.trade.request_range_cm", is(1_000)),
        ("udp.trade.refused_item_a", is(810_410_700)),
        ("udp.trade.refused_item_b", is(810_410_800)),
        ("udp.trade.offer_slots", is(12)),
        ("udp.trade.side.refused", is(0)),
        ("udp.trade.side.own", is(1)),
        ("udp.trade.side.partner", is(2)),
        // The event trade windows' states of ReadyDecideClinetSend (K398 (4), RE-C7-1, RE-C7-2).
        ("udp.trade.ready.own_ok", is(1)),
        ("udp.trade.ready.partner_ok", is(2)),
        ("udp.trade.ready.own_ready", is(3)),
        ("udp.trade.ready.partner_ready", is(4)),
        ("udp.trade.ready.ready_phase", is(5)),
        ("udp.trade.cancel.own", is(1)),
        ("udp.trade.cancel.partner", is(2)),
        ("udp.trade.cancel.request", is(3)),
        ("udp.trade.request_timeout_s", is(30)),
        ("udp.trade.request_cooldown_ms", is(2_000)),
        (
            "udp.trade.text.blocked",
            is("Trade request has been blocked."),
        ),
        (
            "udp.trade.text.no_room",
            is("The trade cannot be completed: not enough room or carrying capacity."),
        ),
        // Item upgrade (Phase 4 Task 11b): docs/phase-4/re-upgrade.md.
        ("udp.upgrade.type_commit", is(1)),
        ("udp.upgrade.type_preview", is(2)),
        ("udp.upgrade.anvil_fx_fail", is(0)),
        ("udp.upgrade.anvil_fx_success", is(1)),
        ("udp.upgrade.cooldown_s", is(1)),
        ("udp.upgrade.free_weight", is(10)),
        ("udp.upgrade.anvil_range_cm", is(1_500)),
        ("udp.upgrade.item.refinement_scroll", is(379_256_000)),
        ("udp.upgrade.item.refined_upgrade_scroll", is(379_257_000)),
        ("udp.upgrade.item.restoration_scroll", is(379_261_000)),
        ("udp.upgrade.item.arcana_scroll", is(810_411_200)),
        ("udp.upgrade.item.guaranteed_scroll", is(810_419_000)),
        ("udp.upgrade.item.lucky_charm", is(379_258_000)),
        (
            "udp.upgrade.item.guaranteed_refined_scroll",
            is(810_420_000),
        ),
        ("udp.upgrade.item.relic_pass_coupon", is(810_421_000)),
        // Account authority (Phase 2 Task 15, G-P2-25).
        ("tcp.authority.client_gm_value", is(0)),
        ("tcp.authority.carriers_must_agree", is(true)),
        ("socketio.url_source", Rule::OneOf(&["tcp-zone-info"])),
        // Side services decided in Phase 1 Task 5 (G-P1-10, K93, K94 P11).
        ("socketio.subevent.port", is(8435)),
        ("socketio.subevent.host", Rule::Name),
        // K417: the client's salt of the auction socket's registration hash (P9-592) is no fact; it is the
        // operator's RO_CHAT_SALT.
        ("socketio.subevent.tls", Rule::Bool),
        (
            "socketio.subevent.transport",
            Rule::OneOf(&["socket.io-v4-websocket"]),
        ),
        (
            "socketio.subevent.connect_time",
            Rule::OneOf(&["unconfirmed", "login", "in-game"]),
        ),
        ("socketio.subevent.events_c2s", Rule::Name),
        ("socketio.subevent.events_s2c", Rule::Name),
        ("socketio.subevent.on_connect_emit", Rule::Name),
        (
            "socketio.subevent.payload.Client_SubEventAuthResult",
            Rule::Name,
        ),
        ("socketio.subevent.payload.Client_SubEventList", Rule::Name),
        ("socketio.subevent.reply.Server_LuckyDrawOpen", Rule::Name),
        ("socketio.subevent.reply.Server_LuckyDrawClose", Rule::Name),
        (
            "socketio.subevent.reply.Server_LuckyDrawSession",
            Rule::Name,
        ),
        (
            "socketio.subevent.reply.Server_LuckyDrawCleanSession",
            Rule::Name,
        ),
        ("socketio.game_events.port", is(3492)),
        ("socketio.game_events.host", Rule::Name),
        ("socketio.game_events.tls", is(false)),
        (
            "socketio.game_events.transport",
            Rule::OneOf(&["socket.io-v4-websocket"]),
        ),
        (
            "socketio.game_events.connect_time",
            Rule::OneOf(&["unconfirmed", "login", "in-game"]),
        ),
        (
            "socketio.game_events.events",
            Rule::OneOf(&["none-cataloged"]),
        ),
        ("socketio.game_events.http_root", Rule::Name),
        ("socketio.clan_http.port", is(8084)),
        ("socketio.clan_http.host", Rule::Name),
        ("socketio.clan_http.tls", Rule::Bool),
        (
            "socketio.clan_http.transport",
            Rule::OneOf(&["https-json-rest"]),
        ),
        (
            "socketio.clan_http.connect_time",
            Rule::OneOf(&["unconfirmed", "login", "in-game"]),
        ),
        ("socketio.clan_http.routes", Rule::Name),
        ("socketio.chat.port", Rule::Int(1..=65_535)),
        ("socketio.auction.port", Rule::Int(1..=65_535)),
        ("socketio.clan.port", Rule::Int(1..=65_535)),
        ("socketio.chat.port_alt", Rule::Int(1..=65_535)),
        ("socketio.auction.port_alt", Rule::Int(1..=65_535)),
        ("socketio.clan.port_alt", Rule::Int(1..=65_535)),
        ("socketio.chat.host", is("chat.riseonlineworld.com")),
        ("socketio.auction.host", is("auction.riseonlineworld.com")),
        ("socketio.clan.host", is("clan.riseonlineworld.com")),
        ("socketio.subevent.http_root", Rule::Name),
        ("socketio.clan_http.http_root", Rule::Name),
        ("socketio.clan_http.clan_list", Rule::Name),
        ("socketio.clan_http.unknown_clan_name", Rule::Name),
        ("socketio.clan.handshake_login.seek_open", is(0)),
        ("socketio.clan_http.list_route", Rule::Name),
        ("socketio.clan_http.clan_route_prefix", Rule::Name),
        // the dungeon window's entry flag: 0 asks the price of an entry, 1 has it (P9-502)
        ("socketio.clan.dungeon.guild_boss", Rule::Int(0..=1)),
        // the create-clan window's join rule: the selected index of its combo box (RE-2.2)
        ("socketio.clan.application_type.join", is(0)),
        ("socketio.clan.application_type.request", is(1)),
        ("socketio.clan.application_type.decline", is(2)),
        // guessed prices (K384 (5)): a count of scrolls, an amount of donated Rise Cash
        (
            "socketio.clan.name_change.price",
            Rule::Int(1..=i64::from(i32::MAX)),
        ),
        (
            "socketio.clan.nation_change.price",
            Rule::Int(1..=i64::from(i32::MAX)),
        ),
        ("pawn.movement.max_walk_speed_cm_per_s", is(450)),
        ("pawn.movement.max_player_walk_speed_cm_per_s", is(150)),
        // The player pawn's vertical movement, read live (RE8-9; the interim vertical bound of K397 (2)).
        ("pawn.movement.max_step_height_cm", is(45)),
        ("pawn.movement.jump_z_velocity_cm_per_s", is(210)),
        ("pawn.movement.gravity_cm_per_s2", is(980)),
        ("pawn.movement.run_base", Rule::OneOf(PAWN_SPEED_FIELDS)),
        ("pawn.movement.walk_base", Rule::OneOf(PAWN_SPEED_FIELDS)),
    ]
}

/// The speed fields of the pawn's movement component that a movement mode can take its base from.
const PAWN_SPEED_FIELDS: &[&str] = &["MaxWalkSpeed", "MaxPlayerWalkSpeed"];

/// The speed in cm/s of the movement component field that `pawn.movement.<base_key>` names.
fn pawn_base_speed(c: &Catalog, base_key: &str) -> i64 {
    let field = fact(c, base_key).value.as_str().unwrap();
    let speed_key = match field {
        "MaxWalkSpeed" => "pawn.movement.max_walk_speed_cm_per_s",
        "MaxPlayerWalkSpeed" => "pawn.movement.max_player_walk_speed_cm_per_s",
        other => panic!("{base_key} names the unknown field {other}"),
    };
    fact(c, speed_key).value.as_integer().unwrap()
}

/// Run and walk take their base from different fields, and running is the faster mode (K93, K96).
#[test]
fn run_base_is_faster_than_walk_base() {
    let c = catalog();
    let run = pawn_base_speed(&c, "pawn.movement.run_base");
    let walk = pawn_base_speed(&c, "pawn.movement.walk_base");
    assert!(
        run > walk,
        "run base {run} cm/s is not faster than walk base {walk} cm/s"
    );
}

fn catalog() -> Catalog {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalog");
    load(&root, &b("2026-12-04")).unwrap()
}

fn fact<'c>(c: &'c Catalog, key: &str) -> &'c Fact {
    c.facts
        .iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("missing fact {key}"))
}

#[test]
fn phase0_facts_present_and_not_guessed() {
    let c = catalog();
    for k in [
        "tcp.zlib.mode",
        "tcp.zlib.level",
        "tcp.zlib.inflate_window_bits",
        "tcp.zlib.persistent_stream",
        "tcp.zlib.client_send_min_body",
        "tcp.cipher.key_md5_input",
        "tcp.cipher.nonce_opcode",
        "tcp.cipher.nonce_len",
        "tcp.frame.stx",
        "tcp.frame.etx",
        "tcp.frame.len",
        "tcp.port_offset",
        "lz4.usage",
        "http.jwt.byte_exact_required",
        "http.login.password_form",
        "udp.netguid.scope",
        "udp.token.wire",
        "udp.net_update_hz",
    ] {
        assert_ne!(
            fact(&c, k).meta.status,
            Status::Guessed,
            "{k} cannot remain guessed"
        );
    }
}

#[test]
fn values_have_the_documented_type_and_vocabulary() {
    let c = catalog();
    for (key, rule) in rules() {
        let value = &fact(&c, key).value;
        assert!(rule.accepts(value), "{key} = {value} is not allowed");
    }
}

#[test]
fn every_fact_has_a_rule() {
    let c = catalog();
    let ruled: BTreeSet<_> = rules().into_iter().map(|(key, _)| key).collect();
    let present: BTreeSet<_> = c.facts.iter().map(|f| f.key.as_str()).collect();
    assert_eq!(present, ruled);
}

/// K417: the client's salt of the chat and auction sockets' hashes is a secret of the deployment
/// (`RO_CHAT_SALT`), so no fact carries it and no generated constant holds it.
#[test]
fn the_chat_salt_is_no_fact() {
    let c = catalog();
    assert!(
        c.facts
            .iter()
            .all(|f| !f.key.contains("registration_hash_salt")),
        "the chat/auction salt is RO_CHAT_SALT alone (K417)"
    );
    // Vacuum guard: the side services' facts are read.
    assert!(c.facts.iter().any(|f| f.key.starts_with("socketio.")));
}

/// The value is only fixed if the key order of the header matters.
#[test]
fn header_order_is_recorded_if_jwt_bytes_matter() {
    let c = catalog();
    let required = fact(&c, "http.jwt.byte_exact_required").value.as_bool();
    let recorded = c.facts.iter().any(|f| f.key == "http.jwt.header_order");
    assert_eq!(required, Some(recorded));
}

/// The markers are byte sequences; read in the recorded order they give `74 19` and `19 74`.
#[test]
fn frame_markers_give_the_bytes_on_the_wire() {
    let c = catalog();
    assert_eq!(
        fact(&c, "tcp.frame.marker_byte_order").value.as_str(),
        Some("be")
    );
    let bytes = |key| {
        let marker = fact(&c, key).value.as_integer().unwrap();
        u16::try_from(marker).unwrap().to_be_bytes()
    };
    assert_eq!(bytes("tcp.frame.stx"), [0x74, 0x19]);
    assert_eq!(bytes("tcp.frame.etx"), [0x19, 0x74]);
}

/// K94 P3: every phase 1 server-to-client TCP message has a per-build frame kind, each kind is one
/// of the three the writer supports, and every kind belongs to such a message, to one that left
/// phase 1 (K112), or to a phase 2 message that got its kind with its writer
/// (`catalog/tcp/frame_types.toml`).
#[test]
fn every_phase_1_s2c_message_has_a_known_frame_kind() {
    // The frame kinds were taken from the Phase 1 login capture. The s2c messages of that capture
    // that later phases own (K112 implementation matrix, Task 39b) keep theirs. A later phase adds
    // the kind of a message it sends: guessed when no capture holds it, observed from a later
    // capture otherwise (ADDED_LATER).
    const ADDED_LATER: [&str; 42] = [
        // Phase 2 gate level text: s2c 0x27/0x15 write_log_from_server, captured (observed: cipher).
        "TCP_FRAME_TYPE_WRITE_LOG_FROM_SERVER",
        // Phase 2 Task 25: s2c 0x38 town_teleport_reject, never captured (guessed: cipher).
        "TCP_FRAME_TYPE_TOWN_TELEPORT_REJECT",
        // Phase 2 Task 23: s2c 0x24 actor_max_walk_speed_set, never captured (guessed: plain).
        "TCP_FRAME_TYPE_ACTOR_MAX_WALK_SPEED_SET",
        // Phase 3 Task 19: s2c 0x30/0x01 inventory_move_stack_result, captured without its frame
        // type (guessed: cipher).
        "TCP_FRAME_TYPE_INVENTORY_MOVE_STACK_RESULT",
        // Phase 3 Task 19: s2c 0x30/0x00 inventory_refresh, never captured (guessed: cipher).
        "TCP_FRAME_TYPE_INVENTORY_REFRESH",
        // Phase 3 Task 22: s2c 0x29/0x01 equip_item_result and 0x29/0x03 unequip_item_result,
        // captured with their frame type in D4-D (observed: cipher).
        "TCP_FRAME_TYPE_EQUIP_ITEM_RESULT",
        "TCP_FRAME_TYPE_UNEQUIP_ITEM_RESULT",
        // Phase 3 Task 22: s2c 0x34/0x00 captured without its frame type, 0x34/0x01 never
        // captured (guessed: cipher).
        "TCP_FRAME_TYPE_ITEM_DURABILITY_UPDATE_SELF",
        "TCP_FRAME_TYPE_ITEM_DURABILITY_UPDATE_ACTOR",
        // Phase 3 Task 24: s2c 0x15/0x02 name_message_hp_2 (observed: cipher, the recordings read
        // with their frame type) and s2c 0x06 player_attack_event (guessed: plain).
        "TCP_FRAME_TYPE_NAME_MESSAGE_HP_2",
        "TCP_FRAME_TYPE_PLAYER_ATTACK_EVENT",
        // Phase 3 Task 25: s2c 0x20 magic_attack_result (observed: cipher, the prototype's reply
        // plan), s2c 0x25/0x01 magic_type3_time_damage_self (captured without its frame type) and
        // s2c 0x81/0x03 magic_trigger_update_charge (never captured; both guessed: cipher).
        "TCP_FRAME_TYPE_MAGIC_ATTACK_RESULT",
        "TCP_FRAME_TYPE_MAGIC_TYPE3_TIME_DAMAGE_SELF",
        "TCP_FRAME_TYPE_MAGIC_TRIGGER_UPDATE_CHARGE",
        // Phase 4 Task 38c: s2c 0x25/0x02 magic_type3_stun_actor (never captured, guessed: plain).
        "TCP_FRAME_TYPE_MAGIC_TYPE3_STUN_ACTOR",
        // Phase 3 Task 28: s2c 0x23 magic_type4_damage and 0x08/0x03 party_member_status_update
        // (observed: plain, the prototype's reply plan) and 0x11 bp_u8_u32_u8_update (observed:
        // cipher, the official recordings).
        "TCP_FRAME_TYPE_MAGIC_TYPE4_DAMAGE",
        "TCP_FRAME_TYPE_BP_U8_U32_U8_UPDATE",
        "TCP_FRAME_TYPE_PARTY_MEMBER_STATUS_UPDATE",
        // Phase 3 Task 25b: s2c 0x21 magic_attack_arrow_apply (captured without its frame type,
        // guessed: plain).
        "TCP_FRAME_TYPE_MAGIC_ATTACK_ARROW_APPLY",
        // Phase 3 final review (G-P3-70): s2c 0x26 ai_play_montage (captured without its frame
        // type, guessed: plain).
        "TCP_FRAME_TYPE_AI_PLAY_MONTAGE",
        // Phase 4 Task 23: s2c 0x10 stealth_skill_notice (never captured, guessed: cipher like
        // 0x11) and s2c 0x16 skill_lock_removed_broadcast (captured without its frame type,
        // guessed: plain).
        "TCP_FRAME_TYPE_STEALTH_SKILL_NOTICE",
        "TCP_FRAME_TYPE_SKILL_LOCK_REMOVED_BROADCAST",
        // Phase 4 Task 13: s2c 0x33 player_change_mount (never captured, guessed: plain).
        "TCP_FRAME_TYPE_PLAYER_CHANGE_MOUNT",
        // Phase 4 Task 33: s2c 0x83 player_helper_start_result (observed).
        "TCP_FRAME_TYPE_PLAYER_HELPER_START_RESULT",
        // Phase 4 Task 35: s2c 0x27/0x29 chat_item_link (never captured, guessed: cipher).
        "TCP_FRAME_TYPE_CHAT_ITEM_LINK",
        // Phase 6 Task 10: s2c 0x27/0x17 clan_membership_set (never captured, guessed: plain).
        "TCP_FRAME_TYPE_CLAN_MEMBERSHIP_SET",
        // Phase 6 Task 8: s2c 0x27/0x30 party_seeking_set (guessed: plain).
        "TCP_FRAME_TYPE_PARTY_SEEKING_SET",
        // Phase 5 Task 7: s2c 0x08 party_membership_set (observed: plain).
        "TCP_FRAME_TYPE_PARTY_MEMBERSHIP_SET",
        // Phase 5 Task 3: the two results of a rune socket (never captured, guessed: cipher).
        "TCP_FRAME_TYPE_RUNE_SOCKET_RESULT_FAILURE",
        "TCP_FRAME_TYPE_RUNE_SOCKET_RESULT_SUCCESS",
        // Phase 7 Tasks 6 and 14: the two records of an event and the squad signal (never captured, guessed:
        // cipher).
        "TCP_FRAME_TYPE_EVENT_NOTIFY",
        "TCP_FRAME_TYPE_EVENT_SCORE_UPDATE",
        "TCP_FRAME_TYPE_SQUAD_GAME_SIGNAL",
        // Phase 6 Task 14: s2c 0x84/0x06 actor_merchant_state_update (never captured, guessed: plain).
        "TCP_FRAME_TYPE_ACTOR_MERCHANT_STATE_UPDATE",
        // Phase 6 Task 7: s2c 0x08/0x04 party_member_remove_skill (captured without its frame type,
        // guessed: plain).
        "TCP_FRAME_TYPE_PARTY_MEMBER_REMOVE_SKILL",
        // Phase 6 Task 7: s2c 0x27/0x31 party_target_set (never captured, guessed: plain).
        "TCP_FRAME_TYPE_PARTY_TARGET_SET",
        // Phase 9 (K383, G7): s2c 0x25/0x03 magic_type3_stun_time_damage_actor and 0x81/0x01
        // magic_trigger_update_base (never captured, guessed: cipher).
        "TCP_FRAME_TYPE_MAGIC_TYPE3_STUN_TIME_DAMAGE_ACTOR",
        "TCP_FRAME_TYPE_MAGIC_TRIGGER_UPDATE_BASE",
        // Phase 9 (K383, G8, 4034ff599): s2c 0x08 party_member_equip_duration,
        // party_member_weapon_durations and character_helper_set_target (never captured, guessed).
        "TCP_FRAME_TYPE_PARTY_MEMBER_EQUIP_DURATION",
        "TCP_FRAME_TYPE_PARTY_MEMBER_WEAPON_DURATIONS",
        "TCP_FRAME_TYPE_CHARACTER_HELPER_SET_TARGET",
        // Phase 11 BATCH23-P: s2c 0x81/0x04 magic_trigger_execute (never captured, guessed: cipher).
        "TCP_FRAME_TYPE_MAGIC_TRIGGER_EXECUTE",
    ];
    // Phase 3 Task 16 renamed two of them with their records (skill_damage_hit,
    // skill_use_actor_flag).
    const MOVED_OUT_OF_PHASE_1: [&str; 7] = [
        "TCP_FRAME_TYPE_ACTOR_INIT_TRANSFORM",
        "TCP_FRAME_TYPE_ACTOR_SKILL_EFFECT",
        "TCP_FRAME_TYPE_ACTOR_SPAWN_COMPACT_REMOTE_LIST",
        "TCP_FRAME_TYPE_ACTOR_STATE_FLAG_BROADCAST",
        "TCP_FRAME_TYPE_EQUIP_ITEM_VISUAL_MULTICAST",
        "TCP_FRAME_TYPE_POSITION_SMOOTHSYNC_BROADCAST",
        "TCP_FRAME_TYPE_SKILL_CAST_PHASE_BROADCAST",
    ];
    use ro_codegen::model::{ConstValue, Dir};
    let c = catalog();
    let kinds: BTreeSet<_> = c
        .constants
        .iter()
        .filter(|k| k.name.starts_with("TCP_FRAME_TYPE_"))
        .map(|k| {
            let known = matches!(&k.value, Some(ConstValue::Str(s))
                if ["cipher", "plain", "compressed"].contains(&s.as_str()));
            assert!(
                known,
                "{} = {:?} is not cipher, plain or compressed",
                k.name, k.value
            );
            k.name.as_str()
        })
        .collect();
    let messages: BTreeSet<_> = c
        .tcp
        .iter()
        .flat_map(|op| op.sub_opcodes.iter().map(move |m| (op, m)))
        .filter(|(op, m)| m.direction == Dir::S2C && m.phase.or(op.phase) == Some(1))
        .map(|(_, m)| format!("TCP_FRAME_TYPE_{}", m.name.to_uppercase()))
        .collect();
    assert!(!messages.is_empty(), "no phase 1 s2c message");
    let mut expected: BTreeSet<_> = messages.iter().map(String::as_str).collect();
    expected.extend(MOVED_OUT_OF_PHASE_1);
    expected.extend(ADDED_LATER);
    assert_eq!(
        kinds, expected,
        "frame kinds and the phase 1 s2c messages plus those moved out of phase 1 differ"
    );
}

/// G-Q-37: the frame kind of each s2c message is generated (`TcpMessage::frame_type` in
/// `tcp/mod.rs`), not written by hand over the constants: every s2c message with a codec and a
/// `TCP_FRAME_TYPE_<MESSAGE>` constant has its arm, and no other arm exists.
#[test]
fn the_generated_frame_type_table_covers_every_s2c_message_with_a_frame_kind() {
    use ro_codegen::generate::generate_to_string;
    use ro_codegen::model::ConstValue;
    let c = catalog();
    let generated = generate_to_string(&c).unwrap();
    let code = &generated.rust["tcp/mod.rs"];
    let marker = "Some(crate::constants::";
    let arms: Vec<&str> = code
        .match_indices(marker)
        .map(|(at, _)| {
            let rest = &code[at + marker.len()..];
            let end = rest
                .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))
                .unwrap();
            &rest[..end]
        })
        .collect();
    let arm_set: BTreeSet<&str> = arms.iter().copied().collect();
    assert_eq!(arm_set.len(), arms.len(), "a constant has two arms");
    // The s2c messages with a codec are the variants of `TcpMessage`, documented
    // "`name` (0xNN/.. s2c)." or "`name` (0xNN/.. s2c when …).".
    let enum_body = code
        .split("pub enum TcpMessage {")
        .nth(1)
        .and_then(|rest| rest.split("\n}").next())
        .unwrap();
    let constants: BTreeSet<&str> = c
        .constants
        .iter()
        .filter(|k| k.module.is_none() && matches!(k.value, Some(ConstValue::Str(_))))
        .map(|k| k.name.as_str())
        .collect();
    let expected: BTreeSet<String> = enum_body
        .lines()
        .filter(|line| {
            line.trim_start().starts_with("/// `")
                && (line.ends_with(" s2c).") || line.contains(" s2c when "))
        })
        .filter_map(|line| line.split('`').nth(1))
        .map(|name| format!("TCP_FRAME_TYPE_{}", name.to_uppercase()))
        .filter(|name| constants.contains(name.as_str()))
        // The arms name the Rust constant, whose identifier the generator writes from the catalog name
        // (`ZLIB_ENVELOPE_S2C` becomes `ZLIB_ENVELOPE_S2_C`).
        .map(|name| ro_codegen::ident::screaming(&name).unwrap())
        .collect();
    let expected: BTreeSet<&str> = expected.iter().map(String::as_str).collect();
    // Vacuum guard: messages of every hand-written table the zone had before.
    for sample in [
        "TCP_FRAME_TYPE_PONG",
        "TCP_FRAME_TYPE_LOGIN_RESULT",
        "TCP_FRAME_TYPE_NAME_MESSAGE_HP_2",
        "TCP_FRAME_TYPE_MAGIC_ATTACK_RESULT",
        "TCP_FRAME_TYPE_MAGIC_TYPE4_DAMAGE",
        "TCP_FRAME_TYPE_AI_PLAY_MONTAGE",
        "TCP_FRAME_TYPE_ACTOR_SPAWN_SELF_FULL",
        "TCP_FRAME_TYPE_ZLIB_ENVELOPE_S2_C",
    ] {
        assert!(expected.contains(sample), "{sample} is not expected");
    }
    assert!(
        code.contains("Self::Pong(_) => Some(crate::constants::TCP_FRAME_TYPE_PONG),"),
        "{code}"
    );
    assert_eq!(arm_set, expected);
}

/// R-PROTO-7: the server writes an s2c TCP record only with its frame kind (`tcp_out::framing`; a
/// record without one is dropped without a word). So every s2c record the server may send, `impl`
/// implemented or stub and not marked never_sent, has its `TCP_FRAME_TYPE_<NAME>` text constant in
/// every build layer (`catalog/builds/<build>/tcp/frame_types.toml`).
#[test]
fn every_sendable_s2c_tcp_record_has_a_frame_kind_in_every_build() {
    use ro_codegen::model::{Dir, ImplState};
    let builds: Vec<String> =
        std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalog/builds"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
    // Vacuum guard: the three client builds of the catalog.
    assert!(builds.len() >= 3, "{builds:?}");
    let mut checked = 0;
    let mut missing = Vec::new();
    for build in &builds {
        let c = load(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../catalog"),
            &b(build),
        )
        .unwrap();
        let kinds: BTreeSet<&str> = c
            .constants
            .iter()
            .filter(|k| {
                k.module.is_none() && matches!(k.value, Some(ro_codegen::model::ConstValue::Str(_)))
            })
            .map(|k| k.name.as_str())
            .collect();
        for opcode in &c.tcp {
            for m in &opcode.sub_opcodes {
                let sendable = m.direction == Dir::S2C
                    && matches!(m.impl_state, Some(ImplState::Implemented | ImplState::Stub))
                    && m.never_sent.is_none();
                if !sendable {
                    continue;
                }
                let name = format!("TCP_FRAME_TYPE_{}", m.name.to_uppercase());
                if !kinds.contains(name.as_str()) {
                    missing.push(format!("{build}: 0x{:02x} {}", opcode.id, m.name));
                }
                checked += 1;
            }
        }
    }
    assert_eq!(missing, [] as [&str; 0], "s2c records without a frame kind");
    // Vacuum guard: at least fifty sendable records in each build (60 at the time of writing).
    assert!(checked >= 50 * builds.len(), "{checked}");
}
