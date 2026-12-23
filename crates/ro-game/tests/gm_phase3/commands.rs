//! The GM commands through the instance: a player's GM call is refused and recorded, the spawn
//! command, GM kills through the death funnel and the level change.

use super::*;

/// K94 P4 / K113 Q11: every Phase 3 GM RPC from an account that is no full GM is an
/// `UnauthorizedGm` violation (High), one per call, the pawn's `GMMonsterSpawn` and the rows whose
/// meanings are open included; nothing happens: no body spawns or dies, no level, class or item
/// changes, nothing goes to World and no item transaction is queued.
#[tokio::test]
async fn gm_rpc_from_a_player_is_refused_and_recorded() {
    for authority in [
        Authority::AuthorityPlayer,
        Authority::AuthorityLimitedGameMaster,
    ] {
        let mut g = gm(authority).await;
        let target = g.object(g.npc);
        let me = g.name();
        let (panel, spawn) = every_phase3_call(target, &me);
        let calls = panel.len();
        let before = g.player().clone();
        g.panel(&panel);
        g.pawn_calls(&[spawn]);
        assert_eq!(
            g.violations("unauthorized_gm"),
            f64::from(u32::try_from(calls + 1).unwrap()),
            "{authority:?}: one per call"
        );
        assert_eq!(
            g.h.instance.npcs().len(),
            1,
            "{authority:?}: nothing spawned"
        );
        assert!(g.h.instance.npc(g.npc).unwrap().is_alive(), "{authority:?}");
        let after = g.player();
        assert_eq!(
            (after.level, after.class, after.nation, after.race),
            (before.level, before.class, before.nation, before.race),
            "{authority:?}"
        );
        assert_eq!(after.unit.health, before.unit.health, "{authority:?}");
        assert!(
            g.forwards.try_recv().is_err(),
            "{authority:?}: nothing for World"
        );
        g.no_item_job();
    }
}

