//! BATCH21-L (K415 (10), RE e29279901 and 4e1741f58): a Death Valley portal is the actor of the gate class its spawn
//! point names (`PortalTimeSpawner_C.PortalClass`, `content.spawn_point.parameters.portal_class`): the Void Portal
//! 65016 is a `BP_PortalGate_Void_C`, a replicated NPC that is both the target and the portal the player sees. A plain
//! `BP_NPC_Base_C` with the portal's monster row was targetable and invisible. The gate writes a spawned NPC's state
//! (`BP_NPC_Base_C`'s fields; `MeteorLocation` is not coded).

use ro_game::interest::InterestRadius;
use ro_game::npc::replicated::BodyClass;

use super::*;

const PORTAL: &str = "PortalTimeSpawner_C_2";
const VOID_GATE: &str = "BP_PortalGate_Void_C";

/// A portal point named [`PORTAL`] (one body of the portal's entry), `offset` cm from the viewer's start.
fn portal_point(offset: f32) -> SpawnPointDef {
    SpawnPointDef {
        id: portal_id(),
        class: SpawnerClass::Portal,
        ..slot_at(1, VIEWER + Vec3::X * offset)
    }
}

fn portal_id() -> SpawnPointId {
    SpawnPointId {
        level_path: common::DORION_LEVEL.to_owned(),
        slot_object_name: PORTAL.to_owned(),
    }
}

/// The portal point naming `class`, and a plain field slot of one monster beside it.
fn level(class: &str) -> ContentBuilder {
    content_with(portal_point(1000.0))
        .spawn_point(slot_at(1, VIEWER + Vec3::Y * 1000.0))
        .actor_class(portal_id(), class)
}

/// The body spawned at the point named `name`.
fn body(w: &Wire, name: &str) -> Npc {
    w.npcs()
        .into_iter()
        .find(|(_, npc)| npc.spawn.point.slot_object_name == name)
        .map(|(_, npc)| npc)
        .expect("a body at the point")
}

/// The archetype export of the open of `npc`: its name, its package's name and its network checksum.
fn archetype_of(w: &Wire, npc: &Npc) -> (String, String, u32) {
    let opens = w.h.opens_of(npc.net.net_guid);
    assert_eq!(opens.len(), 1, "one open");
    let (actor, _, _) = npc_open(&w.h.client.delivered[opens[0]]);
    let spawn = actor.spawn.expect("spawn information: a dynamic actor");
    let zone = w.h.instance.zone().expect("a world");
    let path = zone
        .netguids()
        .lookup(spawn.archetype)
        .and_then(|object| object.path.clone())
        .expect("the archetype is exported by path");
    (
        name_of(&w.h, spawn.archetype).expect("its name"),
        name_of(&w.h, path.outer).expect("its package"),
        path.network_checksum,
    )
}

/// The Void Portal's point names `BP_PortalGate_Void_C`: its body opens with that class's archetype, under its own
/// package, with the gate's checksum, and carries a spawned NPC's state (its NPC id, its HP). Vacuum guard: the plain
/// monster beside it opens as `BP_NPC_Base_C`.
#[tokio::test]
async fn a_portal_opens_as_the_gate_class_its_point_names() {
    let w = Wire::new_from(level(VOID_GATE), 0).await;
    let portal = body(&w, PORTAL);
    assert_eq!(portal.net.class.actor, &udp::BP_PORTAL_GATE_VOID_C);
    assert!(portal.net.net_guid.is_dynamic(), "a spawned actor");
    let (name, package, checksum) = archetype_of(&w, &portal);
    assert_eq!(name, "Default__BP_PortalGate_Void_C");
    assert_eq!(
        package,
        "/Game/MMO/MMOObje/Portal/VoidPortal/BP_PortalGate_Void"
    );
    assert_eq!(Some(checksum), udp::BP_PORTAL_GATE_VOID_C.checksum);
    // Its state is a spawned NPC's, BP_NPC_Base_C's fields.
    let opens = w.h.opens_of(portal.net.net_guid);
    let (_, tape, subs) = npc_open(&w.h.client.delivered[opens[0]]);
    assert_eq!(names(&tape.received), OPEN_FIELDS);
    assert_eq!(tape.values.spawn_s_sid.value(), Some(&MONSTER.0));
    assert_eq!(tape.values.hp.value(), Some(&MAX_HEALTH));
    assert_eq!(subs, [(ContentObject::StablyNamed(portal.net.behavior), 0)]);
    // Vacuum guard: the plain monster.
    let monster = body(&w, "Pack");
    assert_eq!(monster.net.class, BodyClass::SPAWNED_NPC);
    let (name, _, checksum) = archetype_of(&w, &monster);
    assert_eq!(name, "Default__BP_NPC_Base_C");
    assert_eq!(Some(checksum), udp::BP_NPC_BASE_C.checksum);
    assert_ne!(
        udp::BP_NPC_BASE_C.checksum,
        udp::BP_PORTAL_GATE_VOID_C.checksum
    );
}

