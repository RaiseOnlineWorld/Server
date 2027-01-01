//! The town revive (official session 2026-12-12, `official-session-mining.md` §9): the dead dialog's
//! `RegeneServer`, answered with `RespawnClient`, the player's own HP at its maximum (MP kept), the
//! zone's spawn protection (s2c 0x09) and the s2c 0x05 transform at the nation's town point.

use std::time::Duration;

use glam::Vec3;
use ro_bitstream::BitWriter;
use ro_content::Nation;
use ro_game::unit::Life;
use ro_protocol::TcpMessage;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::udp;
use ro_util::Clock;

use super::{content, harness, kill_viewer, later, transforms};
use crate::remote::{Harness, VIEWER};
use crate::ue_client::call;

/// Where the viewer dies: 300 m east of the town point.
const AWAY: Vec3 = Vec3::new(VIEWER.x + 30_000.0, VIEWER.y, VIEWER.z);

/// The town point of `nation` in the test content: its centre and radius.
fn town_of(nation: Nation) -> (Vec3, f32) {
    match nation {
        Nation::Elmorad => (
            crate::common::ELMORAD_TOWN,
            crate::common::ELMORAD_TOWN_RADIUS,
        ),
        _ => (crate::common::KARUS_TOWN, crate::common::KARUS_TOWN_RADIUS),
    }
}

/// The client calls `fields` on its own pawn (one reliable bunch) and a tick runs.
fn pawn_rpcs(h: &mut Harness, fields: &[BitWriter]) {
    let channel = h.pawn_channel();
    let bunch = h.client.actor_calls(channel, true, fields);
    h.send(&[bunch]);
}

/// `RegeneServer()` of the client.
fn regene() -> BitWriter {
    call(
        &pawn::RegeneServerParams {},
        &udp::MODULAR_PLAYER_CHARACTER_C,
    )
}

/// The viewer moved 300 m east, with `mana` MP, killed there; its death's records read.
async fn dead_away(mana: i32) -> (Harness, f32) {
    let (mut h, npc, _jobs) = harness(content(1500)).await;
    h.move_to(h.viewer, AWAY);
    {
        let viewer = h.instance.player_mut(h.viewer).unwrap();
        viewer.unit.mana = mana;
        viewer.unit.yaw_deg = 12.5;
    }
    kill_viewer(&mut h, npc);
    h.ack();
    let _ = h.tcp.drain().await;
    let max = h.instance.player(h.viewer).unwrap().player.unit.max_health;
    #[expect(clippy::cast_precision_loss, reason = "test HP is small")]
    let max = max as f32;
    (h, max)
}

// covers: rpc:ModularPlayerCharacter_C.RegeneServer rpc:ModularPlayerCharacter_C.RespawnClient
#[tokio::test]
async fn revive_in_town_lands_inside_the_point_radius() {
    let (mut h, _) = dead_away(17).await;
    later(&mut h, Duration::from_millis(11_280));
    let from = h.client.delivered.len();
    pawn_rpcs(&mut h, &[regene()]);
    let respawns: Vec<pawn::RespawnClientParams> = h.calls_since(from, h.pawn_channel());
    assert_eq!(respawns, vec![pawn::RespawnClientParams {}]);
    let placed = h.instance.player(h.viewer).unwrap();
    let player = &placed.player;
    assert_eq!(player.unit.life, Life::Alive);
    assert!(placed.death().is_none());
    // HP refilled, MP kept (860 before, 902 at the first tick: no refill).
    assert_eq!(player.unit.health, player.unit.max_health);
    assert_eq!(player.unit.mana, 17);
    // At a spot within the nation's town point, at the point's height.
    let (center, radius) = town_of(player.nation);
    let at = player.unit.position;
    let rounding = 2.0 * center.abs().max_element() * f32::EPSILON;
    assert!(
        (at - center).truncate().length() <= radius + rounding,
        "{at}"
    );
    assert_eq!(at.z, center.z);
    // The TCP records in the observed order: own HP at its maximum, the blink, the town transform.
    let msgs = h.tcp.drain().await;
    let order: Vec<&str> = msgs
        .iter()
        .filter_map(|m| match m {
            TcpMessage::PartyMemberHpUpdate(_) => Some("hp"),
            TcpMessage::ActorStateDelta(_) => Some("blink"),
            TcpMessage::ActorInitTransform(_) => Some("transform"),
            _ => None,
        })
        .collect();
    assert_eq!(order, ["hp", "blink", "transform"], "{msgs:?}");
    for m in &msgs {
        match m {
            TcpMessage::PartyMemberHpUpdate(hp) => {
                assert_eq!((hp.hp, hp.max_hp), (hp.max_hp, hp.max_hp));
            }
            TcpMessage::ActorStateDelta(d) => assert_eq!((d.state_tag, d.state_value), (3, 4)),
            _ => {}
        }
    }
    let transform = transforms(&msgs)[0];
    assert_eq!(transform.actor_kind, 3, "the town selector");
    // It faces a random whole degree, as every official landing with this selector.
    let yaw = h.instance.player(h.viewer).unwrap().player.unit.yaw_deg;
    assert_eq!(yaw.fract(), 0.0, "{yaw}");
    let half = f64::from(yaw).to_radians() / 2.0;
    assert_eq!(
        (transform.rotation_z, transform.rotation_w),
        (half.sin(), half.cos())
    );
    // The spawn protection runs from the revive (Dorion blinks).
    let player = &h.instance.player(h.viewer).unwrap().player;
    assert_eq!(
        player.abnormal_type,
        ro_game::player::AbnormalType::Blinking
    );
    assert!(player.spawn_protection_until().is_some());
}

