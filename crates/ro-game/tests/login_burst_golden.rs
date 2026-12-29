//! Golden (R-PROTO-8, R-TEST-3, R-TEST-4): every captured s2c message the player writes is decoded,
//! a player (and zone context) holding the decoded values is built, the entity writer writes the
//! message again and its encoding equals the captured payload byte for byte. Messages inside a
//! 0x04 envelope are compared with the inflated payload. The test proves that each writer maps the
//! entity's fields onto the wire and that every constant it uses (catalog facts, "none" values)
//! equals the official server's value; it never sends capture bytes (R-PROTO-9).
//!
//! The burst order is checked against every login of the fixture.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeMap;

use common::{player, warrior_row};
use ro_content::ZoneDefinition;
use ro_game::item::{Container, ItemInstance, SlotRef};
use ro_game::player::tcp_out::{self, BurstContext, ServerEvents, SocialPorts, login_burst};
use ro_game::player::{
    AbilityBonus, AbnormalType, ItemSlot, Player, RuneSlot, SPAWN_PROTECTION, SkillShortcut,
    SlotFill,
};
use ro_game::unit::ActorId;
use ro_pcap::{assert_non_vacuous, load_fixture};
use ro_protocol::enums::{ERuinFlagType, ERuinLimitedSlotType, ERuinType, ItemFlag};
use ro_protocol::text::AnsiString;
use ro_protocol::{Dir, TcpMessage, decode_tcp, tcp};
use ro_util::credential::{GuidHash, SessionKey};
use ro_util::{AccountId, CharacterId, Exp, Gold, ItemId, ItemSerial, ZoneId};
use serde_json::Value;

/// Messages of each kind in the fixture (one login seen through three captures).
const EXPECTED: &[(&str, usize)] = &[
    ("0x01", 3),
    ("0x03/0x01 compact", 3),
    ("0x03/0x01 full", 3),
    ("0x08/0x00", 9),
    ("0x08/0x01", 38),
    ("0x12", 51),
    ("0x13/0x02", 42),
    ("0x31/0x01", 3),
    ("0x35/0x01", 3),
];

/// Logins in the fixture (c2s 0x01).
const LOGINS: usize = 3;

fn text(s: &AnsiString) -> String {
    s.to_ascii().unwrap().to_owned()
}

fn i32_of(v: u32) -> i32 {
    i32::from_le_bytes(v.to_le_bytes())
}

fn base() -> Player {
    player(&warrior_row(), 1)
}

fn bytes(word: i32) -> [u8; 4] {
    word.to_le_bytes()
}

fn flag(b: u8) -> bool {
    assert!(b <= 1, "flag byte {b}");
    b == 1
}

fn rune_from_words(flags: i32, value: i32, limits: i32, expire: i32) -> (RuneSlot, u8, [u8; 2]) {
    let f = bytes(flags);
    let l = bytes(limits);
    (
        RuneSlot {
            is_empty: flag(f[0]),
            is_open: flag(f[1]),
            kind: ERuinType::try_from(f[2]).unwrap(),
            value,
            limited: ERuinLimitedSlotType::try_from(l[0]).unwrap(),
            flag: ERuinFlagType::try_from(l[1]).unwrap(),
            expiration_time: expire,
        },
        f[3],
        [l[2], l[3]],
    )
}

fn equipment_slot(r: &tcp::ActorSpawnSelfFullCharacterEquipSlots) -> ItemSlot {
    let runes = [
        rune_from_words(
            r.ruin1_flags,
            r.ruin1_slot_value,
            r.ruin1_limit_flags,
            r.ruin1_expire_time,
        ),
        rune_from_words(
            r.ruin2_flags,
            r.ruin2_slot_value,
            r.ruin2_limit_flags,
            r.ruin2_expire_time,
        ),
        rune_from_words(
            r.ruin3_flags,
            r.ruin3_slot_value,
            r.ruin3_limit_flags,
            r.ruin3_expire_time,
        ),
        rune_from_words(
            r.ruin4_flags,
            r.ruin4_slot_value,
            r.ruin4_limit_flags,
            r.ruin4_expire_time,
        ),
    ];
    let lo = bytes(r.serial_num_low);
    let hi = bytes(r.serial_num_high);
    let fp = bytes(r.flag_and_pad);
    let tf = bytes(r.tail_fill64);
    ItemSlot {
        item_num: r.item_num,
        amount: r.amount,
        slot_number: r.slot_number,
        duration: r.duration,
        remaining_rental_time: r.remaining_rental_time,
        expiration_time: r.expiration_time,
        runes: runes.map(|(rune, _, _)| rune),
        serial: i64::from_le_bytes([lo[0], lo[1], lo[2], lo[3], hi[0], hi[1], hi[2], hi[3]]),
        flag: fp[0],
        fill: SlotFill {
            after_rune_kind: runes.map(|(_, k, _)| k),
            after_rune_flag: runes.map(|(_, _, f)| f),
            tail: [fp[1], fp[2], fp[3], tf[0], tf[1], tf[2], tf[3]],
        },
    }
}

