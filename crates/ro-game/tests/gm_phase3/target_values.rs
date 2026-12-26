//! Phase 8 Task 22c: the values of one target (`GetTargetAttackRateDeffence`, `SetTargetAttackRateDeffence`,
//! `GetTargetResistances`, `SetTargetResistances` and their two answers) and the attack added to a named player
//! (`Server_UpdateForceAttackDamageGMEvent`, answered with `Client_GMAddAttackDamageEvent`). The meanings are
//! read from the names (guessed, R-PROTO-10); RE P9-024 confirms the parameters the thunks read. The values
//! lie in memory only: nothing is saved.

use super::*;
use ro_game::combat::stats::player_fields;
use ro_game::gm::target::GmValues;

fn read_attack(g: &mut Gm, target: ObjectRef) {
    g.panel(&[call(
        &social::GetTargetAttackRateDeffenceParams {
            p_target: Some(target),
        },
        component(),
    )]);
    g.h.ack();
}

fn read_resistances(g: &mut Gm, target: ObjectRef) {
    g.panel(&[call(
        &social::GetTargetResistancesParams {
            p_target: Some(target),
        },
        component(),
    )]);
    g.h.ack();
}

/// `SetTargetAttackRateDeffence` of `target` with these values.
#[expect(clippy::too_many_arguments, reason = "the record's seven values")]
fn set_attack(
    g: &mut Gm,
    target: ObjectRef,
    rates: (f32, f32),
    damage: i32,
    defence: i32,
    health: i32,
    family: i32,
    rank: i32,
) {
    g.panel(&[call(
        &social::SetTargetAttackRateDeffenceParams {
            p_target: Some(target),
            f_hit_rate: Some(rates.0),
            f_evade_rate: Some(rates.1),
            s_damage: Some(damage),
            s_ac: Some(defence),
            i_hp_point: Some(health),
            by_family: Some(family),
            by_rank: Some(rank),
        },
        component(),
    )]);
    g.h.ack();
}

fn set_resistances(g: &mut Gm, target: ObjectRef, values: [f32; 6]) {
    let [fire, cold, light, magic, disease, poison] = values;
    g.panel(&[call(
        &social::SetTargetResistancesParams {
            p_target: Some(target),
            s_fire_r: Some(fire),
            s_cold_r: Some(cold),
            s_light_r: Some(light),
            s_magic_r: Some(magic),
            s_disease_r: Some(disease),
            s_poison_r: Some(poison),
        },
        component(),
    )]);
    g.h.ack();
}

/// The answer of a read of the test monster as its stat row gives it (`world::stat`), as the client
/// decodes it. The test monster's family and rank are 0, and the engine's send rule
/// (`Rpc::write_params`) does not send a zero parameter: its send bit is clear, and the decode gives
/// `None` (the client keeps the parameter's default, 0).
fn monster_as_imported() -> social::ClientGetTargetAttackRateDeffenceParams {
    social::ClientGetTargetAttackRateDeffenceParams {
        f_hit_rate: Some(10.0),
        f_evade_rate: Some(10.0),
        s_damage: Some(60),
        s_ac: Some(15),
        i_hp_point: Some(world::MAX_HEALTH),
        by_family: None,
        by_rank: None,
        ssid: Some(world::MONSTER.0),
    }
}

/// The resistances answer with these six values.
fn resistances(values: [f32; 6]) -> social::ClientGetTargetResistancesParams {
    let [fire, cold, light, magic, disease, poison] = values.map(Some);
    social::ClientGetTargetResistancesParams {
        s_fire_r: fire,
        s_cold_r: cold,
        s_light_r: light,
        s_magic_r: magic,
        s_disease_r: disease,
        s_poison_r: poison,
    }
}

/// A full GM reads a monster's values as its body has them: the stat row's rates, attack, defence and
/// resistances, its HP now, its family, rank and number.
// covers: rpc:SocialSystemComponent_C.GetTargetAttackRateDeffence
// covers: rpc:SocialSystemComponent_C.Client_GetTargetAttackRateDeffence
// covers: rpc:SocialSystemComponent_C.GetTargetResistances
// covers: rpc:SocialSystemComponent_C.Client_GetTargetResistances
#[tokio::test]
async fn a_full_gm_reads_a_monsters_values() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    let target = g.object(g.npc);
    let mark = g.mark();
    read_attack(&mut g, target.clone());
    assert_eq!(
        g.social_rpcs::<social::ClientGetTargetAttackRateDeffenceParams>(mark),
        vec![monster_as_imported()]
    );
    let mark = g.mark();
    read_resistances(&mut g, target);
    // The test monster's resistances are all 0, and a zero parameter is not sent
    // (`Rpc::write_params`): every send bit is clear and the decode gives `None` for each.
    assert_eq!(
        g.social_rpcs::<social::ClientGetTargetResistancesParams>(mark),
        vec![social::ClientGetTargetResistancesParams::default()]
    );
    assert_eq!(g.violations("unauthorized_gm"), 0.0);
}

