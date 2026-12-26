//! Content, character rows and entries shared by the player tests.
#![allow(dead_code, clippy::unwrap_used)]

use glam::{IVec3, Vec3};
use ro_content::test_support::ContentBuilder;
use ro_content::{
    CharacterClass, ClassCoefficient, ClassStart, Content, LevelSelection, Nation, PlayerClass,
    Race, StartPoint, ValueStatus, ZoneDefinition, ZoneLevel,
};
use ro_db::{Appearance, CharacterRow, MORPH_ARRAY_LEN, SKILL_POINT_COLUMNS};
use ro_game::player::{Player, PlayerEntry, PlayerSession};
use ro_game::unit::ActorId;
use ro_protocol::enums::{EDungeonType, RoomType, ZoneAbilityType};
use ro_util::credential::SessionKey;
use ro_util::{AccountId, CharacterId, ClientBuild, Gold, ZoneId};

pub const DORION: i32 = 7000;

pub fn coefficient(class: PlayerClass, hp: f32, mp: f32, sp: f32) -> ClassCoefficient {
    ClassCoefficient {
        class_code: i32::from(u8::from(class)),
        short_sword: 0.0,
        sword: 0.0,
        axe: 0.0,
        club: 0.0,
        spear: 0.0,
        pole: 0.0,
        staff: 0.0,
        bow: 0.0,
        jamadar: 0.0,
        health_factor: hp,
        intelligence_mana_factor: mp,
        stamina_mana_factor: sp,
        defense_factor: 1.0,
        hit_rate: 0.0,
        evasion_rate: 0.0,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn start(
    race: Race,
    character_class: CharacterClass,
    class: PlayerClass,
    stats: [i32; 5],
    vitals: (i32, i32),
    status: ValueStatus,
) -> ClassStart {
    ClassStart {
        race,
        nation: Nation::Karus,
        character_class,
        class,
        strength: stats[0],
        stamina: stats[1],
        dexterity: stats[2],
        intelligence: stats[3],
        charisma: stats[4],
        stat_points: 10,
        stat_status: status,
        maximum_health: vitals.0,
        maximum_mana: vitals.1,
        vital_status: status,
        zone_id: ZoneId(DORION),
        location_cm: Vec3::new(-103_610.45, -2891.39, -56.87),
        rotation_yaw_deg: 0.0,
        random_radius_cm: 1880.0,
    }
}

pub fn dorion() -> ZoneDefinition {
    ZoneDefinition {
        zone_id: ZoneId(DORION),
        zone_name: "Dorion".to_owned(),
        zone_packet_name: "New_Dorion".to_owned(),
        room_type: RoomType::None,
        event_room_type: None,
        dungeon_type: None::<EDungeonType>,
        zone_type: ZoneAbilityType::ZoneAbilityNeutral,
        zone_flags: 0,
        tariff: 10,
        minimum_level: 1,
        maximum_level: 85,
        general_chat_id: DORION,
        trade_chat_id: DORION,
        loyalty_source: 50,
        loyalty_target: -50,
        is_pvp_coin_drop: false,
        is_add_loyalty_monthly: false,
        is_trade_other_nation: false,
        is_trade_same_nation: true,
        trade_player_merchant: 1,
        is_talk_other_nation: false,
        is_talk_same_nation: true,
        is_attack_same_nation: false,
        is_attack_other_nation: true,
        is_war_zone: false,
        is_friendly_npc: false,
        is_clan_update: true,
        is_blink_enabled: true,
        is_player_kill_zone: false,
        is_player_kill_event_zone: false,
        is_event_zone: false,
        is_block_pawn: false,
        maximum_users: 1000,
        row_status: ValueStatus::Observed,
    }
}

/// Warrior (observed level-1 values) and Mage (guessed) of character-values.md §3b.
pub fn content() -> Content {
    content_with_zone(dorion())
}

/// [`content`] with `zone` as its only zone (a Dorion variant, e.g. without blink).
pub fn content_with_zone(zone: ZoneDefinition) -> Content {
    content_builder(zone).build().unwrap()
}

/// The builder of [`content_with_zone`], for a test that adds rows of its own (items).
pub fn content_builder(zone: ZoneDefinition) -> ContentBuilder {
    ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
        .zone(zone)
        .class_coefficient(coefficient(PlayerClass::Warlord, 0.0026, 0.0, 0.003))
        .class_coefficient(coefficient(PlayerClass::Archmage, 0.0010, 0.0018, 0.0))
        .class_start(start(
            Race::OrcWarriorMale,
            CharacterClass::Warrior,
            PlayerClass::Warlord,
            [70, 70, 60, 50, 40],
            (41, 21),
            ValueStatus::Observed,
        ))
        .class_start(start(
            Race::OrcMageMale,
            CharacterClass::Mage,
            PlayerClass::Archmage,
            [50, 40, 50, 75, 75],
            (32, 62),
            ValueStatus::Guessed,
        ))
        .magic(MAGIC_IDS[0])
        .magic(MAGIC_IDS[1])
        // Sprint: +50 % running speed for 10 s (`content.magic_type_4`, E2E-A, Task 22)
        .magic_speed_effect(SPRINT, 10, 150)
        // A slow: `Speed` below 100 (test values; Task 22 fix round 2)
        .magic_speed_effect(SLOW, 5, 60)
        // A long speed-up: +50 % for 600 s (test values; Task 22 fix round 3)
        .magic_speed_effect(LONG_SPEED_UP, 600, 150)
        // A speed no real row has, beyond u16 (test values; Task 22 review M-9)
        .magic_speed_effect(ABSURD_SPEED_UP, 10, 70_000)
        // Their skill rows (Phase 3 Task 25: a cast lands through the magic engine): instant self
        // buffs without a cost, a cooldown or a class.
        .magic_def(speed_buff(SPRINT, 10, 150).0, speed_buff(SPRINT, 10, 150).1)
        .magic_def(speed_buff(SLOW, 5, 60).0, speed_buff(SLOW, 5, 60).1)
        .magic_def(
            speed_buff(LONG_SPEED_UP, 600, 150).0,
            speed_buff(LONG_SPEED_UP, 600, 150).1,
        )
        .magic_def(
            speed_buff(ABSURD_SPEED_UP, 10, 70_000).0,
            speed_buff(ABSURD_SPEED_UP, 10, 70_000).1,
        )
        // L_Dorion and a town point per nation (Task 25)
        .zone_level(ZoneLevel {
            zone_id: ZoneId(DORION),
            level_path: DORION_LEVEL.to_owned(),
            map_name: None,
            level_selection: LevelSelection::Only,
            is_default: true,
            landing_level_number: None,
            row_status: ValueStatus::Observed,
        })
        .start_point(town_point(
            "LunaskarCastleTown1_0",
            KARUS_TOWN,
            KARUS_TOWN_RADIUS,
            Nation::Karus,
        ))
        .start_point(town_point(
            "ProteanTown_Test",
            ELMORAD_TOWN,
            ELMORAD_TOWN_RADIUS,
            Nation::Elmorad,
        ))
        // A Karus gate of L_Dorion and its destinations (Task 27; test values in the official
        // shape: GateListName menu order, DT_TeleportGateInfoDB rows).
        .gate(ro_content::GateActor {
            level_path: DORION_LEVEL.to_owned(),
            actor_name: "GateActor_Test".to_owned(),
            gate_guid: GATE_GUID.to_owned(),
            position_cm: GATE,
            nation: Nation::Karus,
            click_distance_cm: GATE_CLICK_DISTANCE,
            destination_names: GATE_MENU.iter().map(|&d| d.to_owned()).collect(),
        })
        // A gate of every nation (the export's L_ClanBoss_5v5 gates are `Nation::All`) at the same
        // place, to Lunaskar only (Task 27 review M-1).
        .gate(ro_content::GateActor {
            level_path: DORION_LEVEL.to_owned(),
            actor_name: "GateActor_AllNations_Test".to_owned(),
            gate_guid: ALL_NATIONS_GATE_GUID.to_owned(),
            position_cm: GATE,
            nation: Nation::All,
            click_distance_cm: GATE_CLICK_DISTANCE,
            destination_names: vec![GATE_MENU[0].to_owned()],
        })
        // A gate to the OrcCamp spot above the most a gate costs (Phase 4 Task 14).
        .gate(ro_content::GateActor {
            level_path: DORION_LEVEL.to_owned(),
            actor_name: "GateActor_Dear_Test".to_owned(),
            gate_guid: DEAR_GATE_GUID.to_owned(),
            position_cm: GATE,
            nation: Nation::Karus,
            click_distance_cm: GATE_CLICK_DISTANCE,
            destination_names: vec!["DearCamp".to_owned()],
        })
        .teleport_gate(teleport_gate("DearCamp", 1, 85, 0, DEAR_GATE_COST))
        .start_point(StartPoint {
            gate_name: "Dear Camp".to_owned(),
            level_number: 0,
            ..town_point(
                "DearCampTown_Test",
                ORC_CAMP,
                ORC_CAMP_RADIUS,
                Nation::Karus,
            )
        })
        .teleport_gate(teleport_gate("LunaskarKingdom", 1, 85, LUNASKAR, GATE_COST))
        .teleport_gate(teleport_gate("OrcCamp", 1, 85, 0, GATE_COST))
        .teleport_gate(teleport_gate("Haddar", 59, 85, 0, GATE_COST))
        .teleport_gate(teleport_gate("ProteanKingdom", 1, 85, PROTEAN, GATE_COST))
        // OrcCamp's arrival point in L_Dorion (its zone is none, so it is no town point).
        .start_point(StartPoint {
            gate_name: "Orc Camp".to_owned(),
            level_number: 0,
            ..town_point("OrcCampTown_Test", ORC_CAMP, ORC_CAMP_RADIUS, Nation::Karus)
        })
        // Haddar's arrival point (never reached: the level range refuses it).
        .start_point(StartPoint {
            gate_name: "Haddar".to_owned(),
            level_number: 0,
            ..town_point("HaddarTown_Test", ORC_CAMP, ORC_CAMP_RADIUS, Nation::Karus)
        })
        // Lunaskar's default level and its Karus town point.
        .zone_level(ZoneLevel {
            zone_id: ZoneId(LUNASKAR),
            level_path: LUNASKAR_LEVEL.to_owned(),
            map_name: None,
            level_selection: LevelSelection::Only,
            is_default: true,
            landing_level_number: None,
            row_status: ValueStatus::Observed,
        })
        .start_point(StartPoint {
            level_path: LUNASKAR_LEVEL.to_owned(),
            level_number: LUNASKAR,
            ..town_point(
                "LunaskarTown_Test",
                LUNASKAR_TOWN,
                LUNASKAR_TOWN_RADIUS,
                Nation::Karus,
            )
        })
        // ...and its Elmorad town point (test values).
        .start_point(StartPoint {
            level_path: LUNASKAR_LEVEL.to_owned(),
            level_number: LUNASKAR,
            ..town_point(
                "LunaskarElmoradTown_Test",
                LUNASKAR_ELMORAD_TOWN,
                LUNASKAR_TOWN_RADIUS,
                Nation::Elmorad,
            )
        })
}

/// The all-nations test gate's GUID (test value).
pub const ALL_NATIONS_GATE_GUID: &str = "0A0B0C0D-11223344-55667788-99AABBCD";
/// Lunaskar's Elmorad town point (test values, 50 m west of the Karus one).
pub const LUNASKAR_ELMORAD_TOWN: Vec3 = Vec3::new(173_000.0, 13_000.0, 2_100.0);

/// Lunaskar Kingdom's zone number.
pub const LUNASKAR: i32 = 2000;
/// A zone no test server serves.
pub const PROTEAN: i32 = 1000;
/// The package of Lunaskar's default level.
pub const LUNASKAR_LEVEL: &str = "/Game/Maps/LunaskarKingdom/L_LunaskarKingdom";
/// The test gate's GUID (test value, the official 35-character form).
pub const GATE_GUID: &str = "0A0B0C0D-11223344-55667788-99AABBCC";
/// The test gate: 10 m east of the Karus town point, so the first player stands in its reach.
pub const GATE: Vec3 = Vec3::new(-102_610.45, -2891.3936, -56.871857);
/// `ClickDistance` of every official gate (K75), cm.
pub const GATE_CLICK_DISTANCE: f32 = 2500.0;
/// The test gate's menu (`GateListName`), in menu order.
pub const GATE_MENU: [&str; 4] = ["LunaskarKingdom", "OrcCamp", "Haddar", "ProteanKingdom"];
/// The gate whose only destination costs [`DEAR_GATE_COST`].
pub const DEAR_GATE_GUID: &str = "0A0B0C0D-11223344-55667788-99AABBCE";
/// Above `GATE_COST_MAXIMUM` also after the 25 % of a Farm premium.
pub const DEAR_GATE_COST: i64 = 200_000;
/// `TeleportCost` of every destination of [`GATE_MENU`].
pub const GATE_COST: i64 = 1_000;
/// OrcCamp's arrival point in L_Dorion (test values) and its RandomRadius.
pub const ORC_CAMP: Vec3 = Vec3::new(-60_000.0, 40_000.0, 100.0);
pub const ORC_CAMP_RADIUS: f32 = 500.0;
/// Lunaskar's Karus town point (test values) and its RandomRadius.
pub const LUNASKAR_TOWN: Vec3 = Vec3::new(178_000.0, 13_000.0, 2_100.0);
pub const LUNASKAR_TOWN_RADIUS: f32 = 800.0;

/// A `DT_TeleportGateInfoDB` row.
fn teleport_gate(
    name: &str,
    minimum_level: i32,
    maximum_level: i32,
    level_number: i32,
    cost: i64,
) -> ro_content::TeleportGate {
    ro_content::TeleportGate {
        name: name.to_owned(),
        minimum_level,
        maximum_level,
        level_number,
        cost: Gold(cost),
    }
}

/// The package of the Dorion level.
pub const DORION_LEVEL: &str = "/Game/Maps/Dorion/L_Dorion";

/// The Karus town point of L_Dorion (`content.map_start_point` `LunaskarCastleTown1_0`, build
/// 2026-12-04): its centre and RandomRadius.
pub const KARUS_TOWN: Vec3 = Vec3::new(-103_610.45, -2891.3936, -56.871857);
/// RandomRadius of [`KARUS_TOWN`], cm.
pub const KARUS_TOWN_RADIUS: f32 = 1880.2515;

/// An Elmorad town point of L_Dorion (test values: 86 m east of the Karus point, so a landing
/// tells the two apart; the real `ProteanCastleTown1_1` overlaps the Karus point).
pub const ELMORAD_TOWN: Vec3 = Vec3::new(-95_000.0, -2871.0, -66.0);
/// RandomRadius of [`ELMORAD_TOWN`] (the real `ProteanCastleTown1_1`'s), cm.
pub const ELMORAD_TOWN_RADIUS: f32 = 1236.185;

/// A town point of `nation` in L_Dorion for zone 7000.
fn town_point(actor_name: &str, at: Vec3, radius_cm: f32, nation: Nation) -> StartPoint {
    StartPoint {
        level_path: DORION_LEVEL.to_owned(),
        actor_name: actor_name.to_owned(),
        location_cm: at,
        rotation_pitch_deg: 0.0,
        rotation_yaw_deg: 0.0,
        rotation_roll_deg: 0.0,
        town_nation: nation,
        random_radius_cm: radius_cm,
        nation,
        minimum_level: 1,
        maximum_level: 85,
        level_number: DORION,
        gate_name: String::new(),
        player_level_cap: 0,
    }
}

/// The name of the skill [`speed_buff`] makes of `id`.
pub fn speed_buff_name(id: i32) -> String {
    format!("Speed {id}")
}

/// The skill row of a speed buff of the tests (Phase 3 Task 25): an instant self buff of type 4 with no
/// cost, cooldown or class; its speed and duration are the `magic_speed_effect` of the builder.
pub fn speed_buff(
    id: i32,
    duration_seconds: u32,
    speed_percent: i32,
) -> (ro_content::MagicBase, Vec<ro_content::MagicEffect>) {
    let base = ro_content::MagicBase {
        magic_id: ro_content::MagicId(id),
        // A name of its own: two skills of a class at one place of its tree must be told apart (a nation
        // change translates the bar by name, `MagicTable::tree_counterparts`).
        english_name: speed_buff_name(id),
        skill_page_id: 1060,
        class: Some(PlayerClass::Warlord),
        category: Some(ro_content::SkillPointCategory::SkillPointFree),
        required_skill_points: 0,
        needs_unlock: false,
        mana_cost: 0,
        required_item: None,
        cast_time: ro_content::RawCastTime(0.0),
        cooldown: std::time::Duration::ZERO,
        cast_range: ro_content::CastRange::SelfOrWeapon,
        target: ro_protocol::enums::SkillMoral::MoralSelf,
        special_type: ro_protocol::enums::EMagicEtcTypes::None,
        first_effect_type: 4,
        second_effect_type: 0,
        success_rate: ro_content::RawSuccessRate(100),
        item_group: ro_content::RawItemGroup(9),
        setting: ro_content::MagicServerSetting::default(),
    };
    let row = ro_content::MagicType4 {
        magic_id: ro_content::MagicId(id),
        buff_type: 6,
        radius_cm: 0,
        duration_seconds,
        attack_speed_percent: 100,
        movement_speed_percent: speed_percent,
        defense: 0,
        defense_percent: 100,
        maximum_health: 0,
        maximum_health_percent: 100,
        maximum_mana: 0,
        maximum_mana_percent: 100,
        strength: 0,
        stamina: 0,
        dexterity: 0,
        intelligence: 0,
        charisma: 0,
        resistances: ro_content::BuffResistances {
            fire: 0,
            cold: 0,
            lightning: 0,
            magic: 0,
            disease: 0,
            poison: 0,
        },
        attack: 100,
        magic_attack: 100,
        special_amount: 0,
        hit_rate: 100,
        avoid_rate: 0,
        experience_percent: 0,
        is_passive_ability: None,
    };
    (base, vec![ro_content::MagicEffect::Buff(row)])
}

/// The Sprint skill (magic 30323821: `MAGIC_TYPE4.Speed` 150 for 10 s; the E2E-A cast).
pub const SPRINT: i32 = 30_323_821;

/// A slow (test values: `MAGIC_TYPE4.Speed` 60 for 5 s): it never speeds the caster up.
pub const SLOW: i32 = 105_003_001;

/// A long speed-up (test values: `MAGIC_TYPE4.Speed` 150 for 600 s; the content has rows of 600 to
/// 3600 s).
pub const LONG_SPEED_UP: i32 = 105_004_001;

/// A speed-up whose `Speed` (70000) does not fit the window's u16 (test values; the content's
/// highest is 200).
pub const ABSURD_SPEED_UP: i32 = 105_005_001;

/// Two magic ids of [`content`] (test values), for the skill-bar tests.
pub const MAGIC_IDS: [i32; 2] = [105_001_001, 105_002_001];

pub fn row(race: Race, class: PlayerClass, stats: [i32; 5], vitals: (i32, i32)) -> CharacterRow {
    CharacterRow {
        id: CharacterId(170_647),
        account: AccountId(238_402),
        slot: 0,
        name: "New_Hero1".to_owned(),
        nation: i32::from(u8::from(Nation::Karus)),
        race: i32::from(u8::from(race)),
        class: i32::from(u8::from(class)),
        level: 1,
        experience: 0,
        health: vitals.0,
        mana: vitals.1,
        strength: stats[0],
        stamina: stats[1],
        dexterity: stats[2],
        intelligence: stats[3],
        charisma: stats[4],
        stat_points: 10,
        skill_points: [0; SKILL_POINT_COLUMNS],
        awake_level: 0,
        action_points: 0,
        action_points_reset_day: None,
        gold: 0,
        loyalty: 0,
        loyalty_monthly: 0,
        loyalty_period: None,
        verify_rank: 0,
        zone_id: DORION,
        channel: None,
        resurrection_gate_name: None,
        position: IVec3::new(-103_610, -2891, -56),
        rotation_yaw: 0.0,
        appearance: Appearance {
            skin_color_index: 0,
            eye_index: 2,
            hair_index: 1,
            hair_color: -16_777_216,
            eye_color: -1,
            lip_edge_color: 0,
            lip_center_color: 0,
            eye_shadow_color: 0,
            eyelash_color: 0,
            head_tattoo_image_index: 255,
            tattoo_color: 0,
            mask_scalar: 10,
            fade_distance: 100,
            morph_array: vec![0; MORPH_ARRAY_LEN],
        },
        game_total_seconds: 0,
        logged_out_at: None,
        created_at: jiff::Timestamp::UNIX_EPOCH,
        hides_equipment_info: false,
    }
}

pub fn warrior_row() -> CharacterRow {
    row(
        Race::OrcWarriorMale,
        PlayerClass::Warlord,
        [70, 70, 60, 50, 40],
        (41, 21),
    )
}

pub fn mage_row() -> CharacterRow {
    row(
        Race::OrcMageMale,
        PlayerClass::Archmage,
        [50, 40, 50, 75, 75],
        (32, 62),
    )
}

pub fn entry(authority: i32, actor_id: ActorId) -> PlayerEntry {
    PlayerEntry {
        authority,
        actor_id,
        bank_money: Gold(0),
        seal_password: None,
        premiums: ro_game::premium::Premiums::default(),
        session: PlayerSession {
            session_key: SessionKey::new("test-session-key".to_owned()),
            session_idx: 3,
            start_time_s: 120,
            from_previous_level: false,
        },
        items: Vec::new(),
        shortcuts: Vec::new(),
        saved_skills: Vec::new(),
        professions: Vec::new(),
        animals: Vec::new(),
        helper: ro_db::CharacterHelper::default(),
        auto_loot: None,
        quests: Vec::new(),
        sign_ins: Vec::new(),
        bingo: Vec::new(),
    }
}

pub fn player(row: &CharacterRow, authority: i32) -> Player {
    Player::from_row(
        row,
        entry(authority, ActorId::new(9000).unwrap()),
        &content(),
    )
    .unwrap()
}

/// A server-side zone TCP connection over an in-memory stream after the cipher handshake (c2s
/// 0x79, s2c nonce frame): its outbound queue, which a `PlayerJoin` carries, and the client end,
/// which the caller keeps open. The writer task runs; nothing reads the client end.
pub async fn connection(
    clock: std::sync::Arc<ro_util::ManualClock>,
) -> (ro_net_tcp::TcpSender, tokio::io::DuplexStream) {
    use rand::SeedableRng;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio_util::codec::{Decoder, Encoder};

    let (server, mut client) = tokio::io::duplex(1 << 16);
    let conn = ro_net_tcp::TcpConn::new(
        ro_net_tcp::CipherKey::from_facts(),
        ro_net_tcp::TcpLimits::default(),
        clock,
    );
    let mut rng = rand::rngs::StdRng::seed_from_u64(3);
    let accept = conn.accept(server, &mut rng);
    let handshake = async {
        let mut codec = ro_net_tcp::FrameCodec::new(u16::MAX);
        let mut push = Vec::new();
        ro_protocol::TcpMessage::LoginPush(ro_protocol::tcp::LoginPush {})
            .encode(&mut push)
            .unwrap();
        let mut wire = bytes::BytesMut::new();
        codec
            .encode(
                ro_net_tcp::Frame {
                    frame_type: ro_net_tcp::FrameType::Cipher,
                    payload: bytes::Bytes::from(push),
                },
                &mut wire,
            )
            .unwrap();
        client.write_all(&wire).await.unwrap();
        let mut buf = bytes::BytesMut::new();
        while codec.decode(&mut buf).unwrap().is_none() {
            assert_ne!(client.read_buf(&mut buf).await.unwrap(), 0, "nonce frame");
        }
    };
    let ((), accepted) = tokio::join!(handshake, accept);
    let (_reader, writer) = accepted.unwrap();
    let sender = writer.sender();
    tokio::spawn(writer.run());
    (sender, client)
}
