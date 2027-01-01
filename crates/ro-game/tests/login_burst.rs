//! The player entity and its zone TCP login burst (plan Task 23): values from the character row,
//! the class factors and the configuration; authority equal in both client carriers (K94 P4);
//! catalog frame kinds (K94 P3); a new actor id per entry (K94 P5).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{DORION, content, content_with_zone, dorion, entry, mage_row, player, warrior_row};
use glam::Vec3;
use ro_content::{PlayerClass, ZoneDefinition};
use ro_db::CharacterShortcut;
use ro_db::EventRoomRunId;
use ro_game::event::free_for_all::character_swap::RoomMode;
use ro_game::instance::ActorIdAllocator;
use ro_game::player::tcp_out::{BurstContext, ServerEvents, SocialPorts, framing, login_burst};
use ro_game::player::{
    AbnormalType, Player, PlayerError, SKILL_BAR_MAX, SPAWN_PROTECTION, skill_bar_from_rows,
};
use ro_game::unit::ActorId;
use ro_game::world::{HomePlace, RoomKey, RoomPlace, RoomSeat};
use ro_net_tcp::Framing;
use ro_protocol::enums::RoomType;
use ro_protocol::{Dir, TcpMessage, decode_tcp, facts, tcp};
use ro_util::credential::GuidHash;
use ro_util::{CharacterId, EventId, ZoneId};
use std::time::{Duration, Instant};

fn social() -> SocialPorts {
    SocialPorts {
        chat_url: "https://chat.example.test:9443/".to_owned(),
        auction_url: "https://auction.example.test:9444/".to_owned(),
        clan_url: "https://clan.example.test:9096/".to_owned(),
    }
}

fn context(zone: &ZoneDefinition) -> BurstContext<'_> {
    BurstContext {
        zone,
        channel: 1,
        social: social(),
        events: ServerEvents::default(),
        guid_hash: GuidHash::new("0123ABCD-4567EF01-89ABCDEF-01234567".to_owned()),
    }
}

fn kind(msg: &TcpMessage) -> &'static str {
    match msg {
        TcpMessage::LoginResult(_) => "0x01",
        TcpMessage::ZoneInfo(_) => "0x35/0x01",
        TcpMessage::PartyMemberMpUpdate(_) => "0x08/0x01",
        TcpMessage::PartyMemberHpUpdate(_) => "0x08/0x00",
        TcpMessage::ItemWeightUpdate(_) => "0x12",
        TcpMessage::CharStateAttrDelta(_) => "0x13/0x02",
        _ => "other",
    }
}

fn roundtrip(msg: &TcpMessage) {
    let mut bytes = Vec::new();
    msg.encode(&mut bytes).unwrap();
    assert_eq!(&decode_tcp(Dir::S2C, &bytes).unwrap(), msg, "{}", kind(msg));
}

