//! Remote players and level actors on UDP (Phase 2 Task 19): channels opened and closed by interest
//! management, driven through the instance's tick with the simulated engine client
//! (`common/ue_client.rs`) on a real `UeConnection` (harness `common/remote.rs`). The viewer entered
//! over the zone TCP login and joined over UDP; the other players are test players with actor
//! NetGUIDs (`Instance::assign_actor_ids`), the level is in memory (two `NPC_C`, a chat area, the
//! WorldSettings). Interest management is set up from the `[interest]` tunables and the catalog's
//! relevancy facts (`InterestTuning::setup`). The layout comparison with the captured remote pawn
//! open is `remote_actors_golden.rs`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "common/remote.rs"]
mod remote;
#[path = "common/ue_client.rs"]
mod ue_client;
#[path = "common/zone_join.rs"]
mod zone_join;

use glam::Vec3;
use remote::{
    CHAT, FAR_NPC, FIRST_ACTOR_ID, Harness, NEAR_NPC, START_MS, VIEWER, WORLD_SETTINGS,
    empty_setup, fields, level_setup, new_actor, object, pawn_open, remote_open_fields,
    seeded_level_setup, tuning, updates_on,
};
use ro_game::instance::{InstanceInput, LeaveReason, ObserversOf};
use ro_game::unit::UnitRef;
use ro_game::zone::remote_actors::{RelevancyError, update_every_ticks};
use ro_game::zone::world_actors::ZoneSetupError;
use ro_net_ue::NetGuid;
use ro_net_ue::replication::{SpawnInfo, read_content_block_header, read_new_actor};
use ro_protocol::enums::{EChannelCloseReason, ENetRole};
use ro_protocol::packet::HISTORY_WINDOW;
use ro_protocol::rep::{FieldUpdates, ReplicatedClass};
use ro_protocol::udp::{self, NpcCRep};
use ro_util::{Clock, ManualClock, ZoneId};
use std::sync::Arc;
use tokio::sync::mpsc;
use ue_client::{AnyRefs, take};

// ------------------------------------------------------------------------------------------------
// Remote pawns
// ------------------------------------------------------------------------------------------------

#[tokio::test]
async fn appear_opens_the_remote_pawn_with_full_state() {
    let mut h = Harness::new(empty_setup(), &tuning(128, 0)).await;
    let opened_at_join = h.opens.len();
    let (b, ids) = h.subject(h.viewer_at() + Vec3::X * 1000.0);
    h.update();
    let opens = h.opens_of(ids.pawn);
    assert_eq!(opens.len(), 1, "the pawn opens once");
    assert_eq!(
        h.opens.len(),
        opened_at_join + 1,
        "only the pawn: never the remote PlayerState or controller (R-15)"
    );
    assert_eq!(h.session().remote_pawns(), [b]);

    let (actor, tape) = pawn_open(&h.client.delivered[opens[0]]);
    // A dynamic actor with its spawn information: the pawn archetype (the own pawn's), where it
    // stands, its facing.
    let own = pawn_open(&h.client.delivered[h.opens[2].1]).0;
    let spawn = actor.spawn.as_ref().unwrap();
    let own_spawn = own.spawn.as_ref().unwrap();
    assert_eq!(spawn.archetype, own_spawn.archetype);
    assert_eq!(spawn.level, own_spawn.level);
    let player = &h.instance.player(b).unwrap().player;
    let expected = ro_net_ue::replication::SpawnInfo::from_transform(
        spawn.archetype,
        spawn.level,
        [
            f64::from(player.unit.position.x),
            f64::from(player.unit.position.y),
            f64::from(player.unit.position.z),
        ],
        [0.0, 90.0, 0.0],
        [1.0; 3],
        [0.0; 3],
    );
    assert_eq!(*spawn, expected);

    // The full state for a connection that does not own it; never mana or MaxMana (owner_only,
    // G-P2-18), although the subject has both.
    assert_eq!(tape.received, remote_open_fields());
    assert!(player.unit.mana > 0 && player.unit.max_mana > 0);
    let v = &tape.values;
    assert_eq!(v.remote_role.value(), Some(&ENetRole::RoleSimulatedProxy));
    assert_eq!(v.role.value(), Some(&ENetRole::RoleAuthority));
    assert_eq!(v.owner.value(), Some(&object(ids.controller)));
    assert_eq!(v.controller.value(), Some(&object(ids.controller)));
    assert_eq!(v.instigator.value(), Some(&object(ids.pawn)));
    assert_eq!(v.player_state.value(), Some(&object(ids.state)));
    assert_eq!(v.b_proxy_is_character_movement_active.value(), Some(&true));
    assert_eq!(v.replicated_movement_mode.value(), Some(&1));
    assert_eq!(v.i_rep.value(), Some(&player.actor_id.irep()));
    assert_eq!(v.hp.value(), Some(&player.unit.health));
    assert_eq!(v.max_hp.value(), Some(&player.unit.max_health));
    assert_eq!(v.m_total_gear_score.value(), Some(&180));
}