/// The members of an 0x31 `RuinSlotDetails` as a tuple (each list has its own rune types).
macro_rules! parts {
    ($r:expr) => {
        (
            $r.is_slot_empty,
            $r.is_slot_open,
            $r.slot_type,
            $r.align_hole_after_slot_type,
            $r.slot_value,
            $r.limited_slot,
            $r.ruin_flag,
            $r.align_hole_after_ruin_flag,
            $r.ruin_expiration_time,
        )
    };
}

/// An 0x31 list element as an [`ItemSlot`]; the three list types share their field names.
macro_rules! list_slot {
    ($e:expr) => {{
        let e = $e;
        let rune = |r: (
            bool,
            bool,
            ERuinType,
            [u8; 1],
            i32,
            ERuinLimitedSlotType,
            ERuinFlagType,
            [u8; 2],
            i32,
        )| {
            (
                RuneSlot {
                    is_empty: r.0,
                    is_open: r.1,
                    kind: r.2,
                    value: r.4,
                    limited: r.5,
                    flag: r.6,
                    expiration_time: r.8,
                },
                r.3[0],
                r.7,
            )
        };
        let runes = [
            rune(parts!(e.ruin_slot1)),
            rune(parts!(e.ruin_slot2)),
            rune(parts!(e.ruin_slot3)),
            rune(parts!(e.ruin_slot4)),
        ];
        ItemSlot {
            item_num: e.item_num,
            amount: e.amount,
            slot_number: e.slot_number,
            duration: e.duration,
            remaining_rental_time: e.remaining_rental_time,
            expiration_time: e.expiration_time,
            runes: runes.map(|(r, _, _)| r),
            serial: e.serial_num,
            flag: e.item_flag,
            fill: SlotFill {
                after_rune_kind: runes.map(|(_, k, _)| k),
                after_rune_flag: runes.map(|(_, _, f)| f),
                tail: e.align_hole_tail,
            },
        }
    }};
}

fn zone_of(m: &tcp::ZoneInfo) -> (ZoneDefinition, u16) {
    let name = text(&m.zone_name);
    let (base_name, channel) = name.rsplit_once(' ').unwrap();
    let mut zone = common::dorion();
    zone.zone_id = ZoneId(m.zone_number);
    zone.zone_name = base_name.to_owned();
    zone.zone_type = m.zone_type;
    zone.zone_flags = m.zone_flags;
    zone.tariff = i16::from(m.tariff_percent);
    zone.minimum_level = i16::from(m.min_level);
    zone.maximum_level = i16::from(m.max_level);
    zone.general_chat_id = m.general_chat_id;
    zone.trade_chat_id = m.trade_chat_id;
    zone.loyalty_source = i64::from(m.loyalty_source);
    zone.loyalty_target = i64::from(m.loyalty_target);
    zone.is_pvp_coin_drop = m.pvp_coin_drop;
    zone.is_add_loyalty_monthly = m.is_add_loyalty_monthly;
    zone.is_trade_other_nation = m.trade_other_nation;
    zone.is_trade_same_nation = m.trade_same_nation;
    zone.trade_player_merchant = i16::from(m.trade_player_merchant);
    zone.is_talk_other_nation = m.talk_other_nation;
    zone.is_talk_same_nation = m.talk_same_nation;
    zone.is_attack_same_nation = m.attack_same_nation;
    zone.is_attack_other_nation = m.attack_other_nation;
    zone.is_war_zone = m.war_zone;
    zone.is_friendly_npc = m.friendly_npc;
    zone.is_clan_update = m.clan_update;
    zone.is_blink_enabled = m.blink_enabled;
    zone.is_player_kill_zone = m.pk_zone;
    zone.is_player_kill_event_zone = m.pk_event_zone;
    zone.is_event_zone = m.event_zone;
    zone.is_block_pawn = m.block_pawn;
    (zone, channel.parse().unwrap())
}