/// The GM panel's `Server_GmSpawnMonster` and the pawn's `GMMonsterSpawn` spawn through the spawn
/// manager: each body is a combat-ready NPC with an actor id of the spawned NPCs' allocator (K148),
/// within the radius around the GM, kept by the manager as a GM body; `GMMonsterSpawn` is answered
/// with `SpawnMonsterMessage`. The admin API's spawn at a position takes the same path. A GM body
/// never respawns: killed, it is removed after its corpse time. An NPC without combat values and a
/// count out of its bounds are refused, nothing spawns.
// covers: rpc:SocialSystemComponent_C.Server_GmSpawnMonster
// covers: rpc:ModularPlayerCharacter_C.GMMonsterSpawn
// covers: rpc:ModularPlayerCharacter_C.SpawnMonsterMessage
#[tokio::test]
async fn spawn_command_spawns_through_the_spawn_manager() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    let at = g.player().unit.position;
    g.panel(&[call(
        &social::ServerGmSpawnMonsterParams {
            proto_id: Some(world::MONSTER.0),
            count: Some(3),
            radius: Some(200.0),
            is_map_monster: false,
            box_death_time: None,
            monster_respawn_time: None,
            monster_respawn_time_max: None,
            slot_radius: None,
        },
        component(),
    )]);
    let spawned: Vec<NpcKey> =
        g.h.instance
            .npcs()
            .iter()
            .filter(|(k, _)| *k != g.npc)
            .map(|(k, _)| k)
            .collect();
    assert_eq!(spawned.len(), 3);
    for key in &spawned {
        let npc = g.h.instance.npc(*key).unwrap();
        assert_eq!(npc.template, world::MONSTER);
        assert!(npc.is_alive());
        assert!((npc.unit.position - at).truncate().length() <= 200.0 + 1e-3);
        // On the surface the GM stands on (95 cm under its location), the template's 90 cm above it
        // (Phase 4 Task 4b, fix round 1).
        assert_eq!(npc.unit.position.z, at.z - 95.0 + 90.0);
        assert!((SPAWNED_IDS.first..=SPAWNED_IDS.last).contains(&npc.actor_id.get()));
        assert!(g.h.instance.spawns().is_gm_body(*key));
        assert_eq!(npc.unit.health, world::MAX_HEALTH);
    }
    assert!(
        !g.h.instance.spawns().is_gm_body(g.npc),
        "a slot's body stays a slot's"
    );

    let mark = g.mark();
    let me = g.name();
    g.pawn_calls(&[call(
        &pawn::GmMonsterSpawnParams {
            gm_name: name("not trusted"),
            proto_id: Some(world::MONSTER.0),
            count: Some(2),
            radius: Some(50.0),
            is_map_monster: true,
            box_death_time: Some(30.0),
            monster_respawn_time: Some(10.0),
            max_monster_respawn_time: Some(20.0),
            slot_radiou: Some(5.0),
        },
        &udp::MODULAR_PLAYER_CHARACTER_C,
    )]);
    assert_eq!(g.h.instance.npcs().len(), 6);
    g.h.ack();
    let answers = g.pawn_rpcs::<pawn::SpawnMonsterMessageParams>(mark);
    assert_eq!(
        answers,
        vec![pawn::SpawnMonsterMessageParams {
            gm_name: name(&me),
            proto_id: Some(world::MONSTER.0),
            count: Some(2),
            radius: Some(50.0),
            is_map_monster: true,
        }]
    );

    // The admin API's spawn at a position: one body with its feet exactly there.
    let there = at + Vec3::new(700.0, -300.0, 0.0);
    let outcome = g
        .execute(GmCommand::SpawnMonster {
            near: g.h.character,
            npc: world::MONSTER,
            count: 1,
            at: Some(there),
            radius_cm: 0.0,
        })
        .await;
    assert_eq!(outcome, Ok(GmOutcome::Spawned { count: 1 }));
    let placed: Vec<NpcKey> =
        g.h.instance
            .npcs()
            .iter()
            .filter(|(_, n)| n.unit.position == there + Vec3::Z * 90.0)
            .map(|(k, _)| k)
            .collect();
    assert_eq!(placed.len(), 1);

    // A GM body killed is removed after its corpse time (the level entry's 5 s) and never comes
    // back.
    let body = placed[0];
    let actor_id = g.h.instance.npc(body).unwrap().actor_id.get();
    let outcome = g
        .execute(GmCommand::KillNpc {
            near: g.h.character,
            actor_id,
        })
        .await;
    assert_eq!(outcome, Ok(GmOutcome::Accepted));
    assert!(!g.h.instance.npc(body).unwrap().is_alive());
    g.h.clock.advance(Duration::from_secs(6));
    g.h.ack();
    assert!(g.h.instance.npc(body).is_none(), "removed after its corpse");
    g.h.clock.advance(Duration::from_secs(120));
    g.h.update();
    assert!(
        g.h.instance
            .npcs()
            .iter()
            .all(|(_, n)| n.actor_id.get() != actor_id),
        "a GM body never respawns"
    );

    // Refusals: no combat values, a count out of its bounds; nothing spawns.
    let count = g.h.instance.npcs().len();
    let outcome = g
        .execute(GmCommand::SpawnMonster {
            near: g.h.character,
            npc: NpcId(1),
            count: 1,
            at: None,
            radius_cm: 0.0,
        })
        .await;
    assert_eq!(outcome, Err(GmError::Refused(GmRefusal::NotSpawnable(1))));
    let outcome = g
        .execute(GmCommand::SpawnMonster {
            near: g.h.character,
            npc: world::MONSTER,
            count: 0,
            at: None,
            radius_cm: 0.0,
        })
        .await;
    assert_eq!(outcome, Err(GmError::OutOfRange("count")));
    assert_eq!(g.h.instance.npcs().len(), count);
}