#[tokio::test]
async fn disappear_closes_and_releases_the_channel() {
    let mut h = Harness::new(empty_setup(), &tuning(128, 0)).await;
    let near = h.viewer_at() + Vec3::X * 1000.0;
    let (b, b_ids) = h.subject(near);
    h.update();
    let channel = h.channel_of(b_ids.pawn);
    let opened = h.opens_of(b_ids.pawn)[0];

    // Out of range (beyond the 88 m exit radius, no relevant timeout): a Relevancy close.
    h.move_to(b, h.viewer_at() + Vec3::X * 9000.0);
    h.update();
    assert_eq!(
        h.closes_since(channel, opened),
        [Some(EChannelCloseReason::Relevancy)]
    );
    assert!(h.session().remote_pawns().is_empty());

    // The client acknowledged the close: the channel index is free again for the next open.
    let (_, c_ids) = h.subject(near);
    h.update();
    assert_eq!(
        h.channel_of(c_ids.pawn),
        channel,
        "the freed index is reused"
    );

    // A subject that leaves the instance: a Destroyed close in the tick of its leave.
    let (d, d_ids) = h.subject(near);
    h.update();
    let d_channel = h.channel_of(d_ids.pawn);
    let d_opened = h.opens_of(d_ids.pawn)[0];
    let character = h.instance.player(d).unwrap().player.character;
    let admission = h.instance.player(d).unwrap().admission;
    h.input(InstanceInput::PlayerLeave {
        character,
        admission,
        reason: LeaveReason::Logout,
    });
    h.ack();
    assert_eq!(
        h.closes_since(d_channel, d_opened),
        [Some(EChannelCloseReason::Destroyed)]
    );
    assert_eq!(h.session().remote_pawns().len(), 1, "only c is left");
}

#[tokio::test]
async fn reopen_after_close_sends_full_state_again() {
    let mut h = Harness::new(empty_setup(), &tuning(128, 0)).await;
    let near = h.viewer_at() + Vec3::X * 1000.0;
    let (b, ids) = h.subject(near);
    h.update();
    h.move_to(b, h.viewer_at() + Vec3::X * 9000.0);
    h.update();
    // Changed while closed.
    h.instance.player_mut(b).unwrap().unit.health -= 10;
    h.update();
    h.move_to(b, near);
    h.update();
    let opens = h.opens_of(ids.pawn);
    assert_eq!(opens.len(), 2, "closed and opened again");
    let (first, first_tape) = pawn_open(&h.client.delivered[opens[0]]);
    let (second, second_tape) = pawn_open(&h.client.delivered[opens[1]]);
    assert_eq!(first.actor, second.actor, "the same pawn");
    assert_eq!(
        second_tape.received,
        remote_open_fields(),
        "the full state again, not only the change"
    );
    let health = h.instance.player(b).unwrap().player.unit.health;
    assert_eq!(second_tape.values.hp.value(), Some(&health));
    assert_ne!(first_tape.values.hp.value(), Some(&health));
}

/// Review Focus 1: a subject walking back and forth across the enter radius (79 m and 87 m, inside
/// the 88 m exit radius) is opened once and never closed.
#[tokio::test]
async fn edge_walking_does_not_churn_channels() {
    let mut h = Harness::new(empty_setup(), &tuning(128, 0)).await;
    let at = h.viewer_at();
    let (b, ids) = h.subject(at + Vec3::X * 7900.0);
    for cycle in 0..100 {
        let x = if cycle % 2 == 0 { 8700.0 } else { 7900.0 };
        h.move_to(b, at + Vec3::X * x);
        h.update();
    }
    assert_eq!(h.opens_of(ids.pawn).len(), 1, "opened once");
    assert!(h.client.closed.is_empty(), "never closed");
    // Control: one step beyond the exit radius closes it.
    h.move_to(b, at + Vec3::X * 8900.0);
    h.update();
    assert_eq!(h.client.closed.len(), 1);
}

