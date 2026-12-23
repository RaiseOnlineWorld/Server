//! The registration (`ServerPlayerAnimalExchange(itemslot, ItemNum)`, `ro_game::animal::register`):
//! its checks, the one transaction that uses the item up and makes its entry (K202), the entry and the
//! list the client gets; every refusal changes nothing.

use jiff::SignedDuration;
use ro_db::{EconomyLogEntry, ItemOpRecord};
use ro_game::animal::RegisterRefusal;
use ro_game::effect::Effect;
use ro_game::item::ItemInstance;
use ro_game::item::ItemTxnFailure;
use ro_protocol::enums::ItemFlag;
use ro_protocol::structs::CharacterAnimals;
use ro_util::{ItemId, ItemSerial};

use crate::rows;
use crate::setup::{
    DURATION_HOURS, EMOTE_ITEM, MOUNT_ITEM, MOUNT_OF_PET_SKILL, MOUNT_TWIN, MOUNT_WITHOUT_ROW,
    PET_ITEM, SWORD, exchange, give, inv, next_job, now, one, plan, register, types,
};

/// The serial of the first test item (far above the world's own).
const SERIAL: i64 = 70_000;

fn violates(effects: &[Effect]) -> bool {
    effects.iter().any(|e| matches!(e, Effect::Violation(_)))
}

/// A mount's entry: its serial, item and flag, an end `Duration` hours after the registration; the
/// list the client gets names it with its skill and its end. The pet's entry follows it.
#[test]
fn a_mount_makes_an_entry_with_its_time_and_is_listed() {
    let mut t = types();
    give(&mut t, 3, one(SERIAL, MOUNT_ITEM));
    assert!(
        t.player(t.p).animals.entries.is_empty(),
        "vacuum guard: no entry"
    );
    let at = now(&t);
    let entry = register(&mut t, 3);
    let end = at + SignedDuration::from_hours(i64::from(DURATION_HOURS));
    assert_eq!(
        (entry.serial, entry.item, entry.expires_at, entry.flag),
        (
            ItemSerial(SERIAL),
            ItemId(MOUNT_ITEM),
            Some(end),
            ItemFlag::ItemFlagNone
        )
    );
    let player = t.player(t.p);
    assert_eq!(player.animals.entries, [entry]);
    assert_eq!(
        player.animals.list,
        [CharacterAnimals {
            item_id: MOUNT_ITEM,
            skill_id: rows::DINO_MOUNT,
            level: 0,
            // The item's `Kind`, as recorded (221 a pet, 222 a mount).
            type_value: 222,
            // The server's local time, 3 hours ahead (docs/phase-4/wire-times.md).
            unix_expration_time: i32::try_from(end.as_second() + 3 * 3600).unwrap(),
            item_flag: 0,
        }]
    );
    give(&mut t, 4, one(SERIAL + 1, PET_ITEM));
    register(&mut t, 4);
    let list: Vec<(i32, u8)> = t
        .player(t.p)
        .animals
        .list
        .iter()
        .map(|a| (a.item_id, a.type_value))
        .collect();
    assert_eq!(list, [(MOUNT_ITEM, 222), (PET_ITEM, 221)]);
}

