//! GM commands (Phase 2 Task 29, `ro_game::gm`): the GM panel's `Server_Gm*` calls on the
//! `SocialSystemComponent_C` sub-object, gated by the full-GM authority, and the World path the
//! admin API shares. Driven through the instance's tick with the simulated engine client
//! (`common/ue_client.rs`, harness `common/remote.rs`): the GM is the harness's viewer (a zone TCP
//! login joined over UDP); the other players are zone TCP logins (`Zone::login`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "gm/claim.rs"]
mod claim;
#[path = "gm/client_report.rs"]
mod client_report;
mod common;
#[path = "gm/not_offered.rs"]
mod not_offered;
#[path = "common/remote.rs"]
mod remote;
#[path = "common/ue_client.rs"]
mod ue_client;
#[path = "common/zone_join.rs"]
mod zone_join;

use glam::Vec3;
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};
use remote::{Harness, VIEWER, tuning};
use ro_bitstream::BitWriter;
use ro_content::BonusKind;
use ro_game::gm::{
    GmAction, GmCall, GmCommand, GmContext, GmError, GmForward, GmNoticeScope, GmOrder, GmOutcome,
    GmReply, GmTarget, MAX_COORDINATE_CM, MAX_NOTICE_CHARS, decode_gm_call, execute, execute_call,
};
use ro_game::instance::InstanceInput;
use ro_game::player::{AbnormalType, Authority};
use ro_game::teleport::TeleportKind;
use ro_game::unit::{PlayerId, UnitRef};
use ro_net_ue::Bits;
use ro_net_ue::replication::ContentObject;
use ro_protocol::enums::{EGmModeType, GmBonusEventTypes};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::tcp::ActorInitTransform;
use ro_protocol::udp;
use ro_protocol::ue::{ObjectExport, ObjectPath, ObjectRef, Vector};
use ro_protocol::{FString, TcpMessage};
use ro_util::{CharacterId, ZoneId};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};
use ue_client::call;
use zone_join::TcpClient;

fn violations(metrics: &PrometheusHandle, kind: &str) -> f64 {
    metrics
        .render()
        .lines()
        .find(|l| l.starts_with("ro_violations_total") && l.contains(&format!("kind=\"{kind}\"")))
        .and_then(|l| l.rsplit(' ').next())
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0)
}

/// The GM's harness (its account authority as given), with its violation counters.
async fn gm_harness(authority: Authority) -> (Harness, PrometheusHandle) {
    let recorder = PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    let mut h = Harness::new_recorded(remote::empty_setup(), &tuning(128, 0), &recorder).await;
    let viewer = h.viewer;
    h.instance.player_mut(viewer).unwrap().authority = authority;
    (h, metrics)
}

/// The GM's controller sub-object `SocialSystemComponent`, as the client names it.
fn social_object(h: &Harness) -> ContentObject {
    let pc = h.session().actor_ids().unwrap().controller;
    ContentObject::ClientSubObject(ObjectRef {
        net_guid: ObjectRef::DEFAULT_GUID,
        export: Some(Box::new(ObjectExport {
            flags: ObjectRef::HAS_PATH | ObjectRef::HAS_NETWORK_CHECKSUM,
            path: Some(ObjectPath {
                outer: ObjectRef::new(pc.0),
                name: FString::new("SocialSystemComponent"),
                network_checksum: udp::SOCIAL_SYSTEM_COMPONENT_C.checksum,
            }),
        })),
    })
}

/// Sends the GM panel calls `fields` (on the GM's controller channel) and runs a tick.
fn gm_calls(h: &mut Harness, fields: &[BitWriter]) {
    let target = social_object(h);
    let channel = h.pc_channel();
    let bunch = h.client.object_calls(channel, &target, fields);
    h.send(&[bunch]);
}

fn name(text: &str) -> Option<FString> {
    Some(FString::new(text))
}

fn component() -> &'static ro_protocol::tables::ClassInfo {
    &udp::SOCIAL_SYSTEM_COMPONENT_C
}

/// A GM notice is never a TCP message: neither GM line of s2c 0x27 (0x27 and 0x28) was ever seen
/// officially, and the notice is the clan-socket banner (K136, `never_sent`).
fn assert_no_gm_message(msgs: Vec<TcpMessage>, who: &str) {
    assert!(
        !msgs.iter().any(|m| matches!(
            m,
            TcpMessage::ChatGmMessage27(_) | TcpMessage::ChatGmMessage28(_)
        )),
        "a GM notice as TCP 0x27/0x27 or 0x27/0x28 for {who}"
    );
}

async fn drain(tcp: &mut TcpClient) -> Vec<TcpMessage> {
    let unwrapped = |msg| match msg {
        TcpMessage::ZlibEnvelopeS2c(e) => *e.compressed_block,
        other => other,
    };
    tcp.drain().await.into_iter().map(unwrapped).collect()
}

/// The s2c 0x05 transforms among `msgs`.
fn transforms(msgs: Vec<TcpMessage>) -> Vec<ActorInitTransform> {
    msgs.into_iter()
        .filter_map(|m| match m {
            TcpMessage::ActorInitTransform(t) => Some(t),
            _ => None,
        })
        .collect()
}

/// The s2c 0x05 a GM move of player `id` to its current position sends (the entity's transform
/// with the GM selector, `TeleportKind::Gm`).
fn gm_move(h: &Harness, id: PlayerId) -> ActorInitTransform {
    let player = &h.instance.player(id).unwrap().player;
    player.transform_candidate(TeleportKind::Gm.selector(), player.unit.position)
}

fn position(h: &Harness, id: PlayerId) -> Vec3 {
    h.instance.player(id).unwrap().player.unit.position
}

/// A ready, normal viewer: a zone TCP login has no UDP join (the harness's viewer has one), and its
/// spawn protection is not part of these tests.
fn watching(h: &mut Harness, id: PlayerId) {
    h.instance.set_view_ready(id);
    h.instance.player_mut(id).unwrap().abnormal_type = AbnormalType::Normal;
}

/// Runs the forwarded GM panel call `call` of the harness's GM through World (`execute_call`)
/// while the instance ticks.
async fn forwarded(h: &mut Harness, ctx: &GmContext, call: GmCall) -> Result<GmOutcome, GmError> {
    let ctx = ctx.clone();
    let gm = h.character;
    let task = tokio::spawn(async move { execute_call(&ctx, GmForward { gm, call }).await });
    h.run_until(task).await
}

/// Runs the GM command `command` through World (`execute`) while the instance ticks.
async fn executed(
    h: &mut Harness,
    ctx: &GmContext,
    command: GmCommand,
) -> Result<GmOutcome, GmError> {
    let ctx = ctx.clone();
    let task = tokio::spawn(async move { execute(&ctx, command).await });
    h.run_until(task).await
}

fn vector(v: Vec3) -> Option<Vector> {
    Some(Vector {
        x: f64::from(v.x),
        y: f64::from(v.y),
        z: f64::from(v.z),
    })
}

/// The log lines written while installed (the tick runs on the test's thread).
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Captured {
    fn install(&self) -> tracing::subscriber::DefaultGuard {
        let writer = self.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::DEBUG)
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        tracing::subscriber::set_default(subscriber)
    }

    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