fn social_of(m: &tcp::ZoneInfo) -> SocialPorts {
    SocialPorts {
        chat_url: text(&m.social_socket_url),
        auction_url: text(&m.auction_socket_url),
        clan_url: text(&m.clans_social_url),
    }
}

fn events_of(m: &tcp::ZoneInfo) -> ServerEvents {
    ServerEvents {
        death_match: m.is_death_match_mode_active,
        snow_war: m.is_snow_war_mode_active,
        castle_war: m.is_castle_defense_war_active,
        global_server: m.is_global_server,
        death_match_preset: Some(m.death_match_preset_event_id),
    }
}

/// The message the player writes for a decoded one, and its key.
fn rewrite(decoded: &TcpMessage) -> Option<(&'static str, TcpMessage)> {
    let mut p = base();
    let out = match decoded {
        TcpMessage::LoginResult(m) => (
            "0x01",
            TcpMessage::LoginResult(
                p.login_result_accepted(&GuidHash::new(text(&m.session_guid)))
                    .unwrap(),
            ),
        ),
        TcpMessage::ZoneInfo(m) => {
            let (zone, channel) = zone_of(m);
            (
                "0x35/0x01",
                TcpMessage::ZoneInfo(
                    p.zone_info(&zone, channel, &social_of(m), events_of(m))
                        .unwrap(),
                ),
            )
        }
        TcpMessage::PartyMemberHpUpdate(m) => {
            p.character = CharacterId(i64::from(m.character_id));
            p.unit.max_health = i32_of(m.max_hp);
            p.unit.health = i32_of(m.hp);
            (
                "0x08/0x00",
                TcpMessage::PartyMemberHpUpdate(p.health_update().unwrap()),
            )
        }
        TcpMessage::PartyMemberMpUpdate(m) => {
            p.character = CharacterId(i64::from(m.character_id));
            p.unit.max_mana = i32_of(m.max_mp);
            p.unit.mana = i32_of(m.mp);
            p.repair.equipment = flag(m.need_equip_repair);
            p.repair.weapon = flag(m.need_weapon_repair);
            (
                "0x08/0x01",
                TcpMessage::PartyMemberMpUpdate(p.mana_update().unwrap()),
            )
        }
        TcpMessage::ItemWeightUpdate(m) => {
            p.weight.carried = i32_of(m.item_weight);
            p.weight.maximum = i32_of(m.max_weight);
            (
                "0x12",
                TcpMessage::ItemWeightUpdate(p.weight_update().unwrap()),
            )
        }
        TcpMessage::CharStateAttrDelta(m) => {
            let c = &mut p.combat;
            c.attack_power = i32_of(m.total_atack_power);
            c.defense = i32_of(m.total_defanse);
            p.weight.maximum = i32_of(m.max_weight);
            p.weight.carried = i32_of(m.item_weight);
            p.unit.max_health = i32_of(m.max_hp);
            p.unit.max_mana = i32_of(m.max_mana);
            p.stats.strength = i32::from(m.str_stats);
            p.stats.stamina = i32::from(m.sta_stats);
            p.stats.dexterity = i32::from(m.dex_stats);
            p.stats.intelligence = i32::from(m.int_stats);
            p.stats.charisma = i32::from(m.cha_stats);
            c.item_bonus.strength = i32_of(m.str_stats_item_bonus);
            c.item_bonus.stamina = i32_of(m.sta_stats_item_bonus);
            c.item_bonus.dexterity = i32_of(m.dex_stats_item_bonus);
            c.item_bonus.intelligence = i32_of(m.int_stats_item_bonus);
            c.item_bonus.charisma = i32_of(m.cha_stats_item_bonus);
            c.skill_bonus.strength = i32_of(m.str_stats_skill_bonus);
            c.skill_bonus.stamina = i32_of(m.sta_stats_skill_bonus);
            c.skill_bonus.dexterity = i32_of(m.dex_stats_skill_bonus);
            c.skill_bonus.intelligence = i32_of(m.int_stats_skill_bonus);
            c.skill_bonus.charisma = i32_of(m.cha_stats_skill_bonus);
            c.resistances.fire = i32_of(m.total_fire_r);
            c.resistances.cold = i32_of(m.total_cold_r);
            c.resistances.lightning = i32_of(m.total_lightning_r);
            c.resistances.magic = i32_of(m.total_magic_r);
            c.resistances.disease = i32_of(m.total_disease_r);
            c.resistances.poison = i32_of(m.total_poison_r);
            c.masteries.dagger = i32_of(m.dagger_r);
            c.masteries.sword = i32_of(m.sword_r);
            c.masteries.mace = i32_of(m.mace_r);
            c.masteries.axe = i32_of(m.axe_r);
            c.masteries.spear = i32_of(m.spear_r);
            c.masteries.bow = i32_of(m.bow_r);
            c.masteries.jamadar = i32_of(m.jamadar_r);
            c.attack_against.warrior = m.total_physical_attack_for_warrior;
            c.attack_against.rogue = m.total_physical_attack_for_rogue;
            c.attack_against.mage = m.total_physical_attack_for_mage;
            c.attack_against.priest = m.total_physical_attack_for_priest;
            c.attack_against.monster = m.total_physical_attack_for_monster;
            c.attack_against.boss = m.total_physical_attack_for_boss;
            c.defense_against.warrior = m.total_physical_defense_for_warrior;
            c.defense_against.rogue = m.total_physical_defense_for_rogue;
            c.defense_against.mage = m.total_physical_defense_for_mage;
            c.defense_against.priest = m.total_physical_defense_for_priest;
            c.defense_against.monster = m.total_physical_defense_for_monster;
            c.defense_against.boss = m.total_physical_defense_for_boss;
            c.ap_bonus_amount = m.ap_bonus_amount;
            c.ac_amount = i32_of(m.ac_amount);
            c.max_hp_bonus = i32_of(m.total_max_hp_bonus);
            c.max_mp_bonus = i32_of(m.total_max_mp_bonus);
            c.item_exp_gain = m.item_exp_gain_amount;
            c.item_noah_gain = m.item_noah_gain_amount;
            c.item_np_bonus = m.item_np_bonus;
            c.max_weight_bonus = i32_of(m.max_weight_bonus);
            c.gear_score = i32_of(m.total_gear_score);
            c.abilities = m
                .attributes
                .iter()
                .map(|a| AbilityBonus {
                    kind: a.ability_bonus_type,
                    value: a.ability_bonus_value,
                })
                .collect();
            (
                "0x13/0x02",
                TcpMessage::CharStateAttrDelta(p.ability_values().unwrap()),
            )
        }
        TcpMessage::ActorSpawnSelfCompact(m) => {
            p.name = text(&m.name);
            p.session.session_idx = m.session_idx;
            p.session.start_time_s = m.start_time;
            p.session.from_previous_level = flag(m.from_previous_level);
            p.ranks.personal = m.personal_rank;
            p.ranks.knights = m.knights_rank;
            p.ranks.player = m.player_rank;
            p.ranks.king_title = m.player_king_title_id;
            p.character = CharacterId(i64::from(m.player_character_id));
            p.verify_rank = i16::from(m.verify_rank);
            (
                "0x03/0x01 compact",
                TcpMessage::ActorSpawnSelfCompact(p.self_identity().unwrap()),
            )
        }
        TcpMessage::ActorSpawnSelfFull(m) => {
            let c = &m.character;
            p.unit.max_health = i32_of(c.max_hp);
            p.unit.health = i32_of(c.hp);
            p.unit.mana = i32_of(c.mana);
            p.unit.max_mana = i32_of(c.max_mana);
            p.nation = c.nation;
            p.class = c.player_class;
            p.level = i32::from(c.level);
            p.race = c.race;
            assert_eq!(
                c.skin_race,
                u8::from(c.race),
                "the skin race is the character's race"
            );
            p.authority = c.authority;
            p.display.gm_mode_type = c.gm_mode_type;
            p.display.invisibility_type = c.invisibility_type;
            p.display.is_player_helper = flag(c.is_player_helper);
            p.display.helmet_hidden = flag(c.is_helmet_hidden);
            p.display.armor_hidden = flag(c.is_armor_hidden);
            p.display.wings_hidden = flag(c.is_wings_hidden);
            p.display.helmet_hidden_equip = flag(c.is_helmet_hidden_equip);
            p.display.anim_fx_id = c.anim_fx_id;
            p.abnormal_type = AbnormalType::from_wire(c.is_blinking).unwrap();
            // The login activity (standing, no stall, no team, on foot) is the entity's own.
            let ap = &mut p.appearance;
            ap.skin_color_index = i16::from(c.skin_color_index);
            ap.eye_index = i16::from(c.eye_index);
            ap.hair_index = i16::from(c.hair_index);
            ap.hair_color = i32_of(c.hair_rgb);
            ap.lip_edge_color = i32_of(c.lip_edge_rgb);
            ap.lip_center_color = i32_of(c.lip_center_rgb);
            ap.eye_shadow_color = i32_of(c.eye_shadow_rgb);
            ap.eyelash_color = i32_of(c.eye_lash_rgb);
            ap.head_tattoo_image_index = i16::from(c.head_tattoo_image_index);
            ap.tattoo_color = i32_of(c.tattoo_rgb);
            ap.eye_color = i32_of(c.eye_rgb);
            ap.mask_scalar = i16::from(c.mask_scalar);
            ap.fade_distance = i16::from(c.fade_distance);
            ap.morph_array = c.skin_morph_array.clone();
            // The bare records production sends must be the captured empty records, apart from
            // the alignment bytes the official server copies from memory (SlotFill).
            let bare = tcp_out::empty_equipment();
            assert_eq!(c.equip_slots.len(), bare.len(), "equipment record count");
            for (record, empty) in c.equip_slots.iter().zip(&bare) {
                let mut captured = equipment_slot(record);
                if captured.item_num == 0 {
                    captured.fill = SlotFill::default();
                    assert_eq!(&captured, empty, "empty equipment record");
                }
            }
            // The captured records go to the writer as they are: they carry the alignment bytes
            // the official server copies from memory, which no item of this server has.
            let equipment: Vec<ItemSlot> = c.equip_slots.iter().map(equipment_slot).collect();
            p.weight.maximum = i32_of(c.max_weight);
            p.weight.carried = i32_of(c.item_weight);
            p.awake_level = i32::from(c.awake_level);
            (
                "0x03/0x01 full",
                TcpMessage::ActorSpawnSelfFull(p.self_state_with(&equipment).unwrap()),
            )
        }
        TcpMessage::InventoryFullSync(m) => {
            let inventory: Vec<ItemSlot> = m.inventory_list.iter().map(|e| list_slot!(e)).collect();
            let bank: Vec<ItemSlot> = m
                .bank_inventory_list
                .iter()
                .map(|e| list_slot!(e))
                .collect();
            p.skill_bar = m
                .skill_shortcuts
                .iter()
                .map(|s| SkillShortcut {
                    column: s.colum,
                    slot: s.slot,
                    fill: s.align_hole_after_slot,
                    skill: s.skill_no,
                })
                .collect();
            p.character = CharacterId(i64::from(m.character_id));
            p.account = AccountId(i64::from(m.user_id));
            p.session.session_key = SessionKey::new(text(&m.session_key));
            p.name = text(&m.player_name);
            p.class = u8::try_from(m.player_class).unwrap().try_into().unwrap();
            p.unit.health = m.health;
            p.unit.mana = m.mana;
            p.level = m.level;
            p.exp = Exp(text(&m.experience).parse().unwrap());
            p.unit.position = glam::Vec3::new(m.pos_x as f32, m.pos_y as f32, m.pos_z as f32);
            p.unit.yaw_deg = m.rotation_yaw;
            p.race = u8::try_from(m.race).unwrap().try_into().unwrap();
            p.nation = m.nation;
            p.skill_points = [
                m.skill_po0,
                m.skill_po1,
                m.skill_po2,
                m.skill_po3,
                m.skill_po4,
                m.skill_po5,
                m.skill_po6,
                m.skill_po7,
                m.skill_po8,
                m.skill_po9,
                m.skill_po10,
            ];
            p.loyalty_monthly = i64::from(m.loyalty_monthly);
            p.stats.charisma = m.charisma;
            p.stats.intelligence = m.intelligence;
            p.stats.dexterity = m.dexterity;
            p.stats.stamina = m.stamina;
            p.stats.strength = m.strength;
            p.stat_points = m.stat_points;
            p.authority = m.authority;
            p.loyalty = text(&m.loyalty).parse().unwrap();
            p.gold = Gold(text(&m.gold).parse().unwrap());
            p.zone = ZoneId(m.zone);
            p.bank_money = Gold(text(&m.bank_money).parse().unwrap());
            p.action_points = m.action_points;
            p.awake_level = m.awake_level;
            (
                "0x31/0x01",
                TcpMessage::InventoryFullSync(p.inventory_sync_with(&inventory, &bank).unwrap()),
            )
        }
        _ => return None,
    };
    Some(out)
}

