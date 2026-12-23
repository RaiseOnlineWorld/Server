//! The repair request end to end: its gold, a pending exchange's gold, and the level NPC it needs.

use super::*;

/// A repair at an NPC: the duration back to the maximum, the price `GetNeedRepairGold` taken as a
/// Consume with a gold row `ItemRepair`, s2c 0x34/0x00 for the slot and `ChangeGoldClinetSend`
/// (Type 1, the price, the balance; G-P3-63).
#[tokio::test]
async fn repair_costs_gold_and_restores_durability() {
    let mut w = wire().await;
    w.set_items(&[(
        equip_at(6),
        ItemInstance::plain(ItemSerial(1), SWORD, 1, 500),
    )]);
    w.h.tcp.drain().await;
    let price = repair_price(Gold(38_400), 500, 1000);
    assert!(price.0 > 0, "vacuum guard: {price:?}");
    let player = w.player().clone();
    let limits = w.h.instance.txn_limits(w.h.viewer).unwrap();
    let mark = w.h.client.delivered.len();
    let mut effects = equipment::repair(&player, w.h.viewer, equip_at(6), &w.content, &limits, CAP);
    w.h.instance.apply(&mut effects);
    w.h.tick();
    let p = w.player();
    assert_eq!(p.inventory.get(equip_at(6)).unwrap().duration, 1000);
    assert_eq!(p.gold, Gold(100_000 - price.0));
    assert_eq!(
        gold_changes(&w, mark),
        [(
            1,
            u64::try_from(price.0).unwrap(),
            u64::try_from(100_000 - price.0).unwrap()
        )]
    );
    let msgs = w.h.tcp.drain().await;
    let updates: Vec<ItemDurabilityUpdateSelf> = msgs
        .iter()
        .filter_map(|m| match m {
            TcpMessage::ItemDurabilityUpdateSelf(u) => Some(u.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(updates.len(), 1);
    assert_eq!(
        (
            updates[0].slot_index,
            updates[0].durability,
            updates[0].slot_type
        ),
        (6, 1000, 2)
    );
    let job = w.next_job();
    assert!(matches!(
        job.record.ops[..],
        [ItemOpRecord::SetDuration { to: 1000, .. }]
    ));
    assert_eq!(job.record.gold.map(|g| g.delta.get()), Some(-price.0));
    assert_eq!(job.record.log.len(), 1, "the gold row");
    job.done.send(Ok(())).unwrap();
    // Nothing missing: nothing to repair, no answer, no job.
    let player = w.player().clone();
    let mut effects = equipment::repair(&player, w.h.viewer, equip_at(6), &w.content, &limits, CAP);
    assert!(effects.is_empty());
    w.h.instance.apply(&mut effects);
    w.no_job();
}

/// A repair the player cannot pay is refused, never clamped: the planner answers `NotEnoughGold`
/// for a purse one short of the price, and the same repair goes through with the price in hand.
#[tokio::test]
async fn repair_without_enough_gold_is_refused() {
    let mut w = wire().await;
    w.set_items(&[(inv(4), ItemInstance::plain(ItemSerial(1), SWORD, 1, 0))]);
    let price = repair_price(Gold(38_400), 0, 1000);
    w.h.instance.player_mut(w.h.viewer).unwrap().gold = Gold(price.0 - 1);
    let player = w.player().clone();
    assert!(
        price.0 > 1 && player.gold.0 < price.0,
        "vacuum guard: {price:?} against {:?}",
        player.gold
    );
    let limits = w.h.instance.txn_limits(w.h.viewer).unwrap();
    assert_eq!(
        plan_repair(&w, &player, inv(4), price).err(),
        Some(TxnError::NotEnoughGold)
    );
    assert!(equipment::repair(&player, w.h.viewer, inv(4), &w.content, &limits, CAP).is_empty());
    w.h.instance.player_mut(w.h.viewer).unwrap().gold = price;
    let player = w.player().clone();
    assert_eq!(
        equipment::repair(&player, w.h.viewer, inv(4), &w.content, &limits, CAP).len(),
        1,
        "the price in hand pays"
    );
}

/// Gold a pending exchange holds back pays no repair (`check_gold` subtracts the reserve): the
/// purse alone would pay, the purse less the held 1000 would not.
#[tokio::test]
async fn repair_against_gold_held_by_a_pending_exchange_is_refused() {
    let mut w = wire().await;
    w.set_items(&[(
        equip_at(6),
        ItemInstance::plain(ItemSerial(1), SWORD, 1, 500),
    )]);
    let price = repair_price(Gold(38_400), 500, 1000);
    let purse = Gold(price.0 + 500);
    w.h.instance.player_mut(w.h.viewer).unwrap().gold = purse;
    let player = w.player().clone();
    assert!(
        plan_repair(&w, &player, equip_at(6), price).is_ok(),
        "vacuum guard: the purse pays without the exchange"
    );
    let pending = pending_purchase(&mut w, -1000);
    assert_eq!(
        w.player().gold,
        purse,
        "the exchange holds the gold back, it took none"
    );
    let player = w.player().clone();
    assert_eq!(
        plan_repair(&w, &player, equip_at(6), price).err(),
        Some(TxnError::NotEnoughGold)
    );
    let limits = w.h.instance.txn_limits(w.h.viewer).unwrap();
    assert!(
        equipment::repair(&player, w.h.viewer, equip_at(6), &w.content, &limits, CAP).is_empty()
    );
    drop(pending);
}

/// The planner's answer to a repair of `at` for `price` to the sword's maximum.
fn plan_repair(
    w: &Wire,
    player: &Player,
    at: SlotRef,
    price: Gold,
) -> Result<ro_game::item::ItemTxn, TxnError> {
    plan(
        &player.inventory,
        player.gold,
        &w.content.items,
        &w.h.instance.txn_limits(w.h.viewer).unwrap(),
        TxnRequest {
            id: TxnId::DRAFT,
            character: player.character,
            action: TxnAction::Repair {
                at,
                to: 1000,
                price,
            },
        },
    )
}

/// `ChangeGoldClinetSend` (Type, newGold, CurrentGold) the client got on its pawn after `mark`.
fn gold_changes(w: &Wire, mark: usize) -> Vec<(u8, u64, u64)> {
    w.h.calls_since::<ro_protocol::rpcs::modular_player_character_c::ChangeGoldClinetSendParams>(
        mark,
        w.h.pawn_channel(),
    )
    .into_iter()
    .map(|c| {
        (
            c.type_value.unwrap_or(0),
            c.new_gold.unwrap_or(0),
            c.current_gold.unwrap_or(0),
        )
    })
    .collect()
}

/// The repairing merchant of the level (`remote::npc_seed`: Althea 7111, type 21), 5 m east of the
/// viewer, and a quest NPC (Agatha 7114, type 0) 3 m north.
const MERCHANT: &str = "AltheaPotionMerchant3";
const QUEST: &str = "AgathaQuest";

/// Dorion's level with [`MERCHANT`], [`QUEST`] and the WorldSettings.
fn repair_setup() -> ro_game::zone::world_actors::ZoneSetup {
    use glam::Vec3;
    let content = common::content_builder(common::dorion())
        .level_actor(
            common::DORION_LEVEL,
            remote::placed(
                MERCHANT,
                ro_protocol::udp::NPC_C.name,
                Some(7111),
                remote::VIEWER + Vec3::X * 500.0,
            ),
        )
        .level_actor(
            common::DORION_LEVEL,
            remote::placed(
                QUEST,
                ro_protocol::udp::NPC_C.name,
                Some(7114),
                remote::VIEWER + Vec3::Y * 300.0,
            ),
        )
        .level_actor(
            common::DORION_LEVEL,
            ro_content::LevelActor {
                placement: None,
                ..remote::placed(
                    remote::WORLD_SETTINGS,
                    ro_protocol::udp::WORLD_SETTINGS.name,
                    None,
                    Vec3::ZERO,
                )
            },
        )
        .npc_init_seed(remote::npc_seed(7111))
        .npc_init_seed(remote::npc_seed(7114))
        .build()
        .unwrap();
    ro_game::zone::world_actors::ZoneSetup::from_content(
        &content,
        ro_util::ZoneId(common::DORION),
        1,
        None,
        remote::NPC_IDS,
        ro_game::instance::ActorIdRange {
            first: 1_000_000,
            last: 1_000_999,
        },
    )
    .unwrap()
}

/// The client's reference to the level actor `name` (its NetGUID in the instance's cache).
fn npc_ref(h: &Harness, name: &str) -> ro_protocol::ue::ObjectRef {
    let cache = h.instance.zone().unwrap().netguids();
    (1..=100_000u64)
        .map(ro_net_ue::NetGuid)
        .find(|guid| {
            cache
                .lookup(*guid)
                .and_then(|object| object.path.as_ref())
                .is_some_and(|path| path.name.to_text().ok().as_deref() == Some(name))
        })
        .map(|guid| ro_protocol::ue::ObjectRef::new(guid.0))
        .unwrap_or_else(|| panic!("{name} is not in the cache"))
}

/// `EquipItemRepair` of the weapon slot at `npc`, in one tick.
fn send_equip_repair(w: &mut Wire, npc: ro_protocol::ue::ObjectRef) {
    let pawn = w.h.pawn_channel();
    let bunch = w.h.client.actor_calls(
        pawn,
        true,
        &[ue_client::call(
            &ro_protocol::rpcs::modular_player_character_c::EquipItemRepairParams {
                equip_slot_index: Some(EquipmentType::WeaponRight),
                npc: Some(npc),
            },
            &ro_protocol::udp::MODULAR_PLAYER_CHARACTER_C,
        )],
    );
    w.h.send(&[bunch]);
}

/// `EquipItemRepair` and `InventoryRepair` through the UDP session and the NPC interaction gate at
/// the merchant 5 m away: each restores the duration of its slot (the equipment slot
/// `equipSlotIndex`, the inventory slot `SlotIndex`), takes its price and answers s2c 0x34/0x00
/// and `ChangeGoldClinetSend(1, price, balance)` (G-P3-58, G-P3-60, G-P3-63).
// covers: rpc:ModularPlayerCharacter_C.EquipItemRepair rpc:ModularPlayerCharacter_C.InventoryRepair
#[tokio::test]
async fn repairs_at_a_level_npc_go_through_the_udp_session() {
    let mut w = wire_at(repair_setup(), false).await;
    w.set_items(&[
        (
            equip_at(6),
            ItemInstance::plain(ItemSerial(1), SWORD, 1, 500),
        ),
        (inv(4), ItemInstance::plain(ItemSerial(2), SWORD, 1, 250)),
    ]);
    w.h.tcp.drain().await;
    let npc = npc_ref(&w.h, MERCHANT);
    let equip_price = repair_price(Gold(38_400), 500, 1000);
    let mark = w.h.client.delivered.len();
    send_equip_repair(&mut w, npc.clone());
    assert_eq!(
        w.player().inventory.get(equip_at(6)).unwrap().duration,
        1000
    );
    let after_first = 100_000 - equip_price.0;
    assert_eq!(w.player().gold, Gold(after_first));
    assert_eq!(
        gold_changes(&w, mark),
        [(
            1,
            u64::try_from(equip_price.0).unwrap(),
            u64::try_from(after_first).unwrap()
        )]
    );
    assert_eq!(kinds(&w.h.tcp.drain().await), ["0x34/0x00"]);
    w.next_job().done.send(Ok(())).unwrap();
    let inventory_price = repair_price(Gold(38_400), 250, 1000);
    let pawn = w.h.pawn_channel();
    let mark = w.h.client.delivered.len();
    let bunch = w.h.client.actor_calls(
        pawn,
        true,
        &[ue_client::call(
            &ro_protocol::rpcs::modular_player_character_c::InventoryRepairParams {
                slot_index: Some(4),
                npc: Some(npc),
            },
            &ro_protocol::udp::MODULAR_PLAYER_CHARACTER_C,
        )],
    );
    w.h.send(&[bunch]);
    assert_eq!(w.player().inventory.get(inv(4)).unwrap().duration, 1000);
    let after_second = after_first - inventory_price.0;
    assert_eq!(w.player().gold, Gold(after_second));
    assert_eq!(
        gold_changes(&w, mark),
        [(
            1,
            u64::try_from(inventory_price.0).unwrap(),
            u64::try_from(after_second).unwrap()
        )]
    );
    w.next_job().done.send(Ok(())).unwrap();
    assert_eq!(w.violations("unexpected_message"), 0.0);
}

/// The NPC interaction gate refuses a repair: farther than `NpcInteractionRangeCm` (1100 cm) from
/// the merchant, silently (normal play); at an NPC that does not repair (the quest NPC, type 0),
/// recorded (R-SEC-3). Nothing changes either way.
#[tokio::test]
async fn repair_beyond_reach_or_at_a_quest_npc_is_refused() {
    let mut w = wire_at(repair_setup(), false).await;
    w.set_items(&[(
        equip_at(6),
        ItemInstance::plain(ItemSerial(1), SWORD, 1, 500),
    )]);
    w.h.tcp.drain().await;
    let merchant = npc_ref(&w.h, MERCHANT);
    let quest = npc_ref(&w.h, QUEST);
    let home = w.player().unit.position;
    // 20 m east of its place: 15 m from the merchant, beyond the 11 m.
    w.h.instance.player_mut(w.h.viewer).unwrap().unit.position = home + glam::Vec3::X * 2000.0;
    send_equip_repair(&mut w, merchant.clone());
    assert_eq!(w.player().inventory.get(equip_at(6)).unwrap().duration, 500);
    w.no_job();
    assert_eq!(
        w.violations("unexpected_message"),
        0.0,
        "out of reach is normal play"
    );
    w.h.instance.player_mut(w.h.viewer).unwrap().unit.position = home;
    send_equip_repair(&mut w, quest);
    assert_eq!(w.player().inventory.get(equip_at(6)).unwrap().duration, 500);
    w.no_job();
    assert_eq!(w.violations("unexpected_message"), 1.0);
    // Vacuum guard: back at the merchant the same request is served.
    send_equip_repair(&mut w, merchant);
    assert_eq!(
        w.player().inventory.get(equip_at(6)).unwrap().duration,
        1000
    );
    w.next_job().done.send(Ok(())).unwrap();
}

/// A repair whose NPC is no placed NPC of the level is refused by the gate and recorded.
#[tokio::test]
async fn repair_without_an_npc_of_the_level_is_refused() {
    let mut w = wire().await;
    w.set_items(&[(
        equip_at(6),
        ItemInstance::plain(ItemSerial(1), SWORD, 1, 500),
    )]);
    send_equip_repair(&mut w, ro_protocol::ue::ObjectRef::new(424_242));
    assert_eq!(w.player().inventory.get(equip_at(6)).unwrap().duration, 500);
    w.no_job();
    assert_eq!(w.violations("unexpected_message"), 1.0);
}

/// The official `ItemRepair` (0x14579BCF0) refuses the kinds 252 (costumes), 255 (what is left are uses
/// or hours) and 91 to 94 (accessories): nothing changes, nothing is paid and nothing is answered. Else
/// an NPC would refill a used scroll or potion pack (final review I-1).
#[tokio::test]
async fn an_npc_repairs_no_uses_no_costume_and_no_accessory() {
    let mut w = wire().await;
    let limits = w.h.instance.txn_limits(w.h.viewer).unwrap();
    let mut repaired = Vec::new();
    for kind in KINDS {
        let item = ItemId(KIND_BASE + kind * 1000);
        w.set_items(&[(inv(4), ItemInstance::plain(ItemSerial(1), item, 1, 10))]);
        w.h.tcp.drain().await;
        let player = w.player().clone();
        let mut effects = equipment::repair(&player, w.h.viewer, inv(4), &w.content, &limits, CAP);
        if effects.is_empty() {
            assert!(w.h.tcp.drain().await.is_empty(), "{kind}");
            continue;
        }
        w.h.instance.apply(&mut effects);
        let left = w.player().inventory.get(inv(4)).unwrap().duration;
        assert_eq!(left, 1000, "{kind}");
        w.next_job().done.send(Ok(())).unwrap();
        w.h.tick();
        repaired.push(kind);
    }
    assert_eq!(repaired, [90, 95, 210]);
    w.no_job();
}