impl std::io::Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// R-SEC-1 (fix round 1): the log lines of a served and of a refused notice call carry the RPC name
/// and the text length, never the notice text.
#[tokio::test]
async fn a_notice_call_never_logs_its_text() {
    let (mut h, _) = gm_harness(Authority::AuthorityGameMaster).await;
    let (tx, _banners) = mpsc::channel(8);
    h.instance.set_gm_notices(tx);
    let logs = Captured::default();
    let guard = logs.install();
    let served = "GEHEIMDUYURU";
    let too_long = "ASIRIUZUNDUYURU".repeat(20);
    gm_calls(
        &mut h,
        &[
            call(
                &social::ServerGmNoticeParams {
                    message: Some(FString::new(served)),
                    show_top_notice: true,
                },
                component(),
            ),
            call(
                &social::ServerGmNoticeParams {
                    message: Some(FString::new(&too_long)),
                    show_top_notice: true,
                },
                component(),
            ),
        ],
    );
    drop(guard);
    let text = logs.text();
    let lines = |what: &str| text.lines().filter(|l| l.contains(what)).count();
    assert_eq!(lines("GM: panel call refused"), 1, "{text}");
    assert_eq!(lines("GM: panel call"), 2, "{text}");
    assert!(text.contains("rpc=\"Server_GmNotice\""), "{text}");
    assert!(text.contains("notice_chars=12"), "{text}");
    assert!(text.contains("notice_chars=300"), "{text}");
    assert!(
        !text.contains("GEHEIM") && !text.contains("ASIRIUZUN"),
        "notice text in the log: {text}"
    );
}

/// K94 P4 / K113 Q11: a GM panel call from an account that is no full GM changes nothing and is an
/// `UnauthorizedGm` violation (High), one per call; a limited GM (250) is no full GM either. A
/// `Server_Gm*` call Phase 2 does not serve counts too (review M-3), and one datagram of refused
/// calls writes one log line, the rest only counted.
#[tokio::test]
async fn gm_rpc_from_non_gm_is_refused_and_recorded() {
    for authority in [
        Authority::AuthorityPlayer,
        Authority::AuthorityLimitedGameMaster,
    ] {
        let (mut h, metrics) = gm_harness(authority).await;
        let mut other = h.zone_login("Hedef", VIEWER + Vec3::X * 500.0).await;
        drain(&mut other.tcp).await;
        let id = h.instance.player_id(other.character).unwrap();
        let logs = Captured::default();
        let guard = logs.install();
        gm_calls(
            &mut h,
            &[
                call(
                    &social::ServerGmUpdateUserPositionByValueParams {
                        str_player_name: name("Hedef_hero"),
                        position: Some(Vector {
                            x: 0.0,
                            y: 0.0,
                            z: 0.0,
                        }),
                    },
                    component(),
                ),
                call(
                    &social::ServerGmChangeGmModeParams {
                        new_gm_mode: Some(EGmModeType::GmMode),
                    },
                    component(),
                ),
                // A reward (P11-024): a GM call like the others.
                call(
                    &social::ServerGmGiveRewardExParams {
                        str_player_name: name("Hedef_hero"),
                        i_reward_type: Some(1),
                        i_reward_count: Some(5),
                    },
                    component(),
                ),
            ],
        );
        drop(guard);
        let unit = &h.instance.player(id).unwrap().player.unit;
        assert_eq!(
            unit.position,
            VIEWER + Vec3::X * 500.0,
            "{authority:?}: not moved"
        );
        let gm = h.instance.player(h.viewer).unwrap();
        assert_eq!(gm.player.gm_mode, EGmModeType::NoGmMode, "{authority:?}");
        assert!(drain(&mut other.tcp).await.is_empty());
        assert_eq!(
            violations(&metrics, "unauthorized_gm"),
            3.0,
            "{authority:?}: one per call, the unserved one too"
        );
        let text = logs.text();
        let lines = text
            .lines()
            .filter(|l| l.contains("violation") && l.contains("unauthorized_gm"))
            .count();
        assert_eq!(lines, 1, "{authority:?}: one line for the datagram: {text}");
    }
}

/// `Server_GmUpdateUserPositionByValue` places the named player as a teleport inside the zone
/// (review I-1, `teleport_within_zone`): a server-side position set, so the speed check's anchor
/// restarts at the destination and the placement epoch moves on (the jump never counts as
/// travel), and the client gets the s2c 0x05 with the GM selector.
// covers: rpc:SocialSystemComponent_C.Server_GmUpdateUserPositionByValue
#[tokio::test]
async fn gm_position_update_reseeds_the_anchor() {
    let (mut h, metrics) = gm_harness(Authority::AuthorityGameMaster).await;
    let mut other = h.zone_login("Hedef", VIEWER + Vec3::X * 500.0).await;
    drain(&mut other.tcp).await;
    let id = h.instance.player_id(other.character).unwrap();
    let epoch = h.instance.player(id).unwrap().placement_epoch();
    let to = VIEWER + Vec3::new(20_000.0, -3000.0, 40.0);
    gm_calls(
        &mut h,
        &[call(
            &social::ServerGmUpdateUserPositionByValueParams {
                str_player_name: name("Hedef_hero"),
                position: vector(to),
            },
            component(),
        )],
    );
    let placed = h.instance.player(id).unwrap();
    assert_eq!(placed.player.unit.position, to);
    assert_eq!(
        placed.speed_anchor().position,
        to,
        "the anchor restarts there"
    );
    assert_eq!(placed.placement_epoch(), epoch + 1, "a placement");
    let moved = gm_move(&h, id);
    assert_eq!(moved.actor_kind, 1, "the GM selector (guessed)");
    assert_eq!(
        drain(&mut other.tcp).await,
        [TcpMessage::ActorInitTransform(moved)]
    );
    assert_eq!(violations(&metrics, "unauthorized_gm"), 0.0);
}

/// Review I-1 (R-14 #5, Task 25): a GM move reaches the players that see the moved player, as the
/// official server's in-zone teleports do: they get the same s2c 0x05 as the moved player's own
/// client, a player out of view gets nothing, and the interest update then closes the moved player
/// for its old neighbours.
#[tokio::test]
async fn a_gm_move_reaches_the_players_that_see_the_moved_one() {
    let (mut h, _) = gm_harness(Authority::AuthorityGameMaster).await;
    let mut other = h.zone_login("Hedef", VIEWER + Vec3::X * 500.0).await;
    let mut near = h.zone_login("Yakin", VIEWER + Vec3::X * 1000.0).await;
    let mut far = h.zone_login("Uzak", VIEWER + Vec3::X * 60_000.0).await;
    let id = h.instance.player_id(other.character).unwrap();
    let near_id = h.instance.player_id(near.character).unwrap();
    let far_id = h.instance.player_id(far.character).unwrap();
    for p in [id, near_id, far_id] {
        watching(&mut h, p);
    }
    h.update();
    h.update();
    let sees = |h: &Harness, viewer: PlayerId| {
        h.instance
            .player(viewer)
            .unwrap()
            .visible()
            .contains(UnitRef::Player(id))
    };
    assert!(sees(&h, near_id), "the neighbour sees the moved player");
    assert!(sees(&h, h.viewer), "the GM sees it");
    assert!(!sees(&h, far_id), "600 m away");
    for tcp in [&mut other.tcp, &mut near.tcp, &mut far.tcp, &mut h.tcp] {
        drain(tcp).await;
    }

    let to = VIEWER + Vec3::new(40_000.0, 0.0, 0.0);
    gm_calls(
        &mut h,
        &[call(
            &social::ServerGmUpdateUserPositionByValueParams {
                str_player_name: name("Hedef_hero"),
                position: vector(to),
            },
            component(),
        )],
    );
    assert_eq!(position(&h, id), to);
    let moved = gm_move(&h, id);
    assert_eq!(
        transforms(drain(&mut other.tcp).await),
        std::slice::from_ref(&moved)
    );
    assert_eq!(
        transforms(drain(&mut near.tcp).await),
        std::slice::from_ref(&moved),
        "the observer gets the same 0x05"
    );
    assert_eq!(
        transforms(drain(&mut h.tcp).await),
        [moved],
        "the GM is an observer too"
    );
    assert!(
        transforms(drain(&mut far.tcp).await).is_empty(),
        "out of view"
    );

    h.update();
    h.update();
    assert!(!sees(&h, near_id), "gone for the old neighbour");
}

