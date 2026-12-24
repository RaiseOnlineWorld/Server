//! Phase 2 UDP catalog records (plan Phase 2 Task 16): the codec of the records Task 16 resolved
//! (round trip and malformed input, R-PROTO-8) and the relevancy facts of R-01.
//!
//! The capture comparison of the system message is `phase2_udp_golden.rs`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

use ro_bitstream::{BitReader, BitWriter};
use ro_protocol::enums::MmoESystemMessageType;
use ro_protocol::rpcs::social_system_component_c::{
    ClientClientGetActiveZoneListParams, ClientReceiveSystemMessageParams,
};
use ro_protocol::structs::{ChannelSpesificRulesData, ZoneNetWorkOnlineServer};
use ro_protocol::{DecodeError, FString, facts};

/// The zone-entry line of the reference capture (frame 1547): Alert, "You have entered Dorion 1".
fn zone_entry() -> ClientReceiveSystemMessageParams {
    ClientReceiveSystemMessageParams {
        system_message_type: Some(MmoESystemMessageType::Alert),
        message: Some(FString::new("You have entered Dorion 1")),
    }
}

fn encode(params: &ClientReceiveSystemMessageParams) -> (Vec<u8>, usize) {
    let mut w = BitWriter::new();
    params.encode(&mut w).unwrap();
    let bits = w.num_bits();
    (w.finish(false), bits)
}

#[test]
fn system_message_params_roundtrip() {
    let params = zone_entry();
    let (bytes, bits) = encode(&params);
    // Send bit + 4-bit enum (ESystemMessageType _MAX = 10) + send bit + FString (i32 length and 26
    // bytes with the terminator): the capture's 246 parameter bits.
    assert_eq!(bits, 1 + 4 + 1 + 32 + 26 * 8);
    let mut r = BitReader::new(&bytes, bits);
    let back = ClientReceiveSystemMessageParams::decode(&mut r).unwrap();
    assert_eq!(r.position(), bits, "the whole parameter block is consumed");
    assert_eq!(back, params);

    // Every value of the enum fits its 4 bits and comes back.
    for raw in 0u8..=9 {
        let kind = MmoESystemMessageType::try_from(raw).unwrap();
        let params = ClientReceiveSystemMessageParams {
            system_message_type: Some(kind),
            message: None,
        };
        let (bytes, bits) = encode(&params);
        assert_eq!(bits, 1 + 4 + 1);
        let back = ClientReceiveSystemMessageParams::decode(&mut BitReader::new(&bytes, bits));
        assert_eq!(back.unwrap(), params);
    }

    // Nothing sent: two zero send bits.
    let empty = ClientReceiveSystemMessageParams {
        system_message_type: None,
        message: None,
    };
    let (bytes, bits) = encode(&empty);
    assert_eq!(bits, 2);
    let back = ClientReceiveSystemMessageParams::decode(&mut BitReader::new(&bytes, bits));
    assert_eq!(back.unwrap(), empty);
}

#[test]
fn malformed_system_message_params_are_errors() {
    // A value beyond the enum (10 is _MAX, 11..=15 are unused 4-bit values) is refused.
    for raw in 10u64..=15 {
        let mut w = BitWriter::new();
        w.write_bit(true);
        w.write_bits(raw, 4);
        w.write_bit(false);
        let bits = w.num_bits();
        let bytes = w.finish(false);
        let err = ClientReceiveSystemMessageParams::decode(&mut BitReader::new(&bytes, bits));
        assert!(
            matches!(err, Err(DecodeError::InvalidEnum { .. })),
            "{raw}: {err:?}"
        );
    }
    // Every truncation of the zone-entry block is an error, never a panic.
    let (bytes, bits) = encode(&zone_entry());
    for cut in 0..bits {
        let r = ClientReceiveSystemMessageParams::decode(&mut BitReader::new(&bytes, cut));
        assert!(r.is_err(), "cut at {cut} of {bits}");
    }
    // A string length beyond the bits that follow is an error.
    let mut w = BitWriter::new();
    w.write_bit(false);
    w.write_bit(true);
    w.write_u32_le(1_000_000);
    let bits = w.num_bits();
    let bytes = w.finish(false);
    assert!(ClientReceiveSystemMessageParams::decode(&mut BitReader::new(&bytes, bits)).is_err());
}

/// `NetCullDistanceSquared` as the radius interest management uses (cm).
fn radius_cm(squared: i64) -> f64 {
    (squared as f64).sqrt()
}