/// The kills go through Task 26's death funnel: the panel's `Server_GmKillNpc` kills the NPC the GM
/// targets, `server_CommandNpckill` kills it and is answered with `Client_CommandNpcKill` (the
/// monster's name), `Server_GmKillPlayer` (through World) kills the named player; a dead target is
/// refused.
// covers: rpc:SocialSystemComponent_C.Server_GmKillNpc
// covers: rpc:SocialSystemComponent_C.server_CommandNpckill
// covers: rpc:SocialSystemComponent_C.Client_CommandNpcKill
// covers: rpc:SocialSystemComponent_C.Server_GmKillPlayer
#[tokio::test]
async fn gm_kills_go_through_the_death_funnel() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    let target = g.object(g.npc);
    g.panel(&[call(
        &social::ServerGmKillNpcParams {
            p_target: Some(target),
            force_kill: false,
            all_ssid: false,
        },
        component(),
    )]);
    assert!(!g.h.instance.npc(g.npc).unwrap().is_alive());

    let outcome = g
        .execute(GmCommand::SpawnMonster {
            near: g.h.character,
            npc: world::MONSTER,
            count: 1,
            at: None,
            radius_cm: 0.0,
        })
        .await;
    assert_eq!(outcome, Ok(GmOutcome::Spawned { count: 1 }));
    let body =
        g.h.instance
            .npcs()
            .iter()
            .find(|(k, _)| *k != g.npc)
            .map(|(k, _)| k)
            .unwrap();
    let mark = g.mark();
    let target = g.object(body);
    g.panel(&[call(
        &social::ServerCommandNpckillParams {
            target: Some(target),
        },
        component(),
    )]);
    assert!(!g.h.instance.npc(body).unwrap().is_alive());
    g.h.ack();
    assert_eq!(
        g.social_rpcs::<social::ClientCommandNpcKillParams>(mark),
        vec![social::ClientCommandNpcKillParams {
            monstername: name(world::MONSTER_NAME),
        }]
    );

    let mut other = g.h.zone_login("Hedef", VIEWER + Vec3::X * 500.0).await;
    let _ = drain(&mut other.tcp).await;
    let id = g.h.instance.player_id(other.character).unwrap();
    g.panel(&[call(
        &social::ServerGmKillPlayerParams {
            str_player_name: name("Hedef_hero"),
        },
        component(),
    )]);
    assert_eq!(g.forwarded().await, Ok(GmOutcome::Accepted));
    assert!(g.h.instance.player(id).unwrap().player.is_dead());
    let again = g
        .execute(GmCommand::KillPlayer {
            character: other.character,
        })
        .await;
    assert_eq!(again, Err(GmError::Refused(GmRefusal::Dead)));
}