/// The registration is one Exchange: the item's delete with its economy row (5,
/// `DeleteOperationShopAnimal`) and the entry's row with the item's serial; nothing changes before
/// the commit, then the item is gone and the entry listed. A refused commit keeps the item and makes
/// no entry.
// covers: rpc:MMOPlayerController_C.ServerPlayerAnimalExchange
#[test]
fn the_registration_is_one_transaction() {
    for committed in [true, false] {
        let mut t = types();
        give(&mut t, 0, one(SERIAL, MOUNT_ITEM));
        let effects = exchange(&t, 0, MOUNT_ITEM);
        assert!(
            effects
                .iter()
                .any(|e| matches!(e, Effect::ItemTxnNoticed { .. })),
            "vacuum guard: planned: {effects:?}"
        );
        t.w.apply(effects);
        let job = next_job(&mut t);
        assert_eq!(
            job.record.ops,
            [ItemOpRecord::Delete {
                at: ro_db::Place {
                    container: 2,
                    slot_number: 0,
                },
                serial: SERIAL,
                amount: 1,
            }]
        );
        let animal = job.record.animal.unwrap();
        assert_eq!((animal.serial, animal.item_id), (SERIAL, MOUNT_ITEM));
        assert!(matches!(
            job.record.log.as_slice(),
            [EconomyLogEntry::Item { serial: SERIAL, reason, .. }] if reason.get() == 5
        ));
        assert!(
            t.player(t.p).inventory.get(inv(0)).is_some(),
            "nothing before the commit"
        );
        assert!(t.player(t.p).animals.entries.is_empty());
        let answer = if committed {
            Ok(())
        } else {
            Err(ItemTxnFailure::Conflict)
        };
        job.done.send(answer).unwrap();
        t.w.step();
        let player = t.player(t.p);
        if committed {
            assert_eq!(player.inventory.get(inv(0)), None, "used up");
            assert_eq!(player.animals.entries.len(), 1);
            assert_eq!(player.animals.list.len(), 1);
        } else {
            assert!(player.inventory.get(inv(0)).is_some(), "kept");
            assert!(player.animals.entries.is_empty() && player.animals.list.is_empty());
        }
    }
}

/// An item that has an end keeps it (a timed item never becomes a lasting one); one whose end has
/// passed, or without an end and a duration, is refused.
#[test]
fn an_end_is_kept_and_a_passed_one_refused() {
    let mut t = types();
    let later = now(&t) + SignedDuration::from_hours(5);
    let past = now(&t) - SignedDuration::from_secs(1);
    let with_end = |serial, item, end| ItemInstance {
        expires_at: Some(end),
        ..one(serial, item)
    };
    give(&mut t, 0, with_end(SERIAL, MOUNT_ITEM, later));
    give(&mut t, 1, with_end(SERIAL + 1, PET_ITEM, past));
    give(
        &mut t,
        2,
        ItemInstance::plain(ItemSerial(SERIAL + 2), ItemId(PET_ITEM), 1, 0),
    );
    assert_eq!(register(&mut t, 0).expires_at, Some(later));
    assert_eq!(plan(&t, 1, PET_ITEM), Err(RegisterRefusal::NoTime));
    assert_eq!(plan(&t, 2, PET_ITEM), Err(RegisterRefusal::NoTime));
}

/// Every refusal names its cause; a request the client never sends is a violation (R-SEC-3).
#[test]
fn refusals_name_their_cause() {
    let mut t = types();
    give(&mut t, 0, one(SERIAL, MOUNT_ITEM));
    give(&mut t, 1, one(SERIAL + 1, SWORD));
    give(&mut t, 2, one(SERIAL + 2, EMOTE_ITEM));
    give(&mut t, 3, one(SERIAL + 3, MOUNT_WITHOUT_ROW));
    give(&mut t, 4, one(SERIAL + 4, MOUNT_OF_PET_SKILL));
    let other = |sent| RegisterRefusal::OtherItem {
        held: ItemId(MOUNT_ITEM),
        sent,
    };
    let cases: [(u8, i32, RegisterRefusal, bool); 8] = [
        (32, MOUNT_ITEM, RegisterRefusal::Slot(32), true),
        (9, MOUNT_ITEM, RegisterRefusal::Empty, false),
        (0, PET_ITEM, other(PET_ITEM), true),
        (1, SWORD, RegisterRefusal::NotAnAnimal(ItemId(SWORD)), true),
        (
            2,
            EMOTE_ITEM,
            // It has no end (see the emote's own test).
            RegisterRefusal::NoTime,
            false,
        ),
        (
            3,
            MOUNT_WITHOUT_ROW,
            RegisterRefusal::NoMountRow(ItemId(MOUNT_WITHOUT_ROW)),
            false,
        ),
        (0, MOUNT_ITEM + 1, other(MOUNT_ITEM + 1), true),
        // A mount item whose skill summons a pet is no mount.
        (
            4,
            MOUNT_OF_PET_SKILL,
            RegisterRefusal::NotAnAnimal(ItemId(MOUNT_OF_PET_SKILL)),
            true,
        ),
    ];
    for (slot, item, refusal, violation) in cases {
        assert_eq!(
            plan(&t, slot, item),
            Err(refusal),
            "slot {slot} item {item}"
        );
        assert_eq!(
            violates(&exchange(&t, slot, item)),
            violation,
            "slot {slot} item {item}"
        );
    }
    assert!(
        plan(&t, 0, MOUNT_ITEM).is_ok(),
        "vacuum guard: the right request passes"
    );
}

