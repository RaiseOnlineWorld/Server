//! The RPCs the server refuses on purpose (Phase 8 Task 2; K112, K219 (7)): the generated table of
//! `ro_protocol::refusal`, driven through the instance's tick with the simulated engine client
//! (`common/remote.rs`). Every refusal without an answer is counted, changes nothing and is answered
//! with nothing, whatever its parameters are. A refusal with an answer has a handler and a test of
//! its own. The TCP rows are in `endpoint/refusals.rs`; the control messages are in `refusals/control.rs`.
//!
//! A row of a new class needs its channel in [`target`]. The `covers:` marker of a row stands on the
//! test of its group, not here: this test walks the table and would prove any row.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

#[path = "refusals/client_requests.rs"]
mod client_requests;
mod common;
#[path = "refusals/control.rs"]
mod control;
#[path = "refusals/groups.rs"]
mod groups;
#[path = "refusals/never_sent.rs"]
mod never_sent;
#[path = "refusals/nft.rs"]
mod nft;
#[path = "common/remote.rs"]
mod remote;
#[path = "common/ue_client.rs"]
mod ue_client;
#[path = "common/never_sent.rs"]
mod unsent;
#[path = "common/zone_join.rs"]
mod zone_join;

use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};
use remote::{Harness, NEAR_NPC, new_actor, tuning};
use ro_bitstream::BitWriter;
use ro_game::player::Player;
use ro_net_ue::NetGuid;
use ro_net_ue::replication::ContentObject;
use ro_protocol::refusal::{RefusalLevel, rpcs};
use ro_protocol::rpcs::RPCS;
use ro_protocol::tables::ClassInfo;
use ro_protocol::ue::{ObjectExport, ObjectPath, ObjectRef};
use ro_protocol::{Dir, FString, TcpMessage, udp};

/// The channel of [`NEAR_NPC`], the one NPC in view: a placed actor (client build 2026-12-04) by its
/// path, a spawned one (every level NPC since client build 2026-12-17, K238 (3)) by its archetype.
fn near_npc_channel(h: &Harness) -> u32 {
    let cache = h.instance.zone().unwrap().netguids();
    let name_of = |guid: NetGuid| {
        cache
            .lookup(guid)
            .and_then(|object| object.path.as_ref())
            .and_then(|path| path.name.to_text().ok())
    };
    let channels: Vec<u32> = h
        .opens
        .iter()
        .map(|(_, i)| &h.client.delivered[*i])
        .filter(|delivered| {
            let actor = new_actor(delivered);
            name_of(actor.actor).as_deref() == Some(NEAR_NPC)
                || actor
                    .spawn
                    .is_some_and(|s| name_of(s.archetype).as_deref() == Some("Default__NPC_C"))
        })
        .map(|delivered| delivered.channel)
        .collect();
    assert_eq!(channels.len(), 1, "{NEAR_NPC} opened once, alone");
    channels[0]
}

/// Where the client calls an RPC of a class: the channel and the object on it.
fn target(h: &Harness, class: &'static ClassInfo) -> (u32, ContentObject) {
    if class.name == udp::MODULAR_PLAYER_CHARACTER_C.name {
        (h.pawn_channel(), ContentObject::Actor)
    } else if class.name == udp::MMO_PLAYER_CONTROLLER_C.name {
        (h.pc_channel(), ContentObject::Actor)
    } else if class.name == udp::MMO_PLAYER_STATE_C.name {
        let state = h.session().actor_ids().unwrap().state;
        (h.channel_of(state), ContentObject::Actor)
    } else if class.name == udp::NPC_C.name {
        (near_npc_channel(h), ContentObject::Actor)
    } else if let Some(name) = [
        udp::SOCIAL_SYSTEM_COMPONENT_C.name,
        udp::CHARACTER_HELPER_COMPONENT_C.name,
    ]
    .into_iter()
    .find(|name| *name == class.name)
    {
        // A component of the controller, named by its path: the class name without `_C`.
        let controller = h.session().actor_ids().unwrap().controller;
        let object = ContentObject::ClientSubObject(ObjectRef {
            net_guid: ObjectRef::DEFAULT_GUID,
            export: Some(Box::new(ObjectExport {
                flags: ObjectRef::HAS_PATH | ObjectRef::HAS_NETWORK_CHECKSUM,
                path: Some(ObjectPath {
                    outer: ObjectRef::new(controller.0),
                    name: FString::new(name.strip_suffix("_C").unwrap()),
                    network_checksum: class.checksum,
                }),
            })),
        });
        (h.pc_channel(), object)
    } else {
        panic!(
            "tell this test where the client calls an RPC of {}",
            class.name
        )
    }
}

/// One RPC field with `bits` parameter bits, all set: the server must not read them.
fn field(class: &ClassInfo, index: u16, bits: u32) -> BitWriter {
    let bound = u32::from(class.net_field_count.unwrap()) + 1;
    let mut w = BitWriter::new();
    w.write_int_wrapped(u32::from(index), bound);
    w.write_int_packed(bits);
    for _ in 0..bits {
        w.write_bits(1, 1);
    }
    w
}

