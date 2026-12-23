//! The equip and unequip requests end to end: the move and its answer, the swap, the stat and weight
//! push, the HP clamp, the refused slots, the pending exchanges and the observers' visual.

use super::*;

/// c2s 0x29/0x01 with `None` (a double click): the sword moves from inventory slot 1 to its slot
/// (6), answered with s2c 0x29/0x01 (the emptied inventory slot with its number, the equipped
/// item), written behind as one Rearrange.
// covers: tcp:0x29:send_equip_item tcp:0x29:equip_item_result
#[tokio::test]
async fn equip_moves_the_item_and_answers_success() {
    let mut w = wire().await;
    w.equip(1, EquipmentType::None);
    assert_eq!(w.worn(), [(6, SWORD.0)]);
    assert_eq!(w.held(), [(2, RING.0), (3, CAPE.0)]);
    let msgs = w.h.tcp.drain().await;
    let results = equip_results(&msgs);
    assert_eq!(results.len(), 1);
    let r = &results[0];
    assert!(!r.skip_inventory_write);
    assert_eq!(
        (
            r.inventory_slot_item.item_num,
            r.inventory_slot_item.slot_number,
            r.inventory_slot_item.serial_num
        ),
        (0, 1, 0),
        "the emptied slot carries its number (frames 16722, 17028)"
    );
    assert_eq!(
        (
            r.equipped_item.item_num,
            r.equipped_item.slot_number,
            r.equipped_item.duration,
            r.equipped_item.serial_num
        ),
        (SWORD.0, 6, 900, 1)
    );
    let job = w.next_job();
    assert!(matches!(
        job.record.ops[..],
        [ItemOpRecord::Move { serial: 1, .. }]
    ));
    assert!(
        job.record.log.is_empty(),
        "a Rearrange writes no economy row"
    );
    job.done.send(Ok(())).unwrap();
}

/// Equip into a filled slot: the two items change places; the answer's inventory record is the
/// item that came out.
#[tokio::test]
async fn equip_into_a_filled_slot_swaps() {
    let mut w = wire().await;
    w.set_items(&[
        (inv(1), ItemInstance::plain(ItemSerial(1), SWORD, 1, 900)),
        (
            equip_at(6),
            ItemInstance::plain(ItemSerial(9), SWORD, 1, 10),
        ),
    ]);
    w.h.tcp.drain().await;
    w.equip(1, EquipmentType::WeaponRight);
    let worn = w.player().inventory.get(equip_at(6)).unwrap();
    assert_eq!((worn.serial.0, worn.duration), (1, 900));
    assert_eq!(w.player().inventory.get(inv(1)).unwrap().serial.0, 9);
    let r = &equip_results(&w.h.tcp.drain().await)[0];
    assert_eq!(
        (
            r.inventory_slot_item.item_num,
            r.inventory_slot_item.serial_num
        ),
        (SWORD.0, 9)
    );
    assert!(matches!(
        w.next_job().record.ops[..],
        [ItemOpRecord::Swap { .. }]
    ));
}

/// An equip changes the derived values: 0x12, the visual, 0x29/0x01, 0x08/0x00 (the maximum HP
/// moved), 0x13/0x02, in this order and in the request's tick (the official order, K99); the
/// maximum weight follows the sword's STR.
// covers: tcp:0x13:char_state_attr_delta tcp:0x12:item_weight_update
#[tokio::test]
async fn equip_pushes_stats_and_weight_in_the_same_tick() {
    let mut w = wire().await;
    let before = w.player().clone();
    w.equip(1, EquipmentType::None);
    let msgs = w.h.tcp.drain().await;
    assert_eq!(
        kinds(&msgs),
        ["0x12", "0x29/0x02", "0x29/0x01", "0x08/0x00", "0x13/0x02"]
    );
    let p = w.player();
    assert_eq!(p.unit.max_health, before.unit.max_health + 50);
    assert_eq!(p.weight.maximum, before.weight.maximum + 5 * 50);
    assert_eq!(p.combat.item_bonus.strength, 5);
    assert!(p.combat.attack_power > before.combat.attack_power);
    let TcpMessage::CharStateAttrDelta(stats) = &msgs[4] else {
        panic!()
    };
    assert_eq!(
        (stats.max_hp, stats.max_weight, stats.str_stats_item_bonus),
        (
            u32::try_from(p.unit.max_health).unwrap(),
            u32::try_from(p.weight.maximum).unwrap(),
            5
        )
    );
    assert_eq!(
        stats.attributes.len(),
        1,
        "ItemMaxHp only: the non-zero item sums"
    );
    let TcpMessage::ItemWeightUpdate(weight) = &msgs[0] else {
        panic!()
    };
    // The official 0x12 of an equip (K33): the sword counted a second time and the maximum before
    // the recalc (frames 16722, 17452 of the official session 2026-12-12; register row).
    assert_ne!(
        before.weight.maximum, p.weight.maximum,
        "vacuum guard: the sword's STR moved the maximum"
    );
    assert_eq!(
        before.weight.carried, p.weight.carried,
        "the sword only moved"
    );
    assert_eq!(
        (weight.item_weight, weight.max_weight),
        (
            u32::try_from(p.weight.carried + SWORD_WEIGHT).unwrap(),
            u32::try_from(before.weight.maximum).unwrap()
        )
    );
}