fn payload(r: &Value) -> (Dir, Vec<u8>) {
    let dir = match r["dir"].as_str().unwrap() {
        "c2s" => Dir::C2S,
        _ => Dir::S2C,
    };
    (
        dir,
        hex::decode(r["payload_hex"].as_str().unwrap()).unwrap(),
    )
}

#[test]
fn every_burst_message_reencodes_byte_exact_from_its_decoded_values() {
    let fx = load_fixture("2026-12-04", "tcp-frames");
    let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut scanned = 0usize;
    for r in &fx.records {
        scanned += 1;
        let (dir, captured) = payload(r);
        if dir != Dir::S2C {
            continue;
        }
        let source = r["source_ref"].as_str().unwrap();
        let decoded = decode_tcp(Dir::S2C, &captured).unwrap();
        // An envelope is compared on its inflated payload: its compression is the transport's.
        let (inner, expected) = match &decoded {
            TcpMessage::ZlibEnvelopeS2c(env) => {
                let len = usize::from(u16::from_le_bytes([captured[1], captured[2]]));
                (
                    (*env.compressed_block).clone(),
                    ro_zlib::decompress(&captured[3..], len).unwrap(),
                )
            }
            other => (other.clone(), captured.clone()),
        };
        let Some((key, written)) = rewrite(&inner) else {
            continue;
        };
        let mut out = Vec::new();
        written.encode(&mut out).unwrap();
        // No payload in the message: the fixture's records may hold identity data (R-SEC-1).
        assert!(
            out == expected,
            "{source}: {key} written by the player differs from the capture"
        );
        *counts.entry(key).or_default() += 1;
    }
    let expected: BTreeMap<_, _> = EXPECTED.iter().copied().collect();
    assert_eq!(counts, expected, "messages compared per kind");
    assert_non_vacuous(scanned, &fx);
}

