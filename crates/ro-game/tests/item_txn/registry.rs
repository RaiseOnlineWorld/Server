//! The serial registry of an instance (Phase 4 Task 9, G-P3-31): one serial is held by one player in
//! memory, a second holder is refused and reported.

use super::*;
use crate::fix_round_1::capture_logs;
use ro_game::instance::InstanceError;

/// The character of the second player.
const OTHER: CharacterId = CharacterId(12);

impl World {
    /// A second player of the instance with `items`.
    fn second(&mut self, items: &[(u16, ItemInstance)]) -> Result<PlayerId, InstanceError> {
        let mut player = common::player(&common::warrior_row(), 1);
        player.character = OTHER;
        player.gold = Gold(100);
        player.weight.maximum = i32::try_from(MAX_WEIGHT).unwrap();
        player.inventory = inventory(items, &self.content);
        self.instance.add_player(player, AdmissionId::new(11))
    }

    fn holder(&self, serial: i64) -> Option<PlayerId> {
        self.instance.serials().holder(ItemSerial(serial))
    }
}

/// A character whose item a player of the instance holds already does not enter: the first holder
/// keeps it. Once that one is gone, the character enters.
#[test]
fn a_second_holder_does_not_enter_until_the_first_one_left() {
    let (logs, _guard) = capture_logs();
    let mut w = world();
    let before = w.state();
    assert_eq!(
        w.second(&[(0, potions(8, 5)), (4, sword(2))]),
        Err(InstanceError::ItemHeldByAnother(OTHER))
    );
    assert_eq!(w.instance.player_count(), 1);
    assert_eq!(w.state(), before);
    assert_eq!(logs.lines("ERROR", "dupe signal").len(), 1);
    assert_eq!(logs.lines("WARN", "duplicate_item").len(), 1);
    assert_eq!(w.holder(8), None, "nothing of the refused player is kept");

    let leave = |w: &mut World, character, admission| {
        w.tx.try_send(InstanceInput::PlayerLeave {
            character,
            admission: AdmissionId::new(admission),
            reason: LeaveReason::Logout,
        })
        .unwrap();
        w.tick();
    };
    leave(&mut w, HERO, 10);
    assert!(w.instance.serials().is_empty(), "its items went with it");
    let other = w.second(&[(0, potions(8, 5)), (4, sword(2))]).unwrap();
    assert_eq!((w.holder(2), w.holder(8)), (Some(other), Some(other)));
    assert_eq!(w.instance.serials().len(), 2);
}

/// An item that exists and that another player holds is not received: refused before anything is
/// queued, and reported.
#[test]
fn an_item_another_player_holds_is_not_received() {
    let (logs, _guard) = capture_logs();
    let mut w = world();
    let other = w.second(&[(0, sword(70))]).unwrap();
    let before = w.state();
    w.start(take_over(sword(70)));
    w.no_job();
    assert!(!w.player().has_pending_txn() && !w.player().inventory.has_locks());
    assert_eq!(w.state(), before);
    assert_eq!(w.holder(70), Some(other));
    assert_eq!(logs.lines("ERROR", "dupe signal").len(), 1);
    // The same item from a player that is not here is received.
    w.start(take_over(sword(71)));
    w.next_job().done.send(Ok(())).unwrap();
    w.tick();
    assert_eq!(w.holder(71), Some(w.hero));
}