/// Review Focus 2: 200 players enter view at once. Opens are spread by the open budget (at most 4
/// a tick), the session never has more packets in flight than the packet notify window, even while
/// the client acknowledges nothing, and every datagram is at most 1024 bytes and does not end in a
/// zero byte (`Client::receive` asserts both on every datagram).
#[tokio::test]
async fn mass_appear_respects_window_and_datagram_size() {
    let mut h = Harness::new(empty_setup(), &tuning(200, 0)).await;
    let at = h.viewer_at();
    let mut subjects = Vec::new();
    for i in 0..200u16 {
        let angle = f32::from(i) * std::f32::consts::TAU / 200.0;
        let radius = 500.0 + f32::from(i % 50) * 90.0;
        subjects.push(
            h.subject(at + Vec3::new(angle.cos(), angle.sin(), 0.0) * radius)
                .1,
        );
    }
    let mut channels = 0;
    // No acknowledgement for 90 ticks: the queue waits for the window.
    for _ in 0..90 {
        h.tick();
        let now = h.session().remote_pawns().len();
        assert!(now - channels <= 4, "at most the open budget per tick");
        channels = now;
    }
    assert_eq!(channels, 200, "every subject has its channel");
    assert!(
        h.max_in_flight <= HISTORY_WINDOW as usize,
        "{}",
        h.max_in_flight
    );
    // Then the client acknowledges: everything arrives.
    for _ in 0..60 {
        h.ack();
    }
    for ids in &subjects {
        assert_eq!(h.opens_of(ids.pawn).len(), 1);
    }
    assert!(
        h.max_in_flight <= HISTORY_WINDOW as usize,
        "{}",
        h.max_in_flight
    );
    assert!(h.max_in_flight > 0);
    assert_eq!(h.client.flush_dropped, 0);
    assert!(
        h.client.export_errors.is_empty(),
        "{:?}",
        h.client.export_errors
    );
}

/// Spec 9.4: a remote pawn's changes reach the connection only while its channel is open, as a
/// property update of the changed fields, at the pawn's `NetUpdateFrequency` (5 Hz: one update
/// every 6 ticks at 30 Hz, G-P2-20); `mana` never (owner_only, G-P2-18).
#[tokio::test]
async fn remote_changes_replicate_only_while_open() {
    let mut h = Harness::new(empty_setup(), &tuning(128, 0)).await;
    let near = h.viewer_at() + Vec3::X * 1000.0;
    let (b, ids) = h.subject(near);
    h.update();
    let opened = h.opens_of(ids.pawn)[0];
    let channel = h.channel_of(ids.pawn);
    let every =
        usize::try_from(update_every_ticks(udp::MODULAR_PLAYER_CHARACTER_C.name, 30)).unwrap();
    assert_eq!(every, 6, "5 Hz at the 30 Hz tick");
    // A change every tick for 5 update periods.
    for _ in 0..5 * every {
        let unit = &mut h.instance.player_mut(b).unwrap().unit;
        unit.health -= 1;
        unit.mana -= 1;
        h.ack();
    }
    let updates = updates_on(&h, channel, opened);
    assert_eq!(updates.len(), 5, "one update per update period");
    for update in &updates {
        assert_eq!(
            update.received,
            fields(&["hp"]),
            "only the change, never mana"
        );
    }
    // One more change, then one period: any `every` ticks in a row hold exactly one due tick of the
    // pawn (its phase is its NetGUID's index, review M-1, G-Q-69), so exactly one more update
    // carries it together with any change of the loop after the loop's last due tick (G-Q-69:
    // exact, not "at most one").
    h.instance.player_mut(b).unwrap().unit.health -= 1;
    for _ in 0..every {
        h.ack();
    }
    let updates = updates_on(&h, channel, opened);
    assert_eq!(updates.len(), 6);
    let health = h.instance.player(b).unwrap().player.unit.health;
    assert_eq!(updates.last().unwrap().values.hp.value(), Some(&health));

    // Closed: no more bunches for it, whatever changes.
    h.move_to(b, h.viewer_at() + Vec3::X * 9000.0);
    h.update();
    let closed_at = h.client.delivered.len();
    for _ in 0..3 * every {
        h.instance.player_mut(b).unwrap().unit.health -= 1;
        h.ack();
    }
    assert!(
        h.client.delivered[closed_at..]
            .iter()
            .all(|d| d.channel != channel),
        "nothing on the closed channel"
    );
    assert_eq!(h.opens_of(ids.pawn).len(), 1);
}