fn sample(metrics: &PrometheusHandle, name: &str, label: &str) -> f64 {
    metrics
        .render()
        .lines()
        .find(|l| l.starts_with(name) && l.contains(label))
        .and_then(|l| l.rsplit(' ').next())
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0)
}

fn state(h: &Harness) -> Player {
    h.instance.player(h.viewer).unwrap().player.clone()
}

// covers: rpc:MMOPlayerController_C.ServerBlockPlayer rpc:MMOPlayerController_C.ServerCamera
// covers: rpc:MMOPlayerController_C.ServerMutePlayer rpc:MMOPlayerController_C.ServerPause
// covers: rpc:MMOPlayerController_C.ServerRestartPlayer
// covers: rpc:MMOPlayerController_C.ServerSendLatestAsyncPhysicsTimestamp
// covers: rpc:MMOPlayerController_C.ServerSetSpectatorWaiting
// covers: rpc:MMOPlayerController_C.ServerUnblockPlayer rpc:MMOPlayerController_C.ServerUnmutePlayer
// covers: rpc:MMOPlayerController_C.ServerUpdateCamera
// covers: rpc:MMOPlayerController_C.ServerUpdateContainerVisibility
// covers: rpc:MMOPlayerController_C.ServerViewNextPlayer
// covers: rpc:MMOPlayerController_C.ServerViewPrevPlayer rpc:MMOPlayerController_C.ServerViewSelf
// covers: rpc:SocialSystemComponent_C.Server_RaceTestCallback
/// Every silent refusal, once without parameters and once with bits no codec wrote.
#[tokio::test]
async fn every_refused_call_is_counted_and_changes_nothing() {
    let recorder = PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    let mut h =
        Harness::new_recorded(remote::seeded_level_setup(), &tuning(128, 0), &recorder).await;
    // The level's NPCs open after the join.
    h.update();
    h.update();
    h.tcp.drain().await;
    let silent: Vec<_> = rpcs().iter().filter(|(_, _, r)| r.is_silent()).collect();
    let (mut sent, mut violations) = (0u32, 0u32);
    let mut not_in_build = Vec::new();
    for (class_name, name, refusal) in &silent {
        let class = udp::CLASSES
            .iter()
            .find(|c| c.name == *class_name)
            .unwrap_or_else(|| panic!("no class {class_name}"));
        let info = RPCS
            .iter()
            .find(|r| r.class == *class_name && r.name == *name)
            .unwrap_or_else(|| panic!("no RPC {class_name}.{name}"));
        assert_eq!(info.direction, Dir::C2S, "{}", refusal.record);
        let Some(index) = info.index else {
            // Not in the served client build: without a field index the client cannot send it.
            not_in_build.push(refusal.record);
            continue;
        };
        let label = format!("level=\"{}\"", refusal.level.as_str());
        for bits in [0, 37] {
            let before = state(&h);
            let counted = sample(&metrics, "ro_refused_calls_total", &label);
            let mark = h.client.delivered.len();
            let (channel, object) = target(&h, class);
            let bunch = h
                .client
                .object_calls(channel, &object, &[field(class, index, bits)]);
            h.send(&[bunch]);
            let record = refusal.record;
            assert_eq!(
                sample(&metrics, "ro_refused_calls_total", &label) - counted,
                1.0,
                "{record} with {bits} bits is counted once"
            );
            assert_eq!(state(&h), before, "{record} with {bits} bits");
            assert_eq!(
                h.client.delivered.len(),
                mark,
                "{record} with {bits} bits got an answer"
            );
            sent += 1;
            if refusal.level != RefusalLevel::Expected {
                violations += 1;
            }
        }
    }
    // The rows client build 2026-12-23 (17.0.1) does not have; their records stay for the code
    // (K248, `catalog/builds/2026-12-23/udp/rpcs.toml`). Exact: a row that loses its index too is
    // no longer tried and must be named here.
    not_in_build.sort_unstable();
    assert_eq!(
        not_in_build,
        [
            "rpc:ModularPlayerCharacter_C.serverRunMontage",
            "rpc:ModularPlayerCharacter_C.serverSetMovementMode",
            "rpc:NPC_C.AddDeleteItemLogCPP",
        ]
    );
    for name in ["ServerPause", "ServerMutePlayer", "ServerViewSelf"] {
        assert!(silent.iter().any(|(_, n, _)| *n == name), "{name}");
    }
    // Vacuum guard: the four rows of K218 (2), the 41 `NPC_C` copies, 10 rows of the engine's movement,
    // 4 test functions, 4 NFT requests, 15 calls of the engine's player controller and the 18 requests of
    // `client_requests.rs`, each twice.
    assert!(silent.len() >= 95, "{}", silent.len());
    assert_eq!(
        usize::try_from(sent).unwrap(),
        2 * (silent.len() - not_in_build.len())
    );
    assert_eq!(
        sample(&metrics, "ro_violations_total", "kind=\"refused_call\""),
        f64::from(violations)
    );
    assert!(h.tcp.drain().await.is_empty(), "no TCP answer either");
    // The connection still works: a call on it is not taken for a refused one.
    assert!(h.instance.udp_session(h.viewer).is_some());
}