#[tokio::test]
async fn revive_reseeds_the_movement_anchor() {
    let (mut h, _) = dead_away(17).await;
    later(&mut h, Duration::from_secs(5));
    let epoch = h.instance.player(h.viewer).unwrap().placement_epoch();
    pawn_rpcs(&mut h, &[regene()]);
    let placed = h.instance.player(h.viewer).unwrap();
    let anchor = placed.speed_anchor();
    assert_eq!(anchor.position, placed.player.unit.position);
    assert_eq!(anchor.at, h.clock.now());
    assert_eq!(placed.placement_epoch(), epoch + 1);
    let history: Vec<_> = placed.move_history().points().collect();
    assert_eq!(history.len(), 1, "the history restarts at the landing");
    assert_eq!(history[0].at.position, placed.player.unit.position);
}

/// A living player's `RegeneServer` revives nothing and sends nothing; a malformed one (an extra
/// parameter bit) is refused before it is served (R-PROTO-7); `Server_ClientReviveReady`,
/// `HizliKalk` and `ServerRegeneSkillIsOkey` revive nothing.
// covers: rpc:ModularPlayerCharacter_C.Server_ClientReviveReady rpc:ModularPlayerCharacter_C.HizliKalk rpc:ModularPlayerCharacter_C.ServerRegeneSkillIsOkey
#[tokio::test]
async fn only_regene_revives_and_only_the_dead() {
    let (mut h, npc, _jobs) = harness(content(1500)).await;
    let from = h.client.delivered.len();
    let at = h.viewer_at();
    pawn_rpcs(&mut h, &[regene()]);
    assert!(
        h.calls_since::<pawn::RespawnClientParams>(from, h.pawn_channel())
            .is_empty()
    );
    assert_eq!(h.viewer_at(), at);
    kill_viewer(&mut h, npc);
    h.ack();
    let class = &udp::MODULAR_PLAYER_CHARACTER_C;
    pawn_rpcs(
        &mut h,
        &[
            call(&pawn::ServerClientReviveReadyParams {}, class),
            call(&pawn::HizliKalkParams {}, class),
            call(&pawn::ServerRegeneSkillIsOkeyParams { succes: true }, class),
        ],
    );
    // RegeneServer with one parameter bit it does not have.
    let valid = regene();
    let bits = valid.num_bits();
    let bytes = valid.finish(false);
    let mut malformed = BitWriter::new();
    let mut r = ro_bitstream::BitReader::new(&bytes, bits);
    // The field header: the index, then the packed payload size (0, one byte).
    for _ in 0..bits - 8 {
        malformed.write_bit(r.read_bit().unwrap());
    }
    malformed.write_int_packed(1);
    malformed.write_bit(true);
    pawn_rpcs(&mut h, &[malformed]);
    let placed = h.instance.player(h.viewer).unwrap();
    assert!(matches!(placed.player.unit.life, Life::Dead { .. }));
    assert!(
        h.calls_since::<pawn::RespawnClientParams>(from, h.pawn_channel())
            .is_empty()
    );
    // The well-formed request still revives.
    pawn_rpcs(&mut h, &[regene()]);
    assert_eq!(
        h.calls_since::<pawn::RespawnClientParams>(from, h.pawn_channel())
            .len(),
        1
    );
}

/// Every RPC the client got on its pawn's channel after delivered index `from`.
fn pawn_rpcs_since(h: &Harness, from: usize) -> Vec<&'static str> {
    let channel = h.pawn_channel();
    h.client.delivered[from..]
        .iter()
        .filter(|d| d.channel == channel && !d.open)
        .flat_map(|d| crate::ue_client::items(d, &udp::MODULAR_PLAYER_CHARACTER_C))
        .filter_map(|item| match item {
            crate::ue_client::Item::Rpc(name, _) => Some(name),
            _ => None,
        })
        .collect()
}

