//! `CharacterHelperComponent_C.TownForce` (K385 section F; controller ruling of 2026-12-27, `guessed`): the
//! assistant's forced return to town is the town return of c2s 0x05/0x01, with its checks and refusals. It lands
//! where the town button lands and is refused where the button is: within the damage window (reason 2) and
//! for a dead player (dropped).

use std::time::Duration;

use ro_game::unit::UnitRef;
use ro_net_ue::replication::ContentObject;
use ro_protocol::rpcs::character_helper_component_c as component;
use ro_protocol::ue::{ObjectExport, ObjectPath, ObjectRef};
use ro_protocol::{FString, TcpMessage, udp};

use super::{apply, content, harness, hit, kill_viewer, later, refusals, transforms};
use crate::remote::Harness;

/// The client's assistant calls `TownForce()` on its controller's `CharacterHelperComponent`, named by its
/// path, and one tick runs; the TCP records of that tick.
async fn town_force(h: &mut Harness) -> Vec<TcpMessage> {
    let controller = h.session().actor_ids().unwrap().controller;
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
        &component::TownForceParams {},
        &udp::CHARACTER_HELPER_COMPONENT_C,
    );
    let channel = h.pc_channel();
    let bunch = h.client.object_calls(
        channel,
        &ContentObject::ClientSubObject(component_ref),
        &[field],
    );
    h.send(&[bunch]);
    h.tcp.drain().await
}

/// Accepted as the town return is: one s2c 0x05 with the town selector, and the player moved.
// covers: rpc:CharacterHelperComponent_C.TownForce
#[tokio::test]
async fn town_force_lands_like_the_town_return() {
    let (mut h, _npc, _jobs) = harness(content(1500)).await;
    later(&mut h, Duration::from_secs(4));
    let at = h.viewer_at();
    let msgs = town_force(&mut h).await;
    assert!(refusals(&msgs).is_empty(), "{msgs:?}");
    let moved = transforms(&msgs);
    assert_eq!(moved.len(), 1, "{msgs:?}");
    assert_eq!(moved[0].actor_kind, 3, "the town return's selector");
    assert_ne!(h.viewer_at(), at, "the return landed");
}

/// Refused as the town return is: within 3.0 s of damage taken reason 2 with the seconds left, and nothing
/// for a dead player.
#[tokio::test]
async fn town_force_is_refused_where_the_town_return_is() {
    let (mut h, npc, _jobs) = harness(content(1500)).await;
    let viewer = UnitRef::Player(h.viewer);
    later(&mut h, Duration::from_secs(4));
    apply(&mut h, vec![hit(UnitRef::Npc(npc), viewer, 1)]);
    let msgs = town_force(&mut h).await;
    assert_eq!(
        refusals(&msgs),
        [(2, Duration::from_millis(3000).as_secs_f32())],
        "{msgs:?}"
    );
    assert!(transforms(&msgs).is_empty(), "{msgs:?}");

    later(&mut h, Duration::from_secs(4));
    kill_viewer(&mut h, npc);
    let at = h.viewer_at();
    let msgs = town_force(&mut h).await;
    assert!(
        transforms(&msgs).is_empty(),
        "a dead player does not go: {msgs:?}"
    );
    assert_eq!(h.viewer_at(), at);
}