#[test]
fn relevancy_facts_follow_the_class_defaults() {
    // R-01: pawns, NPCs and player states cull at 80 m, MerchantProxyLite_C keeps the engine's 150 m.
    let eighty = [
        facts::UDP_RELEVANCY_MODULAR_PLAYER_CHARACTER_C_NET_CULL_DISTANCE_SQ,
        facts::UDP_RELEVANCY_MMO_PLAYER_STATE_C_NET_CULL_DISTANCE_SQ,
        facts::UDP_RELEVANCY_NPC_C_NET_CULL_DISTANCE_SQ,
    ];
    for squared in eighty {
        assert_eq!(radius_cm(squared), 8000.0);
    }
    assert_eq!(
        radius_cm(facts::UDP_RELEVANCY_MERCHANT_PROXY_LITE_C_NET_CULL_DISTANCE_SQ),
        15_000.0
    );

    // Only the world actors are always relevant; only the player state is owner-only (R-15).
    assert_eq!(
        [
            facts::UDP_RELEVANCY_SOCIAL_GAME_STATE_C_ALWAYS_RELEVANT,
            facts::UDP_RELEVANCY_WORLD_SETTINGS_ALWAYS_RELEVANT,
            facts::UDP_RELEVANCY_MODULAR_PLAYER_CHARACTER_C_ALWAYS_RELEVANT,
            facts::UDP_RELEVANCY_MMO_PLAYER_STATE_C_ALWAYS_RELEVANT,
            facts::UDP_RELEVANCY_NPC_C_ALWAYS_RELEVANT,
            facts::UDP_RELEVANCY_MERCHANT_PROXY_LITE_C_ALWAYS_RELEVANT,
        ],
        [true, true, false, false, false, false]
    );
    assert_eq!(
        [
            facts::UDP_RELEVANCY_MMO_PLAYER_STATE_C_ONLY_RELEVANT_TO_OWNER,
            facts::UDP_RELEVANCY_MODULAR_PLAYER_CHARACTER_C_ONLY_RELEVANT_TO_OWNER,
            facts::UDP_RELEVANCY_NPC_C_ONLY_RELEVANT_TO_OWNER,
            facts::UDP_RELEVANCY_MERCHANT_PROXY_LITE_C_ONLY_RELEVANT_TO_OWNER,
        ],
        [true, false, false, false]
    );

    // Update rates and priorities: pawn and NPC 5 Hz, player state 2 Hz, priority 3; the merchant
    // proxy keeps the engine defaults 100 Hz and 1.
    assert_eq!(
        facts::UDP_RELEVANCY_MODULAR_PLAYER_CHARACTER_C_NET_UPDATE_FREQUENCY,
        5.0
    );
    assert_eq!(facts::UDP_RELEVANCY_NPC_C_NET_UPDATE_FREQUENCY, 5.0);
    assert_eq!(
        facts::UDP_RELEVANCY_MMO_PLAYER_STATE_C_NET_UPDATE_FREQUENCY,
        2.0
    );
    assert_eq!(
        facts::UDP_RELEVANCY_MERCHANT_PROXY_LITE_C_NET_UPDATE_FREQUENCY,
        100.0
    );
    for priority in [
        facts::UDP_RELEVANCY_MODULAR_PLAYER_CHARACTER_C_NET_PRIORITY,
        facts::UDP_RELEVANCY_MMO_PLAYER_STATE_C_NET_PRIORITY,
        facts::UDP_RELEVANCY_NPC_C_NET_PRIORITY,
    ] {
        assert_eq!(priority, 3.0);
    }
    assert_eq!(facts::UDP_RELEVANCY_MERCHANT_PROXY_LITE_C_NET_PRIORITY, 1.0);
}

/// One row of the GM zone list (Task 16b, `ZoneNetWorkOnlineServer`).
fn zone_row(number: i32, channel: i32) -> ZoneNetWorkOnlineServer {
    ZoneNetWorkOnlineServer {
        m_n_zone_number: number,
        main_zone_number: 7000,
        max_user: 500,
        max_login: 50,
        total_user: 12,
        prem_users_percent: 25,
        zone_ip: FString::new("203.0.113.7"),
        zone_port: 7000,
        zone_name: FString::new("Dorion 1"),
        zone_spesific_parameters: ChannelSpesificRulesData {
            channel_id: channel,
            is_row_enable: false,
            is_crafting_disabled: false,
            is_fishing_disabled: false,
            is_all_drop_disabled: false,
            is_item_drop_disabled: false,
            is_gold_drop_disabled: false,
        },
    }
}

// covers: rpc:SocialSystemComponent_C.Client_Client_GetActiveZoneList
#[test]
fn the_gm_zone_list_params_roundtrip() {
    // Task 16b: the reply struct of Server_GmGetActiveZoneList (official session S3.9).
    let params = ClientClientGetActiveZoneListParams {
        zone_list: Some(vec![zone_row(7000, 1), zone_row(7001, 2)]),
        process_index: Some(3),
    };
    let mut w = BitWriter::new();
    params.encode(&mut w).unwrap();
    let bits = w.num_bits();
    let bytes = w.finish(false);
    let mut r = BitReader::new(&bytes, bits);
    let back = ClientClientGetActiveZoneListParams::decode(&mut r).unwrap();
    assert_eq!(r.position(), bits, "the whole parameter block is consumed");
    assert_eq!(back, params);
    // A cut block is an error, never a panic.
    for cut in [1, bits / 2, bits - 1] {
        assert!(
            ClientClientGetActiveZoneListParams::decode(&mut BitReader::new(&bytes, cut)).is_err()
        );
    }
}
