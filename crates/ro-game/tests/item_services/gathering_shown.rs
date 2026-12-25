//! What the clients see of a gathering node (Phase 5 Task 15b): it is opened as a placed actor for a player
//! that comes near, with its place, its state and the turns it holds, and every turn updates it. The fields
//! are those of the opens of the official session of 2026-12-12 (`docs/phase-5/re-gathering.md`).

use ro_game::unit::PlayerId;
use ro_net_ue::NetGuid;
use ro_net_ue::replication::{ContentObject, read_content_block_header, read_new_actor};
use ro_protocol::enums::{ENetRole, MmoObjeStatus};
use ro_protocol::rep::{FieldMask, FieldUpdates, ReplicatedClass};
use ro_protocol::udp::NativeObjectBaseActorCRep;

use crate::gathering::{COPPER, TURN_S, ask, at_the_quarry, wait};
use crate::remote::new_actor;
use crate::ue_client::{AnyRefs, Delivered, take};
use crate::{Services, udp};

type Tape = FieldUpdates<NativeObjectBaseActorCRep>;

fn tape(d: &Delivered) -> Tape {
    let mut r = d.data.reader();
    if d.open {
        let actor = read_new_actor(&mut r, true, &mut AnyRefs).unwrap();
        assert!(
            actor.spawn.is_none(),
            "a placed actor has no spawn information"
        );
    }
    let header = read_content_block_header(&mut r, true, &mut AnyRefs).unwrap();
    assert_eq!(header.object, ContentObject::Actor);
    assert!(header.has_rep_layout);
    let payload = take(&mut r, header.payload_bits);
    NativeObjectBaseActorCRep::read_props(&mut payload.reader(), &mut AnyRefs).unwrap()
}

/// The state and the turns a tape carries.
fn state(tape: &Tape) -> (Option<MmoObjeStatus>, Option<u8>) {
    let rep = &tape.values;
    (
        rep.obje_status.value().copied(),
        rep.turn_item_current_count.value().copied(),
    )
}

/// The delivered index of the open of the node `name`.
fn open_of(s: &Services, name: &str) -> usize {
    let zone = s.h.instance.zone().unwrap();
    let is_node = |guid: NetGuid| {
        zone.netguids()
            .lookup(guid)
            .and_then(|object| object.path.as_ref())
            .is_some_and(|path| path.name.to_text().is_ok_and(|text| text == name))
    };
    let delivered = &s.h.client.delivered;
    let opens: Vec<usize> = (0..delivered.len())
        .filter(|i| delivered[*i].open && is_node(new_actor(&delivered[*i]).actor))
        .collect();
    assert_eq!(opens.len(), 1, "{name} is opened once");
    opens[0]
}

#[tokio::test]
async fn a_node_is_opened_with_its_turns_and_updated_by_every_turn() {
    // The checksum the official server exports for every node (142 channels of 2026-12-06 and 2026-12-12).
    assert_eq!(udp::NATIVE_OBJECT_BASE_ACTOR_C.checksum, Some(0x2624_4241));
    let mut s = at_the_quarry().await;
    let viewer: PlayerId = s.h.viewer;
    let at = s.player().unit.position;
    s.h.move_to(viewer, at);
    // The interest update, then the nodes of the quarry within the open budget.
    for _ in 0..40 {
        s.h.tick();
    }
    let open = open_of(&s, COPPER);
    let opened = tape(&s.h.client.delivered[open]);
    assert_eq!(state(&opened), (Some(MmoObjeStatus::WaitPosses), Some(2)));
    assert_eq!(opened.values.role.value(), Some(&ENetRole::RoleAuthority));
    let class = &udp::NATIVE_OBJECT_BASE_ACTOR_C;
    let sent = [
        "RemoteRole",
        "ReplicatedMovement",
        "Role",
        "ObjeStatus",
        "TurnItemCurrentCount",
    ];
    assert_eq!(opened.received, FieldMask::of_names(class, &sent).unwrap());
    let channel = s.h.client.delivered[open].channel;
    let updates = |s: &Services| -> Vec<(Option<MmoObjeStatus>, Option<u8>)> {
        s.h.client.delivered[open + 1..]
            .iter()
            .filter(|d| d.channel == channel && !d.data.is_empty())
            .map(|d| state(&tape(d)))
            .collect()
    };
    s.social_rpc(&ask(COPPER));
    assert_eq!(updates(&s), []);
    for _ in 0..2 {
        wait(&mut s, TURN_S + 1);
        s.next_item_job().done.send(Ok(())).unwrap();
        s.h.tick();
    }
    wait(&mut s, 4);
    s.h.tick();
    assert_eq!(
        updates(&s),
        [
            (None, Some(1)),
            (Some(MmoObjeStatus::WaitCrack), Some(0)),
            (Some(MmoObjeStatus::WaitSpawn), None),
        ]
    );
}
