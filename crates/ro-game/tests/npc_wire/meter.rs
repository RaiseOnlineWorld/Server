//! The damage meter of a party against a monster (Phase 6 Task 9; RE batch 15, `TotalDamage` raw,
//! `ContributionPercentage` a percent, `RatioByHigger` against the highest member).

use super::*;
use ro_game::instance::InstanceInput;
use ro_game::party::{PartyCause, PartyId, PartyInput, PartyMember, PartyUpdate, PartyView};
use ro_protocol::rep::Rpc;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::mmo_player_state_c as ps;
use ro_protocol::rpcs::modular_player_character_c as pawn;

/// A call of the viewer's pawn, then an acknowledged tick.
fn pawn_rpc<R: Rpc>(w: &mut Wire, rpc: &R) {
    let channel = w.h.pawn_channel();
    let call = ue_client::call(rpc, &udp::MODULAR_PLAYER_CHARACTER_C);
    let bunch = w.h.client.actor_calls(channel, true, &[call]);
    w.h.send(&[bunch]);
    w.h.ack();
}

/// A call of the viewer's controller, then an acknowledged tick.
fn controller_rpc<R: Rpc>(w: &mut Wire, rpc: &R) {
    let channel = w.h.pc_channel();
    let call = ue_client::call(rpc, &udp::MMO_PLAYER_CONTROLLER_C);
    let bunch = w.h.client.actor_calls(channel, true, &[call]);
    w.h.send(&[bunch]);
    w.h.ack();
}

/// The viewer joins a party whose leader is a player 2 m away, then hits the monster `key` beyond its HP:
/// the viewer and the leader.
fn a_party_after_a_kill(w: &mut Wire, key: NpcKey) -> (PartyMember, PartyMember) {
    let (mate, _) = w.h.subject(VIEWER + Vec3::new(200.0, 0.0, 0.0));
    let member = |w: &Wire, id| PartyMember::of(&w.h.instance.player(id).unwrap().player).unwrap();
    let (me, other) = (member(w, w.h.viewer), member(w, mate));
    let view = PartyView {
        id: PartyId(77),
        leader: other.character,
        members: vec![other.clone(), me.clone()],
        version: 1,
    };
    w.h.input(InstanceInput::Party(PartyInput::Update(
        PartyUpdate::Changed {
            view,
            cause: PartyCause::Joined,
            who: me.character,
        },
    )));
    let viewer = w.h.viewer;
    w.h.instance.apply(&mut vec![Effect::Damage {
        from: UnitRef::Player(viewer),
        to: UnitRef::Npc(key),
        amount: MAX_HEALTH + 500,
        kind: ro_game::combat::DamageKind::Basic,
        magic: None,
    }]);
    w.h.ack();
    (me, other)
}

/// The meter answers on the viewer's PlayerState since `mark`.
fn answers(w: &Wire, mark: usize) -> Vec<ps::ClientSyncDpsMeterParams> {
    let state = w.h.channel_of(w.h.session().actor_ids().unwrap().state);
    w.h.client.delivered[mark..]
        .iter()
        .filter(|d| d.channel == state && !d.open)
        .flat_map(|d| ue_client::items(d, &udp::MMO_PLAYER_STATE_C))
        .filter_map(|item| match item {
            ue_client::Item::Rpc(name, params) if name == ps::ClientSyncDpsMeterParams::NAME => {
                Some(ue_client::decode::<ps::ClientSyncDpsMeterParams>(&params))
            }
            _ => None,
        })
        .collect()
}

