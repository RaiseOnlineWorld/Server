//! Consumed pieces through the saves (never per use), the start items and the save interval.

use super::*;

/// A magic the test content does not hold: its landing has no cooldown, no MP and no effect.
const NO_MAGIC: ro_content::MagicId = ro_content::MagicId(1);

/// The landing of a cast whose item is `count` pieces of `item` from the lowest free stacks (a
/// potion's or an arrow's use, K173 (1)).
pub fn cast_item_landing(id: PlayerId, item: i32, count: u32, at: std::time::Instant) -> Effect {
    Effect::CastLanding(Box::new(ro_game::magic::Landing {
        caster: UnitRef::Player(id),
        magic: NO_MAGIC,
        at,
        mana_cost: 0,
        item: Some(ro_game::magic::landing::LandingItem {
            player: id,
            item: ItemId(item),
            count,
            slot: None,
            records_at: 0,
        }),
        buff_gate: None,
        revives_caster: false,
        effects: Vec::new(),
        open_cast: None,
        release: false,
    }))
}

/// The potions of `character` the database holds: (serial, container, slot, pieces).
fn stored_potions(f: &Fixture, character: CharacterId) -> Vec<(i64, i16, i32, i32)> {
    f.characters
        .inner
        .held_items(character)
        .iter()
        .filter(|i| i.item_id == POTION)
        .map(|i| (i.serial, i.container, i.slot_number, i.amount))
        .collect()
}

fn potion_start(amount: i32) -> StartGrant {
    StartGrant {
        items: vec![StartItem {
            serial: 7003,
            item_id: POTION,
            container: INVENTORY,
            slot_number: 0,
            amount,
            duration: 0,
            item_flag: 0,
            expiration_hours: None,
        }],
        ..StartGrant::default()
    }
}

fn potion_content() -> Content {
    ContentBuilder::new(ro_util::ClientBuild::new("2026-12-04").unwrap())
        .zone(common::dorion())
        .class_coefficient(common::coefficient(
            ro_content::PlayerClass::Warlord,
            0.0026,
            0.0,
            0.003,
        ))
        .item(item(POTION, 1, 2))
        .build()
        .unwrap()
}