/// §7 item 7 of `docs/phase-4/skill-points.md` (K184): `SetLevel` 80 on a fresh character gives
/// 142 free skill points with the trees 0, and 287 free stat points with the class's base stats;
/// `AllSkillPointChangeClinet` carries the 142.
#[tokio::test]
async fn set_level_80_gives_the_level_totals() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    let mark = g.mark();
    let outcome = g
        .execute(GmCommand::SetLevel {
            character: g.h.character,
            level: 80,
        })
        .await;
    assert_eq!(outcome, Ok(GmOutcome::Accepted));
    g.h.ack();
    let after = g.player().clone();
    assert_eq!(after.level, 80);
    assert_eq!(after.skill_points, [142, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(after.stat_points, 287);
    assert_eq!(after.stats, points::class_base_stats(after.class).unwrap());
    let resets = g.pawn_rpcs::<pawn::AllSkillPointChangeClinetParams>(mark);
    assert_eq!(resets.len(), 1);
    assert_eq!(resets[0].new_skill_point, Some(142));
    assert_eq!(resets[0].succes.unwrap_or(0), 0);
    let stat = g.pawn_rpcs::<pawn::AllPointChangeClinetParams>(mark);
    assert_eq!(stat.len(), 1);
    assert_eq!(stat[0].new_total_point, Some(287));
}

/// `SetLevel` sets the level and the counter to 0, puts the points on Task 27's formulas of the new
/// level (the class's base stats, the free stat and skill points), recomputes the maxima (Task 22)
/// and pushes them, sends the level records and the reset records to the player and saves it. A
/// level above `LevelCap` or below 1 is refused. The panel's `Server_GmChangeLevel` (through
/// World) takes the same path. A GM's stat reset is free.
// covers: rpc:SocialSystemComponent_C.Server_GmChangeLevel
// covers: rpc:SocialSystemComponent_C.Server_GmResetPlayerStatSkill
#[tokio::test]
async fn set_level_recomputes_and_pushes() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    let before = g.player().clone();
    let mark = g.mark();
    let outcome = g
        .execute(GmCommand::SetLevel {
            character: g.h.character,
            level: 60,
        })
        .await;
    assert_eq!(outcome, Ok(GmOutcome::Accepted));
    g.h.ack();
    let after = g.player().clone();
    assert_eq!(after.level, 60);
    assert_eq!(after.exp.0, 0);
    assert_eq!(after.stats, points::class_base_stats(after.class).unwrap());
    assert_eq!(after.stat_points, points::free_stat_points(60));
    assert_eq!(
        after.free_skill_points(),
        i32::from(points::free_skill_points(60))
    );
    assert_ne!(
        after.unit.max_health, before.unit.max_health,
        "the maxima are recomputed"
    );
    let levels = g.pawn_rpcs::<pawn::ChangePlayerLvlClinetParams>(mark);
    assert_eq!(levels.len(), 1);
    assert_eq!(levels[0].level, Some(60));
    // A zero travels as the absent value.
    assert_eq!(levels[0].exp.unwrap_or(0), 0);
    assert_eq!(
        g.pawn_rpcs::<pawn::AllPointChangeClinetParams>(mark).len(),
        1
    );
    assert_eq!(
        g.pawn_rpcs::<pawn::AllSkillPointChangeClinetParams>(mark)
            .len(),
        1
    );
    assert_eq!(
        g.pawn_rpcs::<pawn::UpdateExpClinetParams>(mark)
            .last()
            .map(|u| u.i_exp.unwrap_or(0)),
        Some(0)
    );
    let pushes = drain(&mut g.h.tcp).await;
    assert!(
        pushes
            .iter()
            .any(|m| matches!(m, TcpMessage::PartyMemberHpUpdate(_))),
        "the new maximum HP is pushed: {pushes:?}"
    );
    assert!(
        pushes
            .iter()
            .any(|m| matches!(m, TcpMessage::CharStateAttrDelta(_))),
        "the derived values are pushed: {pushes:?}"
    );
    assert!(
        std::iter::from_fn(|| g.jobs.try_recv().ok())
            .any(|job| matches!(job, PersistJob::Snapshot(_))),
        "the character is saved"
    );

    for level in [86, 300] {
        let refused = g
            .execute(GmCommand::SetLevel {
                character: g.h.character,
                level,
            })
            .await;
        assert_eq!(
            refused,
            Err(GmError::Refused(GmRefusal::AboveLevelCap {
                level,
                cap: 85
            })),
            "{level}"
        );
    }
    let refused = g
        .execute(GmCommand::SetLevel {
            character: g.h.character,
            level: 0,
        })
        .await;
    assert_eq!(refused, Err(GmError::OutOfRange("level")));
    assert_eq!(g.player().level, 60);

    // The panel's level change takes the same path.
    let me = g.name();
    g.panel(&[call(
        &social::ServerGmChangeLevelParams {
            str_player_name: name(&me),
            new_level: Some(70),
            new_awake_level: Some(3),
        },
        component(),
    )]);
    assert_eq!(g.forwarded().await, Ok(GmOutcome::Accepted));
    assert_eq!(g.player().level, 70);
    assert_eq!(g.player().stat_points, points::free_stat_points(70));
    assert_eq!(
        g.player().awake_level,
        after.awake_level,
        "the awake level is not served"
    );

    // The panel's stat reset (through World) is free: the gold stays.
    g.h.instance.player_mut(g.h.viewer).unwrap().stat_points = 0;
    let mark = g.mark();
    g.panel(&[call(
        &social::ServerGmResetPlayerStatSkillParams {
            str_player_name: name(&me),
            b_is_stat: true,
        },
        component(),
    )]);
    assert_eq!(g.forwarded().await, Ok(GmOutcome::Accepted));
    assert_eq!(g.player().stat_points, points::free_stat_points(70));
    assert_eq!(g.player().gold, Gold(1000));
    assert_eq!(
        g.pawn_rpcs::<pawn::AllPointChangeClinetParams>(mark)
            .last()
            .map(|p| p.succes.unwrap_or(0)),
        Some(0),
        "the reset is done (code 0)"
    );
}
