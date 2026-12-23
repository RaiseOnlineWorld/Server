//! The uses of a piece that holds several (`Kind` 255) through the saves (final review C-1): never
//! written per use, written by every save, kept through a K145 disconnect and loaded at the next entry.

use super::uses::cast_item_landing;
use super::*;

const PACK: i32 = 810_410_700;
const SERIAL: i64 = 7005;

fn content() -> Content {
    ContentBuilder::new(ro_util::ClientBuild::new("2026-12-04").unwrap())
        .zone(common::dorion())
        .class_coefficient(common::coefficient(
            ro_content::PlayerClass::Warlord,
            0.0026,
            0.0,
            0.003,
        ))
        .item(Item {
            kind: 255,
            duration: 1000,
            ..item(PACK, 0, 1)
        })
        .build()
        .unwrap()
}

fn start(uses: i32) -> StartGrant {
    StartGrant {
        items: vec![StartItem {
            serial: SERIAL,
            item_id: PACK,
            container: INVENTORY,
            slot_number: 0,
            amount: 1,
            duration: uses,
            item_flag: 0,
            expiration_hours: None,
        }],
        ..StartGrant::default()
    }
}

/// The uses the database holds.
fn stored(f: &Fixture, character: CharacterId) -> Option<i32> {
    let held = f.characters.inner.held_items(character);
    held.iter().find(|i| i.serial == SERIAL).map(|i| i.duration)
}

