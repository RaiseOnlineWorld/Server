//! The level streaming messages (Phase 5 Task 5c, `ro_game::zone::streaming`): what a client says about
//! the sublevels of its level, and the one answer. The test level is L_Dorion with two sublevels.

use super::*;
use ro_bitstream::BitReader;
use ro_protocol::rep::Rpc;
use ro_protocol::structs::UpdateLevelStreamingLevelStatus;
use ro_protocol::ue::{CookPackageName, LevelVisibilityInfo, LevelVisibilityTransactionId, Name};
use ue_client::AnyRefs;

const FLOOR_1: &str = "/Game/Maps/NarunTower/Sublevel/L_NarunTowerKat1_P";
const FLOOR_2: &str = "/Game/Maps/NarunTower/Sublevel/L_NarunTowerKat2_P";

fn package(name: &str) -> Name {
    Name::Text {
        name: FString::new(name),
        number: 0,
    }
}

/// A sublevel the client shows (`request` `None`: what it reports after the join), or one it asks to
/// change under a request id.
fn entry(name: &str, request: Option<u32>) -> LevelVisibilityInfo {
    LevelVisibilityInfo {
        package_name: package(name),
        file_name: None,
        cook_package_name: CookPackageName::None,
        is_visible: request.is_none(),
        try_make_visible: false,
        visibility_request_id: LevelVisibilityTransactionId {
            is_client_instigator: request.is_some(),
            transaction_index: request.unwrap_or(0),
        },
    }
}

fn one(entry: LevelVisibilityInfo) -> bytes_writer::W {
    call(
        &pc::ServerUpdateLevelVisibilityParams {
            level_visibility: Some(entry),
        },
        pc_class(),
    )
}

fn many(entries: Vec<LevelVisibilityInfo>) -> bytes_writer::W {
    call(
        &pc::ServerUpdateMultipleLevelsVisibilityParams {
            level_visibilities: Some(entries),
        },
        pc_class(),
    )
}

/// A joined player in a level with the sublevels [`FLOOR_1`] and [`FLOOR_2`].
async fn joined() -> Harness {
    let mut h = Harness::with_deps(|deps| {
        deps.session.content = Arc::new(
            common::content_builder(common::dorion())
                .sublevel(common::DORION_LEVEL, FLOOR_1)
                .sublevel(common::DORION_LEVEL, FLOOR_2)
                .build()
                .unwrap(),
        );
    })
    .await;
    h.join();
    h
}

/// The transaction indices of the acknowledgements since `mark`; anything else fails.
fn acks_since(h: &Harness, mark: usize) -> Vec<(Option<Name>, u32)> {
    h.rpcs_since(mark)
        .iter()
        .map(|(channel, name, params, _)| {
            assert_eq!(
                (*channel, *name),
                (h.pc(), "ClientAckUpdateLevelVisibility")
            );
            let ack = decode::<pc::ClientAckUpdateLevelVisibilityParams>(params);
            assert!(ack.b_client_ack_can_make_visible);
            let id = ack.transaction_id.unwrap();
            assert!(id.is_client_instigator, "the engine's client insists on it");
            (ack.package_name, id.transaction_index)
        })
        .collect()
}

// covers: rpc:MMOPlayerController_C.ServerUpdateMultipleLevelsVisibility
#[tokio::test]
async fn the_report_after_the_join_gets_no_answer() {
    let mut h = joined().await;
    let mark = h.mark();
    h.pc_call(&[many(vec![entry(FLOOR_1, None), entry(FLOOR_2, None)])]);
    assert!(h.rpcs_since(mark).is_empty());
    assert!(h.closed.is_empty());
    // Vacuum guard: the same list with one request is answered.
    h.pc_call(&[many(vec![entry(FLOOR_1, None), entry(FLOOR_2, Some(3))])]);
    assert_eq!(acks_since(&h, mark), [(Some(package(FLOOR_2)), 3)]);
}

// covers: rpc:MMOPlayerController_C.ServerUpdateLevelVisibility rpc:MMOPlayerController_C.ClientAckUpdateLevelVisibility
#[tokio::test]
async fn every_request_is_acknowledged_with_its_id() {
    let mut h = joined().await;
    let mark = h.mark();
    h.pc_call(&[one(entry(FLOOR_1, Some(1))), one(entry(FLOOR_1, Some(2)))]);
    assert_eq!(
        acks_since(&h, mark),
        [(Some(package(FLOOR_1)), 1), (Some(package(FLOOR_1)), 2)]
    );
}

#[tokio::test]
async fn a_package_the_level_does_not_stream_gets_no_answer_and_the_link_stays() {
    let mut h = joined().await;
    let mark = h.mark();
    h.pc_call(&[one(entry("/Game/Maps/Dorion/L_Dorion", Some(1)))]);
    // One unknown entry refuses the whole list; an empty list says nothing.
    h.pc_call(&[many(vec![
        entry(FLOOR_1, Some(2)),
        entry("/Game/Maps/Dorion/L_Dorion", None),
    ])]);
    h.pc_call(&[many(Vec::new())]);
    assert!(h.rpcs_since(mark).is_empty());
    assert!(h.closed.is_empty());
    h.pc_call(&[one(entry(FLOOR_1, Some(3)))]);
    assert_eq!(acks_since(&h, mark).len(), 1, "vacuum guard");
}