/// The canonical form of the captured ends of `item`: the capture names them in the server's local time,
/// 3 hours ahead (docs/phase-4/wire-times.md), memory holds UTC.
fn in_utc(item: &mut ItemInstance) {
    const AHEAD_S: i32 = 3 * 3600;
    item.expires_at = item
        .expires_at
        .map(|end| end - jiff::SignedDuration::from_secs(i64::from(AHEAD_S)));
    if ro_game::item::bound::end(item).is_some() {
        item.remaining_rental_time -= AHEAD_S;
    }
}

/// The canonical item of a captured record and whether its kind stacks. A captured plain stack
/// has serial 0 on the wire: its stored serial is not in the capture, so it gets `stored`.
fn canonical(slot: &ItemSlot, stored: i64) -> (ItemInstance, bool) {
    let plain_stack = slot.serial == 0 && slot.flag == 0;
    let mut item = ItemInstance {
        serial: ItemSerial(if slot.serial == 0 {
            stored
        } else {
            slot.serial
        }),
        item: ItemId(slot.item_num),
        amount: u32::try_from(slot.amount).unwrap(),
        duration: slot.duration,
        flag: ItemFlag::try_from(slot.flag).unwrap(),
        expires_at: (slot.expiration_time != 0)
            .then(|| jiff::Timestamp::from_second(i64::from(slot.expiration_time)).unwrap()),
        runes: slot.runes,
        remaining_rental_time: slot.remaining_rental_time,
        is_test_shop_item: false,
    };
    in_utc(&mut item);
    (item, plain_stack)
}