#[tokio::test(start_paused = true)]
async fn uses_are_written_by_the_saves_and_loaded_at_the_next_entry() {
    for (uses, taken, after) in [(1000, 5, Some(995)), (5, 5, None)] {
        let f = fixture(content());
        let (persist, _writer) = f.writer();
        let (mut instance, tx) = f.instance(persist).await;
        let (account, character) = f.account_with("Ali", start(uses)).await;
        let key = f.session(&account).await;
        let admission = f.admit(&account, &key, character).await;
        let admitted = admission.admission;
        let id = f.join(&mut instance, &tx, admission, &key).await.unwrap();
        for _ in 0..3 {
            instance.apply(&mut vec![cast_item_landing(id, PACK, 1, f.clock.now())]);
            instance.tick(f.clock.now());
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(stored(&f, character), Some(uses), "no write per use");
        f.clock.advance(SAVE_INTERVAL);
        instance.tick(f.clock.now());
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(stored(&f, character), Some(uses - 3), "the periodic save");
        for _ in 3..taken {
            instance.apply(&mut vec![cast_item_landing(id, PACK, 1, f.clock.now())]);
        }
        tx.send(leave(character, admitted, LeaveReason::Logout))
            .await
            .unwrap();
        instance.tick(f.clock.now());
        let key = f.session(&account).await;
        let again = completes(f.admit(&account, &key, character)).await;
        assert_eq!(stored(&f, character), after, "the final save");
        let loaded: Vec<i32> = again.items.iter().map(|i| i.duration).collect();
        assert_eq!(loaded, Vec::from_iter(after));
    }
}

/// A transaction whose outcome is unknown disconnects the player (K145). The wear memory holds is
/// forgotten then, for a repair may not have been paid; the uses are not: nothing gives a use back, and
/// a disconnect must not refill a pack.
#[tokio::test(start_paused = true)]
async fn an_unknown_outcome_gives_no_use_back() {
    for failure in [
        ro_game::item::ItemTxnFailure::OutcomeUnknown,
        ro_game::item::ItemTxnFailure::Conflict,
    ] {
        let f = fixture(content());
        let (persist, mut jobs) = PersistHandle::unattached(NonZeroUsize::new(16).unwrap());
        let (mut instance, tx) = f.instance(persist).await;
        let (account, character) = f.account_with("Ali", start(1000)).await;
        let key = f.session(&account).await;
        let admission = f.admit(&account, &key, character).await;
        let id = f.join(&mut instance, &tx, admission, &key).await.unwrap();
        for _ in 0..3 {
            instance.apply(&mut vec![cast_item_landing(id, PACK, 1, f.clock.now())]);
        }
        let player = &instance.player(id).unwrap().player;
        let slot = |n| ro_game::item::SlotRef::new(Container::Inventory, n).unwrap();
        let txn = ro_game::item::plan(
            &player.inventory,
            player.gold,
            &f.content.items,
            &instance.txn_limits(id).unwrap(),
            ro_game::item::TxnRequest {
                id: ro_game::item::TxnId::DRAFT,
                character: player.character,
                action: ro_game::item::TxnAction::Move {
                    from: slot(0),
                    to: slot(3),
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
        moved.done.send(Err(failure)).unwrap();
        instance.tick(f.clock.now());
        assert_eq!(instance.player_count(), 0, "K145: disconnected");
        let saved = loop {
            if let PersistJob::FinalSave { snapshot, .. } = jobs.try_recv().expect("the final save")
            {
                break snapshot;
            }
        };
        assert_eq!(
            saved.item_durations,
            [ro_db::ItemDuration {
                serial: SERIAL,
                duration: 997
            }],
            "{failure:?}"
        );
    }
}

/// `Repair Hammer` (Phase 4 Task 37): the use and the repaired durations live in memory and go into the
/// same save, so a crash gives both back and never one of them.
#[tokio::test(start_paused = true)]
async fn a_hammer_use_and_its_repair_are_written_by_the_same_save() {
    const SWORD_SERIAL: i64 = 7006;
    let builder = ContentBuilder::new(ro_util::ClientBuild::new("2026-12-04").unwrap());
    let content = builder
        .zone(common::dorion())
        .class_coefficient(common::coefficient(
            ro_content::PlayerClass::Warlord,
            0.0026,
            0.0,
            0.003,
        ))
        .item(Item {
            kind: 255,
            duration: 20,
            ..item(PACK, 0, 1)
        })
        .item(item(SWORD, 0, 30))
        .build()
        .unwrap();
    let mut grant = start(20);
    grant.items.push(StartItem {
        serial: SWORD_SERIAL,
        item_id: SWORD,
        container: EQUIPMENT,
        slot_number: WEAPON_RIGHT,
        amount: 1,
        duration: 40,
        item_flag: 0,
        expiration_hours: None,
    });
    let f = fixture(content);
    let (persist, _writer) = f.writer();
    let (mut instance, tx) = f.instance(persist).await;
    let (account, character) = f.account_with("Ali", grant).await;
    let key = f.session(&account).await;
    let admission = f.admit(&account, &key, character).await;
    let id = f.join(&mut instance, &tx, admission, &key).await.unwrap();
    let database = |f: &Fixture| {
        let held = f.characters.inner.held_items(character);
        let of = |serial| held.iter().find(|i| i.serial == serial).unwrap().duration;
        (of(SERIAL), of(SWORD_SERIAL))
    };
    let Effect::CastLanding(mut landing) = cast_item_landing(id, PACK, 1, f.clock.now()) else {
        panic!()
    };
    landing.effects = vec![Effect::RepairWorn {
        player: id,
        percent: 100,
    }];
    // The second one of the tick finds nothing to repair and takes nothing.
    let hammer = Effect::CastLanding(landing);
    instance.apply(&mut vec![hammer.clone(), hammer]);
    instance.tick(f.clock.now());
    tokio::time::sleep(Duration::from_secs(1)).await;
    let inventory = &instance.player(id).unwrap().player.inventory;
    let held = |serial| {
        let at = inventory.find_serial(ro_util::ItemSerial(serial)).unwrap();
        inventory.get(at).unwrap().duration
    };
    assert_eq!((held(SERIAL), held(SWORD_SERIAL)), (19, 100), "in memory");
    assert_eq!(database(&f), (20, 40), "no write per use");
    f.clock.advance(SAVE_INTERVAL);
    instance.tick(f.clock.now());
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(database(&f), (19, 100), "the save writes both");
}

/// The sword worn to [`SWORD_LEFT`] and a hammer of 20 uses, joined without a writer: the tests answer the
/// jobs themselves.
struct Hammered {
    f: Fixture,
    instance: Instance,
    jobs: mpsc::Receiver<PersistJob>,
    id: PlayerId,
    _tx: mpsc::Sender<InstanceInput>,
}

const SWORD_SERIAL: i64 = 7006;
const SWORD_LEFT: i32 = 40;

impl Hammered {
    async fn new() -> Self {
        let mut sword = ro_content::ItemDef::from_item(item(SWORD, 0, 30));
        sword.buy_price = ro_util::Gold(38_400);
        let content = ContentBuilder::new(ro_util::ClientBuild::new("2026-12-04").unwrap())
            .zone(common::dorion())
            .class_coefficient(common::coefficient(
                ro_content::PlayerClass::Warlord,
                0.0026,
                0.0,
                0.003,
            ))
            .item(Item {
                kind: 255,
                duration: 20,
                ..item(PACK, 0, 1)
            })
            .item_def(sword)
            .build()
            .unwrap();
        let mut grant = start(20);
        grant.gold = 1_000_000;
        grant.items.push(StartItem {
            serial: SWORD_SERIAL,
            item_id: SWORD,
            container: EQUIPMENT,
            slot_number: WEAPON_RIGHT,
            amount: 1,
            duration: SWORD_LEFT,
            item_flag: 0,
            expiration_hours: None,
        });
        let f = fixture(content);
        let (persist, jobs) = PersistHandle::unattached(NonZeroUsize::new(16).unwrap());
        let (mut instance, tx) = f.instance(persist).await;
        let (account, character) = f.account_with("Ali", grant).await;
        let key = f.session(&account).await;
        let admission = f.admit(&account, &key, character).await;
        let id = f.join(&mut instance, &tx, admission, &key).await.unwrap();
        Self {
            f,
            instance,
            jobs,
            id,
            _tx: tx,
        }
    }

    fn hammer(&mut self) {
        let Effect::CastLanding(mut landing) =
            cast_item_landing(self.id, PACK, 1, self.f.clock.now())
        else {
            panic!()
        };
        landing.effects = vec![Effect::RepairWorn {
            player: self.id,
            percent: 100,
        }];
        self.instance.apply(&mut vec![Effect::CastLanding(landing)]);
    }

    fn wear(&mut self) {
        let player = self.instance.player(self.id).unwrap().player.clone();
        let limits = self.instance.txn_limits(self.id).unwrap();
        let kind = ro_game::equipment::WearKind::Dealt;
        let items = &self.f.content.items;
        let hit = ro_game::equipment::wear_effect(&player, self.id, items, &limits, kind, 80);
        self.instance.apply(&mut vec![hit.unwrap()]);
    }

    /// The sword repaired at an NPC for gold.
    fn paid_repair(&mut self) {
        let player = self.instance.player(self.id).unwrap().player.clone();
        let limits = self.instance.txn_limits(self.id).unwrap();
        let at = ro_game::item::SlotRef::new(Container::Equipment, 6).unwrap();
        let cap = ro_util::Gold(2_100_000_000);
        let content = &self.f.content;
        let mut repair = ro_game::equipment::repair(&player, self.id, at, content, &limits, cap);
        assert_eq!(repair.len(), 1, "vacuum guard: planned");
        self.instance.apply(&mut repair);
    }

    /// The hammer moved from slot 0 to 3: a transaction that sets no duration.
    fn unrelated(&mut self) {
        let player = &self.instance.player(self.id).unwrap().player;
        let slot = |n| ro_game::item::SlotRef::new(Container::Inventory, n).unwrap();
        let request = ro_game::item::TxnRequest {
            id: ro_game::item::TxnId::DRAFT,
            character: player.character,
            action: ro_game::item::TxnAction::Move {
                from: slot(0),
                to: slot(3),
            },
        };
        let limits = self.instance.txn_limits(self.id).unwrap();
        let items = &self.f.content.items;
        let txn =
            ro_game::item::plan(&player.inventory, player.gold, items, &limits, request).unwrap();
        self.instance.apply(&mut vec![Effect::ItemTxn {
            player: self.id,
            txn,
        }]);
    }

    /// Memory now: the hammer's uses and the sword's duration.
    fn held(&self) -> (i32, i32) {
        let inventory = &self.instance.player(self.id).unwrap().player.inventory;
        let of = |serial| {
            let at = inventory.find_serial(ro_util::ItemSerial(serial)).unwrap();
            inventory.get(at).unwrap().duration
        };
        (of(SERIAL), of(SWORD_SERIAL))
    }

    /// The next item transaction ends with `failure`; what the final save of the disconnect writes of the
    /// hammer and of the sword.
    fn fail(&mut self, failure: ro_game::item::ItemTxnFailure) -> (Option<i32>, Option<i32>) {
        let job = loop {
            if let PersistJob::ItemTxn(job) = self.jobs.try_recv().expect("the item job") {
                break job;
            }
        };
        job.done.send(Err(failure)).unwrap();
        self.instance.tick(self.f.clock.now());
        assert_eq!(self.instance.player_count(), 0, "K145: disconnected");
        let saved = loop {
            if let PersistJob::FinalSave { snapshot, .. } =
                self.jobs.try_recv().expect("the final save")
            {
                break snapshot;
            }
        };
        let of = |serial| {
            let mut all = saved.item_durations.iter();
            all.find(|d| d.serial == serial).map(|d| d.duration)
        };
        (of(SERIAL), of(SWORD_SERIAL))
    }
}

const FAILURES: [ro_game::item::ItemTxnFailure; 2] = [
    ro_game::item::ItemTxnFailure::OutcomeUnknown,
    ro_game::item::ItemTxnFailure::Conflict,
];

/// Review M-1: a disconnect (K145) after a hammer use keeps the use and the repair, with the wear since.
#[tokio::test(start_paused = true)]
async fn a_disconnect_keeps_a_hammer_use_together_with_its_repair() {
    for failure in FAILURES {
        let mut c = Hammered::new().await;
        c.hammer();
        c.wear();
        assert_eq!(c.held(), (19, 98), "vacuum guard");
        c.unrelated();
        assert_eq!(c.fail(failure), (Some(19), Some(98)), "{failure:?}");
    }
}

/// The wear and the repair paid with gold stay forgotten as before: neither is written for free.
#[tokio::test(start_paused = true)]
async fn a_disconnect_still_forgets_a_wear_and_a_paid_repair() {
    for failure in FAILURES {
        let mut c = Hammered::new().await;
        c.wear();
        c.unrelated();
        assert_eq!(c.fail(failure).1, None, "{failure:?}: the wear");
        let mut c = Hammered::new().await;
        c.paid_repair();
        assert_eq!(c.held(), (20, 100), "vacuum guard");
        assert_eq!(c.fail(failure).1, None, "{failure:?}: not paid for");
        // Repaired by the hammer first, worn, then paid for at the NPC: the last one is what failed.
        let mut c = Hammered::new().await;
        c.hammer();
        c.wear();
        c.paid_repair();
        assert_eq!(c.held(), (19, 100), "vacuum guard");
        assert_eq!(c.fail(failure).1, None, "{failure:?}: the last repair");
    }
}

/// While a paid repair of a worn item waits for its answer, the hammer is refused and keeps its use.
#[tokio::test(start_paused = true)]
async fn a_hammer_waits_for_a_paid_repair() {
    let mut c = Hammered::new().await;
    c.paid_repair();
    c.wear();
    c.hammer();
    assert_eq!(c.held(), (20, 98), "refused");
    let PersistJob::ItemTxn(job) = c.jobs.try_recv().expect("the repair's job") else {
        panic!()
    };
    job.done.send(Ok(())).unwrap();
    c.instance.tick(c.f.clock.now());
    c.hammer();
    assert_eq!(c.held(), (19, 100), "after the answer");
}
