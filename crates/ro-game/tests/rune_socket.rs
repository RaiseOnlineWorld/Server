//! The rules of the rune socket (Phase 5 Task 3, `ro_game::item::rune`): what each stone does to which
//! item, the refusals with their codes, the fee, the rates and the choice of the bonus. The requests are
//! planned on a player without an instance; the flow through the instance is `item_services/rune.rs`, the
//! database `rune_socket_db.rs`, the tables `ro_content::rune`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use jiff::{SignedDuration, Timestamp};
use ro_content::rune::{RUNE_STONES, weight_sum};
use ro_content::{
    Content, Item, ItemBase, ItemDef, ItemGear, RuneBonusRow, RuneBonusTable as Table, RuneTable,
};
use ro_db::AccountPremium;
use ro_game::item::rune::{
    RuneAttempt, RuneOutcome, RuneRefusal as Refusal, RuneRequest, pick_bonus, plan_rune,
};
use ro_game::item::{
    Container, EconomyReason, Inventory, ItemInstance, ItemTxn, SlotRef, TxnClass,
};
use ro_game::player::{Player, RuneSlot};
use ro_game::premium::Premiums;
use ro_game::random_stream::FRandomStream;
use ro_protocol::enums::{ERuinFlagType, ERuinLimitedSlotType, ERuinType, ItemFlag, RuneErrorCode};
use ro_util::{Gold, ItemId, ItemSerial};

/// Every class with a fee, and three without one: jewellery, ancient, rewindable.
const CLASSES: [i32; 13] = [1, 2, 3, 5, 33, 35, 36, 38, 39, 41, 34, 42, 100];
/// The classes that split the upgrade step ("+9.1").
const REGENERATED: [i32; 4] = [5, 35, 38, 41];

/// (kind, slot code) of the test items.
const SWORD: (i32, i32) = (21, 0);
const SPEAR: (i32, i32) = (51, 1);
const TWO_HANDED_SWORD: (i32, i32) = (22, 3);
const BOW: (i32, i32) = (70, 4);
const SHIELD: (i32, i32) = (60, 2);
const RING: (i32, i32) = (93, 12);
const EARRING: (i32, i32) = (91, 10);
const NECKLACE: (i32, i32) = (92, 11);
const BELT: (i32, i32) = (94, 14);
const PICKAXE: (i32, i32) = (150, 117);
const FISHING_ROD: (i32, i32) = (153, 3);
const COSTUME: (i32, i32) = (252, 105);
const SHOULDER: (i32, i32) = (172, 125);
/// The four armour kinds 0xD2, 0xDC, 0xE6 and 0xF0 with the slot codes of body, legs, head, hands, feet.
const ARMOUR_KINDS: [i32; 4] = [210, 220, 230, 240];
const ARMOUR_SLOTS: [(i32, Table); 5] = [
    (5, Table::Pauldron),
    (6, Table::Pad),
    (7, Table::Helmet),
    (8, Table::Glove),
    (9, Table::Boot),
];
const VEST: (i32, i32) = (210, 5);
const HELMET: (i32, i32) = (210, 7);
const BOOTS: (i32, i32) = (210, 9);
/// The tables of temporary runes that hold bonuses in the build: the weapons' and the shield's.
const WEAPON_TIMED: [Table; 3] = [Table::OneHandTimed, Table::TwoHandTimed, Table::ShieldTimed];

const GENESIS: i32 = 508_150_107;
const ARC_GENESIS: i32 = 508_150_119;
const DESIRE: i32 = 508_150_106;
const ARC_UNLOCK: i32 = 508_150_112;
const DESTRUCTION: i32 = 508_150_105;
const ARC_REMOVAL: i32 = 508_150_111;
const SHOULDER_CLEAR: i32 = 508_160_000;
const SHOULDER_WRITE: i32 = 508_161_000;
const SHOULDER_UNLOCK: i32 = 508_162_000;
const SHOULDER_RENEW: i32 = 508_163_000;
/// Common to Unique, and Common to Mythic.
const RUNES: [i32; 4] = [508_150_101, 508_150_102, 508_150_103, 508_150_104];
const ARCSTONES: [i32; 6] = [
    508_150_113,
    508_150_114,
    508_150_115,
    508_150_116,
    508_150_117,
    508_150_118,
];
/// The duration of an arcstone with 20 HP at level 1, and of one whose bonus only shields have.
const ARC_HP: i32 = 3_001;
const ARC_SHIELD_ONLY: i32 = 2_001;

const PURSE: Gold = Gold(1_000_000_000);
const NOW_S: i64 = 1_800_000_000;

fn now() -> Timestamp {
    Timestamp::from_second(NOW_S).unwrap()
}

/// The number of the test item of `shape`, the class `quality` and the upgrade step `step`.
fn number((kind, slot): (i32, i32), quality: i32, step: i32) -> ItemId {
    ItemId(kind * 1_000_000 + slot % 10 * 101_000 + quality * 1_000 + step)
}

fn definition(id: ItemId, (kind, slot): (i32, i32), quality: i32, step: i32) -> ItemDef {
    let name = if REGENERATED.contains(&quality) {
        format!("Test (+{step}.1)")
    } else {
        format!("Test (+{step})")
    };
    ItemDef {
        gear: ItemGear {
            quality,
            ..ItemGear::default()
        },
        ..ItemDef::from_item(Item {
            item_id: id,
            extension_number: 0,
            name,
            kind,
            slot,
            race_code: 0,
            class_code: 0,
            required_level: 0,
            weight: 1,
            defense: 0,
            strength_bonus: 0,
            stamina_bonus: 0,
            dexterity_bonus: 0,
            intelligence_bonus: 0,
            charisma_bonus: 0,
            maximum_health_bonus: 0,
            maximum_mana_bonus: 0,
            duration: 100,
            countable: 0,
        })
    }
}

fn bonus(kind: ERuinType, minimum: i32, maximum: i32, weight: i32) -> RuneBonusRow {
    RuneBonusRow {
        kind,
        minimum,
        maximum,
        weight,
        flag: ERuinFlagType::None,
        limited: ERuinLimitedSlotType::None,
        lifetime_minutes: 0,
    }
}

/// The lifetimes of a temporary rune with their weights.
const LIFETIMES: [(i32, i32); 3] = [(43_200, 5_000), (86_400, 3_000), (129_600, 2_000)];

/// The value of a table's bonuses, so that a rune tells which table it is from.
fn mark(table: Table) -> i32 {
    let place = Table::ALL.iter().position(|t| *t == table).unwrap();
    i32::try_from(place).unwrap() * 100 + 1
}

