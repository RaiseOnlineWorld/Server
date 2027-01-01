//! GM kills without experience or loot, the reset refusal, malformed GM calls, the forced damage and
//! the inventory answer, and the round trip of every Phase 3 GM RPC.

use super::*;
use ro_game::gm::{AttackValues, TargetCall};

/// Review m-3 (guessed (HDKO), registered): a monster a GM kills pays nothing: the player that hit
/// it gains no experience and no loot box drops.
#[tokio::test]
async fn a_gm_kill_pays_no_experience_and_no_loot() {
    // The vacuum guard (re-review m-B): the player's own kill of the same monster pays experience
    // and drops a box.
    let mut p = gm(Authority::AuthorityGameMaster).await;
    let exp = p.player().exp;
    let health = p.h.instance.npc(p.npc).unwrap().unit.health;
    let mut kill = vec![ro_game::effect::Effect::Damage {
        from: ro_game::unit::UnitRef::Player(p.h.viewer),
        to: ro_game::unit::UnitRef::Npc(p.npc),
        amount: health,
        kind: ro_game::combat::DamageKind::Basic,
        magic: None,
    }];
    p.h.instance.apply(&mut kill);
    assert!(!p.h.instance.npc(p.npc).unwrap().is_alive());
    assert!(p.player().exp > exp, "a player's kill pays experience");
    assert_eq!(
        p.h.instance.loot_boxes().count(),
        1,
        "a player's kill drops a box"
    );
    let mut g = gm(Authority::AuthorityGameMaster).await;
    let mut hit = vec![ro_game::effect::Effect::Damage {
        from: ro_game::unit::UnitRef::Player(g.h.viewer),
        to: ro_game::unit::UnitRef::Npc(g.npc),
        amount: 10,
        kind: ro_game::combat::DamageKind::Basic,
        magic: None,
    }];
    g.h.instance.apply(&mut hit);
    assert!(
        g.h.instance.npc(g.npc).unwrap().ledger.total() > 0,
        "the GM hit it"
    );
    let exp = g.player().exp;
    let boxes = g.h.instance.loot_boxes().count();
    let outcome = g
        .execute(GmCommand::KillNpc {
            near: g.h.character,
            actor_id: g.h.instance.npc(g.npc).unwrap().actor_id.get(),
        })
        .await;
    assert_eq!(outcome, Ok(GmOutcome::Accepted));
    assert!(!g.h.instance.npc(g.npc).unwrap().is_alive());
    // Both halves in one assertion, so a failure shows the experience and the boxes together.
    assert_eq!(
        (g.player().exp, g.h.instance.loot_boxes().count()),
        (exp, boxes),
        "no experience and no loot from a GM kill"
    );
}

/// Review m-6: a GM's reset refused tells its real reason, and the target's client hears nothing
/// of a reset it did not ask for.
#[tokio::test]
async fn a_gm_reset_names_its_refusal() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    g.h.instance.player_mut(g.h.viewer).unwrap().level = 90;
    let mark = g.mark();
    let refused = g
        .execute(GmCommand::ResetStatSkill {
            character: g.h.character,
            stats: true,
        })
        .await;
    assert_eq!(
        refused,
        Err(GmError::Refused(GmRefusal::AboveLevelCap {
            level: 90,
            cap: 85
        }))
    );
    g.h.ack();
    assert!(
        g.pawn_rpcs::<pawn::AllPointChangeClinetParams>(mark)
            .is_empty(),
        "no refusal for a reset the client did not ask for"
    );
    {
        let player = g.h.instance.player_mut(g.h.viewer).unwrap();
        player.level = 82;
        player.skill_points = [0; 11];
        player.skill_points[0] = 5;
    }
    let refused = g
        .execute(GmCommand::ResetStatSkill {
            character: g.h.character,
            stats: false,
        })
        .await;
    assert_eq!(refused, Err(GmError::Refused(GmRefusal::NothingToReset)));
}

/// Review m-2: a malformed GM RPC from a player is a `MalformedPacket` and still an `UnauthorizedGm`
/// violation (High), on the panel and on the pawn; nothing happens.
#[tokio::test]
async fn a_malformed_gm_rpc_from_a_player_is_an_unauthorized_call() {
    let mut g = gm(Authority::AuthorityPlayer).await;
    g.panel(&[malformed(
        social::ServerGmSpawnMonsterParams::INFO.index.unwrap(),
        component(),
    )]);
    g.pawn_calls(&[malformed(
        pawn::GmMonsterSpawnParams::INFO.index.unwrap(),
        &udp::MODULAR_PLAYER_CHARACTER_C,
    )]);
    assert_eq!(g.violations("unauthorized_gm"), 2.0);
    assert_eq!(g.violations("malformed_packet"), 2.0);
    assert_eq!(g.h.instance.npcs().len(), 1, "nothing spawned");
}