/// `Server_GmTeleport`: `isSummon` brings the named player to the GM, otherwise the GM goes to the
/// player; a teleport into another zone goes to the zone transfer, which Task 27 brings (refused
/// until then, nothing moves).
// covers: rpc:SocialSystemComponent_C.Server_GmTeleport
#[tokio::test]
async fn gm_teleport_same_zone_and_cross_zone() {
    let (mut h, _) = gm_harness(Authority::AuthorityGameMaster).await;
    let far = VIEWER + Vec3::X * 9000.0;
    let mut other = h.zone_login("Hedef", far).await;
    drain(&mut other.tcp).await;
    let id = h.instance.player_id(other.character).unwrap();
    gm_calls(
        &mut h,
        &[call(
            &social::ServerGmTeleportParams {
                str_player_name: name("Hedef_hero"),
                is_summon: true,
            },
            component(),
        )],
    );
    assert_eq!(
        h.instance.player(id).unwrap().player.unit.position,
        VIEWER,
        "summoned"
    );

    h.move_to(id, far);
    gm_calls(
        &mut h,
        &[call(
            &social::ServerGmTeleportParams {
                str_player_name: name("Hedef_hero"),
                is_summon: false,
            },
            component(),
        )],
    );
    let gm = h.instance.player(h.viewer).unwrap();
    assert_eq!(gm.player.unit.position, far, "the GM went to the player");

    let ctx = h.gm_context();
    let refused = execute(
        &ctx,
        GmCommand::Teleport {
            character: other.character,
            zone: Some(ZoneId(2000)),
            position: Some(Vec3::ZERO),
        },
    )
    .await;
    assert!(
        matches!(refused, Err(GmError::CrossZone { zone: 2000, .. })),
        "{refused:?}"
    );
    assert_eq!(h.instance.player(id).unwrap().player.unit.position, far);
}

/// Final re-review N-1 follow-up (controller ruling; guessed, registered: a GM does not move a dead
/// player): a GM's placement of a dead player inside its instance is refused like its channel and
/// zone moves. The admin API's teleport (without a zone, or into the player's own zone), its
/// position move and a summon within the instance answer "move into zone N refused: the character
/// is dead"; the panel's position update and summon are dropped. The corpse stays where it fell. A
/// live player still moves by each of them.
#[tokio::test]
async fn a_gm_placement_of_a_dead_player_is_refused() {
    let (mut h, _) = gm_harness(Authority::AuthorityGameMaster).await;
    let start = VIEWER + Vec3::X * 500.0;
    let mut dead = h.zone_login("Olu", start).await;
    let mut alive = h.zone_login("Canli", start).await;
    drain(&mut dead.tcp).await;
    drain(&mut alive.tcp).await;
    let dead_id = h.instance.player_id(dead.character).unwrap();
    let alive_id = h.instance.player_id(alive.character).unwrap();
    let ctx = h.gm_context();
    let killed = executed(
        &mut h,
        &ctx,
        GmCommand::KillPlayer {
            character: dead.character,
        },
    )
    .await;
    assert_eq!(killed, Ok(GmOutcome::Accepted));
    assert!(
        h.instance.player(dead_id).unwrap().player.is_dead(),
        "vacuum guard: the kill killed"
    );
    drain(&mut dead.tcp).await;
    let zone = h.instance.player(dead_id).unwrap().player.zone;
    let to = VIEWER + Vec3::new(1500.0, 0.0, 0.0);
    let gm = h.character;
    let commands = |character: CharacterId| {
        [
            GmCommand::Teleport {
                character,
                zone: None,
                position: Some(to),
            },
            GmCommand::Teleport {
                character,
                zone: Some(zone),
                position: Some(to),
            },
            GmCommand::MoveToPosition {
                character,
                position: to,
            },
            GmCommand::Summon { character, to: gm },
        ]
    };
    for command in commands(dead.character) {
        let what = format!("{command:?}");
        assert_eq!(
            executed(&mut h, &ctx, command).await,
            Err(GmError::CrossZone {
                zone: zone.0,
                reason: "the character is dead".to_owned(),
            }),
            "{what}"
        );
        assert_eq!(position(&h, dead_id), start, "{what}: the corpse stays");
    }
    let panel = |player: &str| {
        [
            call(
                &social::ServerGmUpdateUserPositionByValueParams {
                    str_player_name: name(player),
                    position: vector(to),
                },
                component(),
            ),
            call(
                &social::ServerGmTeleportParams {
                    str_player_name: name(player),
                    is_summon: true,
                },
                component(),
            ),
        ]
    };
    for field in panel("Olu_hero") {
        gm_calls(&mut h, &[field]);
        assert_eq!(position(&h, dead_id), start, "the panel moves no corpse");
    }
    assert!(
        transforms(drain(&mut dead.tcp).await).is_empty(),
        "no GM move reaches the dead player's client"
    );

    // Vacuum guard: each of them moves a live player.
    for command in commands(alive.character) {
        let what = format!("{command:?}");
        assert_eq!(
            executed(&mut h, &ctx, command).await,
            Ok(GmOutcome::Accepted),
            "{what}"
        );
        assert_ne!(position(&h, alive_id), start, "{what}: moved");
        h.move_to(alive_id, start);
    }
    for field in panel("Canli_hero") {
        gm_calls(&mut h, &[field]);
        assert_ne!(
            position(&h, alive_id),
            start,
            "the panel moves a live player"
        );
        h.move_to(alive_id, start);
    }
}

/// K177 (residue review, same-pass GM placement race): a GM placement ordered through World in the
/// same tick as a GM kill of the player, queued before it, is judged by compute on the living
/// player; the placement applies after the kill and refuses the corpse with "the character is
/// dead", which it answers there. The corpse stays where it fell.
#[tokio::test]
async fn a_gm_placement_of_a_player_killed_in_the_same_pass_is_refused() {
    let (mut h, _) = gm_harness(Authority::AuthorityGameMaster).await;
    let start = VIEWER + Vec3::X * 500.0;
    let to = VIEWER + Vec3::new(1500.0, 0.0, 0.0);
    let mut target = h.zone_login("Olu", start).await;
    drain(&mut target.tcp).await;
    let id = h.instance.player_id(target.character).unwrap();
    let place = GmAction::Place {
        character: target.character,
        position: to,
    };

    // Vacuum guard: alone, the order moves the living player.
    let (reply, mut answer) = oneshot::channel();
    h.inbound
        .try_send(InstanceInput::Gm(Box::new(GmOrder {
            action: place.clone(),
            reply,
        })))
        .unwrap();
    h.tick();
    assert_eq!(answer.try_recv().unwrap(), GmReply::Done);
    assert_eq!(position(&h, id), to, "vacuum guard: moved");
    h.move_to(id, start);

    let (kill_reply, mut killed) = oneshot::channel();
    let (place_reply, mut placed) = oneshot::channel();
    let kill = GmAction::Kill {
        target: GmTarget::Player(target.character),
    };
    for (action, reply) in [(kill, kill_reply), (place, place_reply)] {
        h.inbound
            .try_send(InstanceInput::Gm(Box::new(GmOrder { action, reply })))
            .unwrap();
    }
    h.tick();
    assert_eq!(killed.try_recv().unwrap(), GmReply::Done);
    assert!(
        h.instance.player(id).unwrap().player.is_dead(),
        "vacuum guard: the kill killed"
    );
    assert_eq!(
        placed.try_recv().unwrap(),
        GmReply::TransferRefused {
            reason: "the character is dead"
        }
    );
    assert_eq!(position(&h, id), start, "the corpse stays");
}