#[test]
fn new_level1_character_produces_a_burst_without_guessed_bags() {
    let zone = dorion();
    let p = player(&warrior_row(), 1);
    let burst = login_burst(&p, &context(&zone)).unwrap();
    let kinds: Vec<_> = burst.iter().map(kind).collect();
    assert_eq!(
        kinds,
        [
            "0x01",
            "0x35/0x01",
            "0x08/0x01",
            "0x12",
            "0x08/0x00",
            "0x08/0x01",
            "0x13/0x02"
        ]
    );
    for msg in &burst {
        roundtrip(msg);
    }
    // K99: one 0x12 with the real weights: nothing carried, (STR 70 + level 1) * 50.
    let TcpMessage::ItemWeightUpdate(weight) = &burst[3] else {
        panic!("0x12")
    };
    assert_eq!((weight.item_weight, weight.max_weight), (0, 3550));
    let TcpMessage::CharStateAttrDelta(ability) = &burst[6] else {
        panic!("0x13/0x02")
    };
    assert_eq!((ability.max_hp, ability.max_mana), (41, 21));
    // The port of the client's recalc (K141, Phase 3 Task 22): unarmed D = 3, c = 0, so
    // trunc((70 + 40) x 3 x 0.005) + 3 = 4 (the Phase 1 value 3 was a guess, K98 O-6).
    assert_eq!((ability.total_atack_power, ability.total_defanse), (4, 1));
    assert!(ability.attributes.is_empty());

    let sync = p.inventory_sync().unwrap();
    assert!(sync.bags_list.is_empty(), "K85: bags empty");
    assert!(sync.premium_infos.is_empty(), "K85: premium infos empty");
    assert!(sync.inventory_list.is_empty() && sync.bank_inventory_list.is_empty());
    // No stored bar: the official 80 slots, all empty (K33).
    assert_eq!(sync.skill_shortcuts.len(), 80);
    assert!(sync.skill_shortcuts.iter().all(|s| s.skill_no == 0));
    assert_eq!((sync.health, sync.mana, sync.level), (41, 21, 1));
    assert_eq!((sync.pos_x, sync.pos_y, sync.pos_z), (-103_610, -2891, -56));
    assert_eq!(sync.clan_id, -1);
    assert_eq!(
        (sync.room_id, sync.event_id, sync.room_type),
        (-1, -1, RoomType::None)
    );
    roundtrip(&TcpMessage::InventoryFullSync(sync));

    let state = p.self_state().unwrap();
    let records = &state.character.equip_slots;
    assert_eq!(records.len(), 40);
    assert!(
        records
            .iter()
            .all(|r| r.item_num == 0 && r.slot_number == -1)
    );
    assert_eq!(state.character.is_blinking, 4);
    roundtrip(&TcpMessage::ActorSpawnSelfFull(state));

    let identity = p.self_identity().unwrap();
    assert_eq!(identity.player_clan_id, u32::MAX);
    assert_eq!((identity.session_idx, identity.start_time), (3, 120));
    roundtrip(&TcpMessage::ActorSpawnSelfCompact(identity));
}

#[test]
fn guessed_fields_of_a_mage_are_reported_by_the_player() {
    let mage = player(&mage_row(), 1);
    for field in ["strength", "intelligence", "max_health", "max_mana"] {
        assert!(mage.guessed_fields().contains(&field), "mage: {field}");
    }
    // The attack is the port of the client's recalc since Phase 3 Task 22 (K141): verified.
    assert!(!mage.guessed_fields().contains(&"attack_power"));
    let state = mage.ability_values().unwrap();
    assert_eq!((state.max_hp, state.max_mana), (32, 62));

    let warrior = player(&warrior_row(), 1);
    // The gear score is the port of the client's item sums since Phase 4 Task 12: verified.
    assert!(!warrior.guessed_fields().contains(&"gear_score"));
    assert!(!warrior.guessed_fields().contains(&"strength"));
    assert!(!warrior.guessed_fields().contains(&"max_health"));
}

#[test]
fn zone_info_announces_the_configured_social_ports() {
    let zone = dorion();
    let p = player(&warrior_row(), 1);
    let info = p
        .zone_info(&zone, 2, &social(), ServerEvents::default())
        .unwrap();
    assert_eq!(
        info.social_socket_url.as_bytes(),
        b"https://chat.example.test:9443/"
    );
    assert_eq!(
        info.auction_socket_url.as_bytes(),
        b"https://auction.example.test:9444/"
    );
    assert_eq!(
        info.clans_social_url.as_bytes(),
        b"https://clan.example.test:9096/"
    );
    assert_eq!(info.zone_name.as_bytes(), b"Dorion 2");
    // channel 2 of zone 7000 is announced as zone 7001 (K113 Q2, official session Task 13)
    assert_eq!(info.zone_number, DORION + 1);
    assert!(!info.is_death_match_mode_active && !info.is_snow_war_mode_active);
    assert_eq!(
        info.death_match_preset_event_id, 1,
        "the fact of no death match"
    );
    // C8 sweep: a Snowball War room announces its mode and the snowball set.
    let room = ServerEvents::default().with_room(Some(RoomMode {
        snow_war: true,
        preset: Some(3),
    }));
    let info = p.zone_info(&zone, 2, &social(), room).unwrap();
    assert!(info.is_snow_war_mode_active && !info.is_death_match_mode_active);
    assert_eq!(info.death_match_preset_event_id, 3);
    assert_eq!(
        info.anim_break_min_montage_percent.to_bits(),
        30.0_f32.to_bits()
    );
}

