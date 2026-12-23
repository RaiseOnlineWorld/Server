//! Death, corpse and respawn of field-slot bodies (Rise's rule, study S3; the corpse-then-delay
//! order is the registered guess of `docs/phase-3/hdko-npc-ai.md` §5.4 item 2).

use super::*;

/// One Azurak (Rise's level values, `event-spawn-model.md` Case 1): `RegTime` 20 s, `MaxRegTime` 0,
/// `DisappearTime` 60 s; spawned and alive after the first delay.
fn azurak() -> (World, NpcKey) {
    let mut w = World::of(content(
        vec![field("Azurak", 0, vec![entry(MONSTER, 1, 20, 0, 60)])],
        &[MONSTER],
    ));
    w.tick_at(FIRST_DELAY);
    let key = w.alive()[0];
    (w, key)
}

#[test]
fn dead_npc_turns_into_a_corpse_then_respawns_after_its_time() {
    let (mut w, key) = azurak();
    let death = w.at(FIRST_DELAY);
    let actor_id = w.npc(key).actor_id;
    w.kill(key);
    let npc = w.npc(key);
    assert_eq!(
        npc.life,
        NpcLife::Corpse {
            until: death + secs(60)
        }
    );
    assert_eq!(npc.unit.life, ro_game::unit::Life::Dead { since: death });
    assert_eq!(npc.unit.health, 0);
    // The corpse stays 60 s; then the body waits 20 s (corpse first, then the delay: registered).
    w.tick_at(FIRST_DELAY + secs(60));
    assert_eq!(
        w.npc(key).life,
        NpcLife::AwaitingRespawn {
            at: death + secs(80)
        }
    );
    w.tick_at(FIRST_DELAY + secs(80) - ms(1));
    assert!(!w.npc(key).is_alive());
    w.tick_at(FIRST_DELAY + secs(80));
    let npc = w.npc(key);
    assert_eq!(npc.life, NpcLife::Alive);
    assert_eq!(npc.unit.life, ro_game::unit::Life::Alive);
    // The same arena entry and actor id come back (the registered "respawn reuses the actor").
    assert_eq!(npc.actor_id, actor_id);
    assert_eq!(w.npcs().len(), 1);
}

#[test]
fn respawn_delay_stays_between_reg_time_and_max_reg_time() {
    // RegTime 20 s, MaxRegTime 50 s, DisappearTime 5 s; 200 bodies killed in one tick.
    let mut w = World::of(content(
        vec![field("Wide", 0, vec![entry(MONSTER, 200, 20, 50, 5)])],
        &[MONSTER],
    ));
    w.tick_at(FIRST_DELAY);
    let death = w.at(FIRST_DELAY);
    let keys = w.alive();
    assert_eq!(keys.len(), 200);
    for key in &keys {
        w.kill(*key);
    }
    w.tick_at(FIRST_DELAY + secs(5));
    let delays: Vec<Duration> = keys
        .iter()
        .map(|key| match w.npc(*key).life {
            NpcLife::AwaitingRespawn { at } => at - (death + secs(5)),
            other => panic!("not awaiting its respawn: {other:?}"),
        })
        .collect();
    // Never shorter than RegTime, never longer than MaxRegTime, and no symmetric spread.
    assert!(
        delays.iter().all(|d| (secs(20)..=secs(50)).contains(d)),
        "{delays:?}"
    );
    // A uniform draw over 30 s: 200 delays are far from equal; the lowest lies in the first and the
    // highest in the last tenth of the range (each fails with 0.9^200 ≈ 7e-10).
    assert!(*delays.iter().min().unwrap() < secs(23));
    assert!(*delays.iter().max().unwrap() > secs(47));
    // Each body comes back at its own time.
    w.tick_at(FIRST_DELAY + secs(5 + 50));
    assert_eq!(w.alive().len(), 200);
}

#[test]
fn max_reg_time_not_above_reg_time_gives_a_fixed_delay() {
    let mut w = World::of(content(
        vec![field("Fixed", 0, vec![entry(MONSTER, 20, 20, 10, 6)])],
        &[MONSTER],
    ));
    w.tick_at(FIRST_DELAY);
    let death = w.at(FIRST_DELAY);
    let keys = w.alive();
    assert_eq!(keys.len(), 20);
    for key in keys {
        w.kill(key);
    }
    w.tick_at(FIRST_DELAY + secs(6));
    assert_eq!(w.npcs().len(), 20);
    for (_, npc) in w.npcs() {
        assert_eq!(
            npc.life,
            NpcLife::AwaitingRespawn {
                at: death + secs(6 + 20)
            }
        );
    }
}

#[test]
fn corpse_stays_its_disappear_time() {
    let mut w = World::of(content(
        vec![field("Short", 0, vec![entry(MONSTER, 1, 20, 0, 6)])],
        &[MONSTER],
    ));
    w.tick_at(FIRST_DELAY);
    let key = w.alive()[0];
    let death = w.at(FIRST_DELAY);
    w.kill(key);
    w.tick_at(FIRST_DELAY + secs(6) - ms(1));
    assert_eq!(
        w.npc(key).life,
        NpcLife::Corpse {
            until: death + secs(6)
        }
    );
    w.tick_at(FIRST_DELAY + secs(6));
    assert!(matches!(w.npc(key).life, NpcLife::AwaitingRespawn { .. }));
}