/// One RPC field of `class` with field index `index` whose parameters are three set bits: a send
/// bit and the start of a value the payload then lacks.
fn malformed(index: u16, class: &'static ClassInfo) -> BitWriter {
    let bound = u32::from(class.net_field_count.unwrap()) + 1;
    let mut w = BitWriter::new();
    w.write_int_wrapped(u32::from(index), bound);
    w.write_int_packed(3);
    for _ in 0..3 {
        w.write_bit(true);
    }
    w
}

/// `Server_UpdateForceDamageGMEvent` (through World) is one HP change of `−nDamage` with no
/// source on the named player (Task 24's HP-change body), answered on the GM's
/// `SocialSystemComponent` with `Client_GMForceDamageEvent`; `Server_GmGetUserInventory` is
/// answered with `Client_OutputInventoryDetails` (the name, the slots, the gold as text). The admin
/// API's `inspect` and `inventory` read the same values.
// covers: rpc:SocialSystemComponent_C.Server_UpdateForceDamageGMEvent
// covers: rpc:SocialSystemComponent_C.Client_GMForceDamageEvent
// covers: rpc:SocialSystemComponent_C.Server_GmGetUserInventory
// covers: rpc:SocialSystemComponent_C.Client_OutputInventoryDetails
#[tokio::test]
async fn force_damage_and_the_inventory_answer_the_gm() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    let mut other = g.h.zone_login("Hedef", VIEWER + Vec3::X * 500.0).await;
    let _ = drain(&mut other.tcp).await;
    let id = g.h.instance.player_id(other.character).unwrap();
    let hp = g.h.instance.player(id).unwrap().player.unit.health;
    let mark = g.mark();
    g.panel(&[call(
        &social::ServerUpdateForceDamageGmEventParams {
            target_user_name: name("Hedef_hero"),
            n_damage: Some(10),
        },
        component(),
    )]);
    assert_eq!(g.forwarded().await, Ok(GmOutcome::Accepted));
    assert_eq!(g.h.instance.player(id).unwrap().player.unit.health, hp - 10);
    assert_eq!(
        g.social_rpcs::<social::ClientGmForceDamageEventParams>(mark),
        vec![social::ClientGmForceDamageEventParams {
            target_user_name: name("Hedef_hero"),
            n_damage: Some(10),
        }]
    );

    g.h.instance.player_mut(id).unwrap().gold = Gold(4321);
    let mark = g.mark();
    g.panel(&[call(
        &social::ServerGmGetUserInventoryParams {
            str_player_name: name("Hedef_hero"),
        },
        component(),
    )]);
    let outcome = g.forwarded().await;
    let Ok(GmOutcome::Inventory(view)) = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(view.gold, Gold(4321));
    let details = g.social_rpcs::<social::ClientOutputInventoryDetailsParams>(mark);
    assert_eq!(details.len(), 1);
    assert_eq!(details[0].user_name, name("Hedef_hero"));
    assert_eq!(details[0].gold_text, name("4321"));
    // An empty array travels as the absent value.
    for (sent, made) in [
        (&details[0].inventory_items, &view.details.inventory_items),
        (&details[0].equipment_items, &view.details.equipment_items),
    ] {
        assert_eq!(
            sent.clone().unwrap_or_default(),
            made.clone().unwrap_or_default()
        );
    }

    let inspected = g
        .execute(GmCommand::InspectTarget {
            target: GmTarget::Npc {
                near: g.h.character,
                actor_id: g.h.instance.npc(g.npc).unwrap().actor_id.get(),
            },
        })
        .await;
    let Ok(GmOutcome::Inspected(report)) = inspected else {
        panic!("{inspected:?}");
    };
    assert_eq!(report.npc, Some(world::MONSTER));
    assert_eq!(report.health, (world::MAX_HEALTH, world::MAX_HEALTH));
    assert!(report.alive);
}