/// Taking off an item that raised the maximum HP lowers it, and the current HP is clamped before
/// it is pushed (Review Focus 5): 0x12, 0x29/0x03, the visual, 0x08/0x00, 0x13/0x02.
// covers: tcp:0x29:send_unequip_item tcp:0x29:unequip_item_result
#[tokio::test]
async fn unequip_lowering_max_hp_clamps_current_hp() {
    let mut w = wire().await;
    w.set_items(&[(
        equip_at(6),
        ItemInstance::plain(ItemSerial(1), SWORD, 1, 900),
    )]);
    w.h.tcp.drain().await;
    let full = w.player().unit.max_health;
    let maximum_before = w.player().weight.maximum;
    assert_eq!(w.player().unit.health, full);
    w.unequip(SWORD, EquipmentType::WeaponRight);
    assert_eq!(w.held(), [(0, SWORD.0)], "the first free inventory slot");
    let p = w.player();
    assert_eq!(p.unit.max_health, full - 50);
    assert_eq!(p.unit.health, full - 50, "clamped to the new maximum");
    let (carried, maximum) = (p.weight.carried, p.weight.maximum);
    let msgs = w.h.tcp.drain().await;
    assert_eq!(
        kinds(&msgs),
        ["0x12", "0x29/0x03", "0x29/0x02", "0x08/0x00", "0x13/0x02"]
    );
    // The official 0x12 of an unequip: the weight once, the maximum before the recalc (frames
    // 17375, 17535: 19350 while the frame's 0x13/0x02 has 18900).
    assert_ne!(maximum_before, maximum, "vacuum guard: the maximum moved");
    let TcpMessage::ItemWeightUpdate(weight) = &msgs[0] else {
        panic!()
    };
    assert_eq!(
        (weight.item_weight, weight.max_weight),
        (
            u32::try_from(carried).unwrap(),
            u32::try_from(maximum_before).unwrap()
        )
    );
    let TcpMessage::UnequipItemResult(UnequipItemResult { returned_item }) = &msgs[1] else {
        panic!()
    };
    assert_eq!(
        (
            returned_item.item_num,
            returned_item.slot_number,
            returned_item.duration
        ),
        (SWORD.0, 0, 900)
    );
    let TcpMessage::PartyMemberHpUpdate(hp) = &msgs[3] else {
        panic!()
    };
    assert_eq!(
        (hp.max_hp, hp.hp),
        (
            u32::try_from(full - 50).unwrap(),
            u32::try_from(full - 50).unwrap()
        )
    );
    // An unequip of an item that is not worn there is refused and recorded.
    w.unequip(SWORD, EquipmentType::WeaponRight);
    assert!(w.h.tcp.drain().await.is_empty());
    assert_eq!(w.violations("unexpected_message"), 1.0);
}

/// A refusal of the rules is answered with nothing; an unmapped slot code is also recorded (D-3).
#[tokio::test]
async fn wrong_slot_and_unmapped_code_get_no_answer() {
    let mut w = wire().await;
    w.equip(1, EquipmentType::Head);
    w.equip(3, EquipmentType::None);
    assert!(w.worn().is_empty());
    assert!(w.h.tcp.drain().await.is_empty(), "no answer (R3-02)");
    w.no_job();
    assert_eq!(
        w.violations("unexpected_message"),
        1.0,
        "only the unmapped code"
    );
    // An index outside the inventory is malformed.
    w.equip(32, EquipmentType::None);
    assert_eq!(w.violations("malformed_packet"), 1.0);
}

/// `items.permissive_equip` (K102, D-3): any item into any requested equipment slot, but the slot
/// must be one of the 40 (range-checked); `None` still needs a verified slot code.
#[tokio::test]
async fn permissive_switch_accepts_only_range_checked_slots() {
    let mut w = wire_with(true).await;
    w.equip(3, EquipmentType::CospWings);
    assert_eq!(w.worn(), [(14, CAPE.0)], "the unmapped cape is accepted");
    w.next_job().done.send(Ok(())).unwrap();
    w.equip(1, EquipmentType::ArrowSlot);
    assert_eq!(w.worn(), [(14, CAPE.0)], "108 is no equipment slot");
    w.no_job();
    w.equip(2, EquipmentType::None);
    assert_eq!(
        w.worn(),
        [(9, RING.0), (14, CAPE.0)],
        "None: the verified code"
    );
    let counted = w
        .metrics
        .render()
        .lines()
        .any(|l| l.starts_with("ro_permissive_equips_total"));
    assert!(counted, "every permissive accept is counted");
}