static CONTENT: LazyLock<Content> = LazyLock::new(|| {
    let mut builder = common::content_builder(common::dorion()).with_premiums();
    let mut shapes = vec![
        SWORD,
        SPEAR,
        TWO_HANDED_SWORD,
        BOW,
        SHIELD,
        RING,
        EARRING,
        NECKLACE,
        BELT,
        PICKAXE,
        FISHING_ROD,
        COSTUME,
        SHOULDER,
    ];
    for kind in ARMOUR_KINDS {
        shapes.extend(ARMOUR_SLOTS.map(|(slot, _)| (kind, slot)));
    }
    let mut rows: Vec<ItemDef> = Vec::new();
    for shape in shapes {
        for quality in CLASSES {
            for step in [7, 8, 9] {
                rows.push(definition(
                    number(shape, quality, step),
                    shape,
                    quality,
                    step,
                ));
            }
        }
    }
    for stone in RUNE_STONES {
        let mut row = definition(stone.item, (97, 17), 0, 0);
        row.item.countable = i32::from(RUNES.contains(&stone.item.0));
        rows.push(row);
    }
    // No stone, although the client's rate table names it.
    rows.push(definition(ItemId(508_150_108), (97, 17), 0, 0));
    let bases: BTreeSet<i32> = rows
        .iter()
        .map(|row| row.item.item_id.0 / 1000 * 1000)
        .collect();
    for base in bases {
        builder = builder.item_base(ItemBase {
            item_base_id: ItemId(base),
            extension_number: 0,
        });
    }
    for row in rows {
        builder = builder.item_def(row);
    }
    for table in Table::ALL {
        let value = mark(table);
        if Table::SHOULDER.contains(&table) {
            for stone in [SHOULDER_WRITE, SHOULDER_RENEW] {
                let row = RuneBonusRow {
                    flag: ERuinFlagType::Reforgable,
                    ..bonus(ERuinType::Hpbonus, value, value, 500)
                };
                builder = builder.rune_bonus(table, stone, row);
            }
        } else if table == Table::HelmetTimed {
            // One record of a timed rune in an armour table: the build's are all empty (P9-139), so
            // this one only shows that each place's own table is read.
            for (minutes, weight) in LIFETIMES {
                let row = RuneBonusRow {
                    flag: ERuinFlagType::Expirated,
                    lifetime_minutes: minutes,
                    ..bonus(ERuinType::Hpbonus, value, value, weight)
                };
                builder = builder.rune_bonus(table, 3_000_000 + ARC_HP, row);
            }
        } else if table.timed().is_none() && !WEAPON_TIMED.contains(&table) {
            // The other armour tables of timed runes hold no bonus, as in the build.
        } else if table.timed().is_some() {
            for stone in RUNES {
                for (kind, weight) in [(ERuinType::Hpbonus, 800), (ERuinType::Acbonus, 900)] {
                    let row = bonus(kind, value, value + 2, weight);
                    builder = builder.rune_bonus(table, stone, row);
                }
            }
        } else {
            // The hand of the build's rows: the one hand's and the shield's left, the two hands' right.
            let hand = if table == Table::TwoHandTimed {
                ERuinLimitedSlotType::RightHand
            } else {
                ERuinLimitedSlotType::LeftHand
            };
            for class in [1, 2, 3, 33, 36, 39] {
                for (minutes, weight) in LIFETIMES {
                    let row = |kind| RuneBonusRow {
                        flag: ERuinFlagType::Expirated,
                        limited: hand,
                        lifetime_minutes: minutes,
                        ..bonus(kind, value, value, weight)
                    };
                    let key = class * 1_000_000 + ARC_HP;
                    builder = builder.rune_bonus(table, key, row(ERuinType::Hpbonus));
                    if table == Table::ShieldTimed {
                        let key = class * 1_000_000 + ARC_SHIELD_ONLY;
                        builder = builder.rune_bonus(table, key, row(ERuinType::Acbonus));
                    }
                }
            }
        }
    }
    builder.build().unwrap()
});

// --- Sockets -------------------------------------------------------------------------------------

const ABSENT: RuneSlot = RuneSlot {
    is_empty: false,
    is_open: false,
    kind: ERuinType::Lock,
    value: 0,
    limited: ERuinLimitedSlotType::None,
    flag: ERuinFlagType::None,
    expiration_time: 0,
};

const PERMANENT: ERuinFlagType = ERuinFlagType::None;
const TEMPORARY: ERuinFlagType = ERuinFlagType::Expirated;
const REFORGEABLE: ERuinFlagType = ERuinFlagType::Reforgable;

fn empty(flag: ERuinFlagType) -> RuneSlot {
    RuneSlot {
        is_empty: true,
        is_open: true,
        kind: ERuinType::Unlock,
        flag,
        ..ABSENT
    }
}

fn locked(flag: ERuinFlagType) -> RuneSlot {
    RuneSlot {
        is_open: true,
        flag,
        ..ABSENT
    }
}

fn filled(flag: ERuinFlagType) -> RuneSlot {
    RuneSlot {
        kind: ERuinType::Strstat,
        value: 5,
        ..empty(flag)
    }
}

fn runes(first: RuneSlot) -> [RuneSlot; 4] {
    [first, ABSENT, ABSENT, ABSENT]
}

// --- Requests ------------------------------------------------------------------------------------

const ITEM_AT: u8 = 3;
const STONE_AT: u8 = 9;

fn at(index: u8) -> SlotRef {
    SlotRef::new(Container::Inventory, u16::from(index)).unwrap()
}

fn item(shape: (i32, i32), quality: i32, sockets: [RuneSlot; 4]) -> ItemInstance {
    let id = number(shape, quality, 9);
    ItemInstance {
        runes: sockets,
        ..ItemInstance::plain(ItemSerial(1), id, 1, 80)
    }
}

fn stone(id: i32) -> ItemInstance {
    ItemInstance::plain(ItemSerial(2), ItemId(id), 1, ARC_HP)
}

fn request(socket: u8) -> RuneRequest {
    RuneRequest {
        item_slot: ITEM_AT,
        socket,
        stone_slot: STONE_AT,
    }
}

/// A player with `item` and `stone` in their slots and [`PURSE`] gold.
fn holding(item: ItemInstance, stone: ItemInstance) -> Player {
    let mut player = common::player(&common::warrior_row(), 1);
    let mut inventory = Inventory::new();
    for (slot, held) in [(ITEM_AT, item), (STONE_AT, stone)] {
        let is_stack = CONTENT.items.get(held.item).unwrap().is_stack();
        inventory.place(at(slot), held, is_stack).unwrap();
    }
    player.inventory = inventory;
    player.gold = PURSE;
    player.weight.maximum = 1_000;
    player
}

fn asked(
    item: ItemInstance,
    stone: ItemInstance,
    socket: u8,
) -> Result<RuneAttempt<'static>, Refusal> {
    plan_rune(&holding(item, stone), request(socket), &CONTENT, now())
}

/// Why the request is refused.
fn refusal(item: ItemInstance, stone: ItemInstance, socket: u8) -> Refusal {
    match asked(item, stone, socket) {
        Err(refusal) => refusal,
        Ok(attempt) => panic!("not refused: {attempt:?}"),
    }
}

/// The outcome of the first roll that works, and its transaction.
fn success(item: ItemInstance, stone: ItemInstance, socket: u8) -> (RuneOutcome, ItemTxn) {
    let attempt = asked(item, stone, socket).unwrap();
    let mut stream = FRandomStream::with_seed(1);
    for _ in 0..1_000 {
        let plan = attempt.roll(&mut stream, now()).unwrap();
        if plan.outcome != RuneOutcome::Failed {
            let txn = attempt
                .transaction(&holding(item, stone), &CONTENT, &plan)
                .unwrap();
            return (plan.outcome, txn);
        }
    }
    panic!("a stone of 60 percent and more never worked in 1000 rolls");
}

/// The item after the first attempt that works.
fn after(held: ItemInstance, stone: ItemInstance, socket: u8) -> ItemInstance {
    let (_, txn) = success(held, stone, socket);
    let mut player = holding(held, stone);
    player.inventory.apply(&txn, &CONTENT.items).unwrap();
    assert_eq!(
        player.inventory.get(at(STONE_AT)),
        None,
        "one stone is gone"
    );
    *player.inventory.get(at(ITEM_AT)).unwrap()
}

