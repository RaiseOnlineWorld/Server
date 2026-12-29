//! The assistant's party target (Phase 9, K383; catalog `tcp/opcodes/other.toml` 0x08/0x07): a party leader's
//! `SetParytTargetServer` naming a living monster it sees goes to every member of its party here, the leader
//! among them, as s2c 0x08/0x07 with the monster's IRep and the receiver's own id (`guessed`). A member that
//! does not lead, an object that is no monster, a dead monster and a player in no party send nothing.

use super::*;
use ro_game::instance::InstanceInput;
use ro_game::party::{PartyCause, PartyId, PartyInput, PartyMember, PartyUpdate, PartyView};
use ro_game::unit::PlayerId;
use ro_protocol::FString;
use ro_protocol::rpcs::character_helper_component_c as component;
use ro_protocol::ue::{ObjectExport, ObjectPath, ObjectRef};

/// The viewer's assistant calls `SetParytTargetServer(Rowtaget)` on its controller's
/// `CharacterHelperComponent`, named by its path (one tick).
fn assistant_targets(w: &mut Wire, target: Option<ObjectRef>) {
    let controller = w.h.session().actor_ids().unwrap().controller;
    let component_ref = ObjectRef {
        net_guid: ObjectRef::DEFAULT_GUID,
        export: Some(Box::new(ObjectExport {
            flags: ObjectRef::HAS_PATH | ObjectRef::HAS_NETWORK_CHECKSUM,
            path: Some(ObjectPath {
                outer: ObjectRef::new(controller.0),
                name: FString::new("CharacterHelperComponent"),
                network_checksum: udp::CHARACTER_HELPER_COMPONENT_C.checksum,
            }),
        })),
    };
    let field = crate::ue_client::call(
        &component::SetParytTargetServerParams { rowtaget: target },
        &udp::CHARACTER_HELPER_COMPONENT_C,
    );
    let channel = w.h.pc_channel();
    let bunch = w.h.client.object_calls(
        channel,
        &ContentObject::ClientSubObject(component_ref),
        &[field],
    );
    w.h.send(&[bunch]);
}

/// The s2c 0x08/0x07 records the viewer's client got since the last look: the id and the target.
async fn helper_targets(w: &mut Wire) -> Vec<(u32, u64)> {
    w.h.tcp
        .drain()
        .await
        .into_iter()
        .filter_map(|msg| match msg {
            TcpMessage::CharacterHelperSetTarget(set) => Some((set.character_id, set.actor_id)),
            _ => None,
        })
        .collect()
}

/// The viewer and `mate` form the party 80, led by `leader`.
fn party_of_two(w: &mut Wire, mate: PlayerId, leader: PlayerId) -> PartyMember {
    let member = |w: &Wire, id| PartyMember::of(&w.h.instance.player(id).unwrap().player).unwrap();
    let (me, other) = (member(w, w.h.viewer), member(w, mate));
    let lead = member(w, leader).character;
    let view = PartyView {
        id: PartyId(80),
        leader: lead,
        members: vec![me.clone(), other],
        version: 1,
    };
    w.h.input(InstanceInput::Party(PartyInput::Update(
        PartyUpdate::Changed {
            view,
            cause: PartyCause::Joined,
            who: me.character,
        },
    )));
    me
}

// covers: tcp:0x08:character_helper_set_target
#[tokio::test]
async fn a_leaders_assistant_target_reaches_the_party_here() {
    let mut w = Wire::new(1, 0).await;
    let (key, npc) = w.only();
    assert!(
        w.observers(key).contains(&w.h.viewer),
        "vacuum guard: the viewer sees it"
    );
    let monster = ObjectRef::new(npc.net.net_guid.0);
    let irep = u64::try_from(npc.actor_id.irep()).unwrap();
    w.h.tcp.drain().await;

    // In no party: nothing.
    assistant_targets(&mut w, Some(monster.clone()));
    assert_eq!(helper_targets(&mut w).await, []);

    let (mate, _) = w.h.subject(VIEWER + Vec3::new(200.0, 0.0, 0.0));
    let viewer = w.h.viewer;
    let me = party_of_two(&mut w, mate, viewer);
    w.h.tcp.drain().await;
    let own_id = u32::try_from(me.player_id).unwrap();
    assistant_targets(&mut w, Some(monster.clone()));
    assert_eq!(
        helper_targets(&mut w).await,
        [(own_id, irep)],
        "the leader hears its own target with its own id"
    );

    // Nothing named, or a NetGUID no monster has, is no target.
    assistant_targets(&mut w, None);
    assistant_targets(
        &mut w,
        Some(ObjectRef::new(npc.net.net_guid.0.wrapping_add(1_000))),
    );
    assert_eq!(helper_targets(&mut w).await, [], "no monster named");

    // A dead monster is no target.
    w.kill(key);
    w.h.tcp.drain().await;
    assistant_targets(&mut w, Some(monster));
    assert_eq!(helper_targets(&mut w).await, [], "the monster is dead");
}

#[tokio::test]
async fn a_member_that_does_not_lead_sends_no_assistant_target() {
    let mut w = Wire::new(1, 0).await;
    let (_, npc) = w.only();
    let monster = ObjectRef::new(npc.net.net_guid.0);
    let (mate, _) = w.h.subject(VIEWER + Vec3::new(200.0, 0.0, 0.0));
    party_of_two(&mut w, mate, mate);
    w.h.tcp.drain().await;
    assistant_targets(&mut w, Some(monster.clone()));
    assert_eq!(helper_targets(&mut w).await, []);
    // Vacuum guard: the same call of a leader is heard.
    let mut lead = PartyView {
        id: PartyId(80),
        leader: w.h.character,
        members: Vec::new(),
        version: 2,
    };
    for id in [w.h.viewer, mate] {
        lead.members
            .push(PartyMember::of(&w.h.instance.player(id).unwrap().player).unwrap());
    }
    w.h.input(InstanceInput::Party(PartyInput::Update(
        PartyUpdate::Changed {
            view: lead,
            cause: PartyCause::Promoted,
            who: w.h.character,
        },
    )));
    w.h.tcp.drain().await;
    assistant_targets(&mut w, Some(monster));
    assert_eq!(helper_targets(&mut w).await.len(), 1);
}