/// A remote pawn's channel follows its pawn: a new NetGUID (a new UDP session of that player)
/// closes the old channel (Destroyed) and opens the new pawn; a pawn that no longer exists is
/// closed although its player is still shown, and opened again once it exists.
#[tokio::test]
async fn a_replaced_or_gone_pawn_is_closed() {
    let mut h = Harness::new(empty_setup(), &tuning(128, 0)).await;
    let (b, first) = h.subject(h.viewer_at() + Vec3::X * 1000.0);
    h.update();
    let channel = h.channel_of(first.pawn);
    let opened = h.opens_of(first.pawn)[0];
    let second = h.instance.assign_actor_ids(b).unwrap();
    assert_ne!(first.pawn, second.pawn);
    h.ack();
    h.ack();
    assert_eq!(
        h.closes_since(channel, opened),
        [Some(EChannelCloseReason::Destroyed)]
    );
    assert_eq!(h.opens_of(second.pawn).len(), 1);
    assert_eq!(h.session().remote_pawns(), [b]);

    // Gone (its UDP session ended) while still shown: closed; back: opened again.
    let second_channel = h.channel_of(second.pawn);
    let second_opened = h.opens_of(second.pawn)[0];
    h.instance.clear_actor_ids(b);
    h.ack();
    h.ack();
    assert_eq!(
        h.closes_since(second_channel, second_opened),
        [Some(EChannelCloseReason::Destroyed)]
    );
    assert!(h.session().remote_pawns().is_empty());
    assert!(
        h.instance
            .player(h.viewer)
            .unwrap()
            .visible()
            .contains(ro_game::unit::UnitRef::Player(b)),
        "still shown"
    );
    let third = h.instance.assign_actor_ids(b).unwrap();
    h.ack();
    h.ack();
    assert_eq!(h.opens_of(third.pawn).len(), 1);
    assert_eq!(h.session().remote_pawns(), [b]);
}

/// Review I-3: a channel the client closes is forgotten by the session with the connection's index.
/// The subject is not opened again while it stays in view; the index goes to the next open, which
/// never gets the old subject's updates or a close, and the session lives on.
#[tokio::test]
async fn a_channel_the_client_closes_is_forgotten() {
    let mut h = Harness::new(empty_setup(), &tuning(128, 0)).await;
    let near = h.viewer_at() + Vec3::X * 1000.0;
    let (b, b_ids) = h.subject(near);
    h.update();
    let channel = h.channel_of(b_ids.pawn);
    let close = h.client.close_actor(channel);
    h.send(&[close]);
    h.update();
    assert!(h.session().remote_pawns().is_empty(), "forgotten");
    assert_eq!(
        h.opens_of(b_ids.pawn).len(),
        1,
        "not opened again while in view"
    );

    // The next open takes the index; the old subject's changes never reach it.
    let (c, c_ids) = h.subject(near + Vec3::Y * 100.0);
    h.update();
    assert_eq!(
        h.channel_of(c_ids.pawn),
        channel,
        "the freed index is reused"
    );
    let reused_at = h.opens_of(c_ids.pawn)[0];
    for _ in 0..3 {
        h.instance.player_mut(b).unwrap().unit.health -= 1;
        h.update();
    }
    for d in &h.client.delivered[reused_at + 1..] {
        if d.channel == channel && !d.data.is_empty() {
            let update = remote::pawn_update(d);
            assert_eq!(
                update.values.hp.value(),
                None,
                "no update of the old subject"
            );
        }
    }
    assert!(
        h.closes_since(channel, reused_at).is_empty(),
        "no stale close"
    );
    assert_eq!(h.session().remote_pawns(), [c], "the session lives on");

    // Out of view and back: opened again.
    h.move_to(b, h.viewer_at() + Vec3::X * 9000.0);
    h.update();
    h.move_to(b, near);
    h.update();
    assert_eq!(h.opens_of(b_ids.pawn).len(), 2);
}

// ------------------------------------------------------------------------------------------------
// Level actors
// ------------------------------------------------------------------------------------------------

/// The name of a stably named actor (its export path); `None` for a dynamic one.
fn name_of(h: &Harness, guid: NetGuid) -> Option<String> {
    let path = h.instance.zone()?.netguids().lookup(guid)?.path.as_ref()?;
    path.name.to_text().ok()
}

/// The opens of the stably named actor `name`, as indices into `client.delivered`.
fn opens_named(h: &Harness, name: &str) -> Vec<usize> {
    h.opens
        .iter()
        .filter(|(_, i)| {
            name_of(h, new_actor(&h.client.delivered[*i]).actor).as_deref() == Some(name)
        })
        .map(|(_, i)| *i)
        .collect()
}