/// What [`the_inventory_projection_reproduces_the_captured_item_records`] compares: inventory
/// records of the 0x31 messages, filled equipment records of the 0x03/0x01 full messages, and
/// among them the records the canonical model cannot reproduce in one member: a serial of 0 on
/// an item with a flag (item_instance.md section 4: the observed exception to "serial 0 exactly
/// for a plain stack").
const PROJECTED: (usize, usize, usize) = (
    PROJECTED_INVENTORY,
    PROJECTED_EQUIPMENT,
    PROJECTED_UNSERIALLED,
);
/// Three 0x31 messages with 12 inventory items each.
const PROJECTED_INVENTORY: usize = 36;
/// Three 0x03/0x01 full messages with 10 worn items each.
const PROJECTED_EQUIPMENT: usize = 30;
/// None of the fixture's records is the exception.
const PROJECTED_UNSERIALLED: usize = 0;

/// The writers read the player's `Inventory` (Phase 3 Task 15): its projection must give the
/// captured item records, apart from the alignment bytes, which no item of this server carries
/// (`every_burst_message_reencodes_byte_exact_from_its_decoded_values` covers the bytes).
#[test]
fn the_inventory_projection_reproduces_the_captured_item_records() {
    let fx = load_fixture("2026-12-04", "tcp-frames");
    let (mut inventory, mut equipment, mut unserialled, mut scanned) =
        (0usize, 0usize, 0usize, 0usize);
    // What the projection must give for a captured record: the record without its alignment
    // bytes; for the known exception the serial the test stored.
    let mut expect = |captured: &ItemSlot, stored: i64| {
        let mut expected = ItemSlot {
            fill: SlotFill::default(),
            ..*captured
        };
        if captured.serial == 0 && captured.flag != 0 {
            unserialled += 1;
            expected.serial = stored;
        }
        expected
    };
    for r in &fx.records {
        scanned += 1;
        let (dir, captured) = payload(r);
        if dir != Dir::S2C {
            continue;
        }
        let decoded = match decode_tcp(Dir::S2C, &captured).unwrap() {
            TcpMessage::ZlibEnvelopeS2c(env) => (*env.compressed_block).clone(),
            other => other,
        };
        let mut p = player(&warrior_row(), 1);
        match &decoded {
            TcpMessage::InventoryFullSync(m) => {
                let records: Vec<ItemSlot> =
                    m.inventory_list.iter().map(|e| list_slot!(e)).collect();
                let mut expected = Vec::new();
                for (i, record) in records.iter().enumerate() {
                    let stored = i64::MAX - i64::try_from(i).unwrap();
                    let (item, stack) = canonical(record, stored);
                    let at = SlotRef::new(
                        Container::Inventory,
                        u16::try_from(record.slot_number).unwrap(),
                    )
                    .unwrap();
                    p.inventory.place(at, item, stack).unwrap();
                    expected.push(expect(record, stored));
                }
                // The official list is in slot order, as the projection is.
                assert_eq!(p.wire_items(Container::Inventory).unwrap(), expected);
                inventory += records.len();
            }
            TcpMessage::ActorSpawnSelfFull(m) => {
                let records: Vec<ItemSlot> =
                    m.character.equip_slots.iter().map(equipment_slot).collect();
                let mut expected = Vec::new();
                for (i, record) in records.iter().enumerate() {
                    let stored = i64::MAX - i64::try_from(i).unwrap();
                    if record.item_num != 0 {
                        // A worn item's record sits at the index of its equipment slot.
                        let (item, stack) = canonical(record, stored);
                        let at =
                            SlotRef::new(Container::Equipment, u16::try_from(i).unwrap()).unwrap();
                        p.inventory.place(at, item, stack).unwrap();
                        equipment += 1;
                    }
                    expected.push(expect(record, stored));
                }
                assert_eq!(p.wire_equipment().unwrap(), expected);
            }
            _ => {}
        }
    }
    assert_eq!((inventory, equipment, unserialled), PROJECTED);
    assert_non_vacuous(scanned, &fx);
}

