//! The dynamic actor channel of a spawned NPC: open, close, reopen, budget, the kind interface.

use super::*;

#[tokio::test]
async fn npc_inside_its_radius_opens_with_spawn_information() {
    let w = Wire::new(1, 0).await;
    let (_, npc) = w.only();
    let opens = w.h.opens_of(npc.net.net_guid);
    assert_eq!(opens.len(), 1, "the monster opens once");
    let (actor, tape, subs) = npc_open(&w.h.client.delivered[opens[0]]);
    assert_eq!(actor.actor, npc.net.net_guid);
    // A dynamic actor with its spawn information: the archetype of its class, the level, where it
    // stands and its facing; no velocity (it stands), never a scale.
    let spawn = actor.spawn.expect("spawn information");
    assert_eq!(
        name_of(&w.h, spawn.archetype).as_deref(),
        Some("Default__BP_NPC_Base_C")
    );
    let expected = SpawnInfo::from_transform(
        spawn.archetype,
        spawn.level,
        at(npc.unit.position),
        [0.0, f64::from(npc.unit.yaw_deg), 0.0],
        [1.0; 3],
        [0.0; 3],
    );
    assert_eq!(spawn, expected);
    // The fields of every captured open, written from the NPC.
    assert_eq!(names(&tape.received), OPEN_FIELDS);
    let v = &tape.values;
    assert_eq!(v.b_hidden.value(), Some(&false));
    assert_eq!(v.remote_role.value(), Some(&ENetRole::RoleSimulatedProxy));
    assert_eq!(v.role.value(), Some(&ENetRole::RoleAuthority));
    assert_eq!(
        v.owner.value().map(|o| o.net_guid),
        Some(npc.net.controller.0)
    );
    assert_eq!(
        v.controller.value().map(|o| o.net_guid),
        Some(npc.net.controller.0)
    );
    assert_eq!(
        v.instigator.value().map(|o| o.net_guid),
        Some(npc.net.net_guid.0)
    );
    assert_eq!(v.b_proxy_is_character_movement_active.value(), Some(&true));
    assert_eq!(
        v.replicated_movement_mode.value(),
        Some(&u8::from(EMovementMode::MoveWalking))
    );
    assert_eq!(v.i_rep.value(), Some(&npc.actor_id.irep()));
    assert_eq!(v.hp.value(), Some(&MAX_HEALTH));
    assert_eq!(v.max_hp.value(), Some(&MAX_HEALTH));
    assert_eq!(v.spawn_s_sid.value(), Some(&MONSTER.0));
    // Its BehaviorComponent: an empty block of the stably named sub-object, as every captured open.
    assert_eq!(subs, [(ContentObject::StablyNamed(npc.net.behavior), 0)]);
    // NetGUIDs: the actor, its controller, its component, in that order (the captured opens).
    assert!(npc.net.net_guid.is_dynamic());
    assert_eq!(npc.net.controller.0, npc.net.net_guid.0 + 2);
    assert_eq!(npc.net.behavior.0, npc.net.net_guid.0 + 4);
    // Its actor id is of the spawned NPCs' range (K148).
    assert!(SPAWNED_IDS.ids().contains(&npc.actor_id.get()));
}

#[tokio::test]
async fn npc_leaving_closes_with_relevancy_after_the_timeout() {
    let mut w = Wire::new(1, 1000).await;
    let (key, npc) = w.only();
    let channel = w.h.channel_of(npc.net.net_guid);
    let opened = w.h.opens_of(npc.net.net_guid)[0];
    // Beyond the 88 m exit radius: still open until the relevant timeout passed.
    w.place(key, VIEWER + Vec3::X * 20_000.0, 0.0, None);
    w.update();
    w.later(500);
    w.update();
    assert!(
        w.h.closes_since(channel, opened).is_empty(),
        "not before the timeout"
    );
    w.later(600);
    w.update();
    assert_eq!(
        w.h.closes_since(channel, opened),
        [Some(EChannelCloseReason::Relevancy)],
        "a plain close bunch with Relevancy (139 of 139 captured)"
    );
}