/// Final review B m-1: an equip planned before an exchange of the same tick started (a purchase
/// applied earlier in the pass) is judged again at apply: refused, no answer, nothing moves.
#[tokio::test]
async fn an_equip_applied_after_a_same_tick_exchange_is_refused() {
    let mut w = wire().await;
    let player = w.player().clone();
    let limits = w.h.instance.txn_limits(w.h.viewer).unwrap();
    let request = SendEquipItem {
        inv_index: 1,
        equip_type: EquipmentType::None,
    };
    let equip = equipment::equip_request(
        &player,
        w.h.viewer,
        &request,
        &w.content.items,
        &limits,
        false,
    );
    assert!(!equip.is_empty(), "vacuum guard: the equip is planned");
    let mut effects = vec![Effect::ItemTxn {
        player: w.h.viewer,
        txn: purchase(&w, -10),
    }];
    effects.extend(equip);
    w.h.tcp.drain().await;
    w.h.instance.apply(&mut effects);
    w.h.tick();
    assert!(
        w.player().has_pending_txn(),
        "vacuum guard: the exchange waits"
    );
    assert!(w.worn().is_empty(), "the equip was refused at apply");
    assert!(equip_results(&w.h.tcp.drain().await).is_empty());
    let pending = w.next_job();
    w.no_job();
    drop(pending);
}

/// While an exchange of the player waits for its commit, an equipment change is refused (it could
/// lower the maximum weight a pending purchase reserved): no answer, nothing changes.
#[tokio::test]
async fn equip_during_a_pending_exchange_is_refused() {
    let mut w = wire().await;
    let pending = pending_purchase(&mut w, -10);
    w.h.tcp.drain().await;
    w.equip(1, EquipmentType::None);
    assert!(w.worn().is_empty());
    assert!(equip_results(&w.h.tcp.drain().await).is_empty());
    w.no_job();
    drop(pending);
}

/// The visual of an equip reaches the players that see the player (Phase 2 writer, owner and
/// observers): here the viewer observes another player whose equip is applied.
// covers: tcp:0x29:equip_item_visual_multicast
#[tokio::test]
async fn observers_receive_the_visual() {
    let mut w = wire().await;
    let at = w.h.viewer_at() + glam::Vec3::X * 300.0;
    let (subject, _) = w.h.subject(at);
    w.h.update();
    {
        let p = w.h.instance.player_mut(subject).unwrap();
        p.inventory = Inventory::new();
        p.inventory
            .place(
                inv(0),
                ItemInstance::plain(ItemSerial(77), SWORD, 1, 900),
                false,
            )
            .unwrap();
    }
    w.h.tcp.drain().await;
    let player = w.h.instance.player(subject).unwrap().player.clone();
    let limits = w.h.instance.txn_limits(subject).unwrap();
    let mut effects = equipment::equip_request(
        &player,
        subject,
        &SendEquipItem {
            inv_index: 0,
            equip_type: EquipmentType::None,
        },
        &w.content.items,
        &limits,
        false,
    );
    assert_eq!(effects.len(), 1, "vacuum guard: the equip is planned");
    w.h.instance.apply(&mut effects);
    w.h.tick();
    let msgs = w.h.tcp.drain().await;
    let visuals: Vec<_> = msgs
        .iter()
        .filter_map(|m| match m {
            TcpMessage::EquipItemVisualMulticast(v) => Some(v.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(visuals.len(), 1, "{:?}", kinds(&msgs));
    assert_eq!(
        (
            visuals[0].actor_id,
            visuals[0].item_id,
            visuals[0].equip_slot_type
        ),
        (player.actor_id.get(), SWORD.0, EquipmentType::WeaponRight)
    );
    assert!(
        equip_results(&msgs).is_empty(),
        "the result is the owner's alone"
    );
}

/// Phase 4 Task 20 M-6: the dead and a stall keeper neither equip nor take off; a sitting player does.
#[tokio::test]
async fn the_dead_and_a_stall_keeper_change_no_equipment() {
    use ro_protocol::enums::{MerchantState, PlayerResHpType};
    type Change = fn(&mut Player);
    let changes: [(&str, Change, bool); 4] = [
        (
            "dead",
            |p| p.activity.posture = PlayerResHpType::PlayerUserDead,
            false,
        ),
        (
            "stall",
            |p| p.activity.merchant = MerchantState::MerchantStateSelling,
            false,
        ),
        (
            "sitting",
            |p| p.activity.posture = PlayerResHpType::PlayerUserSitdown,
            true,
        ),
        (
            "fishing",
            |p| p.activity.posture = PlayerResHpType::PlayerUserIsFish,
            true,
        ),
    ];
    for (what, change, allowed) in changes {
        let mut w = wire().await;
        change(w.h.instance.player_mut(w.h.viewer).unwrap());
        w.equip(1, EquipmentType::WeaponRight);
        assert_eq!(w.worn().len(), usize::from(allowed), "{what}: equip");
        let mut w = wire().await;
        w.equip(1, EquipmentType::WeaponRight);
        w.next_job().done.send(Ok(())).unwrap();
        w.h.tick();
        assert_eq!(w.worn(), [(6, SWORD.0)], "vacuum guard");
        change(w.h.instance.player_mut(w.h.viewer).unwrap());
        w.unequip(SWORD, EquipmentType::WeaponRight);
        assert_eq!(w.worn().len(), usize::from(!allowed), "{what}: unequip");
        assert_eq!(w.violations("unexpected_message"), 0.0, "{what}");
    }
}