fn key(msg: &TcpMessage) -> String {
    let mut bytes = Vec::new();
    msg.encode(&mut bytes).unwrap();
    match bytes.as_slice() {
        [op @ (0x03 | 0x08 | 0x13 | 0x31 | 0x35), sub, ..] => format!("{op:#04x}/{sub:#04x}"),
        [op, ..] => format!("{op:#04x}"),
        [] => String::new(),
    }
}

#[test]
fn burst_order_matches_the_first_login_capture() {
    let fx = load_fixture("2026-12-04", "tcp-frames");
    let zone = common::dorion();
    let ctx = BurstContext {
        zone: &zone,
        channel: 1,
        social: SocialPorts {
            chat_url: "https://chat.example.test:8443/".to_owned(),
            auction_url: "https://auction.example.test:8443/".to_owned(),
            clan_url: "https://clan.example.test:2096/".to_owned(),
        },
        events: ServerEvents::default(),
        guid_hash: GuidHash::new("0123ABCD-4567EF01-89ABCDEF-01234567".to_owned()),
    };
    let ours: Vec<String> = login_burst(&base(), &ctx)
        .unwrap()
        .iter()
        .map(key)
        .collect();

    let mut logins = 0usize;
    let records: Vec<(Dir, Vec<u8>)> = fx.records.iter().map(payload).collect();
    for (i, (dir, bytes)) in records.iter().enumerate() {
        if *dir != Dir::C2S || bytes.first() != Some(&0x01) {
            continue;
        }
        logins += 1;
        let mut captured: Vec<String> = Vec::new();
        for (d, b) in &records[i + 1..] {
            if *d == Dir::C2S {
                break;
            }
            let k = key(&decode_tcp(Dir::S2C, b).unwrap());
            // K99: the capture's repeated 0x12 is sent once.
            if !(k == "0x12" && captured.last().map(String::as_str) == Some("0x12")) {
                captured.push(k);
            }
        }
        assert_eq!(captured, ours, "burst after login {logins}");
    }
    assert_eq!(logins, LOGINS);
    assert_non_vacuous(records.len(), &fx);
}