/// Phase 8 Task 12: a warning line of the server reaches the chat of one player whose client is in the
/// world, and says so when it is not there yet or gone.
#[tokio::test]
async fn a_warning_line_reaches_one_player_in_the_world() {
    const TEXT: &str = "WARNING: a line of the server";
    let (mut h, _) = gm_harness(Authority::AuthorityPlayer).await;
    let mut entering = h.zone_login("Olu", VIEWER + Vec3::X * 500.0).await;
    drain(&mut entering.tcp).await;
    h.tcp.drain().await;
    let (viewer, nobody) = (h.character, CharacterId(i64::MAX));
    for (character, expected) in [
        (viewer, GmReply::Done),
        (entering.character, GmReply::NoConnection),
        (nobody, GmReply::NotHere),
    ] {
        let (reply, mut answer) = oneshot::channel();
        let action = GmAction::Line {
            character,
            text: TEXT.to_owned(),
        };
        h.inbound
            .try_send(InstanceInput::Gm(Box::new(GmOrder { action, reply })))
            .unwrap();
        h.tick();
        assert_eq!(answer.try_recv().unwrap(), expected);
    }
    let lines = |messages: Vec<TcpMessage>| {
        messages
            .iter()
            .filter(|message| {
                matches!(message, TcpMessage::WriteLogFromServer(line)
                    if line.log_text.to_str().unwrap() == TEXT)
            })
            .count()
    };
    assert_eq!(lines(h.tcp.drain().await), 1);
    assert_eq!(lines(entering.tcp.drain().await), 0);
}

/// K403 (4): a GM notice also reaches each player of the instance as the client's global message
/// (`GlobalMessageClinet` on its pawn), with the notice's text in our colour (guessed).
// covers: rpc:ModularPlayerCharacter_C.GlobalMessageClinet
#[tokio::test]
async fn a_notice_is_also_the_clients_global_message() {
    let (mut h, _) = gm_harness(Authority::AuthorityGameMaster).await;
    let (notices_tx, _banners) = mpsc::channel(8);
    h.instance.set_gm_notices(notices_tx);
    h.tick();
    let (pawn_channel, mark) = (h.pawn_channel(), h.client.delivered.len());
    // Vacuum guard: nothing before the notice.
    assert!(
        h.calls_since::<pawn::GlobalMessageClinetParams>(mark, pawn_channel)
            .is_empty()
    );
    gm_calls(
        &mut h,
        &[call(
            &social::ServerGmNoticeParams {
                message: Some(FString::new("Sunucu bakimi")),
                show_top_notice: false,
            },
            component(),
        )],
    );
    h.tick();
    let told = h.calls_since::<pawn::GlobalMessageClinetParams>(mark, pawn_channel);
    let [message] = &told[..] else {
        panic!("one global message: {told:?}");
    };
    assert_eq!(
        message.message_log.as_ref().unwrap().to_text().unwrap(),
        "Sunucu bakimi"
    );
    let color = message.color.as_ref().unwrap();
    assert_eq!(
        [color.r, color.g, color.b, color.a],
        ro_game::gm::GLOBAL_MESSAGE_COLOR
    );
}

/// `Server_GmNotice` hands the clan-socket banner for the players of the GM's instance to the
/// side services and sends no TCP message (the s2c 0x27/0x27 chat line was never seen officially);
/// a global notice (the admin API's) is one banner for every verified clan socket.
// covers: rpc:SocialSystemComponent_C.Server_GmNotice
// covers: tcp:0x27:chat_gm_message_27 tcp:0x27:chat_gm_message_28
#[tokio::test]
async fn notice_reaches_every_player_of_the_scope() {
    let (mut h, _) = gm_harness(Authority::AuthorityGameMaster).await;
    let (notices_tx, mut banners) = mpsc::channel(8);
    h.instance.set_gm_notices(notices_tx.clone());
    let mut a = h.zone_login("Ayse", VIEWER + Vec3::X * 500.0).await;
    let mut b = h.zone_login("Bora", VIEWER + Vec3::X * 30_000.0).await;
    drain(&mut a.tcp).await;
    drain(&mut b.tcp).await;
    drain(&mut h.tcp).await;
    gm_calls(
        &mut h,
        &[call(
            &social::ServerGmNoticeParams {
                message: Some(FString::new("Sunucu bakimi")),
                show_top_notice: true,
            },
            component(),
        )],
    );
    for (who, tcp) in [("a", &mut a.tcp), ("b", &mut b.tcp), ("the GM", &mut h.tcp)] {
        assert_no_gm_message(drain(tcp).await, who);
    }
    // The clan-socket banner (official session 3 S3.2) goes to the side services for the same
    // players, with ShowTopNotice.
    let mut everyone = vec![h.character, a.character, b.character];
    everyone.sort_by_key(|c| c.0);
    let banner = banners.try_recv().expect("the banner for the clan sockets");
    let GmNoticeScope::Characters(mut reached) = banner.to.clone() else {
        panic!("a scoped notice addresses characters: {banner:?}");
    };
    reached.sort_by_key(|c| c.0);
    assert_eq!(
        (reached, banner.text.as_str(), banner.top),
        (everyone.clone(), "Sunucu bakimi", true)
    );

    let ctx = GmContext {
        notices: Some(notices_tx.clone()),
        events: None,
        ..h.gm_context()
    };
    let task = tokio::spawn(async move {
        execute(
            &ctx,
            GmCommand::Notice {
                text: "Herkese".to_owned(),
                global: true,
                scope: None,
                top: true,
            },
        )
        .await
    });
    let outcome = h.run_until(task).await;
    assert_no_gm_message(drain(&mut a.tcp).await, "a");
    let banner = banners.try_recv().expect("the global banner");
    assert_eq!(
        (banner.to, banner.text.as_str(), banner.top),
        (GmNoticeScope::Everyone, "Herkese", true),
        "one banner for every verified clan socket, not the instances' players"
    );
    assert!(
        banners.try_recv().is_err(),
        "one banner, not one per instance"
    );
    assert!(
        matches!(
            outcome,
            Ok(ro_game::gm::GmOutcome::NoticeSent { players: 3 })
        ),
        "{outcome:?}"
    );
}

/// `Server_GmDisconnectPlayer` makes the named player leave as a logout does (`LeaveReason::Kicked`):
/// its final save is queued with the reason `kicked`, it is gone from the instance, its connection
/// closes and World no longer has it in the game.
// covers: rpc:SocialSystemComponent_C.Server_GmDisconnectPlayer
#[tokio::test]
async fn gm_disconnect_closes_the_session_with_a_final_save() {
    let (mut h, _) = gm_harness(Authority::AuthorityGameMaster).await;
    let mut other = h.zone_login("Hedef", VIEWER + Vec3::X * 500.0).await;
    drain(&mut other.tcp).await;
    let logs = Captured::default();
    let guard = logs.install();
    gm_calls(
        &mut h,
        &[call(
            &social::ServerGmDisconnectPlayerParams {
                str_player_name: name("Hedef_hero"),
            },
            component(),
        )],
    );
    drop(guard);
    let text = logs.text();
    let saves: Vec<_> = text
        .lines()
        .filter(|l| l.contains("final save queued"))
        .collect();
    assert_eq!(saves.len(), 1, "{text}");
    assert!(
        saves[0].contains(&format!("character_id={}", other.character.0))
            && saves[0].contains("reason=\"kicked\""),
        "{text}"
    );
    assert!(h.instance.player_id(other.character).is_none(), "gone");
    assert!(
        other.tcp.closed_within(Duration::from_secs(5)).await,
        "connection closed"
    );
    let ctx = h.gm_context();
    let task = tokio::spawn(async move { ctx.world.playing_character(other.character).await });
    assert_eq!(
        h.run_until(task).await.unwrap(),
        None,
        "World no longer has it in the game"
    );
}