/// A seat in room 1 of `zone`.
fn seat_in(zone: i32) -> RoomSeat {
    RoomSeat {
        run: EventRoomRunId(1),
        key: RoomKey {
            zone: ZoneId(zone),
            room: 1,
        },
        event: EventId(-1),
        room_type: RoomType::Event,
        team: None,
        home: HomePlace {
            zone: ZoneId(DORION),
            channel: None,
            place: RoomPlace {
                position: Vec3::ZERO,
                rotation_yaw: 0.0,
            },
        },
    }
}

// covers: rpc:MMOPlayerState_C.SetZoneName
#[test]
fn a_room_server_sends_its_name_dash_zone_in_0x35_and_set_zone_name() {
    // K409 (11): the official room servers name themselves "LandOfDespair-15000" and "SnowWar-18501" in the
    // 0x35 zone_name and in SetZoneName (recordings of 2026-12-26 and 2026-12-25); a channel says "<Zone> n".
    let mut zone = dorion();
    zone.zone_id = ZoneId(15000);
    zone.zone_name = "Land of Despair".to_owned();
    let mut p = player(&warrior_row(), 1);
    let outside = p
        .zone_info(&zone, 1, &social(), ServerEvents::default())
        .unwrap();
    assert_eq!(outside.zone_name.as_bytes(), b"Land of Despair 1");
    p.room = Some(seat_in(15000));
    let info = p
        .zone_info(&zone, 1, &social(), ServerEvents::default())
        .unwrap();
    assert_eq!(info.zone_name.as_bytes(), b"LandOfDespair-15000");
    assert_eq!(info.zone_number, 15000);
    let set = p.zone_name(ZoneId(15000), &zone.zone_name, 1, false);
    assert_eq!(
        set.zone_name.unwrap().to_text().unwrap(),
        "LandOfDespair-15000"
    );
    assert_eq!(set.zone_number, Some(15000));
    // The zone-entry line names the zone as SetZoneName does (guessed for a room: no recording holds it).
    let line = p.zone_entry_message(&zone.zone_name, ZoneId(15000), 1);
    let text = line.message.unwrap().to_text().unwrap();
    assert_eq!(
        text,
        format!(
            "{}LandOfDespair-15000",
            facts::UDP_ZONE_ENTRY_MESSAGE_PREFIX
        )
    );

    let mut snow = dorion();
    snow.zone_id = ZoneId(18501);
    snow.zone_name = "SnowWar".to_owned();
    p.room = Some(seat_in(18501));
    let info = p
        .zone_info(&snow, 1, &social(), ServerEvents::default())
        .unwrap();
    assert_eq!(info.zone_name.as_bytes(), b"SnowWar-18501");
    // Outside a room the names stay "<Zone> n".
    p.room = None;
    let set = p.zone_name(ZoneId(DORION + 1), "Dorion", 2, false);
    assert_eq!(set.zone_name.unwrap().to_text().unwrap(), "Dorion 2");
    let line = p.zone_entry_message("Dorion", ZoneId(DORION + 1), 2);
    assert_eq!(
        line.message.unwrap().to_text().unwrap(),
        format!("{}Dorion 2", facts::UDP_ZONE_ENTRY_MESSAGE_PREFIX)
    );
}

#[test]
fn authority_is_equal_in_self_state_and_inventory_sync() {
    for authority in [0, 1, 250, 255] {
        let p = player(&warrior_row(), authority);
        let state = p.self_state().unwrap();
        let sync = p.inventory_sync().unwrap();
        // Both carry the AuthorityTypes enum (Phase 2 Task 41).
        assert_eq!(i32::from(u8::from(state.character.authority)), authority);
        assert_eq!(sync.authority, state.character.authority);
    }
    let refused = Player::from_row(
        &warrior_row(),
        entry(7, ActorId::new(1).unwrap()),
        &content(),
    );
    assert_eq!(refused.unwrap_err(), PlayerError::Authority(7));
}

#[test]
fn each_burst_message_uses_its_cataloged_framing() {
    let zone = dorion();
    let p = player(&warrior_row(), 1);
    let burst = login_burst(&p, &context(&zone)).unwrap();
    let framings: Vec<_> = burst.iter().map(|m| framing(m).unwrap()).collect();
    assert_eq!(
        framings,
        [
            Framing::Cipher,
            Framing::Cipher,
            Framing::Plain,
            Framing::Cipher,
            Framing::Plain,
            Framing::Plain,
            Framing::Cipher
        ]
    );
    let replies = [
        TcpMessage::ActorSpawnSelfCompact(p.self_identity().unwrap()),
        TcpMessage::ActorSpawnSelfFull(p.self_state().unwrap()),
        TcpMessage::InventoryFullSync(p.inventory_sync().unwrap()),
    ];
    for reply in &replies {
        assert_eq!(framing(reply), Some(Framing::Compressed));
    }
}

