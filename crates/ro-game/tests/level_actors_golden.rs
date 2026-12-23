//! Golden test of the level actors (Task 35, R-PROTO-8, R-TEST-3/4) against the reference session
//! of `tests/golden/2026-12-04/udp-bunches.jsonl` (capture `zone-20261204-141121-multi`): the
//! `ChatAreaMaradon_C` open of the join (frame 1485), the 7 captured `NPC_C` opens (frames
//! 1693-2113) and the 47 `InitNpcClinet` answers (frames 1917-1983) are written by the instance
//! through a real `UeConnection` (`common/level_golden.rs`) and compared with the captured pieces.
//! No tolerance: a difference is fixed in the code or the catalog, never in the fixture.
//!
//! Normalization (fact `udp.netguid.values_session_dependent`):
//! - NetGUIDs: the instance's cache gets an allocator that hands out the captured NetGUIDs in the
//!   order the server assigns them (`ZoneNet::new`, then the join; the level actors in name order).
//!   An object the capture never shows (the `BehaviorComponent` and AI controller of the 40 NPCs
//!   whose open was not captured, the player's actors) gets a NetGUID outside the captured ones.
//! - Channel indices: mapped by actor; every other header field is compared, the reliable
//!   sequences included (each channel's first reliable sequence is the captured 832).
//! - State: the level's actors are the 47 NPCs the answers name, the chat area and the
//!   WorldSettings; each NPC's init seed is the values its captured answer carries (a parameter not
//!   sent is 0, the engine's send rule), its NPC id the `SpawnSSid` of its captured open (a
//!   synthetic id for the 40 others; the answers carry no id), its maximum health the `MaxHp` of
//!   its captured open. Everything else comes from the catalog and the code. The seeds of the
//!   content itself are compared with the captured answers by `level_actors_content.rs`.
//! - `IRep`: a runtime actor id (K94 P5), like a NetGUID a session value. The NPC ids start at the
//!   captured 257, which gives 5 of the 7 captured opens their captured `IRep` (257 + position in
//!   the name order); the official server numbered SylasSupplyMerchant2/3 one lower (256 +
//!   position), for a reason the capture does not show. The content piece of an NPC open is
//!   therefore compared with the captured content written again with our `IRep` in its place; that
//!   the captured content writes again unchanged is checked first.
//! - The client's requests are its own `ServerGetNpcClinet` parameters of c2s frames 1911 and 1937
//!   (by path, or by NetGUID for the 3 NPCs it had been sent), as the client input.
//!
//! What is compared:
//! - The chat area open, opened at the join by both servers: both pieces whole (header and data).
//! - Each NPC open: the export piece's header (its size aside) and the content piece whole (IRep
//!   normalized). The references of our content (decoded from our bunch, in write order) must be
//!   the captured content's. Our export piece is compared bit for bit with what the package map
//!   writes for those references with nothing acknowledged (our opens leave in the join tick); and
//!   the package map, given the captured acknowledgement state (the objects the captured piece
//!   writes without a path), must write the captured export piece bit for bit. The official server
//!   opened these NPCs long after the join, so the two acknowledgement states differ.
//! - Each answer: the content bit for bit and reliable. Our export piece, or its absence, is
//!   compared bit for bit with what the package map writes for the NPC in the state the client had
//!   acknowledged when it asked: the first request bunch leaves before the client received the join
//!   (16 answers with their export), the others after it (no export). The captured export piece of
//!   46 answers (SylasSupplyMerchant2 was acknowledged) is checked against the package map in the
//!   captured acknowledgement state.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::cast_possible_truncation
)]

mod common;
#[path = "common/level_golden.rs"]
mod level_golden;
#[path = "common/ue_client.rs"]
mod ue_client;
#[path = "common/zone_join.rs"]
mod zone_join;

use level_golden::{
    CHAT, Level, REQUESTS_PER_BUNCH, answers, captured_acks, exports_with_acked, logicals,
    npc_content_with_irep, npc_open_references, npc_opens, npc_tape, records, run, same_piece,
};
use ro_net_ue::NetGuid;
use ro_net_ue::replication::read_new_actor;
use ro_pcap::{Fixture, assert_non_vacuous};
use ue_client::AnyRefs;