/// Every violation counted so far, of any kind.
fn all_violations(metrics: &metrics_exporter_prometheus::PrometheusHandle) -> f64 {
    metrics
        .render()
        .lines()
        .filter(|l| l.starts_with("ro_violations_total"))
        .filter_map(|l| l.rsplit(' ').next()?.parse::<f64>().ok())
        .sum()
}

/// Re-review n-2: the observed order of the official session 2026-12-12 (frames 186269, 186271,
/// 186275): `RegeneServer`, `RespawnClient`, then `Server_ClientReviveReady` from the revived
/// player, which nothing answers. No call, no violation; the player stays alive where it landed.
// covers: rpc:ModularPlayerCharacter_C.Server_ClientReviveReady
#[tokio::test]
async fn revive_ready_after_the_respawn_is_answered_with_nothing() {
    let (mut h, npc, _jobs, metrics) = super::harness_with(content(1500), None).await;
    kill_viewer(&mut h, npc);
    h.ack();
    let from = h.client.delivered.len();
    pawn_rpcs(&mut h, &[regene()]);
    assert_eq!(pawn_rpcs_since(&h, from), ["RespawnClient"]);
    h.ack();
    let landed = h.viewer_at();
    let health = h.instance.player(h.viewer).unwrap().player.unit.health;
    let before = all_violations(&metrics);
    let logs = super::Captured::default();
    let guard = logs.install();
    let ready = h.client.delivered.len();
    pawn_rpcs(
        &mut h,
        &[call(
            &pawn::ServerClientReviveReadyParams {},
            &udp::MODULAR_PLAYER_CHARACTER_C,
        )],
    );
    drop(guard);
    // Vacuum guard: the zone read the call as the revive's ready signal.
    assert_eq!(
        logs.count("the client is ready after the revive (no answer)"),
        1
    );
    assert!(pawn_rpcs_since(&h, ready).is_empty());
    assert_eq!(all_violations(&metrics), before);
    let placed = h.instance.player(h.viewer).unwrap();
    assert_eq!(placed.player.unit.life, Life::Alive);
    assert!(placed.death().is_none());
    assert_eq!(placed.player.unit.health, health);
    assert_eq!(h.viewer_at(), landed);
}

/// Review I-2 (G-P3-95): a character saved dead (HP 0) enters dead, as the client's own `isDead`
/// has it: posture dead, a death record without a killer and without a second loss, its pawn's
/// `DeathNotify` after the UDP join (so the client opens its dead dialog), every dead gate shut,
/// and `RegeneServer` revives it in town.
#[tokio::test]
async fn a_character_saved_dead_enters_dead_and_revives_in_town() {
    let (mut h, _npc, _jobs, _metrics) = super::harness_with(content(1500), Some(0)).await;
    let placed = h.instance.player(h.viewer).unwrap();
    assert!(placed.player.is_dead());
    assert!(matches!(placed.player.unit.life, Life::Dead { .. }));
    assert_eq!(
        placed.player.activity.posture,
        ro_protocol::enums::PlayerResHpType::PlayerUserDead
    );
    let death = *placed.death().expect("the entry records the death");
    assert_eq!(death.killer, None);
    assert_eq!(death.lost_exp, ro_util::Exp(0), "no second loss");
    // The pawn's `DeathNotify`, once, after the join.
    let pawn_channel = h.pawn_channel();
    let notify: Vec<pawn::DeathNotifyParams> = h.calls_since(0, pawn_channel);
    assert_eq!(notify, vec![pawn::DeathNotifyParams { new_hp: None }]);
    // Gated: no town return.
    later(&mut h, Duration::from_secs(4));
    let at = h.viewer_at();
    h.send_tcp(TcpMessage::TownReturnRequest(
        ro_protocol::tcp::TownReturnRequest {},
    ));
    assert!(transforms(&h.tcp.drain().await).is_empty());
    assert_eq!(h.viewer_at(), at);
    // The dead dialog's revive.
    let from = h.client.delivered.len();
    pawn_rpcs(&mut h, &[regene()]);
    assert_eq!(
        h.calls_since::<pawn::RespawnClientParams>(from, pawn_channel)
            .len(),
        1
    );
    let player = &h.instance.player(h.viewer).unwrap().player;
    assert_eq!(player.unit.life, Life::Alive);
    assert_eq!(player.unit.health, player.unit.max_health);
}

/// Review m-6: a level without a town point of the player's nation revives it where its body lies
/// (registered guess), still with `RespawnClient` and full HP.
#[tokio::test]
async fn without_a_town_point_the_revive_is_where_the_body_lies() {
    let (mut h, _) = dead_away(17).await;
    // A nation the test level has no town point for.
    h.instance.player_mut(h.viewer).unwrap().nation = Nation::None;
    let lies = h.viewer_at();
    let from = h.client.delivered.len();
    pawn_rpcs(&mut h, &[regene()]);
    assert_eq!(
        h.calls_since::<pawn::RespawnClientParams>(from, h.pawn_channel())
            .len(),
        1
    );
    let player = &h.instance.player(h.viewer).unwrap().player;
    assert_eq!(player.unit.life, Life::Alive);
    assert_eq!(player.unit.health, player.unit.max_health);
    assert_eq!(h.viewer_at(), lies);
    assert!(transforms(&h.tcp.drain().await).is_empty());
}