#[tokio::test]
async fn npc_returning_reopens_under_the_same_net_guid() {
    let mut w = Wire::new(1, 0).await;
    let (key, npc) = w.only();
    let home = npc.unit.position;
    let first = w.h.opens_of(npc.net.net_guid);
    assert_eq!(first.len(), 1);
    w.place(key, VIEWER + Vec3::X * 20_000.0, 0.0, None);
    w.update();
    w.place(key, home, 0.0, None);
    w.update();
    let opens = w.h.opens_of(npc.net.net_guid);
    assert_eq!(opens.len(), 2, "opened again");
    // The same NetGUID with the spawn information again and the full state again.
    let (actor, tape, _) = npc_open(&w.h.client.delivered[opens[1]]);
    assert_eq!(actor.actor, npc.net.net_guid);
    assert!(actor.spawn.is_some());
    assert_eq!(names(&tape.received), OPEN_FIELDS);
}

#[tokio::test]
async fn npc_walking_along_the_edge_does_not_flap() {
    // Review Focus 4 (G-Q-69): an NPC moving in and out across its enter radius, inside the exit
    // band, opens once and is never closed.
    let mut w = Wire::new(1, 0).await;
    let (key, npc) = w.only();
    let viewer = w.h.viewer_at();
    let opened = w.h.opens_of(npc.net.net_guid)[0];
    let channel = w.h.channel_of(npc.net.net_guid);
    for step in 0..6 {
        // 79 m and 85 m: inside the 80 m enter radius, then inside the 88 m exit band.
        let distance = if step % 2 == 0 { 7900.0 } else { 8500.0 };
        w.place(key, viewer + Vec3::Y * distance, 0.0, None);
        w.update();
    }
    assert_eq!(w.h.opens_of(npc.net.net_guid).len(), 1, "opened once");
    assert!(w.h.closes_since(channel, opened).is_empty(), "never closed");
}

#[tokio::test]
async fn npc_client_close_is_handled() {
    // G-Q-69: a channel the client closes is forgotten; the NPC is not opened again before it
    // disappears and appears anew.
    let mut w = Wire::new(1, 0).await;
    let (key, npc) = w.only();
    let channel = w.h.channel_of(npc.net.net_guid);
    let close = w.h.client.close_actor(channel);
    w.h.send(&[close]);
    w.update();
    assert!(!w.h.session().holds_channel(UnitRef::Npc(key)));
    assert_eq!(
        w.h.opens_of(npc.net.net_guid).len(),
        1,
        "not reopened while in view"
    );
    // Out of view and back: opened again.
    let home = npc.unit.position;
    w.place(key, VIEWER + Vec3::X * 20_000.0, 0.0, None);
    w.update();
    w.place(key, home, 0.0, None);
    w.update();
    assert_eq!(w.h.opens_of(npc.net.net_guid).len(), 2);
    assert!(w.h.session().holds_channel(UnitRef::Npc(key)));
}

#[tokio::test]
async fn npc_opens_respect_the_open_budget() {
    // Ten monsters enter the view in one interest update: at most the open budget (4) of them
    // opens per tick, the rest on the next ticks, nearest first.
    let mut w = Wire::spawning(10, 0).await;
    let mut per_tick = Vec::new();
    for _ in 0..12 {
        let before = w.h.opens.len();
        w.h.ack();
        let guids: Vec<NetGuid> = w.npcs().iter().map(|(_, n)| n.net.net_guid).collect();
        let opened = w.h.opens[before..]
            .iter()
            .filter(|(_, i)| guids.contains(&new_actor(&w.h.client.delivered[*i]).actor))
            .count();
        per_tick.push(opened);
    }
    assert_eq!(w.npcs().len(), 10);
    assert_eq!(
        per_tick.iter().sum::<usize>(),
        10,
        "every monster opens once: {per_tick:?}"
    );
    assert!(per_tick.iter().all(|n| *n <= 4), "{per_tick:?}");
    assert_eq!(
        per_tick.iter().filter(|n| **n > 0).count(),
        3,
        "{per_tick:?}"
    );
}