#[tokio::test]
async fn always_relevant_actors_open_at_join() {
    let h = Harness::new(level_setup(), &tuning(128, 0)).await;
    // The join: the player's three actors, the game state, the chat area (a configured join class,
    // 500 m away) and the WorldSettings (always relevant); no NPC.
    let names: Vec<Option<String>> = h
        .opens
        .iter()
        .map(|(_, i)| name_of(&h, new_actor(&h.client.delivered[*i]).actor))
        .collect();
    assert_eq!(h.opens.len(), 6, "{names:?}");
    assert_eq!(opens_named(&h, CHAT).len(), 1, "{names:?}");
    assert_eq!(opens_named(&h, WORLD_SETTINGS).len(), 1, "{names:?}");
    assert!(opens_named(&h, NEAR_NPC).is_empty() && opens_named(&h, FAR_NPC).is_empty());
}

#[tokio::test]
async fn level_npcs_open_by_distance_not_at_join() {
    // The placed form of client build 2026-12-04 (the spawned form: `with_spawned_npcs`).
    let mut h = Harness::with_placed_npcs(level_setup(), &tuning(128, 0)).await;
    assert!(opens_named(&h, NEAR_NPC).is_empty(), "not at the join");
    h.update();
    let near = opens_named(&h, NEAR_NPC);
    assert_eq!(near.len(), 1, "30 m away: opened by interest");
    assert!(
        opens_named(&h, FAR_NPC).is_empty(),
        "200 m away: not opened"
    );
    let near_channel = h.client.delivered[near[0]].channel;
    // A stably named actor: no spawn information.
    assert!(new_actor(&h.client.delivered[near[0]]).spawn.is_none());

    // The viewer walks to the far NPC: it opens; the near one, a net-startup actor, keeps its
    // channel (review I-2: never closed for relevancy) and its updates wait while out of view.
    let viewer = h.viewer;
    h.move_to(viewer, VIEWER + Vec3::X * 19_000.0);
    h.update();
    assert_eq!(opens_named(&h, FAR_NPC).len(), 1);
    assert!(
        h.closes_since(near_channel, near[0]).is_empty(),
        "not closed"
    );
    let away = h.client.delivered.len();
    assert!(h.instance.set_level_npc_health(NEAR_NPC, 77));
    for _ in 0..3 {
        h.update();
    }
    assert!(
        h.client.delivered[away..]
            .iter()
            .all(|d| d.channel != near_channel),
        "no update while out of view"
    );

    // Back in view: no reopen; the update carries what changed meanwhile.
    h.move_to(viewer, VIEWER);
    // The appear, then the NPC's next due tick (its own phase of the period). Exact, not a wait
    // (G-Q-69): one `update` is EVERY ticks and holds exactly one interest update, which shows the
    // NPC again; its next due tick lies at most `every` (6) ticks later, inside the second.
    h.update();
    h.update();
    assert_eq!(opens_named(&h, NEAR_NPC).len(), 1, "never opened again");
    let updates: Vec<FieldUpdates<NpcCRep>> = h.client.delivered[away..]
        .iter()
        .filter(|d| d.channel == near_channel && !d.open && !d.data.is_empty())
        .map(|d| {
            let mut r = d.data.reader();
            let header = read_content_block_header(&mut r, true, &mut AnyRefs).unwrap();
            NpcCRep::read_props(
                &mut take(&mut r, header.payload_bits).reader(),
                &mut AnyRefs,
            )
            .unwrap()
        })
        .collect();
    assert_eq!(updates.len(), 1, "the waiting change, once");
    assert_eq!(updates[0].values.hp.value(), Some(&77));
    assert!(h.closes_since(near_channel, near[0]).is_empty());
}

/// The opens with spawn information of the archetype `Default__NPC_C`, as indexes in
/// `client.delivered`.
fn spawned_npc_opens(h: &Harness) -> Vec<usize> {
    h.opens
        .iter()
        .map(|(_, i)| *i)
        .filter(|i| {
            new_actor(&h.client.delivered[*i])
                .spawn
                .is_some_and(|s| name_of(h, s.archetype).as_deref() == Some("Default__NPC_C"))
        })
        .collect()
}