/// Phase 8 Task 19, "a kick closes every link": the admin API's kick (`Disconnect`) of a player joined over UDP
/// ends it as a normal leave, World ends its login session and announces the end (the side services close
/// its sockets on it), the endpoint is told to forget its UDP link and its zone TCP connection closes. The
/// player whose UDP link the harness drives is the one kicked.
#[tokio::test]
async fn a_kick_closes_the_tcp_and_udp_links_and_ends_the_session() {
    let (mut h, _) = gm_harness(Authority::AuthorityPlayer).await;
    let mut ends = h.world.subscribe_session_ends();
    // Vacuum guard: the link is open before the kick, nothing asked to close it. Every tick of the
    // harness drains the endpoint's queue (`Harness::tick`, also inside `run_until`) and keeps the
    // closes in `closed`.
    h.tick();
    assert!(
        h.closed.is_empty(),
        "closed before the kick: {:?}",
        h.closed
    );
    let ctx = h.gm_context();
    let character = h.character;
    let task =
        tokio::spawn(async move { execute(&ctx, GmCommand::Disconnect { character }).await });
    let outcome = h.run_until(task).await;
    assert!(matches!(outcome, Ok(GmOutcome::Accepted)), "{outcome:?}");
    assert!(h.instance.player_id(character).is_none(), "gone");
    assert!(
        !h.closed.is_empty() && h.closed.iter().all(|link| *link == remote::LINK),
        "the endpoint was told to forget the UDP link: {:?}",
        h.closed
    );
    assert!(
        h.tcp.closed_within(Duration::from_secs(5)).await,
        "the zone TCP connection closed"
    );
    let end = tokio::time::timeout(Duration::from_secs(5), ends.recv())
        .await
        .expect("World announced no session end")
        .unwrap();
    assert_eq!((end.character, end.cause), (character, "kicked"));
}

/// The texts of `ClientWasKicked` the client read on its controller channel `channel` since `mark`.
fn kick_texts(h: &Harness, channel: u32, mark: usize) -> Vec<String> {
    use ro_protocol::rpcs::mmo_player_controller_c as pc;
    h.client.delivered[mark..]
        .iter()
        .filter(|d| d.channel == channel && !d.open)
        .flat_map(|d| ue_client::items(d, &udp::MMO_PLAYER_CONTROLLER_C))
        .filter_map(|item| match item {
            ue_client::Item::Rpc(name, params) if name == pc::ClientWasKickedParams::NAME => {
                Some(ue_client::decode::<pc::ClientWasKickedParams>(&params))
            }
            _ => None,
        })
        .map(|p| p.kick_reason.unwrap().to_text().unwrap())
        .collect()
}

/// K393: a GM's or the admin API's kick tells the client why before its link closes: `ClientWasKicked` on its
/// controller with our own text (guessed, `docs/phase-8/guessed-values.md`). A logout says nothing.
// covers: rpc:MMOPlayerController_C.ClientWasKicked
#[tokio::test]
async fn a_gm_or_admin_kick_tells_the_client_why() {
    use ro_game::instance::LeaveReason;
    use ro_game::zone::udp_join::KickNotice;
    let told = [KickNotice::Administrator.text().to_owned()];

    // The admin API's kick (World's order).
    let (mut h, _) = gm_harness(Authority::AuthorityPlayer).await;
    h.tick();
    let (channel, mark) = (h.pc_channel(), h.client.delivered.len());
    let ctx = h.gm_context();
    let character = h.character;
    let task =
        tokio::spawn(async move { execute(&ctx, GmCommand::Disconnect { character }).await });
    let outcome = h.run_until(task).await;
    assert!(matches!(outcome, Ok(GmOutcome::Accepted)), "{outcome:?}");
    assert!(h.instance.player_id(character).is_none(), "gone");
    assert_eq!(kick_texts(&h, channel, mark), told, "the admin API's kick");

    // The GM panel's kick: the GM names itself, whose UDP link the harness drives.
    let (mut h, _) = gm_harness(Authority::AuthorityGameMaster).await;
    let own = h.instance.player(h.viewer).unwrap().player.name.clone();
    let (channel, mark) = (h.pc_channel(), h.client.delivered.len());
    gm_calls(
        &mut h,
        &[call(
            &social::ServerGmDisconnectPlayerParams {
                str_player_name: name(&own),
            },
            component(),
        )],
    );
    assert!(h.instance.player_id(h.character).is_none(), "gone");
    assert_eq!(kick_texts(&h, channel, mark), told, "the panel's kick");

    // Vacuum guard: a logout closes the link without a kick text.
    let (mut h, _) = gm_harness(Authority::AuthorityPlayer).await;
    let (channel, mark) = (h.pc_channel(), h.client.delivered.len());
    let (character, admission) = (h.character, h.admission);
    h.input(InstanceInput::PlayerLeave {
        character,
        admission,
        reason: LeaveReason::Logout,
    });
    assert!(h.instance.player_id(character).is_none(), "gone");
    assert_eq!(h.closed, [remote::LINK], "the link closed");
    assert!(kick_texts(&h, channel, mark).is_empty(), "a logout");
}

/// K403 (1): when the instance shuts down the client is sent back to its main menu with our own text
/// (`ClientReturnToMainMenuWithTextReason`, guessed) before its link closes; a logout and a kick send no such
/// text.
// covers: rpc:MMOPlayerController_C.ClientReturnToMainMenuWithTextReason
#[tokio::test]
async fn a_shutdown_sends_the_client_back_to_its_main_menu() {
    use ro_protocol::rpcs::mmo_player_controller_c as pc;
    let menu_texts = |h: &Harness, channel: u32, mark: usize| -> Vec<String> {
        h.client.delivered[mark..]
            .iter()
            .filter(|d| d.channel == channel && !d.open)
            .flat_map(|d| ue_client::items(d, &udp::MMO_PLAYER_CONTROLLER_C))
            .filter_map(|item| match item {
                ue_client::Item::Rpc(name, params)
                    if name == pc::ClientReturnToMainMenuWithTextReasonParams::NAME =>
                {
                    Some(ue_client::decode::<
                        pc::ClientReturnToMainMenuWithTextReasonParams,
                    >(&params))
                }
                _ => None,
            })
            .map(|p| p.return_reason.unwrap().to_text().unwrap())
            .collect()
    };

    let (mut h, _) = gm_harness(Authority::AuthorityPlayer).await;
    h.tick();
    let (channel, mark) = (h.pc_channel(), h.client.delivered.len());
    let character = h.character;
    h.input(InstanceInput::Shutdown);
    assert!(h.instance.player_id(character).is_none(), "gone");
    assert_eq!(h.closed, [remote::LINK], "the link closed");
    assert_eq!(
        menu_texts(&h, channel, mark),
        [ro_game::zone::udp_join::SHUTDOWN_TEXT.to_owned()]
    );
    assert!(kick_texts(&h, channel, mark).is_empty(), "no kick text");

    // Vacuum guard: a kick sends its own text and no menu text.
    let (mut h, _) = gm_harness(Authority::AuthorityPlayer).await;
    h.tick();
    let (channel, mark) = (h.pc_channel(), h.client.delivered.len());
    let ctx = h.gm_context();
    let character = h.character;
    let task =
        tokio::spawn(async move { execute(&ctx, GmCommand::Disconnect { character }).await });
    let outcome = h.run_until(task).await;
    assert!(matches!(outcome, Ok(GmOutcome::Accepted)), "{outcome:?}");
    assert_eq!(kick_texts(&h, channel, mark).len(), 1, "the kick's text");
    assert!(menu_texts(&h, channel, mark).is_empty(), "a kick");
}

/// Plan T29-3: the admin API and the GM panel take one command path: the admin API's
/// `MoveToPosition` and the panel's `Server_GmUpdateUserPositionByValue` give the same correction
/// and the same server position.
#[tokio::test]
async fn admin_and_gm_share_one_command_path() {
    let (mut h, _) = gm_harness(Authority::AuthorityGameMaster).await;
    let mut other = h.zone_login("Hedef", VIEWER + Vec3::X * 500.0).await;
    drain(&mut other.tcp).await;
    let id = h.instance.player_id(other.character).unwrap();
    let to = VIEWER + Vec3::new(1500.0, 0.0, 0.0);
    let ctx = h.gm_context();
    let character = other.character;
    let task = tokio::spawn(async move {
        execute(
            &ctx,
            GmCommand::MoveToPosition {
                character,
                position: to,
            },
        )
        .await
    });
    let outcome = h.run_until(task).await;
    assert!(
        matches!(outcome, Ok(ro_game::gm::GmOutcome::Accepted)),
        "{outcome:?}"
    );
    let by_admin = drain(&mut other.tcp).await;
    let admin_at = h.instance.player(id).unwrap().player.unit.position;

    h.move_to(id, VIEWER + Vec3::X * 500.0);
    gm_calls(
        &mut h,
        &[call(
            &social::ServerGmUpdateUserPositionByValueParams {
                str_player_name: name("Hedef_hero"),
                position: Some(Vector {
                    x: f64::from(to.x),
                    y: f64::from(to.y),
                    z: f64::from(to.z),
                }),
            },
            component(),
        )],
    );
    let by_gm = drain(&mut other.tcp).await;
    assert_eq!(by_admin, by_gm);
    assert_eq!(
        admin_at,
        h.instance.player(id).unwrap().player.unit.position
    );
    assert_eq!(by_gm.len(), 1);
}