/// A second item of a skill already registered is refused (a cast names the skill only); once the
/// first entry ends, the second passes.
#[test]
fn one_living_entry_per_skill() {
    let mut t = types();
    let soon = now(&t) + SignedDuration::from_secs(10);
    give(
        &mut t,
        0,
        ItemInstance {
            expires_at: Some(soon),
            ..one(SERIAL, MOUNT_ITEM)
        },
    );
    give(&mut t, 1, one(SERIAL + 1, MOUNT_TWIN));
    assert!(
        plan(&t, 1, MOUNT_TWIN).is_ok(),
        "vacuum guard: alone it passes"
    );
    register(&mut t, 0);
    assert_eq!(plan(&t, 1, MOUNT_TWIN), Err(RegisterRefusal::Registered));
    t.w.clock.advance(std::time::Duration::from_secs(11));
    assert!(
        plan(&t, 1, MOUNT_TWIN).is_ok(),
        "the ended entry does not count"
    );
}

/// A protected item may be registered (K193 (1): a use); the entry keeps its flag.
#[test]
fn a_protected_item_may_be_registered() {
    let mut t = types();
    give(
        &mut t,
        0,
        ItemInstance {
            flag: ItemFlag::ItemFlagSealedNone,
            ..one(SERIAL, PET_ITEM)
        },
    );
    assert_eq!(register(&mut t, 0).flag, ItemFlag::ItemFlagSealedNone);
    // The client gets the item's own flag (recorded: a pet item of flag 10, its entry with 10).
    assert_eq!(t.player(t.p).animals.list[0].item_flag, 100);
}

/// The same serial never makes two entries: the commit's `Outcome::carry_out` keeps an entry the
/// list holds already once (review M-3; the list here is given the entry while its commit waits).
#[test]
fn an_entry_is_held_once() {
    let mut t = types();
    give(&mut t, 0, one(SERIAL, PET_ITEM));
    let entry = plan(&t, 0, PET_ITEM).unwrap().entry;
    let effects = exchange(&t, 0, PET_ITEM);
    t.w.apply(effects);
    let p = t.p;
    t.player_mut(p).animals.entries.push(entry);
    next_job(&mut t).done.send(Ok(())).unwrap();
    t.w.step();
    assert!(
        t.player(t.p).inventory.get(inv(0)).is_none(),
        "vacuum guard: committed"
    );
    assert_eq!(t.player(t.p).animals.entries, [entry]);
}

/// Review M-1: two items of one summon skill sent in the same pass, or the second before the first
/// commits, make one entry: the second Exchange is not started (judged again when it starts), and
/// while the first waits the second is refused as `Registered`. Its item stays.
#[test]
fn a_waiting_registration_takes_its_skill() {
    let mut t = types();
    give(&mut t, 0, one(SERIAL, MOUNT_ITEM));
    give(&mut t, 1, one(SERIAL + 1, MOUNT_TWIN));
    assert!(
        plan(&t, 1, MOUNT_TWIN).is_ok(),
        "vacuum guard: alone it passes"
    );
    let mut effects = exchange(&t, 0, MOUNT_ITEM);
    effects.extend(exchange(&t, 1, MOUNT_TWIN));
    let planned = effects
        .iter()
        .filter(|e| matches!(e, Effect::ItemTxnNoticed { .. }))
        .count();
    assert_eq!(planned, 2, "vacuum guard: both planned in one pass");
    t.w.apply(effects);
    assert_eq!(t.player(t.p).pending_txns().len(), 1, "one started");
    assert_eq!(plan(&t, 1, MOUNT_TWIN), Err(RegisterRefusal::Registered));
    next_job(&mut t).done.send(Ok(())).unwrap();
    t.w.step();
    let player = t.player(t.p);
    assert_eq!(player.animals.entries.len(), 1);
    assert!(player.inventory.get(inv(1)).is_some(), "the twin is kept");
}