// --- The stones ----------------------------------------------------------------------------------

/// Each of the 20 stones on an item it is for: the sockets afterwards.
#[test]
fn every_stone_changes_its_socket_and_nothing_else() {
    let mut seen = BTreeSet::new();
    let four = |rune| [rune; 4];
    let mut check = |id: i32, shape, quality, before: [RuneSlot; 4], first: RuneSlot| {
        let held = item(shape, quality, before);
        let found = after(held, stone(id), 1);
        let mut expected = before;
        expected[0] = first;
        assert_eq!(found.runes, expected, "{id}");
        assert_eq!(
            ItemInstance {
                serial: held.serial,
                runes: held.runes,
                ..found
            },
            held,
            "{id}: everything else stays"
        );
        seen.insert(id);
    };
    let one = runes;
    check(GENESIS, SWORD, 1, one(ABSENT), empty(PERMANENT));
    check(ARC_GENESIS, SWORD, 3, one(ABSENT), empty(TEMPORARY));
    check(DESIRE, SWORD, 1, one(locked(PERMANENT)), empty(PERMANENT));
    check(
        ARC_UNLOCK,
        SWORD,
        1,
        one(locked(TEMPORARY)),
        empty(TEMPORARY),
    );
    check(
        DESTRUCTION,
        SWORD,
        1,
        one(filled(PERMANENT)),
        empty(PERMANENT),
    );
    check(
        ARC_REMOVAL,
        SWORD,
        1,
        one(filled(TEMPORARY)),
        empty(TEMPORARY),
    );
    // A new shoulder has four blank sockets, a dropped one may have locked ones.
    check(
        SHOULDER_UNLOCK,
        SHOULDER,
        33,
        four(ABSENT),
        empty(REFORGEABLE),
    );
    check(
        SHOULDER_UNLOCK,
        SHOULDER,
        33,
        four(locked(REFORGEABLE)),
        empty(REFORGEABLE),
    );
    check(
        SHOULDER_CLEAR,
        SHOULDER,
        33,
        four(filled(REFORGEABLE)),
        empty(REFORGEABLE),
    );

    let mut writes = |id: i32, shape, quality, flag, table: Table, stamped: bool| {
        let held = item(shape, quality, runes(empty(flag)));
        let (outcome, _) = success(held, stone(id), 1);
        let RuneOutcome::Written(rune) = outcome else {
            panic!("{id}: {outcome:?}");
        };
        assert!(
            (mark(table)..=mark(table) + 2).contains(&rune.value),
            "{id}"
        );
        assert_eq!((rune.flag, rune.is_open), (flag, true), "{id}");
        assert_eq!(rune.expiration_time != 0, stamped, "{id}");
        seen.insert(id);
    };
    for (id, quality) in RUNES.into_iter().zip([1, 2, 3, 33]) {
        writes(id, SWORD, quality, PERMANENT, Table::OneHand, false);
    }
    for (id, quality) in ARCSTONES.into_iter().zip([1, 2, 3, 33, 36, 39]) {
        writes(id, SWORD, quality, TEMPORARY, Table::OneHandTimed, true);
    }
    writes(
        SHOULDER_WRITE,
        SHOULDER,
        33,
        REFORGEABLE,
        Table::Shoulder1,
        false,
    );

    let shoulder = item(SHOULDER, 33, [filled(REFORGEABLE); 4]);
    let (outcome, _) = success(shoulder, stone(SHOULDER_RENEW), 1);
    let RuneOutcome::Renewed(all) = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(all.map(|rune| rune.value), Table::SHOULDER.map(mark));
    seen.insert(SHOULDER_RENEW);
    let every: BTreeSet<i32> = RUNE_STONES.iter().map(|stone| stone.item.0).collect();
    assert_eq!(seen, every, "vacuum guard: all 20 stones");
    assert_eq!(seen.len(), 20);
}

/// The Renewal Scroll re-rolls every active shoulder rune at once, whatever their number (official: F 30935,
/// 2026-08-08): two filled sockets get new bonuses of their own tables, the open empty and the locked one stay
/// as they are.
#[test]
fn renewal_rerolls_two_filled_sockets() {
    let old = filled(REFORGEABLE);
    let sockets = [old, old, empty(REFORGEABLE), ABSENT];
    let (outcome, _) = success(item(SHOULDER, 33, sockets), stone(SHOULDER_RENEW), 1);
    let RuneOutcome::Renewed(all) = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(
        [all[0].value, all[1].value],
        [mark(Table::SHOULDER[0]), mark(Table::SHOULDER[1])]
    );
    assert_ne!(all[0], old, "vacuum guard: the first rune was rolled again");
    assert_eq!([all[2], all[3]], [empty(REFORGEABLE), ABSENT]);
    let after = after(item(SHOULDER, 33, sockets), stone(SHOULDER_RENEW), 1);
    assert_eq!(after.runes, all);
}

/// The table follows the place of the item (its name alone says so).
#[test]
fn the_bonus_comes_from_the_table_of_the_items_place() {
    let mut places = vec![
        (SWORD, Table::OneHand),
        (SPEAR, Table::OneHand),
        (TWO_HANDED_SWORD, Table::TwoHand),
        (BOW, Table::TwoHand),
        (SHIELD, Table::Shield),
    ];
    for kind in ARMOUR_KINDS {
        places.extend(ARMOUR_SLOTS.map(|(slot, table)| ((kind, slot), table)));
    }
    assert_eq!(places.len(), 25);
    for (shape, table) in places {
        let held = item(shape, 1, runes(empty(PERMANENT)));
        let (outcome, _) = success(held, stone(RUNES[0]), 1);
        let RuneOutcome::Written(rune) = outcome else {
            panic!("{shape:?}: {outcome:?}");
        };
        assert!(
            (mark(table)..=mark(table) + 2).contains(&rune.value),
            "{shape:?}: {rune:?}"
        );
    }
}

#[test]
fn clearing_empties_only_its_slot() {
    let held = item(
        TWO_HANDED_SWORD,
        3,
        [
            filled(PERMANENT),
            filled(PERMANENT),
            filled(TEMPORARY),
            ABSENT,
        ],
    );
    assert_eq!(
        after(held, stone(DESTRUCTION), 2).runes,
        [
            filled(PERMANENT),
            empty(PERMANENT),
            filled(TEMPORARY),
            ABSENT
        ]
    );
    assert_eq!(
        after(held, stone(ARC_REMOVAL), 3).runes[2],
        empty(TEMPORARY)
    );
    // A temporary rune that has ended is cleared by the same stone, its stamp goes with it.
    let ended = RuneSlot {
        flag: REFORGEABLE,
        expiration_time: 5,
        ..filled(TEMPORARY)
    };
    let held = item(SWORD, 3, runes(ended));
    assert_eq!(
        after(held, stone(ARC_REMOVAL), 1).runes[0],
        empty(TEMPORARY)
    );
    // It is no empty socket: a new rune needs the clearing first.
    assert_eq!(refusal(held, stone(ARCSTONES[2]), 1), Refusal::SocketFilled);
}

// --- Sockets of an item --------------------------------------------------------------------------