/// `call` with one parameter bit more than the RPC has: its field header's payload size and an
/// extra set bit after the parameters (R-PROTO-7).
fn with_an_extra_bit<R: ro_protocol::rep::Rpc>(rpc: &R) -> BitWriter {
    let mut params = BitWriter::new();
    rpc.write_params(&mut params, &mut crate::ue_client::AnyRefs)
        .unwrap();
    let param_bits = params.num_bits();
    let valid = call(rpc, &udp::MODULAR_PLAYER_CHARACTER_C);
    let bits = valid.num_bits();
    let bytes = valid.finish(false);
    // The field header: the index, then the packed payload size (one byte below 128 bits).
    let index_bits = bits - 8 - param_bits;
    let mut r = ro_bitstream::BitReader::new(&bytes, bits);
    let mut out = BitWriter::new();
    for _ in 0..index_bits {
        out.write_bit(r.read_bit().unwrap());
    }
    let _size = r.read_bits(8).unwrap();
    out.write_int_packed(u32::try_from(param_bits + 1).unwrap());
    for _ in 0..param_bits {
        out.write_bit(r.read_bit().unwrap());
    }
    out.write_bit(true);
    out
}

/// Review m-8: every decoded revive request with a parameter bit too many is refused as a
/// malformed packet before it is served (R-PROTO-7, R-SEC-3).
#[tokio::test]
async fn malformed_revive_requests_are_refused() {
    let (mut h, npc, _jobs, metrics) = super::harness_with(content(1500), None).await;
    kill_viewer(&mut h, npc);
    h.ack();
    let before = super::violations(&metrics, "malformed_packet");
    let from = h.client.delivered.len();
    for field in [
        with_an_extra_bit(&pawn::RegeneServerParams {}),
        with_an_extra_bit(&pawn::ServerClientReviveReadyParams {}),
        with_an_extra_bit(&pawn::HizliKalkParams {}),
        with_an_extra_bit(&pawn::ServerRegeneSkillIsOkeyParams { succes: true }),
    ] {
        pawn_rpcs(&mut h, &[field]);
    }
    assert_eq!(
        super::violations(&metrics, "malformed_packet") - before,
        4.0
    );
    assert!(
        h.calls_since::<pawn::RespawnClientParams>(from, h.pawn_channel())
            .is_empty()
    );
    assert!(h.instance.player(h.viewer).unwrap().player.is_dead());
}

/// P9-482: in a room with two teams the town revive goes to the team's side, where the room placed the
/// player, not to its nation's: teams mix nations outside the nation wars. The viewer is put into the team
/// of the other side.
#[tokio::test]
async fn a_team_room_revive_lands_at_the_points_of_the_team() {
    use std::num::NonZeroU8;

    use ro_game::world::{HomePlace, RoomKey, RoomPlace, RoomSeat, TEAM_A, TEAM_B, side_of_team};
    use ro_util::{EventId, ZoneId};

    let (mut h, _) = dead_away(17).await;
    let nation = h.instance.player(h.viewer).unwrap().player.nation;
    let (team, side) = match nation {
        Nation::Karus => (TEAM_B, Nation::Elmorad),
        _ => (TEAM_A, Nation::Karus),
    };
    assert_ne!(side, nation, "the team's side is not the player's nation");
    let team = NonZeroU8::new(team).unwrap();
    assert_eq!(side_of_team(team), Some(side));
    let zone = ZoneId(crate::common::DORION);
    h.instance.player_mut(h.viewer).unwrap().room = Some(RoomSeat {
        run: ro_db::EventRoomRunId(7),
        key: RoomKey { zone, room: 1 },
        event: EventId(-6),
        room_type: ro_protocol::enums::RoomType::Event,
        team: Some(team),
        home: HomePlace {
            zone,
            channel: None,
            place: RoomPlace {
                position: Vec3::ZERO,
                rotation_yaw: 0.0,
            },
        },
    });
    later(&mut h, Duration::from_millis(11_280));
    pawn_rpcs(&mut h, &[regene()]);
    let player = &h.instance.player(h.viewer).unwrap().player;
    assert_eq!(player.unit.life, Life::Alive);
    let (center, radius) = town_of(side);
    let at = player.unit.position;
    let rounding = 2.0 * center.abs().max_element() * f32::EPSILON;
    assert!(
        (at - center).truncate().length() <= radius + rounding,
        "{at} is not at the point of the team's side"
    );
    assert_eq!(at.z, center.z);
}