/// K173 (1): potions used in memory write nothing per use; the periodic save writes what was used
/// since the last write as one decrement, and the final save of every kind of leave (a logout, a
/// zone transfer, a disconnect, the K145 kick) writes the rest before the barrier opens, so the
/// next login loads it.
#[tokio::test(start_paused = true)]
async fn consumed_pieces_are_written_by_the_saves_never_per_use() {
    for reason in [
        LeaveReason::Logout,
        LeaveReason::Transfer,
        LeaveReason::Disconnected,
        LeaveReason::Kicked,
    ] {
        let f = fixture(potion_content());
        let (persist, _writer) = f.writer();
        let (mut instance, tx) = f.instance(persist).await;
        let (account, character) = f.account_with("Ali", potion_start(10)).await;
        let key = f.session(&account).await;
        let admission = f.admit(&account, &key, character).await;
        let admitted = admission.admission;
        let id = f.join(&mut instance, &tx, admission, &key).await.unwrap();
        for _ in 0..3 {
            instance.apply(&mut vec![cast_item_landing(id, POTION, 1, f.clock.now())]);
            instance.tick(f.clock.now());
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
        let held = &instance.player(id).unwrap().player;
        let pieces: u32 = held.inventory.all().map(|e| e.item.amount).sum();
        assert_eq!(pieces, 7, "{reason:?}: vacuum guard: used in memory");
        assert_eq!(
            stored_potions(&f, character),
            [(7003, INVENTORY, 0, 10)],
            "{reason:?}: no write per use"
        );
        // The periodic save writes the three as one decrement.
        f.clock.advance(SAVE_INTERVAL);
        instance.tick(f.clock.now());
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(
            stored_potions(&f, character),
            [(7003, INVENTORY, 0, 7)],
            "{reason:?}: the periodic save"
        );
        assert!(instance.player(id).unwrap().player.consumed().is_empty());
        // Two more, then the leave: its final save writes them before the next admission loads.
        for _ in 0..2 {
            instance.apply(&mut vec![cast_item_landing(id, POTION, 1, f.clock.now())]);
        }
        tx.send(leave(character, admitted, reason)).await.unwrap();
        instance.tick(f.clock.now());
        assert_eq!(instance.player_count(), 0, "{reason:?}");
        let key = f.session(&account).await;
        let again = completes(f.admit(&account, &key, character)).await;
        let loaded: Vec<(i64, i32)> = again
            .items
            .iter()
            .filter(|i| i.item_id == POTION)
            .map(|i| (i.serial, i.amount))
            .collect();
        assert_eq!(loaded, [(7003, 5)], "{reason:?}: the next login");
    }
}

/// K173 (1), K145: a move that carried the uses of its stack is answered with an unknown outcome:
/// the database may hold them, so they are not written again; the player is disconnected and its
/// final save writes the uses made after the move was queued, and only those.
#[tokio::test(start_paused = true)]
async fn an_unknown_outcome_leaves_the_carried_uses_to_the_database_and_the_final_save_writes_the_rest()
 {
    let f = fixture(potion_content());
    let (persist, mut jobs) = PersistHandle::unattached(NonZeroUsize::new(16).unwrap());
    let (mut instance, tx) = f.instance(persist).await;
    let (account, character) = f.account_with("Ali", potion_start(10)).await;
    let key = f.session(&account).await;
    let admission = f.admit(&account, &key, character).await;
    let id = f.join(&mut instance, &tx, admission, &key).await.unwrap();
    for _ in 0..3 {
        instance.apply(&mut vec![cast_item_landing(id, POTION, 1, f.clock.now())]);
    }
    let player = &instance.player(id).unwrap().player;
    let txn = ro_game::item::plan(
        &player.inventory,
        player.gold,
        &f.content.items,
        &instance.txn_limits(id).unwrap(),
        ro_game::item::TxnRequest {
            id: ro_game::item::TxnId::DRAFT,
            character: player.character,
            action: ro_game::item::TxnAction::Move {
                from: ro_game::item::SlotRef::new(Container::Inventory, 0).unwrap(),
                to: ro_game::item::SlotRef::new(Container::Inventory, 3).unwrap(),
            },
        },
    )
    .unwrap();
    instance.apply(&mut vec![Effect::ItemTxn { player: id, txn }]);
    let moved = loop {
        if let PersistJob::ItemTxn(job) = jobs.try_recv().expect("the move's job") {
            break job;
        }
    };
    let at = |slot_number| ro_db::Place {
        container: INVENTORY,
        slot_number,
    };
    assert_eq!(
        moved.record.carried,
        [ro_db::ItemDecrement {
            at: at(0),
            serial: 7003,
            by: 3
        }]
    );
    for _ in 0..2 {
        instance.apply(&mut vec![cast_item_landing(id, POTION, 1, f.clock.now())]);
    }
    moved
        .done
        .send(Err(ro_game::item::ItemTxnFailure::OutcomeUnknown))
        .unwrap();
    instance.tick(f.clock.now());
    assert_eq!(instance.player_count(), 0, "K145: disconnected");
    let saved = loop {
        match jobs.try_recv().expect("the final save") {
            PersistJob::FinalSave { snapshot, .. } => break snapshot,
            PersistJob::ItemTxn(job) => panic!("no transaction: {:?}", job.record),
            PersistJob::Snapshot(_)
            | PersistJob::NoticedSnapshot { .. }
            | PersistJob::Barrier { .. }
            | PersistJob::Quest(_)
            | PersistJob::Trade(_)
            | PersistJob::Social(_)
            | PersistJob::DetachedPoints { .. } => {}
        }
    };
    assert_eq!(
        saved.item_decrements,
        [ro_db::ItemDecrement {
            at: at(3),
            serial: 7003,
            by: 2
        }]
    );
}

/// K173 (1), fix round 1 I-3: a periodic snapshot the full queue refuses gives the uses it took
/// back to the ledger, so the next save carries them.
#[tokio::test(start_paused = true)]
async fn a_snapshot_the_queue_refuses_gives_its_uses_back_to_the_next_save() {
    let f = fixture(potion_content());
    let (persist, mut jobs) = PersistHandle::unattached(NonZeroUsize::new(1).unwrap());
    let (mut instance, tx) = f.instance(persist.clone()).await;
    let (account, character) = f.account_with("Ali", potion_start(10)).await;
    let key = f.session(&account).await;
    let admission = f.admit(&account, &key, character).await;
    let id = f.join(&mut instance, &tx, admission, &key).await.unwrap();
    for _ in 0..3 {
        instance.apply(&mut vec![cast_item_landing(id, POTION, 1, f.clock.now())]);
    }
    let kept = |instance: &Instance| -> Vec<(i64, u16, u32)> {
        instance
            .player(id)
            .unwrap()
            .player
            .consumed()
            .pending()
            .map(|c| (c.serial.0, c.at.index(), c.by))
            .collect()
    };
    assert_eq!(kept(&instance), [(7003, 0, 3)]);
    // The queue is full when the periodic save is due: the snapshot is refused.
    persist.try_enqueue(f.blocker(character).await).unwrap();
    f.clock.advance(SAVE_INTERVAL);
    instance.tick(f.clock.now());
    assert_eq!(kept(&instance), [(7003, 0, 3)], "given back");
    let Ok(PersistJob::Snapshot(blocker)) = jobs.try_recv() else {
        panic!("the blocker");
    };
    assert!(blocker.item_decrements.is_empty());
    assert!(
        jobs.try_recv().is_err(),
        "the refused snapshot was not queued"
    );
    // The next save carries them.
    f.clock.advance(SAVE_INTERVAL);
    instance.tick(f.clock.now());
    let Ok(PersistJob::Snapshot(next)) = jobs.try_recv() else {
        panic!("the next periodic save");
    };
    assert_eq!(
        next.item_decrements,
        [ro_db::ItemDecrement {
            at: ro_db::Place {
                container: INVENTORY,
                slot_number: 0,
            },
            serial: 7003,
            by: 3,
        }]
    );
    assert!(kept(&instance).is_empty());
}

/// K173 (1), fix round 1 I-2: the periodic save takes the uses while the database holds it back;
/// a sale of the partly used stack queued behind it waits in the character's order and meets the
/// stack as memory holds it once the save is written: the sale commits, and the database ends equal
/// to memory.
#[tokio::test(start_paused = true)]
async fn a_sale_queued_behind_a_held_save_meets_the_stack_as_memory_holds_it() {
    let f = fixture(potion_content());
    let (persist, _writer) = f.writer();
    let (mut instance, tx) = f.instance(persist).await;
    let (account, character) = f.account_with("Ali", potion_start(10)).await;
    let key = f.session(&account).await;
    let admission = f.admit(&account, &key, character).await;
    let id = f.join(&mut instance, &tx, admission, &key).await.unwrap();
    let gold = instance.player(id).unwrap().player.gold.0;
    for _ in 0..3 {
        instance.apply(&mut vec![cast_item_landing(id, POTION, 1, f.clock.now())]);
    }
    // The database holds the periodic save back.
    f.characters.set_open(false);
    f.clock.advance(SAVE_INTERVAL);
    instance.tick(f.clock.now());
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(
        instance.player(id).unwrap().player.consumed().is_empty(),
        "the save took the uses"
    );
    // The sale of 4 of the 7 potions memory holds.
    let player = &instance.player(id).unwrap().player;
    let txn = ro_game::item::plan(
        &player.inventory,
        player.gold,
        &f.content.items,
        &instance.txn_limits(id).unwrap(),
        ro_game::item::TxnRequest {
            id: ro_game::item::TxnId::DRAFT,
            character: player.character,
            action: ro_game::item::TxnAction::Exchange(ro_game::item::Exchange {
                receive: Vec::new(),
                give: vec![ro_game::item::Give {
                    at: ro_game::item::SlotRef::new(Container::Inventory, 0).unwrap(),
                    count: 4,
                }],
                gold_delta: 40,
                reason: ro_game::item::EconomyReason::ItemRemoval(
                    ro_protocol::enums::EItemDeleteOperationType::DeleteOperationNpcSelling,
                ),
                counterpart: ro_game::item::Counterpart::Npc(ro_util::NpcId(7)),
            }),
        },
    )
    .unwrap();
    instance.apply(&mut vec![Effect::ItemTxn { player: id, txn }]);
    assert!(instance.player(id).unwrap().player.has_pending_txn());
    tokio::time::sleep(Duration::from_secs(1)).await;
    instance.tick(f.clock.now());
    assert_eq!(
        stored_potions(&f, character),
        [(7003, INVENTORY, 0, 10)],
        "nothing written while the save is held"
    );
    assert!(instance.player(id).unwrap().player.has_pending_txn());
    // The save is written, then the sale behind it.
    f.characters.set_open(true);
    tokio::time::sleep(Duration::from_secs(1)).await;
    instance.tick(f.clock.now());
    let player = &instance.player(id).unwrap().player;
    assert!(!player.has_pending_txn(), "the sale was answered");
    let memory: Vec<(i64, i16, i32, i32)> = player
        .inventory
        .all()
        .map(|e| {
            (
                e.item.serial.0,
                i16::from(u8::from(e.at.container().source_type())),
                i32::from(e.at.index()),
                i32::try_from(e.item.amount).unwrap(),
            )
        })
        .collect();
    assert_eq!(memory, [(7003, INVENTORY, 0, 3)], "the sale committed");
    assert_eq!(player.gold.0, gold + 40, "the sale paid");
    assert_eq!(
        stored_potions(&f, character),
        memory,
        "the database is memory"
    );
    assert_eq!(f.characters.inner.gold(character), Some(player.gold.0));
}

/// A system that runs the step `armed` names once for every player: 1 uses one potion as a cast's
/// item (kept in memory, K173 (1)), 2 moves inventory slot 0 to slot 3 (a write-behind Rearrange,
/// which carries the uses of the stack first).
struct Steps(Arc<std::sync::atomic::AtomicU8>);

impl System for Steps {
    fn name(&self) -> &'static str {
        "steps"
    }

    fn run(&self, instance: &Instance, now: std::time::Instant, out: &mut Vec<Effect>) {
        let step = self.0.swap(0, std::sync::atomic::Ordering::SeqCst);
        for (id, placed) in instance.players() {
            match step {
                1 => out.push(cast_item_landing(id, POTION, 1, now)),
                2 => {
                    let player = &placed.player;
                    let txn = ro_game::item::plan(
                        &player.inventory,
                        player.gold,
                        &instance.content().items,
                        &instance.txn_limits(id).unwrap(),
                        ro_game::item::TxnRequest {
                            id: ro_game::item::TxnId::DRAFT,
                            character: player.character,
                            action: ro_game::item::TxnAction::Move {
                                from: ro_game::item::SlotRef::new(Container::Inventory, 0).unwrap(),
                                to: ro_game::item::SlotRef::new(Container::Inventory, 3).unwrap(),
                            },
                        },
                    )
                    .unwrap();
                    out.push(Effect::ItemTxn { player: id, txn });
                }
                _ => {}
            }
        }
    }
}

