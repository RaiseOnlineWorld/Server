//! The box itself (fix round 1 of Task 30's review): a box of an empty list (G-P3-127, review I-3)
//! and a template's extreme `box_life` (review m-6).

use std::time::Duration;

use glam::Vec3;
use ro_bitstream::BitWriter;
use ro_content::{BoxMode, MechanicKey, RawBoxLife};
use ro_game::loot::DropEntry;
use ro_game::loot::container::{BoxContents, LootEntry};
use ro_game::server_zone::ServerZone;
use ro_protocol::rep::{RepContext, Rpc};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::ue::ObjectRef;
use ro_protocol::{DecodeError, EncodeError};

use super::flow::{calls, kill, open};
use super::{MONSTER, content, harness, loot_stat, the_box, with_items};
use crate::remote::VIEWER;

/// The parameter bits of the official server's empty `OpenLootContainer` (frames 9028, 26224 and
/// 56336 of the official session 2026-12-12, `udp-loot.jsonl`): no title, no entry, the location.
const EMPTY_OPEN_BITS: usize = 196;

/// A `RepContext` that takes every reference (the RPC writes none).
struct NoRefs;

impl RepContext for NoRefs {
    fn object_written(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), EncodeError> {
        Ok(())
    }
    fn object_read(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), DecodeError> {
        Ok(())
    }
}

/// The content of the empty list: the combat monster with a shared box, `money` 0 (no gold entry,
/// `fpl` §5.3's gate `money > 0`) and a drop link to a table without a slot (no item entry).
fn empty_list() -> ro_content::test_support::ContentBuilder {
    with_items(super::world::content_at(1500, VIEWER + Vec3::X * 300.0))
        .npc_stat(loot_stat(BoxMode::Shared, 0.0))
        .drop_link(MONSTER, MONSTER.0)
}

#[tokio::test]
async fn an_empty_list_still_spawns_a_box_answered_by_an_empty_container() {
    // Official session 2026-12-12 (G-P3-127, controller ruling 2026-12-14): three monsters whose
    // list was empty left a box, each answered by an empty `OpenLootContainer` (196 bits).
    let (mut h, npc, _jobs) = harness(empty_list()).await;
    kill(&mut h, npc);
    let (_, bx) = the_box(&h);
    assert!(matches!(bx.contents, BoxContents::Shared(_)));
    assert!(bx.entries_for(h.viewer).is_empty(), "the list is empty");
    let mark = h.client.delivered.len();
    open(&mut h);
    let opened = calls::<pawn::OpenLootContainerParams>(&h, mark);
    assert_eq!(opened.len(), 1, "TryToLootBox is answered");
    assert!(opened[0].items_array.as_ref().is_none_or(Vec::is_empty));
    assert!(opened[0].name.is_none() && !opened[0].is_special);
    let mut w = BitWriter::new();
    opened[0].write_params(&mut w, &mut NoRefs).unwrap();
    assert_eq!(w.num_bits(), EMPTY_OPEN_BITS);
}

#[tokio::test]
async fn an_extreme_template_box_life_is_held_to_the_key_range() {
    // A `box_life` that a `Duration` holds but no `Instant` reaches (review m-6): the life is the
    // longest `LootBoxLifeMs` allows, and nothing panics at the spawn or at the owner's open.
    let mut template = super::world::template();
    template.box_life = RawBoxLife(1.0e19);
    let (mut h, npc, _jobs) = harness(content(|b| b.npc(template))).await;
    kill(&mut h, npc);
    let (_, bx) = the_box(&h);
    let (_, maximum_ms) = MechanicKey::LootBoxLifeMs.range();
    let longest = Duration::from_millis(maximum_ms as u64);
    assert_eq!(bx.expires_at - bx.created_at, longest);
    open(&mut h);
    let (_, bx) = the_box(&h);
    assert!(bx.restarted);
    assert!(bx.expires_at - bx.created_at <= longest + Duration::from_secs(1));
}

/// The box names an entry's end as the received item does, in the server's local time (3 hours ahead,
/// docs/phase-4/wire-times.md); minutes after the pick-up and "never" are sent as they are.
#[tokio::test]
async fn an_entrys_end_is_told_in_the_servers_local_time() {
    const END: i32 = 1_800_000_000;
    let (mut h, npc, _jobs) = harness(content(|b| b)).await;
    kill(&mut h, npc);
    let (_, mut bx) = the_box(&h);
    for (stored, told) in [
        (END, END + 3 * 3600),
        (1440, 1440),
        (0, 0),
        (i32::MAX, i32::MAX),
    ] {
        bx.contents = BoxContents::Shared(vec![LootEntry::available(DropEntry {
            item: super::POTION,
            count: 1,
            expiration: stored,
            ..DropEntry::EMPTY
        })]);
        let open = bx.open_container(h.viewer, ServerZone::default()).unwrap();
        assert_eq!(
            open.items_array.unwrap()[0].expiration_time,
            told,
            "{stored}"
        );
    }
}
