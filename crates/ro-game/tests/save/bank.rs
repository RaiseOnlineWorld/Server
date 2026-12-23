//! The account bank across its characters (Phase 4 Task 8; K57, spec 11.4): a relog to another
//! character of the account loads the bank only once every bank operation of the one before is
//! committed, behind World's handover barrier, so no login ever holds an older bank than the last
//! commit.

use super::*;
use ro_game::item::{Inventory, SlotRef, TxnAction, TxnId, TxnRequest, plan};
use ro_util::{Gold, NpcId};

const BANKER: NpcId = NpcId(9029);

fn bank_content() -> Content {
    ContentBuilder::new(ro_util::ClientBuild::new("2026-12-04").unwrap())
        .zone(common::dorion())
        .class_coefficient(common::coefficient(
            ro_content::PlayerClass::Warlord,
            0.0026,
            0.0,
            0.003,
        ))
        .item(item(SWORD, 0, 30))
        .item(item(POTION, 1, 2))
        .build()
        .unwrap()
}

fn at(container: Container, index: u16) -> SlotRef {
    SlotRef::new(container, index).unwrap()
}

/// Starts the bank operation `action` of the player `id`.
fn start(f: &Fixture, instance: &mut Instance, id: PlayerId, action: TxnAction) {
    let player = &instance.player(id).unwrap().player;
    let txn = plan(
        &player.inventory,
        player.gold,
        &f.content.items,
        &instance.txn_limits(id).unwrap(),
        TxnRequest {
            id: TxnId::DRAFT,
            character: player.character,
            action,
        },
    )
    .unwrap();
    instance.apply(&mut vec![Effect::ItemTxn { player: id, txn }]);
    assert!(
        instance.player(id).unwrap().player.has_pending_txn(),
        "the operation waits for its commit"
    );
}

/// (container, slot, serial, pieces) of everything held.
fn held(inventory: &Inventory) -> Vec<(u8, u16, i64, u32)> {
    inventory
        .all()
        .map(|e| {
            (
                u8::from(e.at.container().source_type()),
                e.at.index(),
                e.item.serial.0,
                e.item.amount,
            )
        })
        .collect()
}

fn start_items(gold: i64, serial: i64) -> StartGrant {
    let item = |serial, item_id, slot_number, amount| StartItem {
        serial,
        item_id,
        container: INVENTORY,
        slot_number,
        amount,
        duration: 100,
        item_flag: 0,
        expiration_hours: None,
    };
    StartGrant {
        gold,
        items: vec![item(serial, SWORD, 0, 1), item(serial + 1, POTION, 1, 10)],
        ..StartGrant::default()
    }
}