#[test]
fn actor_id_is_allocated_per_entry() {
    let content = content();
    let mut ids = ActorIdAllocator::new(5000..=u64::MAX);
    let first =
        Player::from_row(&warrior_row(), entry(1, ids.allocate().unwrap()), &content).unwrap();
    let second =
        Player::from_row(&warrior_row(), entry(1, ids.allocate().unwrap()), &content).unwrap();
    assert_eq!(first.character, second.character);
    assert_ne!(first.actor_id, second.actor_id);
    assert_eq!(first.actor_id.get(), 5000);
    assert_eq!(second.actor_id.irep(), 5001);
}

#[test]
fn snapshot_carries_the_volatile_values() {
    let mut p = player(&warrior_row(), 1);
    p.unit.health = 7;
    p.unit.position = Vec3::new(1.5, 2.0, 3.0);
    let snap = p.snapshot();
    assert_eq!(snap.id, CharacterId(170_647));
    assert_eq!(
        (snap.health, snap.mana, snap.level, snap.zone_id),
        (7, 21, 1, DORION)
    );
    assert_eq!(snap.position, Vec3::new(1.5, 2.0, 3.0));
}

#[test]
fn a_row_with_an_unknown_enum_value_is_refused() {
    let content = content();
    let mut bad = warrior_row();
    bad.race = 99;
    let e = Player::from_row(&bad, entry(1, ActorId::new(1).unwrap()), &content);
    assert_eq!(e.unwrap_err(), PlayerError::Race(99));
    let mut no_coef = warrior_row();
    no_coef.class = i32::from(u8::from(PlayerClass::Paladin));
    let e = Player::from_row(&no_coef, entry(1, ActorId::new(1).unwrap()), &content);
    assert_eq!(e.unwrap_err(), PlayerError::NoCoefficient(112));
}

#[test]
fn stored_vitals_above_the_computed_maximum_are_clamped() {
    let mut stored = warrior_row();
    stored.health = 999;
    stored.mana = -5;
    let p = player(&stored, 1);
    assert_eq!((p.unit.health, p.unit.max_health), (41, 41));
    assert_eq!((p.unit.mana, p.unit.max_mana), (0, 21));
}

#[test]
fn a_burst_for_another_zone_is_refused() {
    let mut other = dorion();
    other.zone_id = ro_util::ZoneId(DORION + 1);
    let p = player(&warrior_row(), 1);
    assert_eq!(
        login_burst(&p, &context(&other)).unwrap_err(),
        PlayerError::ZoneMismatch {
            player: DORION,
            announced: DORION + 1
        }
    );
}

fn shortcut(bar: i16, slot: i16, magic_id: i32) -> CharacterShortcut {
    CharacterShortcut {
        bar,
        slot,
        magic_id,
    }
}

fn player_with_bar(rows: Vec<CharacterShortcut>) -> Player {
    let mut e = entry(1, ActorId::new(9000).unwrap());
    e.shortcuts = rows;
    Player::from_row(&warrior_row(), e, &content()).unwrap()
}

#[test]
fn the_stored_skill_bar_fills_the_player_and_is_written_in_the_0x31_layout() {
    // G-P1-33: SKILLSHOTCUT = Colum u8, slot u8, 2 alignment bytes (zero), SkillNo i32; the count
    // (i32) comes first (peer RE section 2; catalog 0x31 skill_shortcuts).
    // The official shape (K33): all 80 slots in bar-major order, the stored ones in place.
    let p = player_with_bar(vec![shortcut(0, 0, 30_156_120), shortcut(7, 9, 30_075_643)]);
    let sync = p.inventory_sync().unwrap();
    assert_eq!(sync.skill_shortcuts.len(), 80, "vacuum guard");
    let mut expected = Vec::new();
    expected.extend_from_slice(&80_i32.to_le_bytes());
    for bar in 0..8u8 {
        for slot in 0..10u8 {
            let skill: i32 = match (bar, slot) {
                (0, 0) => 30_156_120,
                (7, 9) => 30_075_643,
                _ => 0,
            };
            expected.extend_from_slice(&[bar, slot, 0, 0]);
            expected.extend_from_slice(&skill.to_le_bytes());
        }
    }
    let msg = TcpMessage::InventoryFullSync(sync);
    let mut bytes = Vec::new();
    msg.encode(&mut bytes).unwrap();
    assert!(
        bytes.windows(expected.len()).any(|w| w == expected),
        "the count and the 80 8-byte entries appear in the 0x31 bytes"
    );
    roundtrip(&msg);
}