/// Client build 2026-12-17 (K238 (3)): a level NPC is a spawned actor. It opens with its place,
/// closes with `Relevancy` out of view and opens again, in full, under the same NetGUID.
#[tokio::test]
async fn a_level_npc_of_the_new_build_is_spawned_and_closed_by_distance() {
    let mut h = Harness::with_spawned_npcs(seeded_level_setup(), &tuning(128, 0)).await;
    assert!(spawned_npc_opens(&h).is_empty(), "not at the join");
    h.update();
    let opens = spawned_npc_opens(&h);
    assert_eq!(opens.len(), 1, "the near one alone");
    assert!(opens_named(&h, NEAR_NPC).is_empty(), "not by its path");
    let first = &h.client.delivered[opens[0]];
    let (channel, actor) = (first.channel, new_actor(first));
    assert!(actor.actor.is_dynamic());
    let spawn = actor.spawn.unwrap();
    let near = VIEWER + Vec3::X * 3000.0;
    let expected = SpawnInfo::from_transform(
        spawn.archetype,
        spawn.level,
        near.to_array().map(f64::from),
        [0.0; 3],
        [1.0; 3],
        [0.0; 3],
    );
    assert_eq!(spawn, expected, "its place in the level, no turn, no scale");

    assert!(h.session().holds_channel(level_unit(&h, NEAR_NPC)));

    let viewer = h.viewer;
    h.move_to(viewer, VIEWER + Vec3::X * 19_000.0);
    h.update();
    assert_eq!(
        h.closes_since(channel, opens[0]),
        [Some(EChannelCloseReason::Relevancy)]
    );
    assert_eq!(spawned_npc_opens(&h).len(), 2, "the far one");
    assert!(!h.session().holds_channel(level_unit(&h, NEAR_NPC)));

    assert!(h.instance.set_level_npc_health(NEAR_NPC, 77));
    h.move_to(viewer, VIEWER);
    h.update();
    let again = spawned_npc_opens(&h);
    assert_eq!(again.len(), 3, "opened again");
    let last = &h.client.delivered[again[2]];
    assert_eq!(new_actor(last).actor, actor.actor, "the same NetGUID");
    let mut r = last.data.reader();
    read_new_actor(&mut r, true, &mut AnyRefs).unwrap();
    let header = read_content_block_header(&mut r, true, &mut AnyRefs).unwrap();
    let tape = NpcCRep::read_props(
        &mut take(&mut r, header.payload_bits).reader(),
        &mut AnyRefs,
    )
    .unwrap();
    assert_eq!(tape.values.hp.value(), Some(&77), "with its present state");
    assert_eq!(tape.values.max_hp.value(), Some(&100_000));
}

/// G-Q-69: a level NPC at the edge of its enter radius (the viewer walks between 79 m and 87 m
/// from it, inside the 88 m exit radius) is opened once and never closed; one step beyond the
/// exit radius closes it (`Relevancy`, relevant timeout 0).
#[tokio::test]
async fn edge_walking_does_not_churn_npc_channels() {
    let mut h = Harness::with_spawned_npcs(seeded_level_setup(), &tuning(128, 0)).await;
    // The near NPC stands 30 m from the viewer's start (`a_level_npc_of_the_new_build_...`).
    let npc = VIEWER + Vec3::X * 3000.0;
    let viewer = h.viewer;
    h.move_to(viewer, npc - Vec3::X * 7900.0);
    h.update();
    let opens = spawned_npc_opens(&h);
    assert_eq!(opens.len(), 1, "vacuum guard: the near NPC is open");
    let channel = h.client.delivered[opens[0]].channel;
    for cycle in 0..100 {
        let x = if cycle % 2 == 0 { 8700.0 } else { 7900.0 };
        h.move_to(viewer, npc - Vec3::X * x);
        h.update();
    }
    assert_eq!(spawned_npc_opens(&h).len(), 1, "opened once");
    assert!(h.closes_since(channel, opens[0]).is_empty(), "never closed");
    assert!(h.session().holds_channel(level_unit(&h, NEAR_NPC)));
    // Control: one step beyond the exit radius closes it.
    h.move_to(viewer, npc - Vec3::X * 8900.0);
    h.update();
    assert_eq!(
        h.closes_since(channel, opens[0]),
        [Some(EChannelCloseReason::Relevancy)]
    );
}

/// G-Q-69: a level NPC channel the client closes is forgotten: not opened again while the NPC
/// stays in view, no close sent for it, and opened again once it left the view and came back.
#[tokio::test]
async fn an_npc_channel_the_client_closes_is_forgotten() {
    let mut h = Harness::with_spawned_npcs(seeded_level_setup(), &tuning(128, 0)).await;
    h.update();
    let opens = spawned_npc_opens(&h);
    assert_eq!(opens.len(), 1, "vacuum guard: the near NPC is open");
    let first = &h.client.delivered[opens[0]];
    let (channel, actor) = (first.channel, new_actor(first).actor);
    let unit = level_unit(&h, NEAR_NPC);
    assert!(h.session().holds_channel(unit));
    let close = h.client.close_actor(channel);
    h.send(&[close]);
    h.update();
    assert!(!h.session().holds_channel(unit), "forgotten");
    assert_eq!(
        spawned_npc_opens(&h).len(),
        1,
        "not opened again while in view"
    );
    // Out of view (120 m; the far NPC stays out of view too) and back: opened again.
    let viewer = h.viewer;
    h.move_to(viewer, VIEWER - Vec3::X * 9000.0);
    h.update();
    assert!(
        h.closes_since(channel, opens[0]).is_empty(),
        "no close for a channel the client closed"
    );
    h.move_to(viewer, VIEWER);
    h.update();
    let again = spawned_npc_opens(&h);
    assert_eq!(again.len(), 2, "opened again");
    assert_eq!(new_actor(&h.client.delivered[again[1]]).actor, actor);
    assert!(h.session().holds_channel(unit));
}