/// Two characters of one account. The first deposits while the database does not answer, and the
/// player relogs to the second one: the login waits for the deposit and the final save, then loads the
/// bank with the sword. The second one takes it out, and the first one, back in the game, finds it
/// gone. The same for the gold.
#[tokio::test(start_paused = true)]
async fn the_next_character_never_sees_a_bank_older_than_the_last_commit() {
    let f = fixture(bank_content());
    let (persist, _writer) = f.writer();
    let (mut instance, tx) = f.instance(persist).await;
    let (account, first) = f.account_with("Ali", start_items(100, 8001)).await;
    let second = f
        .character(&account, "Ali_second", start_items(50, 8101))
        .await;
    let key = f.session(&account).await;
    let admission = f.admit(&account, &key, first).await;
    let id = f.join(&mut instance, &tx, admission, &key).await.unwrap();

    // The deposit waits at the gate; the player is gone from the client's side already.
    f.characters.set_items_open(false);
    start(
        &f,
        &mut instance,
        id,
        TxnAction::BankMove {
            from: at(Container::Inventory, 0),
            to: at(Container::Bank, 3),
            count: 1,
            npc: BANKER,
        },
    );
    let key = f.session(&account).await;
    let mut login = f.login_task(&account, &key, second).await;
    for _ in 0..50 {
        instance.tick(f.clock.now());
        tokio::task::yield_now().await;
    }
    assert_eq!(
        instance.player_count(),
        1,
        "a pending deposit holds the leave"
    );
    assert!(
        tokio::time::timeout(PARKED, &mut login).await.is_err(),
        "the second character was admitted before the first one's deposit committed"
    );

    // The deposit commits, but the final save waits: still no admission.
    f.characters.set_open(false);
    f.characters.set_items_open(true);
    tick_until(&mut instance, &f.clock, |i| i.player_count() == 0).await;
    assert!(
        tokio::time::timeout(PARKED, &mut login).await.is_err(),
        "the second character was admitted before the first one's final save"
    );
    f.characters.set_open(true);
    let admission = completes(login).await.unwrap().unwrap();
    assert_eq!(admission.character, second);
    let id = f.join(&mut instance, &tx, admission, &key).await.unwrap();
    let player = &instance.player(id).unwrap().player;
    assert_eq!(
        held(&player.inventory),
        [(2, 0, 8101, 1), (2, 1, 8102, 10), (5, 3, 8001, 1)],
        "its own items and the account's bank"
    );

    // It takes the sword, then puts 30 gold in; both are committed before the next login loads.
    start(
        &f,
        &mut instance,
        id,
        TxnAction::BankMove {
            from: at(Container::Bank, 3),
            to: at(Container::Inventory, 5),
            count: 1,
            npc: BANKER,
        },
    );
    tick_until(&mut instance, &f.clock, |i| {
        !i.player(id).unwrap().player.has_pending_txn()
    })
    .await;
    start(
        &f,
        &mut instance,
        id,
        TxnAction::BankGold {
            delta: -30,
            bank: Gold(0),
            npc: BANKER,
        },
    );
    let key = f.session(&account).await;
    let login = f.login_task(&account, &key, first).await;
    tick_until(&mut instance, &f.clock, |i| i.player_count() == 0).await;
    let admission = completes(login).await.unwrap().unwrap();
    assert_eq!(admission.bank_money, Gold(30));
    let id = f.join(&mut instance, &tx, admission, &key).await.unwrap();
    let player = &instance.player(id).unwrap().player;
    assert_eq!(held(&player.inventory), [(2, 1, 8002, 10)]);
    assert_eq!((player.gold, player.bank_money), (Gold(100), Gold(30)));

    // The database agrees: one sword 8001, with the second character.
    let stored: Vec<(CharacterId, i64)> = f
        .characters
        .inner
        .all_held()
        .into_iter()
        .flat_map(|(c, items)| items.into_iter().map(move |i| (c, i.serial)))
        .filter(|(_, serial)| *serial == 8001)
        .collect();
    assert_eq!(stored, [(second, 8001)]);
    assert!(f.characters.inner.bank_items(account.id).is_empty());
}

/// The leaving player gives up waiting for its deposit (`pending_deadline`) while the database still
/// holds it back. Its final save is queued behind the deposit, so the next character's login waits
/// for both and loads the bank with the sword.
#[tokio::test(start_paused = true)]
async fn a_deposit_unanswered_at_the_deadline_still_holds_the_next_login() {
    let f = fixture(bank_content());
    let (persist, _writer) = f.writer();
    let (mut instance, tx) = f.instance(persist).await;
    let (account, first) = f.account_with("Ali", start_items(100, 8001)).await;
    let second = f
        .character(&account, "Ali_second", start_items(50, 8101))
        .await;
    let key = f.session(&account).await;
    let admission = f.admit(&account, &key, first).await;
    let id = f.join(&mut instance, &tx, admission, &key).await.unwrap();
    f.characters.set_items_open(false);
    start(
        &f,
        &mut instance,
        id,
        TxnAction::BankMove {
            from: at(Container::Inventory, 0),
            to: at(Container::Bank, 3),
            count: 1,
            npc: BANKER,
        },
    );
    let key = f.session(&account).await;
    let mut login = f.login_task(&account, &key, second).await;
    for _ in 0..50 {
        instance.tick(f.clock.now());
        tokio::task::yield_now().await;
    }
    assert_eq!(instance.player_count(), 1, "vacuum guard: the leave waits");
    f.clock.advance(Duration::from_secs(
        PersistConfig::default().drain_deadline_s.get(),
    ));
    tick_until(&mut instance, &f.clock, |i| i.player_count() == 0).await;
    assert!(
        tokio::time::timeout(PARKED, &mut login).await.is_err(),
        "admitted while the deposit was unanswered"
    );
    f.characters.set_items_open(true);
    let admission = completes(login).await.unwrap().unwrap();
    let banked: Vec<i64> = admission
        .items
        .iter()
        .filter(|item| item.container == ro_db::BANK_CONTAINER.0)
        .map(|item| item.serial)
        .collect();
    assert_eq!(banked, [8001]);
}
