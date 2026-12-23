//! A wear to zero runs the recalc, the stat snapshot of the setup, and the records' round trip.

use super::*;

/// A wear changes the duration in the tick it is applied and pushes s2c 0x34/0x00; a wear that
/// breaks the weapon runs the recalc (the weapon stops counting) and pushes the stats.
#[tokio::test]
async fn a_wear_to_zero_runs_the_recalc() {
    let mut w = wire().await;
    w.set_items(&[(equip_at(6), ItemInstance::plain(ItemSerial(1), SWORD, 1, 3))]);
    w.h.tcp.drain().await;
    let armed = w.player().combat.attack_power;
    let player = w.player().clone();
    let limits = w.h.instance.txn_limits(w.h.viewer).unwrap();
    let effect = equipment::wear_effect(
        &player,
        w.h.viewer,
        &w.content.items,
        &limits,
        WearKind::Dealt,
        80,
    )
    .unwrap();
    w.h.instance.apply(&mut vec![effect]);
    w.h.tick();
    assert_eq!(w.player().inventory.get(equip_at(6)).unwrap().duration, 1);
    assert_eq!(kinds(&w.h.tcp.drain().await), ["0x34/0x00"]);
    // K171 (1): the wear is in memory; the character save writes it, no job per hit.
    w.no_job();
    let player = w.player().clone();
    let effect = equipment::wear_effect(
        &player,
        w.h.viewer,
        &w.content.items,
        &limits,
        WearKind::Dealt,
        80,
    )
    .unwrap();
    w.h.instance.apply(&mut vec![effect]);
    w.h.tick();
    assert_eq!(w.player().inventory.get(equip_at(6)).unwrap().duration, 0);
    let msgs = w.h.tcp.drain().await;
    assert_eq!(
        kinds(&msgs),
        ["0x34/0x00", "0x12", "0x08/0x00", "0x13/0x02"],
        "the broken weapon's HP bonus goes"
    );
    assert!(w.player().combat.attack_power < armed);
}

/// `Repair Hammer` (Phase 4 Task 37): every worn item gets its s2c 0x34/0x00 with the maximum, a weapon
/// that was broken counts again, and no database job is queued: the save writes both.
#[tokio::test]
async fn a_repair_of_the_worn_items_writes_their_durations_and_the_stats() {
    let mut w = wire().await;
    w.set_items(&[(equip_at(6), ItemInstance::plain(ItemSerial(1), SWORD, 1, 0))]);
    w.h.tcp.drain().await;
    let broken = w.player().combat.attack_power;
    let player = w.h.viewer;
    let repair = Effect::RepairWorn {
        player,
        percent: 100,
    };
    w.h.instance.apply(&mut vec![repair.clone()]);
    w.h.tick();
    let msgs = w.h.tcp.drain().await;
    assert_eq!(
        kinds(&msgs),
        ["0x34/0x00", "0x12", "0x08/0x00", "0x13/0x02"]
    );
    assert_eq!(
        msgs[0],
        TcpMessage::ItemDurabilityUpdateSelf(w.player().durability_update(equip_at(6)).unwrap())
    );
    assert_eq!(
        w.player().inventory.get(equip_at(6)).unwrap().duration,
        1000
    );
    assert!(w.player().combat.attack_power > broken);
    w.no_job();
    // Nothing misses durability: nothing is sent.
    w.h.instance.apply(&mut vec![repair]);
    w.h.tick();
    assert!(w.h.tcp.drain().await.is_empty());
}

/// c2s 0x03/0x0a is answered with s2c 0x13/0x02 (six of six logins of the official session
/// 2026-12-12; G-P1-31).
// covers: tcp:0x03:actor_self_setup_complete
#[tokio::test]
async fn setup_complete_is_answered_with_the_stat_snapshot() {
    let mut w = wire().await;
    let actor_id = w.player().actor_id.get();
    w.h.send_tcp(TcpMessage::ActorSelfSetupComplete(ActorSelfSetupComplete {
        selector: 0,
        actor_id,
    }));
    let msgs = w.h.tcp.drain().await;
    assert_eq!(kinds(&msgs), ["0x13/0x02"]);
    let TcpMessage::CharStateAttrDelta(stats) = &msgs[0] else {
        panic!()
    };
    assert_eq!(stats, &w.player().ability_values().unwrap());
}

// ================================================================================ codecs

/// R-PROTO-8: what the player writes round-trips, and every truncation is refused; the client
/// requests decode, and a cut one is refused.
// covers: tcp:0x34:item_durability_update_actor
#[test]
fn the_records_roundtrip_and_truncations_are_refused() {
    let mut p = common::player(&common::warrior_row(), 1);
    p.inventory
        .place(
            equip_at(6),
            ItemInstance::plain(ItemSerial(5), SWORD, 1, 777),
            false,
        )
        .unwrap();
    p.inventory
        .place(
            inv(4),
            ItemInstance::plain(ItemSerial(6), RING, 1, 1),
            false,
        )
        .unwrap();
    let actor: ItemDurabilityUpdateActor = p.durability_update_actor(equip_at(6)).unwrap();
    assert_eq!(
        (
            actor.actor_id,
            actor.slot_index,
            actor.durability,
            actor.slot_type
        ),
        (p.actor_id.get(), 6, 777, 2)
    );
    let own = p.durability_update(inv(4)).unwrap();
    assert_eq!((own.slot_index, own.durability, own.slot_type), (4, 1, 1));
    let msgs = [
        (
            Dir::S2C,
            TcpMessage::EquipItemResult(
                p.equip_result(inv(3), EquipmentType::WeaponRight).unwrap(),
            ),
        ),
        (
            Dir::S2C,
            TcpMessage::UnequipItemResult(p.unequip_result(inv(4)).unwrap()),
        ),
        (Dir::S2C, TcpMessage::ItemDurabilityUpdateSelf(own)),
        (Dir::S2C, TcpMessage::ItemDurabilityUpdateActor(actor)),
        (
            Dir::C2S,
            TcpMessage::SendEquipItem(SendEquipItem {
                inv_index: 26,
                equip_type: EquipmentType::None,
            }),
        ),
        (
            Dir::C2S,
            TcpMessage::SendUnequipItem(SendUnequipItem {
                item_id: SWORD.0,
                equip_slot_type: EquipmentType::Feet,
            }),
        ),
    ];
    for (dir, msg) in msgs {
        let mut bytes = Vec::new();
        msg.encode(&mut bytes).unwrap();
        assert_eq!(decode_tcp(dir, &bytes).unwrap(), msg);
        for cut in 1..bytes.len() {
            assert!(
                decode_tcp(dir, &bytes[..cut]).is_err(),
                "{msg:?} cut at {cut}"
            );
        }
    }
    // A slot type the enum does not hold is refused (R-PROTO-7).
    let mut bytes = Vec::new();
    TcpMessage::SendUnequipItem(SendUnequipItem {
        item_id: 1,
        equip_slot_type: EquipmentType::Feet,
    })
    .encode(&mut bytes)
    .unwrap();
    *bytes.last_mut().unwrap() = 250;
    assert!(decode_tcp(Dir::C2S, &bytes).is_err());
}