/// R-PROTO-8: every Phase 3 GM RPC the server serves decodes to its call, the pawn's
/// `GMMonsterSpawn` too; a truncation and an absent nation are refused; the rows whose meanings
/// are open are unserved GM calls. Every answer the server writes round-trips (decode, encode, the
/// same bits) and a truncated one does not decode.
#[test]
fn phase3_gm_rpcs_round_trip_and_malformed_ones_are_refused() {
    let params = |w: BitWriter, class: &'static ClassInfo| -> Bits {
        let bits = Bits::from_writer(w);
        let mut r = bits.reader();
        let _ = ro_net_ue::rpc::read_field_header(&mut r, class).unwrap();
        let rest = r.remaining();
        ue_client::take(&mut r, rest)
    };
    let target = ObjectRef::new(1500);
    let (panel, spawn) = every_phase3_call(target.clone(), "Ali");
    let ali = || "Ali".to_owned();
    let expected = [
        Some(GmCall::SpawnMonster {
            npc: world::MONSTER.0,
            count: 2,
            radius_cm: 100.0,
            echo: None,
        }),
        Some(GmCall::KillTarget {
            target: target.clone(),
            all: false,
        }),
        Some(GmCall::CommandNpcKill {
            target: target.clone(),
        }),
        Some(GmCall::KillPlayer { name: ali() }),
        Some(GmCall::ChangeLevel {
            name: ali(),
            level: 10,
        }),
        Some(GmCall::ChangeClass {
            name: ali(),
            class: 110,
        }),
        Some(GmCall::ChangeNation {
            name: ali(),
            nation: Nation::Elmorad,
        }),
        Some(GmCall::ChangeRace {
            name: ali(),
            race: 1,
        }),
        Some(GmCall::ResetStatSkill {
            name: ali(),
            stats: true,
        }),
        Some(GmCall::ForceDamage {
            name: ali(),
            damage: 100,
        }),
        Some(GmCall::GiveItem {
            name: ali(),
            item: POTION.0,
            count: 5,
            plain: true,
        }),
        Some(GmCall::GetUserInventory { name: ali() }),
        Some(GmCall::GiveReward {
            name: ali(),
            kind: 1,
            amount: 100,
        }),
        Some(GmCall::AddAttackDamage {
            name: ali(),
            damage: 10,
        }),
        Some(GmCall::NotOffered(NotOffered::EditorPage(
            social::ServerChangeDamageOverrideByClassToClassParams::NAME,
        ))),
        Some(GmCall::Target(TargetCall::SetResistances {
            target: target.clone(),
            values: [1.0; 6],
        })),
        Some(GmCall::Target(TargetCall::ReadAttack {
            target: target.clone(),
        })),
        Some(GmCall::Target(TargetCall::SetAttack {
            target: target.clone(),
            values: AttackValues {
                hit_rate: 2.5,
                evasion_rate: 3.5,
                damage: 70,
                defence: 20,
                health: 900,
                family: 4,
                rank: 2,
            },
        })),
        Some(GmCall::Target(TargetCall::ReadResistances {
            target: target.clone(),
        })),
    ];
    assert_eq!(panel.len(), expected.len());
    let mut cases: Vec<(Bits, &'static ClassInfo, Option<GmCall>)> = panel
        .into_iter()
        .zip(expected)
        .map(|(w, e)| (params(w, component()), component(), e))
        .collect();
    cases.push((
        params(spawn, &udp::MODULAR_PLAYER_CHARACTER_C),
        &udp::MODULAR_PLAYER_CHARACTER_C,
        Some(GmCall::SpawnMonster {
            npc: world::MONSTER.0,
            count: 2,
            radius_cm: 100.0,
            echo: Some(true),
        }),
    ));
    for (bits, class, expected) in cases {
        let rpc = match &expected {
            Some(call) => call.rpc(),
            None => unreachable!(),
        };
        assert_eq!(
            decode_gm_call(class.name, rpc, &bits).unwrap(),
            expected,
            "{rpc}"
        );
        // Their parameters are not read.
        if matches!(
            expected,
            Some(GmCall::NotOffered(NotOffered::EditorPage(_)))
        ) {
            continue;
        }
        for cut in 0..bits.len() {
            let mut w = BitWriter::new();
            let mut r = bits.reader();
            for _ in 0..cut {
                w.write_bit(r.read_bit().unwrap());
            }
            let short = Bits::from_writer(w);
            assert!(
                decode_gm_call(class.name, rpc, &short).is_err(),
                "{rpc} cut at {cut}"
            );
        }
    }
    let absent = params(
        call(
            &social::ServerGmChangeNationParams {
                str_player_name: name("Ali"),
                new_nation: None,
            },
            component(),
        ),
        component(),
    );
    assert!(
        decode_gm_call(
            component().name,
            social::ServerGmChangeNationParams::NAME,
            &absent
        )
        .is_err()
    );
    // A timed give decodes as not plain (served as a refusal, not as a plain item).
    let timed = params(
        call(
            &social::ServerGmGiveRewardItemParams {
                str_player_name: name("Ali"),
                item_id: Some(POTION.0),
                i_reward_count: Some(1),
                rune_slot_data: Some(no_runes()),
                i_reward_duration: Some(3600),
                expiration_time: None,
                rental_time: None,
                item_flag: None,
            },
            component(),
        ),
        component(),
    );
    let call = decode_gm_call(
        component().name,
        social::ServerGmGiveRewardItemParams::NAME,
        &timed,
    )
    .unwrap()
    .unwrap();
    assert!(matches!(call, GmCall::GiveItem { plain: false, .. }));
    assert!(call.check().is_err());

    // The answers the server writes round-trip and refuse a truncation.
    round_trip(&pawn::SpawnMonsterMessageParams {
        gm_name: name("Ali"),
        proto_id: Some(world::MONSTER.0),
        count: Some(2),
        radius: Some(100.0),
        is_map_monster: true,
    });
    round_trip(&pawn::ClassChangeClinetParams {
        new_class: Some(PlayerClass::Archmage),
    });
    round_trip(&pawn::ChangePlayerClassParams {
        class: Some(u8::from(PlayerClass::Archmage)),
    });
    round_trip(&social::ClientCommandNpcKillParams {
        monstername: name(world::MONSTER_NAME),
    });
    round_trip(&social::ClientGmForceDamageEventParams {
        target_user_name: name("Ali"),
        n_damage: Some(100),
    });
    round_trip(&social::ClientGmAddAttackDamageEventParams {
        target_user_name: name("Ali"),
        n_damage: Some(25),
    });
    // Every value is non-zero: `write_params` does not send a zero parameter, so a `Some(0)` would
    // come back as `None` and the round trip would not give the call back.
    round_trip(&social::ClientGetTargetAttackRateDeffenceParams {
        f_hit_rate: Some(10.0),
        f_evade_rate: Some(10.0),
        s_damage: Some(60),
        s_ac: Some(15),
        i_hp_point: Some(1500),
        by_family: Some(4),
        by_rank: Some(2),
        ssid: Some(world::MONSTER.0),
    });
    round_trip(&social::ClientGetTargetResistancesParams {
        s_fire_r: Some(1.0),
        s_cold_r: Some(2.0),
        s_light_r: Some(3.0),
        s_magic_r: Some(4.0),
        s_disease_r: Some(5.0),
        s_poison_r: Some(6.0),
    });
    let slot = ro_game::item::wire::slot_info(&ro_game::player::ItemSlot {
        item_num: POTION.0,
        amount: 5,
        ..Default::default()
    });
    round_trip(&social::ClientOutputInventoryDetailsParams {
        user_name: name("Ali"),
        inventory_items: Some(vec![slot.clone()]),
        equipment_items: Some(vec![slot]),
        gold_text: name("4321"),
    });
}