/// Review M-2 ruling: a test-shop mount or pet may be registered: a use, not a sale or trade, and the
/// entry never leaves the character (K59 forbids the sale and the trade only).
#[test]
fn a_test_shop_item_may_be_registered() {
    let mut t = types();
    give(
        &mut t,
        0,
        ItemInstance {
            is_test_shop_item: true,
            ..one(SERIAL, PET_ITEM)
        },
    );
    assert!(
        t.player(t.p)
            .inventory
            .get(inv(0))
            .unwrap()
            .is_test_shop_item,
        "vacuum guard: marked"
    );
    let entry = register(&mut t, 0);
    assert_eq!(t.player(t.p).animals.entries, [entry]);
    assert!(t.player(t.p).inventory.get(inv(0)).is_none(), "used up");
}

/// Review M-5: a slot another system's pending exchange holds (here a destroy waiting for its
/// commit), or the same slot's first registration while it waits, is refused `Locked`; once the lock
/// is gone the same request passes. (The trade offer's lock: `tests/trade/refusals.rs`.)
#[test]
fn a_locked_slot_is_not_registered() {
    use ro_game::item::{TxnAction, TxnId, TxnRequest};
    let mut t = types();
    give(&mut t, 0, one(SERIAL, PET_ITEM));
    give(&mut t, 1, one(SERIAL + 1, MOUNT_ITEM));
    let p = t.p;
    let limits = t.w.instance.txn_limits(p).unwrap();
    let player = t.player(p);
    let destroy = ro_game::item::plan(
        &player.inventory,
        player.gold,
        &t.w.content.items,
        &limits,
        TxnRequest {
            id: TxnId::DRAFT,
            character: player.character,
            action: TxnAction::Destroy { at: inv(0) },
        },
    )
    .unwrap();
    assert!(
        plan(&t, 0, PET_ITEM).is_ok(),
        "vacuum guard: unlocked it passes"
    );
    t.player_mut(p).inventory.lock(&destroy, 0).unwrap();
    assert_eq!(plan(&t, 0, PET_ITEM), Err(RegisterRefusal::Locked));
    assert!(!violates(&exchange(&t, 0, PET_ITEM)), "no violation");
    t.player_mut(p).inventory.unlock(&destroy, 0);
    assert!(plan(&t, 0, PET_ITEM).is_ok(), "the lock is gone");
    // The same slot again while its first registration waits.
    let effects = exchange(&t, 1, MOUNT_ITEM);
    t.w.apply(effects);
    assert_eq!(plan(&t, 1, MOUNT_ITEM), Err(RegisterRefusal::Locked));
}

/// Review M-6: an entry is one item; a stack of several pieces is refused and kept (no violation:
/// the dialog takes any slot of the item).
#[test]
fn a_stack_is_not_registered() {
    let mut t = types();
    give(
        &mut t,
        0,
        ItemInstance {
            amount: 2,
            ..one(SERIAL, PET_ITEM)
        },
    );
    give(&mut t, 1, one(SERIAL + 1, PET_ITEM));
    assert!(
        plan(&t, 1, PET_ITEM).is_ok(),
        "vacuum guard: one piece passes"
    );
    assert_eq!(plan(&t, 0, PET_ITEM), Err(RegisterRefusal::Stacked(2)));
    assert!(!violates(&exchange(&t, 0, PET_ITEM)));
    let effects = exchange(&t, 1, PET_ITEM);
    t.w.apply(effects);
    assert!(
        matches!(
            next_job(&mut t).record.ops.as_slice(),
            [ItemOpRecord::Delete { amount: 1, .. }]
        ),
        "one piece used up"
    );
}