/// K173 (1), a lost instance: its player has no final save, so the uses it kept in memory and never
/// wrote come back (the rollback K173 accepts); what it did write lands whole. A potion used, then
/// the stack moved (the move carries the use, waiting at a slow database), then another potion used
/// from the moved stack, then the panic: the next login waits for the move, and loads the stack at
/// its new slot with the first use taken and the second given back, never a part of the move.
#[tokio::test(start_paused = true)]
async fn a_lost_instance_gives_back_the_unwritten_uses_and_lands_each_write_whole() {
    let f = fixture(potion_content());
    let (persist, _writer) = f.writer();
    let step = Arc::new(std::sync::atomic::AtomicU8::new(0));
    let armed = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let handle = f
        .spawned(
            persist,
            vec![
                Box::new(Steps(step.clone())),
                Box::new(PanicWhenArmed(armed.clone())),
            ],
        )
        .await;
    let (account, character) = f.account_with("Ali", potion_start(10)).await;
    let key = f.session(&account).await;
    let admission = f.admit(&account, &key, character).await;
    let (tcp_out, client) = common::connection(f.clock.clone()).await;
    f.clients.lock().unwrap().push(client);
    handle
        .tx
        .send(InstanceInput::PlayerJoin(Box::new(PlayerJoin {
            admission,
            session_key: key.clone(),
            tcp_out,
        })))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;
    let run = |n: u8| {
        step.store(n, std::sync::atomic::Ordering::SeqCst);
    };
    run(1);
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(step.load(std::sync::atomic::Ordering::SeqCst), 0, "used");
    f.characters.set_items_open(false);
    run(2);
    tokio::time::sleep(Duration::from_secs(1)).await;
    run(1);
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(
        stored_potions(&f, character),
        [(7003, INVENTORY, 0, 10)],
        "vacuum guard: nothing written yet"
    );
    armed.store(true, std::sync::atomic::Ordering::SeqCst);
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(handle.tx.is_closed(), "the instance task ended");

    let (channel2, _channel2_inputs) = mpsc::channel(QUEUE);
    f.world
        .open_channel(
            ChannelOpen::new(
                ChannelKey::new(DORION, ChannelNo::new(2).unwrap()),
                "Dorion",
                ENDPOINT,
                InstanceHandle {
                    id: InstanceId(2),
                    tx: channel2,
                },
            )
            .unwrap(),
        )
        .await
        .unwrap();
    let key = f.session(&account).await;
    let mut login = f.login_task(&account, &key, character).await;
    assert!(
        tokio::time::timeout(PARKED, &mut login).await.is_err(),
        "the barrier waits for the move"
    );
    f.characters.set_items_open(true);
    let admission = completes(login).await.unwrap().unwrap();
    let loaded: Vec<(i64, i16, i32, i32)> = admission
        .items
        .iter()
        .filter(|i| i.item_id == POTION)
        .map(|i| (i.serial, i.container, i.slot_number, i.amount))
        .collect();
    assert_eq!(loaded, [(7003, INVENTORY, 3, 9)]);
}