#[tokio::test]
async fn level_actor_opens_reencode_byte_exact_with_capture_values() {
    let (recs, min_samples) = records();
    let run = run(Level::Capture).await;
    let opens = npc_opens(&recs);
    assert_eq!(opens.len(), 7, "the captured NPC opens");
    let mut compared = 0;
    let mut failures = Vec::new();

    // The chat area: opened at the join by both servers, compared whole.
    let chat = logicals(&recs, "actor_open")
        .into_iter()
        .find(|l| l.content.class == "ChatAreaMaradon_C")
        .unwrap();
    let chat_guid = read_new_actor(&mut chat.content.bunch.data().reader(), true, &mut AnyRefs)
        .unwrap()
        .actor
        .0;
    assert_eq!(run.cache_names[&chat_guid], CHAT);
    let ours = run.pieces_of(chat_guid);
    let theirs = [chat.export.as_ref().unwrap(), &chat.content];
    for (i, theirs) in theirs.into_iter().enumerate() {
        let result = ours
            .get(i)
            .ok_or_else(|| "missing piece".to_owned())
            .and_then(|o| same_piece(o, &theirs.bunch, true));
        match result {
            Ok(()) => compared += 1,
            Err(e) => failures.push(format!("{CHAT} piece {i} (frame {}): {e}", theirs.frame)),
        }
    }

    // The NPC opens.
    const PER_NPC: usize = 5;
    for open in &opens {
        let name = &run.cache_names[&open.actor];
        let ours = run.pieces_of(open.actor);
        if ours.len() != 2 {
            failures.push(format!("{name}: {} pieces", ours.len()));
            continue;
        }
        let theirs_export = open.logical.export.as_ref().unwrap();
        let theirs_content = &open.logical.content.bunch;
        match same_piece(ours[0], &theirs_export.bunch, false) {
            Ok(()) => compared += 1,
            Err(e) => failures.push(format!("{name} export header: {e}")),
        }
        // The references our bunch makes, in write order, are the captured bunch's.
        let refs = npc_open_references(ours[1].data());
        if refs == npc_open_references(theirs_content.data()) {
            compared += 1;
        } else {
            failures.push(format!("{name}: references {refs:?}"));
        }
        // Our export piece: nothing was acknowledged when it was written.
        if Some(ours[0].data()) == exports_with_acked(&[], &refs, run.cache()).as_ref() {
            compared += 1;
        } else {
            failures.push(format!("{name}: our export section differs"));
        }
        // The captured export piece: the same references in the captured acknowledgement state.
        let acked = captured_acks(theirs_export);
        if exports_with_acked(&acked, &refs, run.cache()).as_ref()
            == Some(theirs_export.bunch.data())
        {
            compared += 1;
        } else {
            failures.push(format!("{name}: captured export section differs"));
        }
        // The content, IRep normalized (see the module documentation).
        assert_eq!(
            &npc_content_with_irep(theirs_content.data(), None),
            theirs_content.data(),
            "{name}: the captured content re-encodes as it is"
        );
        let our_irep = *npc_tape(ours[1].data()).i_rep.value().unwrap();
        let expected = npc_content_with_irep(theirs_content.data(), Some(our_irep));
        let result = same_piece(ours[1], theirs_content, false).and_then(|()| {
            (ours[1].data() == &expected)
                .then_some(())
                .ok_or_else(|| "payload differs".to_owned())
        });
        match result {
            Ok(()) => compared += 1,
            Err(e) => failures.push(format!(
                "{name} content (frame {}): {e}",
                open.logical.content.frame
            )),
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
    assert_eq!(compared, 2 + PER_NPC * opens.len());
    assert_non_vacuous(
        compared,
        &Fixture {
            records: Vec::new(),
            min_samples: min_samples.min(2 + PER_NPC * opens.len()),
        },
    );
}

#[tokio::test]
async fn init_npc_reply_matches_the_capture_for_seeded_npcs() {
    let (recs, min_samples) = records();
    let run = run(Level::Capture).await;
    let theirs = answers(&recs);
    assert_eq!(theirs.len(), 47, "one captured answer per Dorion NPC");
    assert_eq!(run.requests, 47, "one captured request per Dorion NPC");
    assert_eq!(run.answers.len(), 47, "every request answered");
    let mut compared = 0;
    let mut failures = Vec::new();
    for (npc, (logical, _)) in &theirs {
        let name = &run.cache_names[npc];
        let Some(ours) = run.answers.get(npc) else {
            failures.push(format!("{name}: no answer"));
            continue;
        };
        // The content: the InitNpcClinet block, bit for bit, on a reliable bunch.
        if &ours.content == logical.content.bunch.data() && ours.reliable {
            compared += 1;
        } else {
            failures.push(format!(
                "{name} (frame {}): content {} vs {} bits",
                logical.content.frame,
                ours.content.len(),
                logical.content.bunch.data().len()
            ));
        }
        // Our export piece, or its absence, for what the client had acknowledged.
        let refs = [NetGuid(*npc)];
        if ours.export == exports_with_acked(&ours.acked, &refs, run.cache()) {
            compared += 1;
        } else {
            failures.push(format!("{name}: our export piece differs"));
        }
        // The captured export piece, in the captured acknowledgement state.
        if let Some(export) = &logical.export {
            let acked = captured_acks(export);
            if exports_with_acked(&acked, &refs, run.cache()).as_ref() == Some(export.bunch.data())
            {
                compared += 1;
            } else {
                failures.push(format!("{name}: captured export section differs"));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
    // The answers to the first request bunch carry their export (nothing was acknowledged yet).
    let with_export = run.answers.values().filter(|a| a.export.is_some()).count();
    assert_eq!(with_export, REQUESTS_PER_BUNCH);
    // 47 contents, 47 export checks of ours, 46 captured exports (SylasSupplyMerchant2 had none).
    let captured_exports = theirs.values().filter(|(l, _)| l.export.is_some()).count();
    assert_eq!(captured_exports, 46);
    let expected = 47 + 47 + captured_exports;
    assert_eq!(compared, expected);
    assert_non_vacuous(
        compared,
        &Fixture {
            records: Vec::new(),
            min_samples: min_samples.min(expected),
        },
    );
}