/// R-SEC-2: the development-only command is refused by a production server's context. A summon is
/// a GM action of the panel (review M-9): only the admin API's `summon` route is development-only
/// (`crates/ro-server/tests/admin_commands.rs`).
#[tokio::test]
async fn speed_limit_override_refused_in_production() {
    let (h, _) = gm_harness(Authority::AuthorityGameMaster).await;
    let ctx = GmContext {
        development: false,
        ..h.gm_context()
    };
    for run_cm_s in [Some(10_000), None] {
        let command = GmCommand::SpeedLimitOverride {
            character: h.character,
            run_cm_s,
        };
        assert_eq!(execute(&ctx, command).await, Err(GmError::DevelopmentOnly));
    }
    assert_eq!(
        h.instance.player(h.viewer).unwrap().speed_limit_override(),
        None
    );
    let summon = GmCommand::Summon {
        character: CharacterId(1),
        to: CharacterId(2),
    };
    assert!(!summon.development_only());
    assert_eq!(execute(&ctx, summon).await, Err(GmError::NotInGame(2)));
}

/// K121 U-7: `Server_GmChangeGmMode` from a full GM sets its GM mode and multicasts
/// `MulticatNewGmMode` on its own pawn to its client.
// covers: rpc:SocialSystemComponent_C.Server_GmChangeGmMode
// covers: rpc:ModularPlayerCharacter_C.MulticatNewGmMode
#[tokio::test]
async fn gm_mode_change_is_set_and_multicast() {
    let (mut h, _) = gm_harness(Authority::AuthorityGameMaster).await;
    let mark = h.client.delivered.len();
    gm_calls(
        &mut h,
        &[call(
            &social::ServerGmChangeGmModeParams {
                new_gm_mode: Some(EGmModeType::HideGmMode),
            },
            component(),
        )],
    );
    h.ack();
    let gm = &h.instance.player(h.viewer).unwrap().player;
    assert_eq!(gm.gm_mode, EGmModeType::HideGmMode);
    assert!(gm.in_gm_mode());
    let pawn_channel = h.pawn_channel();
    let calls = h.calls_since::<pawn::MulticatNewGmModeParams>(mark, pawn_channel);
    assert_eq!(
        calls,
        [pawn::MulticatNewGmModeParams {
            new_gm_mode: Some(EGmModeType::HideGmMode)
        }]
    );
}

/// R-PROTO-8: every served GM RPC decodes to its call; a truncation or a position that is not finite
/// is refused, an absent mode, authority or position is the engine's default; an unserved `Server_Gm*` RPC is `Unserved`; another class's RPC
/// and a call of the class that is no GM call are not GM calls.
// covers: rpc:SocialSystemComponent_C.Server_GmGetUserInfo
// covers: rpc:SocialSystemComponent_C.Server_GmActiveGameBonusEvent
#[test]
fn gm_rpcs_round_trip_and_malformed_ones_are_refused() {
    let params = |w: BitWriter| -> Bits {
        // The field header first (index), then the parameters: take what follows the index.
        let bits = Bits::from_writer(w);
        let mut r = bits.reader();
        let _ = ro_net_ue::rpc::read_field_header(&mut r, component()).unwrap();
        let rest = r.remaining();
        ue_client::take(&mut r, rest)
    };
    let cases: Vec<(BitWriter, &str, GmCall)> = vec![
        (
            call(
                &social::ServerGmTeleportParams {
                    str_player_name: name("Ali"),
                    is_summon: true,
                },
                component(),
            ),
            social::ServerGmTeleportParams::NAME,
            GmCall::Teleport {
                name: "Ali".to_owned(),
                summon: true,
            },
        ),
        (
            call(
                &social::ServerGmUpdateUserPositionByValueParams {
                    str_player_name: name("Ali"),
                    position: Some(Vector {
                        x: 1.5,
                        y: -2.0,
                        z: 3.0,
                    }),
                },
                component(),
            ),
            social::ServerGmUpdateUserPositionByValueParams::NAME,
            GmCall::UpdatePosition {
                name: "Ali".to_owned(),
                position: Vec3::new(1.5, -2.0, 3.0),
            },
        ),
        (
            call(
                &social::ServerGmNoticeParams {
                    message: name("hi"),
                    show_top_notice: false,
                },
                component(),
            ),
            social::ServerGmNoticeParams::NAME,
            GmCall::Notice {
                text: "hi".to_owned(),
                global: false,
                top: false,
            },
        ),
        (
            call(
                &social::ServerGmNoticeGlobalParams {
                    message: name("hi"),
                    show_top_notice: true,
                },
                component(),
            ),
            social::ServerGmNoticeGlobalParams::NAME,
            GmCall::Notice {
                text: "hi".to_owned(),
                global: true,
                top: true,
            },
        ),
        (
            call(
                &social::ServerGmDisconnectPlayerParams {
                    str_player_name: name("Ali"),
                },
                component(),
            ),
            social::ServerGmDisconnectPlayerParams::NAME,
            GmCall::Disconnect {
                name: "Ali".to_owned(),
            },
        ),
        (
            call(
                &social::ServerGmGetUserInfoParams {
                    str_player_name: name("Ali"),
                },
                component(),
            ),
            social::ServerGmGetUserInfoParams::NAME,
            GmCall::GetUserInfo {
                name: "Ali".to_owned(),
            },
        ),
        (
            call(
                &social::ServerGmChangeGmModeParams {
                    new_gm_mode: Some(EGmModeType::FxGmMode),
                },
                component(),
            ),
            social::ServerGmChangeGmModeParams::NAME,
            GmCall::ChangeGmMode(EGmModeType::FxGmMode),
        ),
        (
            call(
                &social::ServerGmActiveGameBonusEventParams {
                    e_bonus_type: Some(GmBonusEventTypes::GmbonuseventCoin),
                    i_bonus_rate: Some(150),
                    i_minute_delay: Some(60),
                },
                component(),
            ),
            social::ServerGmActiveGameBonusEventParams::NAME,
            GmCall::BonusEvent {
                kind: Some(BonusKind::Gold),
                percent: 150,
                minutes: 60,
                global: false,
            },
        ),
        (
            call(
                &social::ServerGmGlobalActiveGameBonusEventParams {
                    e_bonus_type: Some(GmBonusEventTypes::GmbonuseventNone),
                    i_bonus_rate: Some(-1),
                    i_minute_delay: Some(5),
                },
                component(),
            ),
            social::ServerGmGlobalActiveGameBonusEventParams::NAME,
            GmCall::BonusEvent {
                kind: None,
                percent: -1,
                minutes: 5,
                global: true,
            },
        ),
    ];
    let class = component().name;
    for (written, rpc, expected) in cases {
        let bits = params(written);
        assert_eq!(
            decode_gm_call(class, rpc, &bits).unwrap(),
            Some(expected),
            "{rpc}"
        );
        for cut in 0..bits.len() {
            let mut w = BitWriter::new();
            let mut r = bits.reader();
            for _ in 0..cut {
                w.write_bit(r.read_bit().unwrap());
            }
            let short = Bits::from_writer(w);
            assert!(
                decode_gm_call(class, rpc, &short).is_err(),
                "{rpc} cut at {cut}"
            );
        }
    }
    // The engine leaves a parameter out when it equals its default (0): an absent mode is `NoGmMode` and an
    // absent authority `AUTHORITY_GAME_MASTER`; the zero position is accepted too. Each is accepted.
    let absent = params(call(
        &social::ServerGmChangeGmModeParams { new_gm_mode: None },
        component(),
    ));
    assert_eq!(
        decode_gm_call(class, social::ServerGmChangeGmModeParams::NAME, &absent).unwrap(),
        Some(GmCall::ChangeGmMode(EGmModeType::NoGmMode))
    );
    let absent = params(call(
        &social::ServerGmUpdatePlayerAuthorityParams {
            str_player_name: name("Ali"),
            new_authority: None,
        },
        component(),
    ));
    assert_eq!(
        decode_gm_call(
            class,
            social::ServerGmUpdatePlayerAuthorityParams::NAME,
            &absent
        )
        .unwrap(),
        Some(GmCall::UpdateAuthority {
            name: "Ali".to_owned(),
            authority: Authority::AuthorityGameMaster,
        })
    );
    // A struct parameter always travels (the writer refuses an unset one, `EncodeError::Unset`): the
    // default position is the zero vector on the wire, and it is accepted.
    let absent = params(call(
        &social::ServerGmUpdateUserPositionByValueParams {
            str_player_name: name("Ali"),
            position: Some(Vector {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            }),
        },
        component(),
    ));
    assert_eq!(
        decode_gm_call(
            class,
            social::ServerGmUpdateUserPositionByValueParams::NAME,
            &absent
        )
        .unwrap(),
        Some(GmCall::UpdatePosition {
            name: "Ali".to_owned(),
            position: Vec3::ZERO,
        })
    );
    let infinite = params(call(
        &social::ServerGmUpdateUserPositionByValueParams {
            str_player_name: name("Ali"),
            position: Some(Vector {
                x: f64::INFINITY,
                y: 0.0,
                z: 0.0,
            }),
        },
        component(),
    ));
    assert!(
        decode_gm_call(
            class,
            social::ServerGmUpdateUserPositionByValueParams::NAME,
            &infinite
        )
        .is_err()
    );
    let ping = params(call(&social::ServerPingParams {}, component()));
    assert_eq!(
        decode_gm_call(
            "MMOPlayerController_C",
            social::ServerGmTeleportParams::NAME,
            &ping
        )
        .unwrap(),
        None
    );
    assert_eq!(
        decode_gm_call(class, social::ServerPingParams::NAME, &ping).unwrap(),
        None,
        "no GM call"
    );
    // P11-024: `Server_GmGiveRewardEx` is a reward of the kind `iRewardType` names (RE 7b6631e44).
    let reward = params(call(
        &social::ServerGmGiveRewardExParams {
            str_player_name: name("Ali"),
            i_reward_type: Some(1),
            i_reward_count: Some(5),
        },
        component(),
    ));
    assert_eq!(
        decode_gm_call(class, social::ServerGmGiveRewardExParams::NAME, &reward).unwrap(),
        Some(GmCall::GiveReward {
            name: "Ali".to_owned(),
            kind: 1,
            amount: 5,
        })
    );
}