#[tokio::test(start_paused = true)]
async fn start_items_are_loaded_with_the_character() {
    let mut sword = item(SWORD, 0, 30);
    sword.strength_bonus = 2;
    sword.maximum_health_bonus = 100;
    sword.defense = 4;
    let content = ContentBuilder::new(ro_util::ClientBuild::new("2026-12-04").unwrap())
        .zone(common::dorion())
        .class_coefficient(common::coefficient(
            ro_content::PlayerClass::Warlord,
            0.0026,
            0.0,
            0.003,
        ))
        .item(sword)
        .item(item(POTION, 1, 2))
        .build()
        .unwrap();
    let f = fixture(content);
    let _instance = f
        .instance(PersistHandle::unattached(NonZeroUsize::new(1).unwrap()).0)
        .await;
    let start = StartGrant {
        items: vec![
            StartItem {
                serial: 7001,
                item_id: SWORD,
                container: EQUIPMENT,
                slot_number: WEAPON_RIGHT,
                amount: 1,
                duration: 100,
                item_flag: 0,
                expiration_hours: None,
            },
            StartItem {
                serial: 7002,
                item_id: POTION,
                container: INVENTORY,
                slot_number: 0,
                amount: 5,
                duration: 0,
                item_flag: 0,
                expiration_hours: None,
            },
        ],
        ..StartGrant::default()
    };
    let (account, character) = f.account_with("Ali", start).await;
    let key = f.session(&account).await;
    let admission = f.admit(&account, &key, character).await;
    assert_eq!(
        admission.items.len(),
        2,
        "vacuum guard: both start items loaded"
    );

    let player = f.player(&admission);
    let mut bare_entry = common::entry(admission.authority, ActorId::new(9000).unwrap());
    bare_entry.items = Vec::new();
    let bare = Player::from_row(&admission.row, bare_entry, &f.content).unwrap();

    // The sword is worn: its record sits at its equipment slot with its serial.
    let equipment = player.wire_equipment().unwrap();
    let worn = &equipment[usize::try_from(WEAPON_RIGHT).unwrap()];
    assert_eq!(
        (worn.item_num, worn.serial, worn.slot_number),
        (SWORD, 7001, WEAPON_RIGHT)
    );
    // The potions are a plain stack: sent with serial 0 (item_instance.md section 4).
    let inventory = player.wire_items(Container::Inventory).unwrap();
    assert_eq!(inventory.len(), 1);
    assert_eq!(
        (
            inventory[0].item_num,
            inventory[0].amount,
            inventory[0].serial
        ),
        (POTION, 5, 0)
    );
    // The canonical item keeps its stored serial: the 0 is the writer's rule for a plain stack.
    assert_eq!(
        player
            .inventory
            .iter(Container::Inventory)
            .map(|(_, item)| item.serial.0)
            .collect::<Vec<_>>(),
        [7002]
    );
    // The worn item's terms: +100 HP, STR +2 = +100 weight capacity, Ac 4 joins the level.
    assert_eq!(player.unit.max_health, bare.unit.max_health + 100);
    assert_eq!(player.weight.maximum, bare.weight.maximum + 2 * 50);
    assert_eq!(player.combat.defense, bare.combat.defense + 4);
    assert_eq!(player.combat.item_bonus.strength, 2);
    // Carried weight: the sword plus five potions.
    assert_eq!(player.weight.carried, 30 + 5 * 2);
    assert!(player.guessed_fields().contains(&"item_weight"));
}

#[test]
fn default_save_interval_is_the_registered_guess() {
    // K91 (9), docs/phase-1/guessed-values.md: 60 s.
    assert_eq!(PersistConfig::default().save_interval_s.get(), 60);
    let parsed: PersistConfig = toml::from_str("save_interval_s = 30").unwrap();
    assert_eq!(parsed.save_interval_s.get(), 30);
    assert!(toml::from_str::<PersistConfig>("save_interval_s = 0").is_err());
}
