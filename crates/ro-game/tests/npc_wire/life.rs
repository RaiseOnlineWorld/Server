//! Death, the corpse's end, the respawn and HP on the open channel.

use super::*;

#[tokio::test]
async fn dead_npc_channel_follows_the_recorded_form() {
    // The official session's monster channels: hp 0 at the death, bHidden true at the corpse's end,
    // the channel open throughout (no Destroyed close: 139 of 139 closes are Relevancy).
    let mut w = Wire::new(1, 0).await;
    let (key, npc) = w.only();
    let channel = w.h.channel_of(npc.net.net_guid);
    let opened = w.h.opens_of(npc.net.net_guid)[0];
    w.kill(key);
    w.update();
    let at_death: Vec<_> = w.updates(channel, opened);
    assert_eq!(at_death.len(), 1, "one update after the death");
    assert_eq!(names(&at_death[0].received), ["hp"]);
    assert_eq!(at_death[0].values.hp.value(), Some(&0));
    assert!(matches!(w.npc(key).life, NpcLife::Corpse { .. }));
    // The corpse time ends: the actor is hidden, its channel stays.
    w.h.clock.advance(Duration::from_secs(u64::from(CORPSE_S)));
    w.update();
    assert!(matches!(w.npc(key).life, NpcLife::AwaitingRespawn { .. }));
    let after = w.updates(channel, opened);
    assert_eq!(after.len(), 2);
    assert_eq!(names(&after[1].received), ["bHidden"]);
    assert_eq!(after[1].values.b_hidden.value(), Some(&true));
    assert!(w.h.closes_since(channel, opened).is_empty(), "never closed");
    assert_eq!(w.h.opens_of(npc.net.net_guid).len(), 1);
}

#[tokio::test]
async fn respawn_follows_the_registered_form() {
    // The respawn reuses the actor and its NetGUID: no close, no reopen; one update with bHidden
    // false and the full HP, and the NPC's settled movement state at its new placement.
    let mut w = Wire::new(1, 0).await;
    let (key, npc) = w.only();
    let channel = w.h.channel_of(npc.net.net_guid);
    let opened = w.h.opens_of(npc.net.net_guid)[0];
    w.kill(key);
    w.update();
    w.h.clock.advance(Duration::from_secs(u64::from(CORPSE_S)));
    w.update();
    let _ = tcp(&mut w).await;
    let before = w.updates(channel, opened).len();
    w.h.clock.advance(Duration::from_secs(u64::from(RESPAWN_S)));
    w.update();
    let revived = w.npc(key);
    assert!(revived.is_alive());
    assert_eq!(revived.net.net_guid, npc.net.net_guid, "the same actor");
    let updates = w.updates(channel, opened);
    assert_eq!(updates.len(), before + 1);
    let last = updates.last().unwrap();
    assert_eq!(names(&last.received), ["bHidden", "hp"]);
    assert_eq!(last.values.b_hidden.value(), Some(&false));
    assert_eq!(last.values.hp.value(), Some(&MAX_HEALTH));
    assert!(w.h.closes_since(channel, opened).is_empty());
    assert_eq!(w.h.opens_of(npc.net.net_guid).len(), 1);
    let moved = states(&tcp(&mut w).await);
    assert_eq!(moved.len(), 1, "one settled state at the new placement");
    let state = &moved[0].smooth_sync_state;
    assert_eq!(moved[0].actor_id, revived.actor_id.get());
    assert_eq!(state.sync_flags, 235, "every part and both rest flags");
    assert_eq!(state.position_x, Some(revived.unit.position.x));
    assert_eq!(state.position_y, Some(revived.unit.position.y));
}