/// Captured s2c 0x09 abnormal-type deltas: the own player's clear (frame 3144, once per view of the
/// login) and the blink sets of spawning actors.
const ABNORMAL_CLEARS: usize = 3;
const ABNORMAL_SETS: usize = 7;

/// Task 38b: the 0x09 the player writes when its spawn protection ends equals the captured clear of
/// the own player byte for byte, with the player's actor id set to the captured one (normalized);
/// a blinking player's delta equals the captured sets of spawning actors.
#[test]
fn abnormal_type_deltas_reencode_byte_exact() {
    let fx = load_fixture("2026-12-04", "tcp-frames");
    let (mut clears, mut sets, mut scanned) = (0usize, 0usize, 0usize);
    for r in &fx.records {
        scanned += 1;
        let (dir, captured) = payload(r);
        if dir != Dir::S2C {
            continue;
        }
        let source = r["source_ref"].as_str().unwrap();
        let TcpMessage::ActorStateDelta(d) = decode_tcp(Dir::S2C, &captured).unwrap() else {
            continue;
        };
        let mut p = base();
        p.actor_id = ActorId::new(d.actor_id).unwrap();
        let written = match AbnormalType::from_wire(u8::try_from(d.state_value).unwrap()) {
            Some(AbnormalType::Normal) => {
                clears += 1;
                assert_eq!(p.abnormal_type, AbnormalType::Blinking, "Dorion blinks");
                let t0 = std::time::Instant::now();
                p.start_spawn_protection(t0);
                assert!(p.spawn_protection_due(t0 + SPAWN_PROTECTION));
                p.end_spawn_protection().unwrap()
            }
            Some(AbnormalType::Blinking) => {
                sets += 1;
                p.abnormal_type = AbnormalType::Blinking;
                p.abnormal_type_delta()
            }
            None => panic!("{source}: 0x09 with an abnormal type Phase 1 does not know"),
        };
        let mut out = Vec::new();
        TcpMessage::ActorStateDelta(written)
            .encode(&mut out)
            .unwrap();
        assert!(
            out == captured,
            "{source}: 0x09 written by the player differs from the capture"
        );
    }
    assert_eq!((clears, sets), (ABNORMAL_CLEARS, ABNORMAL_SETS));
    assert_non_vacuous(scanned, &fx);
}

// covers: tcp:0x31:inventory_full_sync
#[test]
fn the_skill_bar_is_written_as_the_official_eighty_slots() {
    // K33 (Phase 2 Task 11): the captured 0x31 carries every slot of the 8 bars of 10, the empty ones
    // with SkillNo 0. Only the filled slots are stored (game.character_skillbar has no row for an
    // empty slot); from those, the writer gives back the captured list exactly.
    let fx = load_fixture("2026-12-04", "tcp-frames");
    let mut compared = 0usize;
    for r in &fx.records {
        let (dir, captured) = payload(r);
        if dir != Dir::S2C {
            continue;
        }
        let inner = match decode_tcp(Dir::S2C, &captured).unwrap() {
            TcpMessage::ZlibEnvelopeS2c(env) => (*env.compressed_block).clone(),
            other => other,
        };
        let TcpMessage::InventoryFullSync(m) = inner else {
            continue;
        };
        let stored: Vec<ro_db::CharacterShortcut> = m
            .skill_shortcuts
            .iter()
            .filter(|s| s.skill_no != 0)
            .map(|s| ro_db::CharacterShortcut {
                bar: i16::from(s.colum),
                slot: i16::from(s.slot),
                magic_id: s.skill_no,
            })
            .collect();
        // Vacuum guard: the capture has filled and empty slots.
        assert_eq!(m.skill_shortcuts.len(), 80);
        assert!(!stored.is_empty() && stored.len() < 80);
        let bar = ro_game::player::skill_bar_from_rows(CharacterId(1), &stored);
        assert!(
            tcp_out::full_skill_bar(&bar) == m.skill_shortcuts,
            "the written skill bar differs from the capture"
        );
        compared += 1;
    }
    assert_eq!(compared, 3, "one 0x31 per login");
}