/// The unit of the level actor `name`.
fn level_unit(h: &Harness, name: &str) -> UnitRef {
    let zone = h.instance.zone().unwrap();
    let mut placed = zone.placed_level_actors().map(|(index, _, _)| index);
    let index = placed.find(|i| zone.level_actor_name(*i) == Some(name));
    UnitRef::Level(index.unwrap())
}

/// A spawned NPC needs a place: the setup is refused, not the NPC left out.
#[tokio::test]
async fn a_spawned_level_npc_without_a_place_is_refused() {
    let mut h = Harness::new(empty_setup(), &tuning(128, 0)).await;
    let mut setup = level_setup();
    for placed in &mut setup.level_actors {
        if placed.actor.actor_name == FAR_NPC {
            placed.actor.placement = None;
        }
    }
    assert_eq!(
        h.instance.set_zone_with_npc_form(setup, true).unwrap_err(),
        ZoneSetupError::NpcWithoutPlace(FAR_NPC.to_owned())
    );
}

/// Every object reference of the connection's bunches is to an object the client can resolve: a
/// static one exported before or in the same bunch (the client learned its path), a dynamic one
/// opened on its channel or never replicated to this connection (the remote controller and
/// PlayerState, kept unmapped as with the official server). A closed channel takes no further
/// bunch (`Client::process` asserts it), and a reopen exports what the client lacks.
#[tokio::test]
async fn no_reference_to_unexported_guid() {
    // The placed form of client build 2026-12-04 (the spawned form: `with_spawned_npcs`).
    let mut h = Harness::with_placed_npcs(level_setup(), &tuning(128, 0)).await;
    let (b, ids) = h.subject(h.viewer_at() + Vec3::X * 1000.0);
    h.update();
    h.move_to(b, h.viewer_at() + Vec3::X * 9000.0);
    h.update();
    h.move_to(b, h.viewer_at() + Vec3::X * 1000.0);
    h.update();
    assert_eq!(h.opens_of(ids.pawn).len(), 2);
    assert!(
        h.client.export_errors.is_empty(),
        "{:?}",
        h.client.export_errors
    );
    let mut compared = 0;
    for (_, i) in &h.opens {
        let d = &h.client.delivered[*i];
        let known = &h.client.learned[..h.client.known_at[*i]];
        let actor = new_actor(d);
        let mut statics = Vec::new();
        match &actor.spawn {
            Some(spawn) => statics.extend([spawn.archetype, spawn.level]),
            None => statics.push(actor.actor),
        }
        for guid in statics {
            assert!(guid.is_static());
            assert!(
                known.contains(&guid.0),
                "NetGUID {} used before its export",
                guid.0
            );
            compared += 1;
        }
    }
    for open in h.opens_of(ids.pawn) {
        let (_, tape) = pawn_open(&h.client.delivered[open]);
        for reference in [tape.values.owner.value(), tape.values.player_state.value()] {
            let guid = NetGuid(reference.unwrap().net_guid);
            assert!(
                !guid.is_static(),
                "the remote controller and PlayerState are dynamic"
            );
            assert!(
                h.opens_of(guid).is_empty(),
                "and never opened to this connection"
            );
        }
    }
    assert!(compared >= 8, "{compared}");
}

// ------------------------------------------------------------------------------------------------
// Relevancy facts and the boot check
// ------------------------------------------------------------------------------------------------

