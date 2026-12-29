//! The daily sign-in list (plan Phase 7 Task 27) against the official session of 2026-12-04
//! (`tests/golden/2026-12-04/udp-bunches.jsonl`, reliable sequences 849 to 851 of channel 3): the list the
//! server writes for a character without a gift is the captured call bit for bit. The 28 gifts are those of
//! `docs/phase-7/sign-in-rewards.csv`, which the content migration seeds
//! (`ro-content::phase7_events_real` compares the two).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

mod common;
#[path = "common/ue_client.rs"]
mod ue_client;

use std::collections::BTreeSet;

use ro_bitstream::BitReader;
use ro_content::sign_in::{SignInEventRow, SignInRewardRow, SignInRows};
use ro_content::{Item, ItemBase};
use ro_game::daily::sign_in::details;
use ro_net_ue::replication::{ContentObject, read_content_block_header};
use ro_net_ue::{Bits, WireBunch};
use ro_pcap::load_fixture;
use ro_protocol::rpcs::social_system_component_c::ClientUpdateSequentialDetailsParams;
use ro_protocol::udp;
use ro_util::ItemId;
use serde_json::Value;
use ue_client::{AnyRefs, Delivered, Item as Sent, call, decode, items, take};

const LIST: &str = include_str!("../../../docs/phase-7/sign-in-rewards.csv");
/// The controller's channel and the three pieces of the call; the piece before them exports the
/// component's name.
const CHANNEL: u64 = 3;
const PIECES: std::ops::RangeInclusive<u64> = 849..=851;
/// The bits of the joined pieces (`docs/phase-7/re-daily.md`).
const BITS: usize = 19_916;

/// The captured bunch, its pieces joined.
fn captured() -> Bits {
    let fx = load_fixture("2026-12-04", "udp-bunches");
    let mut data = Bits::new();
    let mut pieces = 0;
    for v in &fx.records {
        let number = |k: &str| v.get(k).and_then(Value::as_u64);
        let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default();
        if number("session") != Some(0)
            || text("dir") != "s2c"
            || number("channel") != Some(CHANNEL)
            || !number("ch_seq").is_some_and(|seq| PIECES.contains(&seq))
        {
            continue;
        }
        let bytes = hex::decode(text("hex")).unwrap();
        let bits = usize::try_from(number("bits").unwrap()).unwrap();
        let bunch = WireBunch::read(&mut BitReader::new(&bytes, bits)).unwrap();
        assert!(!bunch.header().has_package_map_exports);
        data.append(bunch.data());
        pieces += 1;
    }
    assert_eq!(pieces, 3, "vacuum guard");
    assert_eq!(data.len(), BITS);
    data
}

/// The server's own call: the seeded list for a character that has received nothing.
fn written() -> ClientUpdateSequentialDetailsParams {
    let rewards: Vec<SignInRewardRow> = LIST
        .lines()
        .skip(1)
        .enumerate()
        .map(|(index, line)| {
            // day,item_id,name,amount,duration,expiration_minutes,item_flag
            let cells: Vec<&str> = line.split(',').collect();
            let number = |i: usize| cells[i].parse::<i32>().unwrap();
            SignInRewardRow {
                event: 1,
                index: i16::try_from(index).unwrap(),
                item: ItemId(number(1)),
                count: number(3),
                duration: number(4),
                unused_expiry_minutes: Some(number(5)),
            }
        })
        .collect();
    assert_eq!(rewards.len(), 28, "list_has_28_days");
    let mut builder = common::content_builder(common::dorion());
    let given: BTreeSet<i32> = rewards.iter().map(|row| row.item.0).collect();
    for id in given {
        builder = builder
            .item_base(ItemBase {
                item_base_id: ItemId(id / 1000 * 1000),
                extension_number: 0,
            })
            .item(single_item(id));
    }
    let content = builder
        .sign_ins(SignInRows {
            events: vec![SignInEventRow {
                event: 1,
                name: "Captured".to_owned(),
                event_hash: 0,
                starts_at_s: None,
                completes_at_s: None,
                is_enabled: true,
            }],
            rewards,
        })
        .build()
        .unwrap();
    let event = content.sign_ins.running(0).expect("the list runs");
    details(
        event,
        None,
        jiff::Timestamp::UNIX_EPOCH,
        ro_game::server_zone::ServerZone::default(),
    )
}

fn single_item(id: i32) -> Item {
    Item {
        item_id: ItemId(id),
        extension_number: 0,
        name: String::new(),
        kind: 0,
        slot: 0,
        race_code: 0,
        class_code: 0,
        required_level: 0,
        weight: 0,
        defense: 0,
        strength_bonus: 0,
        stamina_bonus: 0,
        dexterity_bonus: 0,
        intelligence_bonus: 0,
        charisma_bonus: 0,
        maximum_health_bonus: 0,
        maximum_mana_bonus: 0,
        duration: 1,
        countable: 0,
    }
}

// covers: rpc:SocialSystemComponent_C.Client_UpdateSequentialDetails
#[test]
fn first_answer_matches_the_capture() {
    let data = captured();
    let written = written();
    // The fields first, for a readable difference.
    let sent = items(
        &Delivered {
            channel: 3,
            data: data.clone(),
            open: false,
            reliable: true,
            datagram: 0,
        },
        &udp::MMO_PLAYER_CONTROLLER_C,
    );
    let [Sent::SubRpc(_, name, params)] = &sent[..] else {
        panic!("one call on a component, got {sent:?}");
    };
    assert_eq!(*name, ClientUpdateSequentialDetailsParams::NAME);
    assert_eq!(
        decode::<ClientUpdateSequentialDetailsParams>(params),
        written
    );
    // Then the whole call, its field header included.
    let mut r = data.reader();
    let header = read_content_block_header(&mut r, true, &mut AnyRefs).unwrap();
    assert!(matches!(header.object, ContentObject::StablyNamed(_)));
    let block = take(&mut r, header.payload_bits);
    assert_eq!(r.remaining(), 0, "nothing after the call");
    let ours = Bits::from_writer(call(&written, &udp::SOCIAL_SYSTEM_COMPONENT_C));
    assert_eq!(ours, block);
}