#[test]
fn every_dynamic_kind_answers_the_dynamic_actor_path() {
    // Pre-flight M5: every kind of dynamic actor answers the questions of the one path (its class
    // with relevancy facts and an archetype in the catalog, an interest radius, its update rate and
    // its close reasons), and the interest setup gives each kind's class its radius whatever the
    // level places. Task 30 added `DropBox_C` as the second variant of `DynamicKind`.
    assert!(!DynamicKind::ALL.is_empty());
    let setup = tuning(128, 0).setup(std::iter::empty()).unwrap();
    for kind in DynamicKind::ALL {
        let class = kind.class();
        assert!(
            ro_net_ue::rpc::class_info(class.name).is_some(),
            "{}",
            class.name
        );
        let relevancy = class_relevancy(class.name).expect("relevancy facts");
        assert!(!relevancy.always_relevant && !relevancy.only_relevant_to_owner);
        let radius = relevancy.enter_radius().expect("a radius");
        assert_eq!(setup.radii.dynamic_classes.get(class.name), Some(&radius));
        assert!(!kind.log_name().is_empty());
        assert_eq!(
            kind.close_reason(ro_game::instance::DisappearReason::OutOfRange),
            EChannelCloseReason::Relevancy
        );
        // A spawned NPC is never destroyed (5 Hz); a loot box closes Destroyed when its life ends
        // (Task 30; 100 Hz, the AActor default, every tick at 30 Hz).
        let (every, removed) = match kind {
            DynamicKind::Npc => (6, EChannelCloseReason::Relevancy),
            // The class of a hired merchant is a child of the NPC's; it goes for good all the same.
            DynamicKind::Hired => (6, EChannelCloseReason::Destroyed),
            DynamicKind::LootBox | DynamicKind::Orders => (1, EChannelCloseReason::Destroyed),
            // A pet called back (Phase 4 Task 13): the update rate of its super class.
            DynamicKind::Pet => (6, EChannelCloseReason::Destroyed),
        };
        assert_eq!(update_every_ticks(class.name, 30), every, "{}", class.name);
        assert_eq!(
            kind.close_reason(ro_game::instance::DisappearReason::Removed),
            removed
        );
    }
    assert_eq!(DynamicKind::ALL.len(), 5);
    // The unit reference of a spawned NPC is of the NPC kind; players and level actors are none.
    assert_eq!(
        DynamicKind::of(UnitRef::Npc(NpcKey::default())),
        Some(DynamicKind::Npc)
    );
    assert_eq!(DynamicKind::Npc.class().name, "BP_NPC_Base_C");
}

#[tokio::test]
async fn npc_outside_the_candidate_cells_opens_when_it_walks_into_view() {
    // The monster spawns 300 m away, outside the grid cells interest management takes the
    // viewer's candidates from: its move must refile it, or it is never a candidate.
    let mut w = Wire::new_from(content_with(slot_at(1, FAR)), 0).await;
    let (key, npc) = w.only();
    assert!(w.h.opens_of(npc.net.net_guid).is_empty(), "not in view");
    let near = w.h.viewer_at() + Vec3::X * 1000.0;
    w.place(key, near, 0.0, None);
    assert!(w.filed_near(key, near, 100), "refiled where it stands");
    w.update();
    let opens = w.h.opens_of(npc.net.net_guid);
    assert_eq!(opens.len(), 1, "opened once it walked into view");
    // Back out of the cells: closed for relevancy.
    let channel = w.h.channel_of(npc.net.net_guid);
    w.place(key, FAR, 0.0, None);
    assert!(!w.filed_near(key, near, 9000));
    w.update();
    assert_eq!(
        w.h.closes_since(channel, opens[0]),
        [Some(EChannelCloseReason::Relevancy)]
    );
}