/// Plan Task 19 addition (4): every replicated level class needs relevancy facts; the chat areas
/// are opened at the join by configuration until Task 8a reads their class defaults.
#[test]
fn interest_setup_comes_from_the_relevancy_facts() {
    let tuning = tuning(128, 5000);
    let setup = tuning
        .setup([
            udp::NPC_C.name,
            udp::CHAT_AREA_MARADON_C.name,
            udp::MERCHANT_PROXY_LITE_C.name,
        ])
        .unwrap();
    assert_eq!(setup.radii.player_pawn.enter_cm, 8000, "80 m (R-01)");
    let radii: Vec<(&str, u32)> = setup
        .radii
        .level_classes
        .iter()
        .map(|(c, r)| (c.as_str(), r.enter_cm))
        .collect();
    assert_eq!(
        radii,
        [("MerchantProxyLite_C", 15_000), ("NPC_C", 8000)],
        "a join class has no radius"
    );
    assert_eq!(setup.config, tuning.grid);
    assert_eq!(setup.relevant_timeout_ms, 5000);
    // Always relevant: no radius, opened at the join.
    assert!(
        tuning
            .setup([udp::WORLD_SETTINGS.name])
            .unwrap()
            .radii
            .level_classes
            .is_empty()
    );
    // Update rates: pawn and NPC 5 Hz, PlayerState 2 Hz, the merchant proxy every tick, the game
    // state at the observed 10 Hz, a class without a known rate every tick.
    for (class, every) in [
        (udp::MODULAR_PLAYER_CHARACTER_C.name, 6),
        (udp::NPC_C.name, 6),
        (udp::MMO_PLAYER_STATE_C.name, 15),
        (udp::MERCHANT_PROXY_LITE_C.name, 1),
        (udp::SOCIAL_GAME_STATE_C.name, 3),
        (udp::MMO_PLAYER_CONTROLLER_C.name, 1),
    ] {
        assert_eq!(update_every_ticks(class, 30), every, "{class}");
    }
}

#[tokio::test]
async fn a_replicated_level_class_without_relevancy_is_refused() {
    let mut without_chat = tuning(128, 5000);
    without_chat.join_classes.clear();
    assert_eq!(
        without_chat.setup([udp::NPC_C.name, udp::CHAT_AREA_MARADON_C.name]),
        Err(RelevancyError::NoRelevancy(
            udp::CHAT_AREA_MARADON_C.name.to_owned()
        ))
    );
    let mut measured = tuning(128, 5000);
    measured.join_classes.push(udp::NPC_C.name.to_owned());
    assert_eq!(
        measured.setup([udp::NPC_C.name]),
        Err(RelevancyError::JoinClassMeasured(
            udp::NPC_C.name.to_owned()
        ))
    );
    // The boot path: the instance is not spawned.
    let (closed, _) = mpsc::channel(1);
    let clock: Arc<dyn Clock> = Arc::new(ManualClock::new(START_MS));
    let mut deps = zone_join::instance_deps(clock, FIRST_ACTOR_ID);
    deps.world = ro_game::instance::WorldNotifier::new(closed);
    let refused = ro_game::instance::spawn_zone_instance(
        ro_game::instance::InstanceId(7),
        ro_game::instance::InstanceDef {
            name: "Dorion 1".to_owned(),
            zone: ZoneId(common::DORION),
            channel: 1,
        },
        deps,
        level_setup(),
        Some(&without_chat),
        None,
        None,
        None,
        ro_game::instance::InstanceLinks::default(),
        None,
        None,
    );
    assert!(
        matches!(
            refused,
            Err(ZoneSetupError::Relevancy(RelevancyError::NoRelevancy(_)))
        ),
        "{refused:?}"
    );
}

// ------------------------------------------------------------------------------------------------
// Observers (Phase 2 Task 18: the in-range recipients of a Say line)
// ------------------------------------------------------------------------------------------------

fn observers(
    h: &mut Harness,
    character: ro_util::CharacterId,
) -> Option<Vec<ro_util::CharacterId>> {
    let (reply, mut answer) = tokio::sync::oneshot::channel();
    h.input(InstanceInput::ObserversOf(Box::new(ObserversOf {
        character,
        reply,
    })));
    answer.try_recv().unwrap()
}

#[tokio::test]
async fn observers_of_names_the_characters_that_see_a_player() {
    let mut h = Harness::new(empty_setup(), &tuning(128, 0)).await;
    let (near, _) = h.subject(h.viewer_at() + Vec3::X * 1000.0);
    let (far, _) = h.subject(h.viewer_at() + Vec3::X * 1_000_000.0);
    h.update();
    let near_character = h.instance.player(near).unwrap().player.character;
    let far_character = h.instance.player(far).unwrap().player.character;
    // The viewer sees the near player, nobody sees the far one, and the viewer is seen by the
    // near test player only if that one has a view (test players have none).
    assert_eq!(observers(&mut h, near_character), Some(vec![h.character]));
    assert_eq!(observers(&mut h, far_character), Some(Vec::new()));
    // A character that is not in the instance has no answer.
    assert_eq!(observers(&mut h, ro_util::CharacterId(987_654)), None);
}