#[test]
fn a_two_handed_weapon_has_two_slots_others_one() {
    let mut ones = vec![SWORD, SPEAR, SHIELD];
    for kind in ARMOUR_KINDS {
        ones.extend(ARMOUR_SLOTS.map(|(slot, _)| (kind, slot)));
    }
    let twos = [TWO_HANDED_SWORD, BOW];
    let all = ones
        .into_iter()
        .map(|shape| (shape, 1))
        .chain(twos.map(|shape| (shape, 2)));
    let mut checked = 0;
    for (shape, most) in all {
        let mut sockets = [ABSENT; 4];
        for (index, socket) in (1u8..=4).enumerate() {
            let held = item(shape, 1, sockets);
            if index < most {
                sockets = after(held, stone(GENESIS), socket).runes;
                assert_eq!(sockets[index], empty(PERMANENT), "{shape:?} {socket}");
            } else {
                assert_eq!(
                    refusal(held, stone(GENESIS), socket),
                    Refusal::SocketNotUpgradeable,
                    "{shape:?} {socket}"
                );
            }
            checked += 1;
        }
    }
    assert_eq!(checked, 25 * 4);
    // An existing socket is not created again, whatever it holds.
    for there in [locked(PERMANENT), empty(PERMANENT), filled(PERMANENT)] {
        let held = item(TWO_HANDED_SWORD, 1, runes(there));
        assert_eq!(
            refusal(held, stone(GENESIS), 1),
            Refusal::SocketNotUpgradeable
        );
    }
}

#[test]
fn a_shoulder_has_four() {
    let mut sockets = [ABSENT; 4];
    for (index, socket) in (1u8..=4).enumerate() {
        let held = item(SHOULDER, 33, sockets);
        sockets = after(held, stone(SHOULDER_UNLOCK), socket).runes;
        assert_eq!(sockets[index], empty(REFORGEABLE));
        let held = item(SHOULDER, 33, sockets);
        // The renewal needs one rune at least (official: it re-rolls the active ones, F 30935).
        if index == 0 {
            assert_eq!(
                refusal(held, stone(SHOULDER_RENEW), 1),
                Refusal::NothingToChange
            );
        } else {
            assert!(asked(held, stone(SHOULDER_RENEW), 1).is_ok(), "{index}");
        }
        sockets = after(held, stone(SHOULDER_WRITE), socket).runes;
        assert_eq!(sockets[index].value, mark(Table::SHOULDER[index]));
    }
    let held = item(SHOULDER, 33, sockets);
    assert!(asked(held, stone(SHOULDER_RENEW), 1).is_ok());
    assert_eq!(
        refusal(held, stone(SHOULDER_UNLOCK), 1),
        Refusal::SocketNotUpgradeable
    );
    // The stones of the other sockets do nothing for a shoulder, and the shoulder's nothing for others.
    let fresh = item(SHOULDER, 33, [ABSENT; 4]);
    for id in [
        GENESIS,
        ARC_GENESIS,
        DESIRE,
        DESTRUCTION,
        RUNES[0],
        ARCSTONES[3],
    ] {
        assert_eq!(refusal(fresh, stone(id), 1), Refusal::WrongStone, "{id}");
    }
    for id in [
        SHOULDER_CLEAR,
        SHOULDER_WRITE,
        SHOULDER_UNLOCK,
        SHOULDER_RENEW,
    ] {
        let held = item(SWORD, 33, runes(filled(PERMANENT)));
        assert_eq!(
            refusal(held, stone(id), 1),
            Refusal::ItemNotSuitable,
            "{id}"
        );
    }
}

#[test]
fn a_temporary_slot_needs_its_upgrade_step() {
    let mut allowed = 0;
    for (classes, needed) in [
        (&[1, 2][..], None),
        (&[3, 5][..], Some(9)),
        (&[33, 35, 36, 38, 39, 41][..], Some(8)),
    ] {
        for quality in classes {
            for step in [7, 8, 9] {
                for shape in [SWORD, TWO_HANDED_SWORD, SHIELD] {
                    let held = ItemInstance {
                        item: number(shape, *quality, step),
                        ..item(shape, *quality, [ABSENT; 4])
                    };
                    let found = asked(held, stone(ARC_GENESIS), 1);
                    if needed.is_some_and(|needed| step >= needed) {
                        assert!(found.is_ok(), "{quality} +{step}");
                        allowed += 1;
                    } else {
                        let refused = Some(Refusal::SocketNotUpgradeable);
                        assert_eq!(found.err(), refused, "{quality} +{step}");
                    }
                }
            }
        }
    }
    assert_eq!(allowed, (2 + 6 * 2) * 3, "vacuum guard");
    // One per item, beside the permanent ones; an ended rune still takes the place.
    let beside = [empty(PERMANENT), ABSENT, ABSENT, ABSENT];
    let found = after(item(SWORD, 3, beside), stone(ARC_GENESIS), 2).runes;
    assert_eq!(found[..2], [empty(PERMANENT), empty(TEMPORARY)]);
    for taken in [empty(TEMPORARY), filled(TEMPORARY), filled(REFORGEABLE)] {
        assert_eq!(
            refusal(item(SWORD, 3, runes(taken)), stone(ARC_GENESIS), 2),
            Refusal::SocketNotUpgradeable
        );
    }
}