#[test]
fn a_character_without_stored_rows_sends_eighty_empty_slots() {
    let p = player_with_bar(Vec::new());
    assert!(p.skill_bar.is_empty());
    let bar = p.inventory_sync().unwrap().skill_shortcuts;
    assert_eq!(bar.len(), 80);
    assert!(
        bar.iter()
            .all(|s| s.skill_no == 0 && s.align_hole_after_slot == [0, 0])
    );
}

#[test]
fn skill_bar_rows_outside_the_client_ranges_are_dropped_not_fatal() {
    let rows = vec![
        shortcut(0, 0, 1),
        shortcut(8, 0, 2),  // bar past 7
        shortcut(-1, 0, 3), // negative bar
        shortcut(0, 10, 4), // slot past 9
        shortcut(0, -1, 5), // negative slot
        shortcut(0, 0, 6),  // a second row for bar 0 slot 0
        shortcut(7, 9, 7),
        shortcut(i16::MAX, i16::MAX, 8),
    ];
    let p = player_with_bar(rows);
    let kept: Vec<(u8, u8, i32)> = p
        .skill_bar
        .iter()
        .map(|s| (s.column, s.slot, s.skill))
        .collect();
    assert_eq!(kept, [(0, 0, 1), (7, 9, 7)]);
    assert!(p.skill_bar.iter().all(|s| s.fill == [0, 0]));
}

#[test]
fn the_skill_bar_max_is_every_place_of_the_bars() {
    // skill_bar_from_rows keeps one row per place and has no cap of its own: this equality is
    // what keeps the bar within the client's 80 entries (G-Q-42).
    assert_eq!(SKILL_BAR_MAX, 80);
    assert_eq!(
        usize::try_from(ro_db::SKILLBAR_BARS * ro_db::SKILLBAR_SLOTS).unwrap(),
        SKILL_BAR_MAX
    );
}

#[test]
fn the_skill_bar_never_exceeds_the_80_entries_of_the_client() {
    // Every place of 8 bars x 10 slots is 80 entries; an 81st row (only possible from a bad
    // store) can only repeat a place, and is dropped as such.
    let mut rows: Vec<CharacterShortcut> = (0..8)
        .flat_map(|b| (0..10).map(move |s| shortcut(b, s, 1000 + i32::from(b) * 10 + i32::from(s))))
        .collect();
    assert_eq!(rows.len(), SKILL_BAR_MAX, "vacuum guard: the bar is full");
    rows.push(shortcut(3, 3, 99));
    let bar = skill_bar_from_rows(CharacterId(1), &rows);
    assert_eq!(bar.len(), SKILL_BAR_MAX);
    assert_eq!(bar[33].skill, 1033, "the first row of a place wins");
}

// --- Abnormal type and spawn protection (Task 38b) ------------------------------------------------

fn is_blinking_of(p: &Player) -> i64 {
    i64::from(p.self_state().unwrap().character.is_blinking)
}

#[test]
fn spawn_protection_constants_are_the_catalog_facts() {
    assert_eq!(
        SPAWN_PROTECTION,
        Duration::from_millis(u64::try_from(facts::TCP_PLAYER_SPAWN_PROTECTION_MS).unwrap())
    );
    assert_eq!(SPAWN_PROTECTION, Duration::from_millis(15_050));
    assert_eq!(
        i64::from(AbnormalType::Normal.wire()),
        facts::TCP_ACTOR_STATE_ABNORMAL_TYPE_NORMAL
    );
    assert_eq!(
        i64::from(AbnormalType::Blinking.wire()),
        facts::TCP_ACTOR_STATE_ABNORMAL_TYPE_BLINKING
    );
    for t in [AbnormalType::Normal, AbnormalType::Blinking] {
        assert_eq!(AbnormalType::from_wire(t.wire()), Some(t));
    }
    assert_eq!(AbnormalType::from_wire(0), None, "0 is never captured");
}