/// A blow beyond the monster's HP counts the HP there was, and the kill; the answer holds the party's sums and
/// each member's share, at most once a second; a member that is not the leader resets nothing (official guide
/// F 30901: only party leaders can reset it). A value of 0 is not sent (an RPC parameter's zero value).
// covers: rpc:MMOPlayerState_C.Client_SyncDPSMeter rpc:ModularPlayerCharacter_C.Server_GetPartyDPSMetrics
// covers: rpc:ModularPlayerCharacter_C.Server_ResetPartyDPSMetrics
#[tokio::test]
async fn the_damage_meter_answers_with_what_was_applied() {
    let mut w = Wire::new(1, 0).await;
    let (key, _) = w.only();
    let (me, other) = a_party_after_a_kill(&mut w, key);
    let mark = w.h.client.delivered.len();
    pawn_rpc(&mut w, &pawn::ServerGetPartyDpsMetricsParams {});
    let got = answers(&w, mark);
    assert_eq!(got.len(), 1, "one answer");
    let answer = &got[0];
    assert_eq!(
        answer.total_damage,
        Some(i64::from(MAX_HEALTH)),
        "the HP there was, not the blow"
    );
    assert_eq!(answer.total_all_monster_kill_count, Some(1));
    let stats = answer.user_dps_metrics.clone().unwrap_or_default();
    assert_eq!(stats.len(), 2, "the two members here");
    let of = |m: &PartyMember| stats.iter().find(|s| s.id == m.player_id).unwrap().clone();
    let mine = of(&me);
    assert_eq!(
        (mine.total_damage, mine.total_kill_monster_count),
        (i64::from(MAX_HEALTH), 1)
    );
    assert_eq!(mine.contribution_percentage, 100.0);
    assert_eq!(mine.ratio_by_higger, 1.0);
    let theirs = of(&other);
    assert_eq!(theirs.total_damage, 0);
    assert_eq!(theirs.contribution_percentage, 0.0);

    // A second request in the same second gets no answer.
    let mark = w.h.client.delivered.len();
    pawn_rpc(&mut w, &pawn::ServerGetPartyDpsMetricsParams {});
    assert!(answers(&w, mark).is_empty());

    // The viewer is not the leader: its reset changes nothing.
    pawn_rpc(&mut w, &pawn::ServerResetPartyDpsMetricsParams {});
    w.h.clock.advance(Duration::from_secs(1));
    let mark = w.h.client.delivered.len();
    pawn_rpc(&mut w, &pawn::ServerGetPartyDpsMetricsParams {});
    let got = answers(&w, mark);
    assert_eq!(got.len(), 1);
    assert_eq!(
        got[0].total_damage,
        Some(i64::from(MAX_HEALTH)),
        "only the leader resets"
    );
}

/// `Server_UpdateDPSMeterRequest` of the controller is answered as `Server_GetPartyDPSMetrics` is (`guessed`):
/// the meter as it is now, and within the same second neither is answered again.
// covers: rpc:MMOPlayerController_C.Server_UpdateDPSMeterRequest
#[tokio::test]
async fn the_meter_windows_update_is_answered_as_its_get() {
    let mut w = Wire::new(1, 0).await;
    let (key, _) = w.only();
    let (me, _) = a_party_after_a_kill(&mut w, key);
    let mark = w.h.client.delivered.len();
    controller_rpc(&mut w, &pc::ServerUpdateDpsMeterRequestParams {});
    let got = answers(&w, mark);
    assert_eq!(got.len(), 1, "one answer");
    assert_eq!(got[0].total_damage, Some(i64::from(MAX_HEALTH)));
    assert_eq!(got[0].total_all_monster_kill_count, Some(1));
    let stats = got[0].user_dps_metrics.clone().unwrap_or_default();
    let mine: Vec<_> = stats
        .iter()
        .filter(|s| s.id == me.player_id)
        .map(|s| s.total_damage)
        .collect();
    assert_eq!(mine, [i64::from(MAX_HEALTH)]);

    let mark = w.h.client.delivered.len();
    pawn_rpc(&mut w, &pawn::ServerGetPartyDpsMetricsParams {});
    controller_rpc(&mut w, &pc::ServerUpdateDpsMeterRequestParams {});
    assert!(answers(&w, mark).is_empty());
}

/// P9-412: meter requests go through the party requests' counter: beyond ten in a window none is served,
/// whatever the meter's own once-a-second rule says.
#[tokio::test]
async fn meter_requests_count_with_the_party_requests() {
    let mut w = Wire::new(1, 0).await;
    let (key, _) = w.only();
    let _ = a_party_after_a_kill(&mut w, key);
    w.h.clock.advance(Duration::from_secs(1));
    for _ in 0..10 {
        pawn_rpc(&mut w, &pawn::ServerResetPartyDpsMetricsParams {});
    }
    let mark = w.h.client.delivered.len();
    pawn_rpc(&mut w, &pawn::ServerGetPartyDpsMetricsParams {});
    assert!(
        answers(&w, mark).is_empty(),
        "the eleventh request of the window"
    );
    w.h.clock.advance(Duration::from_secs(1));
    let mark = w.h.client.delivered.len();
    pawn_rpc(&mut w, &pawn::ServerGetPartyDpsMetricsParams {});
    assert_eq!(answers(&w, mark).len(), 1, "a new window");
}