/// Plan T29-1: the authority the client gets is the same on both carriers (0x03/0x01 full and
/// 0x31); the client's anti-cheat quits on a mismatch (R-14 #1).
#[test]
fn authority_is_the_same_on_0x03_and_0x31() {
    for authority in [0, 1, 250] {
        let p = common::player(&common::warrior_row(), authority);
        let state = p.self_state().unwrap();
        let sync = p.inventory_sync().unwrap();
        assert_eq!(
            state.character.authority, sync.authority,
            "authority {authority}"
        );
        assert_eq!(u8::from(sync.authority), u8::try_from(authority).unwrap());
    }
}

/// Review I-3: a GM panel call whose target is not in the GM's instance is forwarded to World
/// (`execute_call`): the target is looked up by its exact name, `isSummon` brings the named player
/// to the GM and its absence takes the GM to the player, the position update and the disconnect
/// reach the named player, and an unknown or differently cased name is refused. The panel's summon
/// runs on a production server (review M-9).
#[tokio::test]
async fn a_forwarded_gm_call_is_carried_out_by_name() {
    let (mut h, _) = gm_harness(Authority::AuthorityGameMaster).await;
    let far = VIEWER + Vec3::X * 9000.0;
    let other = h.zone_login("Hedef", far).await;
    let id = h.instance.player_id(other.character).unwrap();
    let production = GmContext {
        development: false,
        ..h.gm_context()
    };
    let teleport = |summon| GmCall::Teleport {
        name: "Hedef_hero".to_owned(),
        summon,
    };

    let outcome = forwarded(&mut h, &production, teleport(true)).await;
    assert_eq!(outcome, Ok(GmOutcome::Accepted));
    assert_eq!(position(&h, id), VIEWER, "summoned to the GM");
    assert_eq!(position(&h, h.viewer), VIEWER, "the GM stays");

    h.move_to(id, far);
    let outcome = forwarded(&mut h, &production, teleport(false)).await;
    assert_eq!(outcome, Ok(GmOutcome::Accepted));
    assert_eq!(position(&h, h.viewer), far, "the GM went to the player");
    assert_eq!(position(&h, id), far, "the player stays");

    let to = VIEWER + Vec3::new(-2500.0, 800.0, 10.0);
    let update = GmCall::UpdatePosition {
        name: "Hedef_hero".to_owned(),
        position: to,
    };
    assert_eq!(
        forwarded(&mut h, &production, update).await,
        Ok(GmOutcome::Accepted)
    );
    assert_eq!(position(&h, id), to, "placed in the GM's zone");

    for unknown in ["hedef_hero", "Hedef", "Yok_hero"] {
        let call = GmCall::Teleport {
            name: unknown.to_owned(),
            summon: true,
        };
        assert_eq!(
            forwarded(&mut h, &production, call).await,
            Err(GmError::UnknownName(unknown.to_owned())),
            "{unknown}"
        );
    }
    assert_eq!(position(&h, id), to, "nothing moved");

    let kick = GmCall::Disconnect {
        name: "Hedef_hero".to_owned(),
    };
    assert_eq!(
        forwarded(&mut h, &production, kick).await,
        Ok(GmOutcome::Accepted)
    );
    assert!(h.instance.player_id(other.character).is_none(), "gone");
}

/// Review I-3: `Server_GmNoticeGlobal` end to end: the GM's instance hands it to World (its forward
/// queue, `Instance::set_gm_forward`), and World's `execute_call` hands one banner for every
/// verified clan socket (`GmNoticeScope::Everyone`) to the side services.
// covers: rpc:SocialSystemComponent_C.Server_GmNoticeGlobal
#[tokio::test]
async fn a_global_notice_from_the_panel_reaches_every_player() {
    let (mut h, _) = gm_harness(Authority::AuthorityGameMaster).await;
    let mut a = h.zone_login("Ayse", VIEWER + Vec3::X * 30_000.0).await;
    drain(&mut a.tcp).await;
    drain(&mut h.tcp).await;
    let (tx, mut rx) = mpsc::channel(4);
    h.instance.set_gm_forward(tx);
    gm_calls(
        &mut h,
        &[call(
            &social::ServerGmNoticeGlobalParams {
                message: name("Herkese duyuru"),
                show_top_notice: false,
            },
            component(),
        )],
    );
    let forward = rx.try_recv().expect("forwarded to World");
    assert_eq!(
        forward,
        GmForward {
            gm: h.character,
            call: GmCall::Notice {
                text: "Herkese duyuru".to_owned(),
                global: true,
                top: false,
            },
        }
    );
    assert!(rx.try_recv().is_err(), "once");
    assert_no_gm_message(drain(&mut a.tcp).await, "a, before World carries it out");

    let (banner_tx, mut banners) = mpsc::channel(4);
    let ctx = GmContext {
        notices: Some(banner_tx),
        events: None,
        ..h.gm_context()
    };
    let task = tokio::spawn(async move { execute_call(&ctx, forward).await });
    let outcome = h.run_until(task).await;
    assert_eq!(outcome, Ok(GmOutcome::NoticeSent { players: 2 }));
    let banner = banners.try_recv().expect("the global banner");
    assert_eq!(
        (banner.to, banner.text.as_str(), banner.top),
        (GmNoticeScope::Everyone, "Herkese duyuru", false)
    );
    assert!(banners.try_recv().is_err(), "once");
    assert_no_gm_message(drain(&mut a.tcp).await, "a");
    assert_no_gm_message(drain(&mut h.tcp).await, "the GM");
}