/// `rpc` encodes, decodes to itself and encodes to the same bits; every truncation of its bits is
/// refused (R-PROTO-7, R-PROTO-8).
fn round_trip<R: Rpc + PartialEq + std::fmt::Debug>(rpc: &R) {
    let mut w = BitWriter::new();
    rpc.write_params(&mut w, &mut ue_client::AnyRefs).unwrap();
    let bits = Bits::from_writer(w);
    let mut r = bits.reader();
    let back = R::read_params(&mut r, &mut ue_client::AnyRefs).unwrap();
    assert_eq!(r.remaining(), 0, "{}", R::INFO.name);
    assert_eq!(&back, rpc, "{}", R::INFO.name);
    let mut again = BitWriter::new();
    back.write_params(&mut again, &mut ue_client::AnyRefs)
        .unwrap();
    assert_eq!(Bits::from_writer(again), bits, "{}", R::INFO.name);
    for cut in 0..bits.len() {
        let mut w = BitWriter::new();
        let mut r = bits.reader();
        for _ in 0..cut {
            w.write_bit(r.read_bit().unwrap());
        }
        let short = Bits::from_writer(w);
        let mut r = short.reader();
        let decoded = R::read_params(&mut r, &mut ue_client::AnyRefs);
        assert!(
            decoded.is_err() || r.remaining() != 0 || decoded.as_ref().ok() != Some(rpc),
            "{} cut at {cut} decodes to the whole call",
            R::INFO.name
        );
    }
}