/// B-2: client 17.0.0 streams the World Partition cells of Dorion and reports them by their packages,
/// `<level>/_Generated_/<cell>` (the trial server's wire log, 2026-12-23). A cell of the player's own
/// level is acknowledged like a sublevel, with no violation, in a level that has no sublevel; a cell of
/// another level stays refused.
#[tokio::test]
async fn a_cell_of_the_own_world_partition_level_is_acknowledged() {
    let mut h = Harness::with_deps(|deps| {
        deps.session.content = Arc::new(common::content_builder(common::dorion()).build().unwrap());
    })
    .await;
    h.join();
    let cell = format!(
        "{}/_Generated_/CQ9638SQU9EVWAMYF7597TGU7",
        common::DORION_LEVEL
    );
    let mark = h.mark();
    h.pc_call(&[
        many(vec![entry(&cell, None)]),
        one(entry(&cell, Some(8))),
        one(entry(
            "/Game/Maps/REMAKE/LunaskarKingdom/L_LunaskarKingdomNew/_Generated_/CQ9638SQU9EVWAMYF7597TGU7",
            Some(9),
        )),
    ]);
    assert_eq!(acks_since(&h, mark), [(Some(package(&cell)), 8)]);
    assert!(h.closed.is_empty());
}

/// The client loads its floors by itself, so the join orders no floor: no `ClientUpdateLevelStreamingStatus`.
/// It still carries the engine's streaming status, as every official join of 2026-12-22 to -26 does (K385
/// section F corrects K320): `ClientUpdateMultipleLevelsStreamingStatus` with an empty list (1 bit, the
/// official size), then `ClientFlushLevelStreaming`, once each, right after `ClientEnableNetworkVoice`.
// covers: rpc:MMOPlayerController_C.ClientUpdateMultipleLevelsStreamingStatus rpc:MMOPlayerController_C.ClientFlushLevelStreaming
#[tokio::test]
async fn the_join_orders_no_floor_and_flushes_the_streaming_status() {
    let h = joined().await;
    let sent = h.rpcs_since(0);
    let names: Vec<&str> = sent.iter().map(|(_, name, ..)| *name).collect();
    assert!(
        names.contains(&"ClientRestart"),
        "vacuum guard: the join is written"
    );
    assert!(!names.contains(&"ClientUpdateLevelStreamingStatus"));
    let count = |order: &str| names.iter().filter(|name| **name == order).count();
    assert_eq!(count("ClientUpdateMultipleLevelsStreamingStatus"), 1);
    assert_eq!(count("ClientFlushLevelStreaming"), 1);
    let at = |order: &str| names.iter().position(|name| *name == order).unwrap();
    assert_eq!(
        at("ClientUpdateMultipleLevelsStreamingStatus"),
        at("ClientEnableNetworkVoice") + 1
    );
    assert_eq!(
        at("ClientFlushLevelStreaming"),
        at("ClientUpdateMultipleLevelsStreamingStatus") + 1
    );
    assert_eq!(
        round_trip(&pc::ClientUpdateMultipleLevelsStreamingStatusParams {
            level_statuses: None
        }),
        1,
        "the size of every official send"
    );
}

/// `rpc` comes back from its own bits, and no cut of them decodes.
fn round_trip<R: Rpc + PartialEq + std::fmt::Debug>(rpc: &R) -> usize {
    let mut w = ro_bitstream::BitWriter::new();
    rpc.write_params(&mut w, &mut AnyRefs).unwrap();
    let bits = w.num_bits();
    let bytes = w.finish(false);
    let mut r = BitReader::new(&bytes, bits);
    assert_eq!(&R::read_params(&mut r, &mut AnyRefs).unwrap(), rpc);
    assert_eq!(r.remaining(), 0);
    for cut in 0..bits {
        let mut r = BitReader::new(&bytes, cut);
        assert!(
            R::read_params(&mut r, &mut AnyRefs).is_err(),
            "{cut} of {bits}"
        );
    }
    bits
}

// covers: rpc:MMOPlayerController_C.ClientUpdateLevelStreamingStatus rpc:MMOPlayerController_C.ClientUpdateMultipleLevelsStreamingStatus rpc:MMOPlayerController_C.ClientFlushLevelStreaming
#[test]
fn the_six_rows_come_back_and_refuse_a_cut_message() {
    let id = LevelVisibilityTransactionId {
        is_client_instigator: true,
        transaction_index: 300,
    };
    assert!(
        round_trip(&pc::ServerUpdateLevelVisibilityParams {
            level_visibility: Some(entry(FLOOR_1, Some(300)))
        }) > 0
    );
    assert!(
        round_trip(&pc::ServerUpdateMultipleLevelsVisibilityParams {
            level_visibilities: Some(vec![entry(FLOOR_1, None), entry(FLOOR_2, Some(1))])
        }) > 0
    );
    assert!(
        round_trip(&pc::ClientAckUpdateLevelVisibilityParams {
            package_name: Some(package(FLOOR_1)),
            transaction_id: Some(id),
            b_client_ack_can_make_visible: true
        }) > 0
    );
    assert!(
        round_trip(&pc::ClientUpdateLevelStreamingStatusParams {
            package_name: Some(package(FLOOR_1)),
            b_new_should_be_loaded: true,
            b_new_should_be_visible: true,
            b_new_should_block_on_load: false,
            // 0 is the zero value of the parameter, which is not sent and reads back as absent.
            lod_index: None,
            transaction_id: Some(id),
            b_new_should_block_on_unload: true
        }) > 0
    );
    assert!(
        round_trip(&pc::ClientUpdateMultipleLevelsStreamingStatusParams {
            level_statuses: Some(vec![UpdateLevelStreamingLevelStatus {
                package_name: package(FLOOR_2),
                lod_index: 0,
                b_new_should_be_loaded: true,
                b_new_should_be_visible: false,
                b_new_should_block_on_load: true,
                b_new_should_block_on_unload: false
            }])
        }) > 0
    );
    assert_eq!(
        round_trip(&pc::ClientFlushLevelStreamingParams {}),
        0,
        "no parameter"
    );
}