#[test]
fn a_player_entering_a_blink_zone_blinks_and_is_protected_until_the_clear() {
    let zone = dorion();
    assert!(zone.is_blink_enabled, "vacuum guard: Dorion enables blink");
    let mut p = player(&warrior_row(), 1);
    assert_eq!(p.abnormal_type, AbnormalType::Blinking);
    assert_eq!(
        is_blinking_of(&p),
        facts::TCP_ACTOR_STATE_ABNORMAL_TYPE_BLINKING
    );
    assert!(!p.can_attack() && !p.can_be_attacked());
    assert!(p.guessed_fields().contains(&"spawn_protection_start"));

    // The clock runs only from the self spawn.
    let t0 = Instant::now();
    assert_eq!(p.spawn_protection_until(), None);
    assert!(!p.spawn_protection_due(t0 + Duration::from_secs(3600)));
    p.start_spawn_protection(t0);
    assert_eq!(p.spawn_protection_until(), Some(t0 + SPAWN_PROTECTION));
    // A second self request does not move the deadline.
    p.start_spawn_protection(t0 + Duration::from_secs(5));
    assert_eq!(p.spawn_protection_until(), Some(t0 + SPAWN_PROTECTION));
    assert!(!p.spawn_protection_due(t0 + Duration::from_millis(15_049)));
    assert!(p.spawn_protection_due(t0 + Duration::from_millis(15_050)));

    let delta = p.end_spawn_protection().expect("the clear is written");
    assert_eq!(
        delta,
        tcp::ActorStateDelta {
            actor_id: p.actor_id.get(),
            table_selector: u8::try_from(facts::TCP_ACTOR_STATE_TABLE_SELECTOR_ZONE).unwrap(),
            state_tag: u8::try_from(facts::TCP_ACTOR_STATE_TAG_ABNORMAL_TYPE).unwrap(),
            state_value: u32::try_from(facts::TCP_ACTOR_STATE_ABNORMAL_TYPE_NORMAL).unwrap(),
        }
    );
    roundtrip(&TcpMessage::ActorStateDelta(delta));
    assert_eq!(
        framing(&TcpMessage::ActorStateDelta(p.abnormal_type_delta())),
        Some(Framing::Plain)
    );
    assert_eq!(p.abnormal_type, AbnormalType::Normal);
    assert_eq!(p.spawn_protection_until(), None);
    assert!(p.can_attack() && p.can_be_attacked());
    assert_eq!(
        is_blinking_of(&p),
        facts::TCP_ACTOR_STATE_ABNORMAL_TYPE_NORMAL
    );
    // Once: nothing is due and nothing is written again.
    assert!(!p.spawn_protection_due(t0 + Duration::from_secs(3600)));
    assert_eq!(p.end_spawn_protection(), None);
    p.start_spawn_protection(t0 + Duration::from_secs(60));
    assert_eq!(
        p.spawn_protection_until(),
        None,
        "a normal player never restarts it"
    );
}

#[test]
fn a_player_entering_a_zone_without_blink_is_normal_and_nothing_is_scheduled() {
    let zone = ZoneDefinition {
        is_blink_enabled: false,
        ..dorion()
    };
    let mut p = Player::from_row(
        &warrior_row(),
        entry(1, ActorId::new(9000).unwrap()),
        &content_with_zone(zone),
    )
    .unwrap();
    assert_eq!(p.abnormal_type, AbnormalType::Normal);
    assert_eq!(
        is_blinking_of(&p),
        facts::TCP_ACTOR_STATE_ABNORMAL_TYPE_NORMAL
    );
    assert!(p.can_attack() && p.can_be_attacked());
    assert!(!p.guessed_fields().contains(&"spawn_protection_start"));
    let t0 = Instant::now();
    p.start_spawn_protection(t0);
    assert_eq!(p.spawn_protection_until(), None);
    assert!(!p.spawn_protection_due(t0 + SPAWN_PROTECTION));
    assert_eq!(p.end_spawn_protection(), None);
}