#[tokio::test]
async fn a_removed_npc_closes_its_channel_with_relevancy() {
    // A body that never respawns (`is_map_npc` false) is removed after its corpse time: it
    // disappears for its observers in that tick and its channel closes with `Relevancy`, the only
    // reason captured on the class (guessed for a removed body, `docs/phase-3/guessed-values.md`).
    let mut w = Wire::spawning_from(
        content_with(SpawnPointDef {
            is_map_npc: false,
            ..slot(1)
        }),
        0,
    )
    .await;
    w.update();
    let (key, npc) = w.only();
    let channel = w.h.channel_of(npc.net.net_guid);
    let opened = w.h.opens_of(npc.net.net_guid)[0];
    w.kill(key);
    w.update();
    assert!(
        w.h.closes_since(channel, opened).is_empty(),
        "not at the death"
    );
    w.h.clock.advance(Duration::from_secs(u64::from(CORPSE_S)));
    w.update();
    assert!(w.h.instance.npc(key).is_none(), "removed");
    assert_eq!(
        w.h.closes_since(channel, opened),
        [Some(EChannelCloseReason::Relevancy)]
    );
    assert!(!w.h.session().holds_channel(UnitRef::Npc(key)));
}

#[tokio::test]
async fn hp_change_reaches_the_observer_as_a_property_update() {
    // The carrier of a monster's HP to its observers between hits is the UDP `hp` property (the
    // official session 2026-12-12: an update after every hit and every regeneration tick).
    let mut w = Wire::new(1, 0).await;
    let (key, npc) = w.only();
    let channel = w.h.channel_of(npc.net.net_guid);
    let opened = w.h.opens_of(npc.net.net_guid)[0];
    w.h.instance.npc_mut(key).unwrap().unit.health = 1234;
    w.update();
    let updates = w.updates(channel, opened);
    assert_eq!(updates.len(), 1, "one update in one update period");
    assert_eq!(names(&updates[0].received), ["hp"]);
    assert_eq!(updates[0].values.hp.value(), Some(&1234));
    // Nothing more while nothing changes.
    w.update();
    assert_eq!(w.updates(channel, opened).len(), 1);
}

#[tokio::test]
async fn npc_moved_away_killed_and_respawned_in_view_reopens() {
    // The respawn places the body at its slot: it must be refiled there, or a body that died
    // outside every view never appears again near its slot.
    let mut w = Wire::new(1, 0).await;
    let (key, npc) = w.only();
    let guid = npc.net.net_guid;
    let opened = w.h.opens_of(guid)[0];
    let channel = w.h.channel_of(guid);
    w.place(key, FAR, 0.0, None);
    w.update();
    assert_eq!(
        w.h.closes_since(channel, opened),
        [Some(EChannelCloseReason::Relevancy)]
    );
    w.kill(key);
    w.update();
    w.h.clock.advance(Duration::from_secs(u64::from(CORPSE_S)));
    w.update();
    w.h.clock.advance(Duration::from_secs(u64::from(RESPAWN_S)));
    w.update();
    let revived = w.npc(key);
    assert!(revived.is_alive());
    assert!(
        w.filed_near(key, revived.unit.position, 100),
        "refiled at its slot"
    );
    assert_eq!(
        w.h.opens_of(guid).len(),
        2,
        "back in view at its slot: opened again"
    );
}

#[tokio::test]
async fn a_removed_npc_leaves_the_observer_index_and_the_grid_in_its_tick() {
    // A body that never respawns is removed after its corpse time: in that very tick it is gone
    // from the observer index and from the interest grid (no stale subject until the next update).
    let mut w = Wire::new_from(
        content_with(SpawnPointDef {
            is_map_npc: false,
            ..slot(1)
        }),
        0,
    )
    .await;
    let (key, npc) = w.only();
    assert_eq!(w.observers(key), [w.h.viewer]);
    assert!(w.filed_near(key, npc.unit.position, 100));
    w.kill(key);
    w.update();
    // The one tick of the corpse's end: the body is removed.
    w.h.clock.advance(Duration::from_secs(u64::from(CORPSE_S)));
    w.h.ack();
    assert!(w.h.instance.npc(key).is_none(), "removed");
    assert!(w.observers(key).is_empty(), "nobody observes it any more");
    assert!(
        !w.filed_near(key, npc.unit.position, 10_000),
        "not in the grid"
    );
}