#[test]
fn point_without_map_npc_spawns_once_and_is_removed() {
    let mut w = World::of(content(
        vec![
            SpawnPointDef {
                is_map_npc: false,
                ..field("Once", 0, vec![entry(MONSTER, 1, 20, 0, 10)])
            },
            field("Always", 1, vec![entry(OTHER_MONSTER, 1, 20, 0, 10)]),
        ],
        &[MONSTER, OTHER_MONSTER],
    ));
    w.tick_at(FIRST_DELAY);
    assert_eq!(w.npcs().len(), 2);
    let once = w
        .npcs()
        .iter()
        .find(|(_, n)| n.template == MONSTER)
        .map(|(k, _)| *k)
        .unwrap();
    w.kill(once);
    assert!(matches!(w.npc(once).life, NpcLife::Corpse { .. }));
    // Its corpse stays its time, then it is removed and never comes back.
    w.tick_at(FIRST_DELAY + secs(10));
    assert!(w.instance.npc(once).is_none());
    w.tick_at(secs(36_000));
    let templates: Vec<NpcId> = w.npcs().iter().map(|(_, n)| n.template).collect();
    assert_eq!(templates, [OTHER_MONSTER]);
}

#[test]
fn respawn_time_is_stamped_once_and_a_late_tick_releases_once() {
    let (mut w, key) = azurak();
    let death = w.at(FIRST_DELAY);
    w.kill(key);
    let stamped = w.instance.spawns().respawn_due_at(key);
    assert_eq!(stamped, Some(death + secs(80)));
    // A second kill of the corpse changes nothing: no second stamp.
    w.kill(key);
    w.tick_at(FIRST_DELAY + secs(30));
    w.tick_at(FIRST_DELAY + secs(61));
    assert_eq!(w.instance.spawns().respawn_due_at(key), stamped);
    assert_eq!(w.instance.spawns().pending(), 1);
    // One very late tick (ten respawn periods later) applies the corpse end and the respawn once.
    w.tick_at(FIRST_DELAY + secs(800));
    assert!(w.npc(key).is_alive());
    assert_eq!(w.instance.spawns().pending(), 0);
    assert_eq!(w.instance.spawns().respawn_due_at(key), None);
    // Nothing revives it again: a wound taken after the respawn stays; the late tick brings one
    // regeneration tick (Task 29: 5 % of the maximum), not a second respawn.
    w.instance.npc_mut(key).unwrap().unit.health = 7;
    w.tick_at(FIRST_DELAY + secs(1600));
    assert_eq!(w.npc(key).unit.max_health, 1500);
    assert_eq!(w.npc(key).unit.health, 7 + 75, "one tick of 5 % of 1500");
    assert_eq!(w.npcs().len(), 1);
}

#[test]
fn respawn_resets_the_body_and_clears_the_ledger() {
    let (mut w, key) = azurak();
    let striker = UnitRef::Npc(key);
    {
        let npc = w.instance.npc_mut(key).unwrap();
        npc.unit.health = 1;
        npc.unit.mana = 0;
        npc.unit.position += Vec3::new(5000.0, 0.0, 0.0);
        npc.unit.combat.target = Some(striker);
        npc.unit.combat.last_basic_hit_at = Some(w.start);
        npc.unit.combat.last_damage_taken_at = Some(w.start);
        npc.unit.posture = ro_game::posture::Posture::Sitting;
        npc.ledger.record(striker, 25, w.start);
    }
    w.kill(key);
    // The ledger survives the death (the kill credit reads it in the death's apply).
    assert!(w.npc(key).ledger.contains(striker));
    w.tick_at(FIRST_DELAY + secs(80));
    let npc = w.npc(key);
    assert!(npc.is_alive());
    assert_eq!((npc.unit.health, npc.unit.mana), (MAX_HEALTH, MAX_MANA));
    assert_eq!(npc.unit.combat, ro_game::unit::CombatState::default());
    assert_eq!(npc.unit.buffs, ro_game::buff::BuffSet::default());
    assert_eq!(npc.unit.posture, ro_game::posture::Posture::Standing);
    assert!(
        matches!(npc.ai, ro_game::ai::AiState::Idle { .. }),
        "{:?}",
        npc.ai
    );
    assert!(npc.ledger.is_empty(), "the respawn clears the ledger");
    // A new placement inside the point's radius.
    let rounding = 2.0 * position(0).abs().max_element() * f32::EPSILON;
    assert!(horizontal(npc.unit.position, position(0)) <= 200.0 + rounding);
}

#[test]
fn npc_key_is_stale_after_despawn() {
    // A body that never respawns is removed after its corpse; a boss spawned later takes the freed
    // slot, and the old key still resolves to nothing (generation check, spec 9.2).
    let mut w = World::of(content(
        vec![
            SpawnPointDef {
                is_map_npc: false,
                ..field("Once", 0, vec![entry(MONSTER, 1, 20, 0, 1)])
            },
            boss_point("Ent", 1, vec![entry(BOSS, 1, 60, 0, 10)], 1, 0.0),
        ],
        &[MONSTER, BOSS],
    ));
    w.tick_at(FIRST_DELAY);
    let once = w.alive()[0];
    w.kill(once);
    w.tick_at(FIRST_DELAY + secs(1));
    assert!(w.instance.npc(once).is_none());
    assert!(w.instance.unit(UnitRef::Npc(once)).is_none());
    // The boss's begin-play kill: corpse 10 s, then its fixed wait of 60 s.
    w.tick_at(secs(10 + 60));
    let boss = w.alive();
    assert_eq!(boss.len(), 1);
    assert_ne!(boss[0], once);
    assert_eq!(w.npc(boss[0]).template, BOSS);
    assert!(w.instance.npc(once).is_none(), "the old key is stale");
    // A kill or a respawn naming the stale key changes nothing.
    w.kill(once);
    assert!(w.npc(boss[0]).is_alive());
}