/// Armour (0xD2, 0xDC, 0xE6, 0xF0) never gets a temporary socket, whatever its class and step.
#[test]
fn a_kind_without_temporary_slots_is_refused() {
    let mut checked = 0;
    for kind in ARMOUR_KINDS {
        for (slot, _) in ARMOUR_SLOTS {
            for quality in [3, 33, 41] {
                let held = item((kind, slot), quality, [ABSENT; 4]);
                assert_eq!(
                    refusal(held, stone(ARC_GENESIS), 1),
                    Refusal::SocketNotUpgradeable
                );
                assert!(asked(held, stone(GENESIS), 1).is_ok(), "a permanent one");
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 60);
}

// --- Quality -------------------------------------------------------------------------------------

const TIERS: [&[i32]; 6] = [&[1], &[2], &[3, 5], &[33, 35], &[36, 38], &[39, 41]];

#[test]
fn a_rune_above_the_items_quality_is_refused() {
    let mut refused = 0;
    for (rune_tier, id) in RUNES.into_iter().enumerate() {
        for (item_tier, classes) in TIERS.iter().enumerate() {
            for quality in *classes {
                let held = item(SWORD, *quality, runes(empty(PERMANENT)));
                let found = asked(held, stone(id), 1).err();
                let expected = (rune_tier > item_tier).then_some(Refusal::ItemNotSuitable);
                assert_eq!(found, expected, "{id} on {quality}");
                refused += usize::from(expected.is_some());
            }
        }
    }
    // Rare on 1; Epic on 1, 2; Unique on 1, 2, 3, 5.
    assert_eq!(refused, 7);
}

#[test]
fn a_temporary_rune_needs_the_exact_quality() {
    let mut fitting = 0;
    for (rune_tier, id) in ARCSTONES.into_iter().enumerate() {
        for (item_tier, classes) in TIERS.iter().enumerate() {
            for quality in *classes {
                let held = item(SWORD, *quality, runes(empty(TEMPORARY)));
                let found = asked(held, stone(id), 1).err();
                let expected = (rune_tier != item_tier).then_some(Refusal::ItemNotSuitable);
                assert_eq!(found, expected, "{id} on {quality}");
                fitting += usize::from(expected.is_none());
            }
        }
    }
    assert_eq!(fitting, 10);
}

/// An arcstone names its bonus by its duration: only the lifetime is rolled, and it ends that many
/// minutes from now.
#[test]
fn an_arcstone_writes_its_own_bonus_for_one_of_the_lifetimes() {
    let held = item(SWORD, 3, runes(empty(TEMPORARY)));
    let attempt = asked(held, stone(ARCSTONES[2]), 1).unwrap();
    let mut stream = FRandomStream::with_seed(7);
    let mut ends = BTreeSet::new();
    for _ in 0..300 {
        match attempt.roll(&mut stream, now()).unwrap().outcome {
            RuneOutcome::Failed => {}
            RuneOutcome::Written(rune) => {
                assert_eq!(
                    RuneSlot {
                        expiration_time: 0,
                        ..rune
                    },
                    RuneSlot {
                        kind: ERuinType::Hpbonus,
                        value: mark(Table::OneHandTimed),
                        limited: ERuinLimitedSlotType::LeftHand,
                        ..empty(TEMPORARY)
                    }
                );
                ends.insert(i64::from(rune.expiration_time) - NOW_S);
            }
            other => panic!("{other:?}"),
        }
    }
    let expected = LIFETIMES.map(|(minutes, _)| i64::from(minutes) * 60);
    assert_eq!(ends, BTreeSet::from(expected), "30, 60 and 90 days");

    let with = |duration| ItemInstance {
        duration,
        ..stone(ARCSTONES[2])
    };
    // A bonus only shields have, and none at all.
    assert_eq!(
        refusal(held, with(ARC_SHIELD_ONLY), 1),
        Refusal::ItemNotSuitable
    );
    let shield = item(SHIELD, 3, runes(empty(TEMPORARY)));
    assert!(asked(shield, with(ARC_SHIELD_ONLY), 1).is_ok());
    for none in [-1, 0, 1, 8_001, 1_000_000, i32::MAX] {
        assert_eq!(refusal(held, with(none), 1), Refusal::NotAStone, "{none}");
    }
}

/// C-11 (`docs/phase-9/re-c11-runeslot-socket-types.md`, P9-385): a rune is accepted only when its socket
/// is open, the socket's nature (`RuinFlag`: permanent 0, temporary 1, reforgeable 2) is the rune's, and
/// its `LimitedSlot` is a hand the item is worn in. The Arcstones of the build are limited: the one
/// hand's and the shield's to the left hand, the two hands' to the right (K329).
#[test]
fn c11_a_rune_needs_an_open_socket_of_its_nature_and_a_hand_of_the_item() {
    use ERuinLimitedSlotType as Hand;
    let arcstone = stone(ARCSTONES[2]);
    let written = |table, hand| RuneSlot {
        kind: ERuinType::Hpbonus,
        value: mark(table),
        limited: hand,
        ..empty(TEMPORARY)
    };
    // Accepted: a one-handed weapon for either hand, the shield (left), a two-handed sword (right).
    let accepted = [
        (SWORD, written(Table::OneHandTimed, Hand::LeftHand)),
        (SHIELD, written(Table::ShieldTimed, Hand::LeftHand)),
        (
            TWO_HANDED_SWORD,
            written(Table::TwoHandTimed, Hand::RightHand),
        ),
    ];
    for (shape, expected) in accepted {
        let held = item(shape, 3, runes(empty(TEMPORARY)));
        let (outcome, _) = success(held, arcstone, 1);
        let RuneOutcome::Written(rune) = outcome else {
            panic!("{shape:?}: {outcome:?}");
        };
        assert_eq!(
            RuneSlot {
                expiration_time: 0,
                ..rune
            },
            expected,
            "{shape:?}"
        );
        let lifetime = i64::from(rune.expiration_time) - NOW_S;
        let lifetimes = LIFETIMES.map(|(minutes, _)| i64::from(minutes) * 60);
        assert!(lifetimes.contains(&lifetime), "{shape:?}: {lifetime}");
    }
    // A permanent rune and a shoulder's rune in a socket of their own nature.
    assert!(asked(item(SWORD, 1, runes(empty(PERMANENT))), stone(RUNES[0]), 1).is_ok());
    let shoulder = |socket| item(SHOULDER, 33, [socket, ABSENT, ABSENT, ABSENT]);
    assert!(asked(shoulder(empty(REFORGEABLE)), stone(SHOULDER_WRITE), 1).is_ok());

    let refused = [
        // (a) The socket is not open: none, or a locked one.
        (
            item(SWORD, 3, [ABSENT; 4]),
            arcstone,
            Refusal::SocketNotUpgradeable,
        ),
        (
            item(SWORD, 3, runes(locked(TEMPORARY))),
            arcstone,
            Refusal::SocketNotUpgradeable,
        ),
        // (b) The socket is of another nature: a reforgeable one for an Arcstone, a temporary one for a
        // permanent rune, a permanent one of a shoulder for the shoulder's rune.
        (
            item(SWORD, 3, runes(empty(REFORGEABLE))),
            arcstone,
            Refusal::WrongStone,
        ),
        (
            item(SWORD, 1, runes(empty(TEMPORARY))),
            stone(RUNES[0]),
            Refusal::WrongStone,
        ),
        (
            shoulder(empty(PERMANENT)),
            stone(SHOULDER_WRITE),
            Refusal::WrongStone,
        ),
        // (c) The rune's hand is not the item's: a spear of the right hand only takes no Arcstone of the
        // left hand, a bow (two-handed, left) none of the right.
        (
            item(SPEAR, 3, runes(empty(TEMPORARY))),
            arcstone,
            Refusal::ItemNotSuitable,
        ),
        (
            item(BOW, 3, runes(empty(TEMPORARY))),
            arcstone,
            Refusal::ItemNotSuitable,
        ),
    ];
    let mut codes = BTreeSet::new();
    for (held, laid, why) in refused {
        let found = refusal(held, laid, 1);
        assert_eq!(found, why, "{:?} {:?}", held.runes[0], laid.item);
        codes.insert(u8::from(found.code()));
    }
    assert_eq!(
        codes,
        BTreeSet::from([
            u8::from(RuneErrorCode::SocketNotUpgradeable),
            u8::from(RuneErrorCode::WrongStone),
            u8::from(RuneErrorCode::ItemNotSuitable),
        ])
    );
    assert_eq!((accepted.len(), refused.len()), (3, 7), "vacuum guard");
}

// --- What takes no runes -------------------------------------------------------------------------

/// K216 (1), K324: no rune stone works on jewellery. The jewellery of build 2026-12-04 has the classes 1
/// to 3 too, which have a fee: its kind decides, not its class. Every one of the 20 stones is refused,
/// with an empty, a filled and a temporary socket or none.
#[test]
fn jewellery_is_refused_and_nothing_is_taken() {
    let mut checked = 0;
    for shape in [RING, EARRING, NECKLACE, BELT] {
        for quality in [1, 2, 3, 33, 34] {
            for id in RUNE_STONES.map(|stone| stone.item.0) {
                for sockets in [
                    runes(ABSENT),
                    runes(empty(PERMANENT)),
                    runes(filled(PERMANENT)),
                    runes(empty(TEMPORARY)),
                ] {
                    let held = item(shape, quality, sockets);
                    assert_eq!(
                        refusal(held, stone(id), 1),
                        Refusal::ItemNotSuitable,
                        "{shape:?} {quality} {id}"
                    );
                    assert_eq!(
                        Refusal::ItemNotSuitable.code(),
                        RuneErrorCode::ItemNotSuitable
                    );
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, 4 * 5 * 20 * 4);
    for other in [PICKAXE, FISHING_ROD, COSTUME] {
        let held = item(other, 3, [ABSENT; 4]);
        assert_eq!(refusal(held, stone(GENESIS), 1), Refusal::ItemNotSuitable);
    }
    for without_fee in [34, 42, 100] {
        let held = item(SWORD, without_fee, [ABSENT; 4]);
        assert_eq!(refusal(held, stone(GENESIS), 1), Refusal::ItemNotSuitable);
    }
}

#[test]
fn a_locked_item_is_refused() {
    use ItemFlag as F;
    let flagged = |held: ItemInstance, flag| ItemInstance { flag, ..held };
    let held = item(SWORD, 1, [ABSENT; 4]);
    for (flag, why) in [
        (F::ItemFlagSealed, Refusal::ItemNotSuitable),
        (F::ItemFlagLockall, Refusal::ItemNotSuitable),
        (F::ItemFlagDuplicate, Refusal::ItemNotSuitable),
        (F::ItemFlagWaitingprocess, Refusal::ItemNotSuitable),
        (F::ItemFlagNotRuneable, Refusal::ItemNotSuitable),
        (F::ItemFlagSealedNone, Refusal::Protected),
    ] {
        assert_eq!(refusal(flagged(held, flag), stone(GENESIS), 1), why);
    }
    for (flag, why) in [
        (F::ItemFlagSealed, Refusal::StoneNotUsable),
        (F::ItemFlagLockall, Refusal::StoneNotUsable),
        (F::ItemFlagRented, Refusal::StoneNotUsable),
        (F::ItemFlagSealedNone, Refusal::Protected),
    ] {
        assert_eq!(refusal(held, flagged(stone(GENESIS), flag), 1), why);
    }
    // The strictest binding passes to the item (K197 (2)); a rented item stays rented.
    for (own, of_stone, becomes) in [
        (F::ItemFlagNone, F::ItemFlagNone, F::ItemFlagNone),
        (F::ItemFlagNone, F::ItemFlagSoulbound, F::ItemFlagSoulbound),
        (F::ItemFlagBound, F::ItemFlagNone, F::ItemFlagBound),
        (F::ItemFlagRented, F::ItemFlagNone, F::ItemFlagRented),
    ] {
        let found = after(flagged(held, own), flagged(stone(GENESIS), of_stone), 1);
        assert_eq!(found.flag, becomes, "{own:?} {of_stone:?}");
    }
}

/// A timed item keeps its end; a stone is used up until the second its time is over.
#[test]
fn a_timed_item_stays_timed_and_an_ended_stone_is_refused() {
    let end = now() + SignedDuration::from_hours(1);
    let held = ItemInstance {
        expires_at: Some(end),
        remaining_rental_time: 4,
        ..item(SWORD, 1, [ABSENT; 4])
    };
    let found = after(held, stone(GENESIS), 1);
    assert_eq!(
        (found.expires_at, found.remaining_rental_time),
        (Some(end), 4)
    );
    let timed = |seconds| ItemInstance {
        expires_at: Some(Timestamp::from_second(NOW_S + seconds).unwrap()),
        ..stone(GENESIS)
    };
    assert_eq!(after(held, timed(1), 1).expires_at, Some(end));
    assert_eq!(refusal(held, timed(0), 1), Refusal::StoneNotUsable);
    let rented = ItemInstance {
        remaining_rental_time: 1,
        ..stone(GENESIS)
    };
    assert_eq!(refusal(held, rented, 1), Refusal::StoneNotUsable);
}

/// K59: the value of a test shop stone never reaches an item that can be sold.
#[test]
fn a_test_shop_stone_works_on_a_test_shop_item_only() {
    let marked = |held: ItemInstance| ItemInstance {
        is_test_shop_item: true,
        ..held
    };
    let held = item(SWORD, 1, runes(empty(PERMANENT)));
    for id in [DESIRE, RUNES[0], DESTRUCTION] {
        let sockets = match id {
            DESIRE => runes(locked(PERMANENT)),
            DESTRUCTION => runes(filled(PERMANENT)),
            _ => held.runes,
        };
        let held = ItemInstance {
            runes: sockets,
            ..held
        };
        assert_eq!(refusal(held, marked(stone(id)), 1), Refusal::StoneNotUsable);
        assert!(asked(marked(held), marked(stone(id)), 1).is_ok());
        assert!(after(marked(held), stone(id), 1).is_test_shop_item);
    }
}

// --- Refusals ------------------------------------------------------------------------------------

/// Every refusal of the rules, by a request that meets it, and the code the client's window knows.
#[test]
fn each_refusal_has_its_code() {
    use RuneErrorCode as Code;
    let sword = item(SWORD, 1, runes(empty(PERMANENT)));
    let ask = |held, laid, request| {
        plan_rune(&holding(held, laid), request, &CONTENT, now()).expect_err("a refusal")
    };
    let poor = {
        let mut player = holding(item(SWORD, 1, [ABSENT; 4]), stone(GENESIS));
        player.gold = Gold(9_999_999);
        plan_rune(&player, request(1), &CONTENT, now())
            .err()
            .unwrap()
    };
    let slots = |item_slot, socket, stone_slot| RuneRequest {
        item_slot,
        socket,
        stone_slot,
    };
    let rune = stone(RUNES[0]);
    let mut codes = BTreeSet::new();
    for (found, why, code) in [
        (
            ask(sword, rune, request(0)),
            Refusal::NoSuchSocket,
            Code::InvalidSocket,
        ),
        (
            ask(sword, rune, request(5)),
            Refusal::NoSuchSocket,
            Code::InvalidSocket,
        ),
        (
            ask(sword, rune, slots(4, 1, STONE_AT)),
            Refusal::NoItem,
            Code::WrongItem,
        ),
        (
            ask(sword, rune, slots(255, 1, STONE_AT)),
            Refusal::NoItem,
            Code::WrongItem,
        ),
        (
            ask(sword, rune, slots(ITEM_AT, 1, 4)),
            Refusal::NoStone,
            Code::MissingStone,
        ),
        (
            ask(sword, rune, slots(ITEM_AT, 1, 255)),
            Refusal::NoStone,
            Code::MissingStone,
        ),
        (
            ask(sword, stone(508_150_108), request(1)),
            Refusal::NotAStone,
            Code::InvalidStone,
        ),
        (
            ask(item(RING, 1, [ABSENT; 4]), rune, request(1)),
            Refusal::ItemNotSuitable,
            Code::ItemNotSuitable,
        ),
        // A permanent rune for a temporary socket.
        (
            ask(item(SWORD, 1, runes(empty(TEMPORARY))), rune, request(1)),
            Refusal::WrongStone,
            Code::WrongStone,
        ),
        // No socket, and a locked one.
        (
            ask(sword, rune, request(2)),
            Refusal::SocketNotUpgradeable,
            Code::SocketNotUpgradeable,
        ),
        (
            ask(item(SWORD, 1, runes(locked(PERMANENT))), rune, request(1)),
            Refusal::SocketNotUpgradeable,
            Code::SocketNotUpgradeable,
        ),
        (
            ask(item(SWORD, 1, runes(filled(PERMANENT))), rune, request(1)),
            Refusal::SocketFilled,
            Code::SocketOnlyCleared,
        ),
        (
            ask(sword, stone(DESTRUCTION), request(1)),
            Refusal::NothingToChange,
            Code::NotSuitableForOperation,
        ),
        (poor, Refusal::NotEnoughGold, Code::NotEnoughGold),
    ] {
        assert_eq!((found, found.code()), (why, code));
        codes.insert(u8::from(code));
    }
    assert_eq!(codes, BTreeSet::from([0, 1, 3, 4, 5, 6, 8, 9, 10, 12]));
    // The refusals of the instance and the item core.
    for (refusal, code) in [
        (Refusal::NotNow, 7),
        (Refusal::Failed, 11),
        (Refusal::Protected, 3),
        (Refusal::StoneNotUsable, 0),
    ] {
        assert_eq!(u8::from(refusal.code()), code);
    }
    assert!(Refusal::Protected.chat_line().is_some());
}

#[test]
fn the_same_slot_for_item_and_stone_is_refused() {
    let player = holding(item(SWORD, 1, [ABSENT; 4]), stone(GENESIS));
    for slot in [ITEM_AT, STONE_AT] {
        let same = RuneRequest {
            item_slot: slot,
            socket: 1,
            stone_slot: slot,
        };
        let found = plan_rune(&player, same, &CONTENT, now()).err();
        assert_eq!(found, Some(Refusal::NoStone));
    }
}

#[test]
fn a_request_outside_the_inventory_or_the_sockets_is_noticed() {
    let of = |item_slot, socket, stone_slot| {
        RuneRequest {
            item_slot,
            socket,
            stone_slot,
        }
        .outside()
        .is_some()
    };
    assert!(!of(ITEM_AT, 1, STONE_AT) && !of(0, 4, 1));
    for (item_slot, socket, stone_slot) in [(255, 1, 0), (0, 1, 255), (0, 0, 1), (0, 5, 1)] {
        assert!(of(item_slot, socket, stone_slot));
    }
}

// --- Fee, rate, roll -----------------------------------------------------------------------------

#[test]
fn the_premium_discount_is_taken_off() {
    let held = item(SWORD, 33, [ABSENT; 4]);
    let mut player = holding(held, stone(GENESIS));
    let fee = |player: &Player| {
        plan_rune(player, request(1), &CONTENT, now())
            .unwrap()
            .fee()
    };
    assert_eq!(fee(&player), Gold(100_000_000));
    // The Battle premium (kind 2): 15 %, the 85 million of the official list.
    let battle = AccountPremium {
        premium_type: 2,
        active_server: 0,
        expires_at: now() + SignedDuration::from_hours(1),
        is_active: true,
    };
    player.premiums = Premiums::from_stored(
        &[battle],
        NOW_S,
        ro_game::server_number::ServerNumber::DEVELOPMENT,
    );
    assert_eq!(fee(&player), Gold(85_000_000));
    // The gold has to cover the lowered fee, not the full one.
    player.gold = Gold(85_000_000);
    assert_eq!(fee(&player), Gold(85_000_000));
    player.gold = Gold(84_999_999);
    let found = plan_rune(&player, request(1), &CONTENT, now()).err();
    assert_eq!(found, Some(Refusal::NotEnoughGold));
}

/// The rate decides on the draw of 1 to 100 alone: the same draws, made here, say which attempt works.
#[test]
fn the_rates_follow_the_stone() {
    for (id, quality, percent) in [
        (RUNES[0], 1, 60),
        (RUNES[1], 2, 70),
        (RUNES[2], 3, 80),
        (RUNES[3], 33, 90),
        (ARCSTONES[0], 1, 60),
        (ARCSTONES[5], 39, 90),
    ] {
        let flag = if RUNES.contains(&id) {
            PERMANENT
        } else {
            TEMPORARY
        };
        let held = item(SWORD, quality, runes(empty(flag)));
        let attempt = asked(held, stone(id), 1).unwrap();
        assert_eq!(attempt.success_percent(), percent, "{id}");
        let (mut worked, mut failed) = (0, 0);
        for seed in 0..500 {
            let drawn = FRandomStream::with_seed(seed).rand_range(1, 100);
            let plan = attempt
                .roll(&mut FRandomStream::with_seed(seed), now())
                .unwrap();
            assert_eq!(
                plan.outcome != RuneOutcome::Failed,
                drawn <= percent,
                "{id} seed {seed}"
            );
            if drawn <= percent {
                worked += 1;
            } else {
                failed += 1;
            }
        }
        assert!(worked > 0 && failed > 0, "vacuum guard: {worked} {failed}");
    }
    let certain = asked(item(SWORD, 1, [ABSENT; 4]), stone(GENESIS), 1).unwrap();
    assert_eq!(certain.success_percent(), 100);
    for seed in 0..500 {
        let plan = certain
            .roll(&mut FRandomStream::with_seed(seed), now())
            .unwrap();
        assert_eq!(plan.outcome, RuneOutcome::Opened);
    }
}

/// Both bonuses of the stone come, each with every value of its range.
#[test]
fn a_rune_has_a_bonus_and_a_value_of_its_stone() {
    let held = item(SWORD, 1, runes(empty(PERMANENT)));
    let attempt = asked(held, stone(RUNES[0]), 1).unwrap();
    let mut stream = FRandomStream::with_seed(11);
    let mut seen = BTreeSet::new();
    for _ in 0..500 {
        if let RuneOutcome::Written(rune) = attempt.roll(&mut stream, now()).unwrap().outcome {
            seen.insert((u8::from(rune.kind), rune.value - mark(Table::OneHand)));
        }
    }
    let (ac, hp) = (u8::from(ERuinType::Acbonus), u8::from(ERuinType::Hpbonus));
    let expected = [ac, hp].map(|kind| [0, 1, 2].map(|value| (kind, value)));
    assert_eq!(seen, expected.into_iter().flatten().collect());
}

/// The stone and the fee are gone, the item is untouched and held until the commit.
#[test]
fn a_failed_attempt_burns_the_stone() {
    let held = item(SWORD, 1, runes(empty(PERMANENT)));
    let laid = ItemInstance {
        amount: 3,
        ..stone(RUNES[0])
    };
    let mut player = holding(held, laid);
    let attempt = plan_rune(&player, request(1), &CONTENT, now()).unwrap();
    let plan = (0..)
        .map(|seed| {
            attempt
                .roll(&mut FRandomStream::with_seed(seed), now())
                .unwrap()
        })
        .find(|plan| plan.outcome == RuneOutcome::Failed)
        .unwrap();
    assert_eq!((plan.fee, plan.consumed), (Gold(1_000_000), at(STONE_AT)));
    let txn = attempt.transaction(&player, &CONTENT, &plan).unwrap();
    assert_eq!(txn.class(), TxnClass::Exchange);
    assert_eq!(txn.gold_delta(), -1_000_000);
    assert_eq!(txn.reason(), Some(EconomyReason::RUNE));
    assert_eq!(txn.touched(), BTreeSet::from([at(ITEM_AT), at(STONE_AT)]));
    player.inventory.apply(&txn, &CONTENT.items).unwrap();
    assert_eq!(player.inventory.get(at(ITEM_AT)), Some(&held));
    assert_eq!(player.inventory.get(at(STONE_AT)).unwrap().amount, 2);

    // The record: the socket as it is, and that the material is burned.
    let notice = attempt.notice(&plan, Gold(2_100_000_000));
    let record = player.rune_changed(&notice).unwrap();
    assert_eq!(
        (
            record.target_inventory_slot,
            record.rune_stone_inventory_slot,
            record.rune_slot_number
        ),
        (ITEM_AT, STONE_AT, 1)
    );
    assert!(record.is_burn_material && record.rune_is_slot_open);
    assert_eq!(record.rune_type, ERuinType::Unlock);
}

/// A slot that a pending exchange holds is refused, the item's and the stone's.
#[test]
fn a_slot_of_a_pending_exchange_is_refused() {
    let held = item(SWORD, 1, [ABSENT; 4]);
    let mut player = holding(held, stone(GENESIS));
    let attempt = plan_rune(&player, request(1), &CONTENT, now()).unwrap();
    let plan = attempt
        .roll(&mut FRandomStream::with_seed(1), now())
        .unwrap();
    let txn = attempt.transaction(&player, &CONTENT, &plan).unwrap();
    player.inventory.lock(&txn, 0).unwrap();
    let again = plan_rune(&player, request(1), &CONTENT, now()).err();
    assert_eq!(again, Some(Refusal::NotNow));
    player.inventory.unlock(&txn, 0);
    assert!(plan_rune(&player, request(1), &CONTENT, now()).is_ok());
}

/// The vest of the armour tests is one the rules know (vacuum guard of the shapes).
#[test]
fn the_test_items_are_reachable() {
    for (shape, quality) in [(VEST, 1), (SWORD, 41), (SHOULDER, 33), (BOW, 36)] {
        assert!(CONTENT.items.is_reachable(number(shape, quality, 9)));
    }
}

// --- K324: relative weights ----------------------------------------------------------------------

/// K324: the weights are relative. A pool of three bonuses whose weights add up to 2,400 (a fourth, an
/// excluded bonus, is neither in the pool nor in the sum) gives each bonus by its weight over that sum:
/// the counts of 10,000 draws of the seed 324 are exact, and every draw gives a bonus.
#[test]
fn k324_a_bonus_is_drawn_by_its_share_of_the_allowed_weights() {
    let stone = RUNES[0];
    let rows = [
        (ERuinType::Hpbonus, 800),
        (ERuinType::Maxweightbonus, 750),
        (ERuinType::Acbonus, 900),
        (ERuinType::Strstat, 700),
    ]
    .map(|(kind, weight)| (Table::Helmet, stone, bonus(kind, 1, 1, weight)));
    let table = RuneTable::new(rows, &[ERuinType::Maxweightbonus]).unwrap();
    let pool = table.pool(Table::Helmet, stone);
    assert_eq!(pool.len(), 3);
    assert_eq!(
        weight_sum(pool),
        Some(2_400),
        "the excluded bonus is not in the sum"
    );
    let mut stream = FRandomStream::with_seed(324);
    let mut counts: BTreeMap<u8, u32> = BTreeMap::new();
    for draw in 0..10_000 {
        let row = pick_bonus(pool, &mut stream).unwrap_or_else(|| panic!("draw {draw}: no bonus"));
        *counts.entry(u8::from(row.kind)).or_default() += 1;
    }
    let expected = BTreeMap::from([
        (u8::from(ERuinType::Hpbonus), 3_350),
        (u8::from(ERuinType::Acbonus), 3_744),
        (u8::from(ERuinType::Strstat), 2_906),
    ]);
    assert_eq!(counts, expected);
    assert_eq!(counts.values().sum::<u32>(), 10_000, "vacuum guard");
    assert_eq!(
        pick_bonus(&[], &mut stream),
        None,
        "only a pool without weight gives none"
    );
}

/// K324 through the attempt: 1,000 rolls of a common rune (60 percent) on one stream of the seed 324.
/// Every roll that works writes one of the two bonuses of the stone (weights 800 and 900); none works
/// without a bonus.
#[test]
fn k324_a_rune_that_takes_always_gets_a_bonus() {
    let held = item(SWORD, 1, runes(empty(PERMANENT)));
    let attempt = asked(held, stone(RUNES[0]), 1).unwrap();
    let mut stream = FRandomStream::with_seed(324);
    let (mut failed, mut hp, mut ac) = (0, 0, 0);
    for roll in 0..1_000 {
        match attempt.roll(&mut stream, now()).unwrap().outcome {
            RuneOutcome::Failed => failed += 1,
            RuneOutcome::Written(rune) if rune.kind == ERuinType::Hpbonus => hp += 1,
            RuneOutcome::Written(rune) if rune.kind == ERuinType::Acbonus => ac += 1,
            other => panic!("roll {roll}: {other:?}"),
        }
    }
    assert_eq!((failed, hp, ac), (388, 269, 343));
}

// --- P9-139: a timed rune that ends --------------------------------------------------------------

/// P9-139 (`docs/phase-9/re-r2-p9-139-expirated-runes.md`): every place has its `_Expirated` table, and an
/// ended timed rune is refreshed to the matching record of its own place's table. The weapons' and the
/// shield's records hold the bonus: the rune stays, `Reforgable`, as before. The helmet's test table
/// holds one record too; the boots' and the vest's tables hold none (as every armour table of the
/// build), and a ring takes no rune (K324): their sockets are left empty temporary ones. A bonus or a
/// value its own table does not hold leaves the socket empty as well.
#[test]
fn an_ended_timed_rune_becomes_the_record_of_its_places_table() {
    let stamp = i32::try_from(NOW_S).unwrap();
    let timed = |kind, value| RuneSlot {
        kind,
        value,
        limited: ERuinLimitedSlotType::LeftHand,
        expiration_time: stamp,
        ..empty(TEMPORARY)
    };
    let hp = ERuinType::Hpbonus;
    let cases = [
        (SWORD, timed(hp, mark(Table::OneHandTimed)), true),
        (TWO_HANDED_SWORD, timed(hp, mark(Table::TwoHandTimed)), true),
        (SHIELD, timed(hp, mark(Table::ShieldTimed)), true),
        (
            SHIELD,
            timed(ERuinType::Acbonus, mark(Table::ShieldTimed)),
            true,
        ),
        (HELMET, timed(hp, mark(Table::HelmetTimed)), true),
        (BOOTS, timed(hp, mark(Table::BootTimed)), false),
        (VEST, timed(hp, mark(Table::PauldronTimed)), false),
        (RING, timed(hp, mark(Table::OneHandTimed)), false),
        // The one-hand table's bonus with another table's value, and a bonus it does not hold.
        (SWORD, timed(hp, mark(Table::TwoHandTimed)), false),
        (
            SWORD,
            timed(ERuinType::Acbonus, mark(Table::OneHandTimed)),
            false,
        ),
    ];
    for (shape, rune, stays) in cases {
        let beside = filled(PERMANENT);
        let held = item(shape, 3, [rune, beside, ABSENT, ABSENT]);
        let mut player = holding(held, stone(GENESIS));
        assert!(
            !player.runes_ended(NOW_S - 1),
            "{shape:?}: one second early"
        );
        assert!(player.runes_ended(NOW_S), "{shape:?}");
        assert_eq!(player.end_runes(NOW_S, &CONTENT), 1, "{shape:?}");
        let after = player.inventory.get(at(ITEM_AT)).unwrap().runes;
        let first = if stays {
            RuneSlot {
                flag: REFORGEABLE,
                ..rune
            }
        } else {
            empty(TEMPORARY)
        };
        assert_eq!(after, [first, beside, ABSENT, ABSENT], "{shape:?} {rune:?}");
        assert!(!player.runes_ended(NOW_S), "{shape:?}: once only");
        assert_eq!(player.end_runes(NOW_S, &CONTENT), 0, "{shape:?}");
    }
    let kept = cases.iter().filter(|(_, _, stays)| *stays).count();
    assert_eq!((kept, cases.len()), (5, 10), "vacuum guard");
}