/// A point that names a portal class whose net layout the catalog does not hold (the Ice portal of another level) keeps
/// `BP_NPC_Base_C`: the body stays targetable. Vacuum guard: the same point naming the Void gate opens as the gate.
#[tokio::test]
async fn a_portal_class_without_a_net_layout_keeps_bp_npc_base_c() {
    for (class, archetype) in [
        ("BP_PortalGate_Ice_C", "Default__BP_NPC_Base_C"),
        (VOID_GATE, "Default__BP_PortalGate_Void_C"),
    ] {
        let w = Wire::new_from(level(class), 0).await;
        let portal = body(&w, PORTAL);
        assert_eq!(archetype_of(&w, &portal).0, archetype, "{class}");
    }
}

/// A portal gate is seen from its class's cull distance (the class default object of `BP_PortalGate_C`, 120 m), farther
/// than a monster's: the interest setup gives each gate class its radius.
#[test]
fn a_portal_gate_has_its_class_interest_radius() {
    let setup = tuning(128, 0).setup(std::iter::empty()).unwrap();
    let gate_sq =
        u64::try_from(facts::UDP_RELEVANCY_BP_PORTAL_GATE_C_NET_CULL_DISTANCE_SQ).unwrap();
    let gate = InterestRadius {
        enter_cm: u32::try_from(gate_sq.isqrt()).unwrap(),
    };
    let gates = ro_game::npc::replicated::NAMED_BODY_CLASSES
        .into_iter()
        .filter(|class| class.portal_gate);
    for class in gates {
        assert_eq!(
            setup.radii.dynamic_classes.get(class.actor.name),
            Some(&gate),
            "{}",
            class.actor.name
        );
    }
    let monster = setup
        .radii
        .dynamic_classes
        .get(udp::BP_NPC_BASE_C.name)
        .copied();
    assert!(
        monster.is_some_and(|m| m.enter_cm < gate.enter_cm),
        "{monster:?}"
    );
}

/// The names of the RPCs of `BP_PortalGate_C` on `channel`, in the bunches after the open (calls on the actor, no
/// property block).
fn gate_calls(w: &Wire, channel: u32) -> Vec<&'static str> {
    let class = ro_game::npc::replicated::PORTAL_GATE_OWN_RPC_CLASS;
    let mut out = Vec::new();
    for d in
        w.h.client
            .delivered
            .iter()
            .filter(|d| d.channel == channel && !d.open)
    {
        let mut r = d.data.reader();
        while r.remaining() > 0 {
            let Ok(header) = read_content_block_header(&mut r, true, &mut AnyRefs) else {
                break;
            };
            let payload = take(&mut r, header.payload_bits);
            if header.object != ContentObject::Actor || header.has_rep_layout {
                continue;
            }
            let mut p = payload.reader();
            while p.remaining() > 0 {
                let Ok(field) = ro_net_ue::rpc::read_field_header(&mut p, class) else {
                    break;
                };
                let _ = take(&mut p, field.payload_bits);
                if let Some(info) = ro_net_ue::rpc::rpc_info(class.name, field.index) {
                    out.push(info.name);
                }
            }
        }
    }
    out
}