/// Phase 7 Task 24: the bonus events of the panel's server page go to World once they are within the
/// bounds; "Close All Bonus Events" (the kind 0) needs none. A call out of them does nothing and is no
/// violation. `UpdateZoneBonusByZoneID`, which the client never calls, is only logged.
// covers: rpc:SocialSystemComponent_C.Server_GmGlobalActiveGameBonusEvent
// covers: rpc:SocialSystemComponent_C.UpdateZoneBonusByZoneID
#[tokio::test]
async fn a_bonus_event_of_the_panel_goes_to_world_within_its_bounds() {
    let (mut h, metrics) = gm_harness(Authority::AuthorityGameMaster).await;
    let (tx, mut rx) = mpsc::channel(8);
    h.instance.set_gm_forward(tx);
    let start = |kind, percent, minutes| {
        call(
            &social::ServerGmGlobalActiveGameBonusEventParams {
                e_bonus_type: Some(kind),
                i_bonus_rate: Some(percent),
                i_minute_delay: Some(minutes),
            },
            component(),
        )
    };
    let experience = GmBonusEventTypes::GmbonuseventExperience;
    gm_calls(
        &mut h,
        &[
            start(experience, 0, 60),
            start(experience, 1001, 60),
            start(experience, 100, 1441),
            call(
                &social::UpdateZoneBonusByZoneIdParams {
                    zone_id: Some(7000),
                    e_bonus_type: Some(experience),
                    i_bonus_rate: Some(100),
                },
                component(),
            ),
            start(experience, 100, 60),
            start(GmBonusEventTypes::GmbonuseventNone, 0, 0),
        ],
    );
    let expected = [(Some(BonusKind::Experience), 100, 60), (None, 0, 0)];
    for (kind, percent, minutes) in expected {
        let forward = rx.try_recv().expect("forwarded to World");
        assert_eq!(
            forward.call,
            GmCall::BonusEvent {
                kind,
                percent,
                minutes,
                global: true,
            }
        );
    }
    assert!(rx.try_recv().is_err(), "the refused ones stay here");
    assert_eq!(violations(&metrics, "unauthorized_gm"), 0.0);
}

/// Who is no full GM and sends the bonus calls gets nothing but a violation for each (K240 (5)): the server
/// asks the account's authority, at every call.
#[tokio::test]
async fn non_gm_is_refused() {
    bonus_calls_are_refused(Authority::AuthorityPlayer).await;
}

#[tokio::test]
async fn a_limited_gm_gives_no_bonus() {
    bonus_calls_are_refused(Authority::AuthorityLimitedGameMaster).await;
}

async fn bonus_calls_are_refused(authority: Authority) {
    let (mut h, metrics) = gm_harness(authority).await;
    let (tx, mut rx) = mpsc::channel(8);
    h.instance.set_gm_forward(tx);
    let kind = Some(GmBonusEventTypes::GmbonuseventExperience);
    gm_calls(
        &mut h,
        &[
            call(
                &social::ServerGmActiveGameBonusEventParams {
                    e_bonus_type: kind,
                    i_bonus_rate: Some(100),
                    i_minute_delay: Some(60),
                },
                component(),
            ),
            call(
                &social::ServerGmGlobalActiveGameBonusEventParams {
                    e_bonus_type: kind,
                    i_bonus_rate: Some(100),
                    i_minute_delay: Some(60),
                },
                component(),
            ),
            call(
                &social::UpdateZoneBonusByZoneIdParams {
                    zone_id: Some(7000),
                    e_bonus_type: kind,
                    i_bonus_rate: Some(100),
                },
                component(),
            ),
            call(&social::ServerLuckyDrawOpenParams {}, component()),
            call(
                &social::ServerLuckyDrawCloseParams {
                    is_roll_and_close: true,
                },
                component(),
            ),
        ],
    );
    assert!(
        rx.try_recv().is_err(),
        "{authority:?}: nothing reaches World"
    );
    assert_eq!(
        violations(&metrics, "unauthorized_gm"),
        5.0,
        "{authority:?}: one per call"
    );
}

/// Review M-1: both carriers share the bounds: a position finite and within the world bound, a
/// notice of 1 to 255 characters. The panel's call out of them changes nothing and is no
/// violation (a full GM's typo); the admin API's command is refused with the reason.
#[tokio::test]
async fn gm_bounds_are_the_same_on_both_carriers() {
    let (mut h, metrics) = gm_harness(Authority::AuthorityGameMaster).await;
    let mut other = h.zone_login("Hedef", VIEWER + Vec3::X * 500.0).await;
    drain(&mut other.tcp).await;
    let id = h.instance.player_id(other.character).unwrap();
    let beyond = Vec3::new(MAX_COORDINATE_CM * 2.0, 0.0, 0.0);
    gm_calls(
        &mut h,
        &[
            call(
                &social::ServerGmUpdateUserPositionByValueParams {
                    str_player_name: name("Hedef_hero"),
                    position: vector(beyond),
                },
                component(),
            ),
            call(
                &social::ServerGmNoticeParams {
                    message: name(""),
                    show_top_notice: false,
                },
                component(),
            ),
            call(
                &social::ServerGmNoticeParams {
                    message: Some(FString::new(&"x".repeat(MAX_NOTICE_CHARS + 1))),
                    show_top_notice: false,
                },
                component(),
            ),
        ],
    );
    assert_eq!(position(&h, id), VIEWER + Vec3::X * 500.0, "not moved");
    assert!(drain(&mut other.tcp).await.is_empty(), "no 0x05, no notice");
    assert_eq!(violations(&metrics, "unauthorized_gm"), 0.0);
    assert_eq!(violations(&metrics, "malformed_packet"), 0.0);

    let ctx = h.gm_context();
    let character = other.character;
    for (command, refused) in [
        (
            GmCommand::MoveToPosition {
                character,
                position: beyond,
            },
            GmError::OutOfBounds,
        ),
        (
            GmCommand::Teleport {
                character,
                zone: None,
                position: Some(-beyond),
            },
            GmError::OutOfBounds,
        ),
        (
            GmCommand::Notice {
                text: String::new(),
                global: true,
                scope: None,
                top: true,
            },
            GmError::NoticeLength,
        ),
        (
            GmCommand::Notice {
                text: "x".repeat(MAX_NOTICE_CHARS + 1),
                global: true,
                scope: None,
                top: true,
            },
            GmError::NoticeLength,
        ),
    ] {
        assert_eq!(executed(&mut h, &ctx, command).await, Err(refused));
    }
    assert_eq!(position(&h, id), VIEWER + Vec3::X * 500.0, "not moved");

    // the bounds themselves are inclusive: the vacuum guard of the refusals above
    let edge = Vec3::new(-MAX_COORDINATE_CM, VIEWER.y, VIEWER.z);
    assert_eq!(
        executed(
            &mut h,
            &ctx,
            GmCommand::MoveToPosition {
                character,
                position: edge,
            },
        )
        .await,
        Ok(GmOutcome::Accepted)
    );
    assert_eq!(position(&h, id), edge);
    let longest = GmCommand::Notice {
        text: "x".repeat(MAX_NOTICE_CHARS),
        global: true,
        scope: None,
        top: true,
    };
    assert!(matches!(
        executed(&mut h, &ctx, longest).await,
        Ok(GmOutcome::NoticeSent { .. })
    ));
}