/// A GM's values lie on the one monster in memory: the next read gives them back and the damage bodies read
/// them; its HP is set at once. Nothing is saved.
// covers: rpc:SocialSystemComponent_C.SetTargetAttackRateDeffence
// covers: rpc:SocialSystemComponent_C.SetTargetResistances
#[tokio::test]
async fn a_target_edit_is_not_saved() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    let target = g.object(g.npc);
    set_attack(&mut g, target.clone(), (2.5, 3.5), 70, 20, 900, 4, 2);
    set_resistances(&mut g, target.clone(), [12.4, 20.0, 30.0, 40.0, 50.0, 60.6]);
    let npc = g.h.instance.npc(g.npc).unwrap();
    assert_eq!(npc.unit.health, 900);
    assert_ne!(npc.gm_values, GmValues::default(), "vacuum guard");

    let mark = g.mark();
    read_attack(&mut g, target.clone());
    assert_eq!(
        g.social_rpcs::<social::ClientGetTargetAttackRateDeffenceParams>(mark),
        vec![social::ClientGetTargetAttackRateDeffenceParams {
            f_hit_rate: Some(2.5),
            f_evade_rate: Some(3.5),
            s_damage: Some(70),
            s_ac: Some(20),
            i_hp_point: Some(900),
            by_family: Some(4),
            by_rank: Some(2),
            ssid: Some(world::MONSTER.0),
        }]
    );
    let mark = g.mark();
    read_resistances(&mut g, target);
    // A resistance is a whole number on the server: 12.4 is 12, 60.6 is 61.
    assert_eq!(
        g.social_rpcs::<social::ClientGetTargetResistancesParams>(mark),
        vec![resistances([12.0, 20.0, 30.0, 40.0, 50.0, 61.0])]
    );
    // Nothing goes to the database: no item job, and no job of the monster exists at all.
    g.no_item_job();
    assert!(g.forwards.try_recv().is_err(), "nothing goes to World");
}

/// A value out of its bounds changes nothing: a rate that is not a positive finite number, an HP of 0 or above
/// the maximum, a family or rank beyond a byte, a resistance beyond a short. An object that names no unit is
/// not answered.
#[tokio::test]
async fn a_bad_target_edit_changes_nothing() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    let target = g.object(g.npc);
    let bad: [((f32, f32), i32, i32); 6] = [
        ((f32::NAN, 1.0), world::MAX_HEALTH, 0),
        ((1.0, 0.0), world::MAX_HEALTH, 0),
        ((1.0, f32::INFINITY), world::MAX_HEALTH, 0),
        ((1.0, 1.0), 0, 0),
        ((1.0, 1.0), world::MAX_HEALTH + 1, 0),
        ((1.0, 1.0), world::MAX_HEALTH, 256),
    ];
    for (rates, health, family) in bad {
        set_attack(&mut g, target.clone(), rates, 70, 20, health, family, 0);
    }
    set_resistances(&mut g, target.clone(), [40_000.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    set_resistances(&mut g, target.clone(), [f32::NAN, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let npc = g.h.instance.npc(g.npc).unwrap();
    assert_eq!(npc.gm_values, GmValues::default());
    assert_eq!(npc.unit.health, world::MAX_HEALTH);
    let mark = g.mark();
    read_attack(&mut g, target);
    assert_eq!(
        g.social_rpcs::<social::ClientGetTargetAttackRateDeffenceParams>(mark),
        vec![monster_as_imported()]
    );

    // An object that names no unit of the instance gets no answer.
    let mark = g.mark();
    read_attack(&mut g, ObjectRef::new(999_999));
    assert!(
        g.social_rpcs::<social::ClientGetTargetAttackRateDeffenceParams>(mark)
            .is_empty()
    );
    assert_eq!(g.violations("unauthorized_gm"), 0.0);
}

/// `Server_UpdateForceAttackDamageGMEvent` (through World) adds its number to the named player's attack
/// (`m_sTotalHit`) in memory, until it leaves; 0 takes it away again. The GM's client hears
/// `Client_GMAddAttackDamageEvent` with the name and the number. A negative number is refused before
/// anything goes to World.
// covers: rpc:SocialSystemComponent_C.Server_UpdateForceAttackDamageGMEvent
// covers: rpc:SocialSystemComponent_C.Client_GMAddAttackDamageEvent
#[tokio::test]
async fn an_added_attack_reaches_the_named_players_hits() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    let mut other = g.h.zone_login("Hedef", VIEWER + Vec3::X * 500.0).await;
    let _ = drain(&mut other.tcp).await;
    let id = g.h.instance.player_id(other.character).unwrap();
    let attack = |g: &Gm| {
        let player = &g.h.instance.player(id).unwrap().player;
        player_fields(player, &g.h.instance.content().items).total_hit
    };
    let before = attack(&g);
    let send = |g: &mut Gm, damage: i32| {
        g.panel(&[call(
            &social::ServerUpdateForceAttackDamageGmEventParams {
                target_user_name: name("Hedef_hero"),
                n_add_attack_damage: Some(damage),
            },
            component(),
        )]);
    };

    let mark = g.mark();
    send(&mut g, 25);
    assert_eq!(g.forwarded().await, Ok(GmOutcome::Accepted));
    assert_eq!(attack(&g), before + 25);
    assert_eq!(g.h.instance.player(id).unwrap().player.gm_added_attack, 25);
    assert_eq!(
        g.social_rpcs::<social::ClientGmAddAttackDamageEventParams>(mark),
        vec![social::ClientGmAddAttackDamageEventParams {
            target_user_name: name("Hedef_hero"),
            n_damage: Some(25),
        }]
    );

    send(&mut g, 0);
    assert_eq!(g.forwarded().await, Ok(GmOutcome::Accepted));
    assert_eq!(attack(&g), before);

    send(&mut g, -5);
    assert!(
        g.forwards.try_recv().is_err(),
        "refused in the GM's instance"
    );
    assert_eq!(attack(&g), before);
}