/// Phase 4 closing audit A-7 (P9-320): the database committed an item for a player while another player's
/// memory holds it by now. The database is right, so the other holder's memory is wrong: that one is
/// disconnected (its next entry loads what is stored) and the owner receives the item and stays. Both
/// enter again afterwards: the other one without the item, the owner with it.
#[test]
fn a_committed_item_that_another_player_holds_disconnects_the_stale_holder() {
    let (logs, _guard) = capture_logs();
    let mut w = world();
    w.start(take_over(sword(70)));
    let other = w.second(&[(0, sword(70))]).unwrap();
    assert_eq!(
        w.holder(70),
        Some(other),
        "vacuum guard: the other one holds it"
    );
    w.next_job().done.send(Ok(())).unwrap();
    w.tick();
    assert!(
        w.instance.player(other).is_none(),
        "the stale holder is disconnected"
    );
    assert!(w.instance.player(w.hero).is_some(), "the owner stays");
    assert!(
        w.player()
            .inventory
            .all()
            .any(|e| e.item.serial == ItemSerial(70)),
        "the owner holds the item"
    );
    assert_eq!(w.holder(70), Some(w.hero));
    assert_eq!(logs.lines("ERROR", "dupe signal").len(), 1);
    // The stale holder enters again with what is stored for it: not the item.
    let other = w.second(&[(0, potions(80, 1))]).unwrap();
    assert_eq!(w.holder(80), Some(other));
    // The owner leaves and enters again with the item, as stored.
    let held = w.player().inventory.clone();
    w.tx.try_send(InstanceInput::PlayerLeave {
        character: HERO,
        admission: AdmissionId::new(10),
        reason: LeaveReason::Logout,
    })
    .unwrap();
    w.tick();
    assert!(
        w.instance.player(w.hero).is_none(),
        "vacuum guard: the owner left"
    );
    let mut player = common::player(&common::warrior_row(), 1);
    player.character = HERO;
    player.gold = Gold(100);
    player.weight.maximum = i32::try_from(MAX_WEIGHT).unwrap();
    player.inventory = held;
    let hero = w
        .instance
        .add_player(player, AdmissionId::new(12))
        .expect("the owner enters again");
    assert_eq!(w.holder(70), Some(hero), "with its item");
    assert_eq!(
        logs.lines("ERROR", "dupe signal").len(),
        1,
        "no second signal"
    );
}

/// A new item whose drawn serial a player holds is drawn again before anything is queued.
#[test]
fn a_new_item_never_gets_a_serial_that_is_held() {
    let mut w = world();
    w.second(&[(0, sword(5_000)), (1, sword(5_001))]).unwrap();
    w.start(buy(new_sword(), 60, 7));
    let job = w.next_job();
    assert!(
        matches!(
            job.record.ops[..],
            [ItemOpRecord::Create { ref item, .. }] if item.serial == 5_002
        ),
        "{:?}",
        job.record.ops
    );
    // A source that goes on like that is broken: refused, nothing queued.
    let mut w = world();
    w.second(&[
        (0, sword(5_000)),
        (1, sword(5_001)),
        (2, sword(5_002)),
        (3, sword(5_003)),
    ])
    .unwrap();
    w.start(buy(new_sword(), 60, 7));
    w.no_job();
    assert!(!w.player().inventory.has_locks());
}

/// The registry follows every change: a split registers its new stack, a destroyed, a sold and a
/// used-up item are released, a partly used or moved one stays.
#[test]
fn the_registry_follows_every_change_of_the_items() {
    let mut w = world();
    let hero = Some(w.hero);
    assert_eq!((w.holder(1), w.holder(2)), (hero, hero));
    w.start(TxnAction::Split {
        from: inv(0),
        to: inv(5),
        count: 4,
    });
    assert_eq!((w.holder(1), w.holder(5_000)), (hero, hero));
    w.start(TxnAction::Move {
        from: inv(5),
        to: inv(6),
    });
    w.start(TxnAction::Use {
        at: inv(6),
        count: 1,
    });
    assert_eq!(w.holder(5_000), hero, "three pieces are left");
    w.land_item(POTION, 3, Some(inv(6)));
    assert_eq!(w.holder(5_000), None, "used up in memory");
    w.start(TxnAction::Destroy { at: inv(1) });
    assert_eq!(w.holder(2), None);
    for _ in 0..4 {
        w.next_job().done.send(Ok(())).unwrap();
    }
    w.start(sell(inv(0), 36, 100));
    assert_eq!(w.holder(1), hero, "until the commit");
    w.next_job().done.send(Ok(())).unwrap();
    w.tick();
    assert_eq!(w.holder(1), None);
    assert!(w.instance.serials().is_empty());
}

/// The writer's answers read in a tick go before that tick's requests: a commit and a leave read together
/// end the exchange first, so the leave does not wait for it (and a join is never read before the commit
/// it followed).
#[test]
fn an_answer_read_in_a_tick_goes_before_the_requests_of_that_tick() {
    let mut w = world();
    w.start(sell(inv(0), 10, 50));
    let job = w.next_job();
    w.tx.try_send(InstanceInput::PlayerLeave {
        character: HERO,
        admission: AdmissionId::new(10),
        reason: LeaveReason::Logout,
    })
    .unwrap();
    job.done.send(Ok(())).unwrap();
    w.tick();
    assert_eq!(
        w.instance.player_count(),
        0,
        "the commit was read first, so the leave did not wait"
    );
}