// covers: rpc:BP_PortalGate_C.SpawnInit
/// RE c3ed68fb5: a gate's FX come up only through its `SpawnInit` multicast, so the server calls it once on the gate's
/// channel right after the open (reliable, no parameter). Vacuum guard: the plain monster's channel carries none.
#[tokio::test]
async fn a_portal_gate_gets_its_spawn_init_after_the_open() {
    let mut w = Wire::new_from(level(VOID_GATE), 0).await;
    let portal = body(&w, PORTAL);
    let channel = w.h.channel_of(portal.net.net_guid);
    w.update();
    assert_eq!(gate_calls(&w, channel), ["SpawnInit"]);
    let spawn_init =
        w.h.client
            .delivered
            .iter()
            .find(|d| d.channel == channel && !d.open && !d.data.is_empty())
            .expect("a bunch after the open");
    assert!(spawn_init.reliable);
    let monster = body(&w, "Pack");
    let monster_channel = w.h.channel_of(monster.net.net_guid);
    assert_eq!(gate_calls(&w, monster_channel), Vec::<&str>::new());
}

/// Our gate keeps its actor through its death, so when it comes back its channel gets `SpawnInit` again (guessed: the
/// official spawner spawns a new gate). Vacuum guard: one call before the death, none while it is dead.
#[tokio::test]
async fn a_portal_gate_gets_its_spawn_init_again_when_it_comes_back() {
    let mut w = Wire::new_from(level(VOID_GATE), 0).await;
    let (key, portal) = w
        .npcs()
        .into_iter()
        .find(|(_, npc)| npc.spawn.point.slot_object_name == PORTAL)
        .expect("the gate");
    let channel = w.h.channel_of(portal.net.net_guid);
    w.update();
    assert_eq!(gate_calls(&w, channel), ["SpawnInit"], "vacuum guard");
    w.kill(key);
    w.update();
    w.h.clock.advance(Duration::from_secs(u64::from(CORPSE_S)));
    w.update();
    assert_eq!(
        gate_calls(&w, channel),
        ["SpawnInit"],
        "none while it is dead"
    );
    w.h.clock.advance(Duration::from_secs(u64::from(RESPAWN_S)));
    w.update();
    assert!(w.npc(key).is_alive());
    assert_eq!(gate_calls(&w, channel), ["SpawnInit", "SpawnInit"]);
    assert_eq!(
        w.h.opens_of(portal.net.net_guid).len(),
        1,
        "the same channel"
    );
}

const MONUMENT_CLASS: &str =
    "/Game/MMO/AI/AIBehaviorToolkit/Blueprints/RocoMoniment_Base.RocoMoniment_Base_C";

/// RE c3ed68fb5 and 1f25af5a5: the Monument of Fate (65001) opens as `RocoMoniment_Base_C`, the class its template
/// names (`actor_class_path`), with BP_NPC_Base_C's checksum (it owns no net field) and a spawned NPC's state; it gets
/// no SpawnInit. Vacuum guard: the same point with a template naming BP_NPC_Base_C opens as BP_NPC_Base_C.
#[tokio::test]
async fn the_monument_opens_as_the_class_its_template_names() {
    let point = SpawnPointDef {
        id: SpawnPointId {
            level_path: common::DORION_LEVEL.to_owned(),
            slot_object_name: "monomentSpawner_C_0".to_owned(),
        },
        class: SpawnerClass::Monument,
        ..slot_at(1, VIEWER + Vec3::X * 1000.0)
    };
    for (class_path, archetype) in [
        (template().actor_class_path, "Default__BP_NPC_Base_C"),
        (MONUMENT_CLASS.to_owned(), "Default__RocoMoniment_Base_C"),
    ] {
        let content = common::content_builder(common::dorion())
            .spawn_point(point.clone())
            .npc_stat(stat())
            .npc(NpcTemplate {
                actor_class_path: class_path.clone(),
                ..template()
            });
        let mut w = Wire::new_from(content, 0).await;
        let monument = body(&w, "monomentSpawner_C_0");
        let (name, _, checksum) = archetype_of(&w, &monument);
        assert_eq!(name, archetype, "{class_path}");
        assert_eq!(Some(checksum), udp::BP_NPC_BASE_C.checksum, "{class_path}");
        let opens = w.h.opens_of(monument.net.net_guid);
        let (_, tape, _) = npc_open(&w.h.client.delivered[opens[0]]);
        assert_eq!(names(&tape.received), OPEN_FIELDS);
        assert_eq!(tape.values.spawn_s_sid.value(), Some(&MONSTER.0));
        let channel = w.h.channel_of(monument.net.net_guid);
        w.update();
        assert_eq!(gate_calls(&w, channel), Vec::<&str>::new(), "{class_path}");
    }
}
