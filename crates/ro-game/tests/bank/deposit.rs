//! Operation 2 (`InventoryToBanka`): where the pieces go, what is written, what is refused.

use ro_protocol::enums::ServerEconomyReason;

use super::*;

const BAG: Container = Container::Inventory;
const VAULT: Container = Container::Bank;

/// A whole item moves as it is; a part of a stack becomes a new stack with a serial of its own; onto
/// a stack of its kind the pieces join it. The log names each piece once, from the character's side.
// covers: rpc:ModularPlayerCharacter_C.ServerBankaIslem rpc:ModularPlayerCharacter_C.SendClinetBankaIslem
#[tokio::test]
async fn a_deposit_moves_splits_and_merges() {
    let mut b = at_the_bank().await;
    b.set_items(&[(inv(0), sword(1)), (inv(1), potions(2, 40))]);

    let (record, answer) = b.carried_out((DEPOSIT, 159, 0, 1)).await;
    assert_eq!(told(&answer), (DEPOSIT, 159, 0, (SWORD.0, 1, 1), EMPTY));
    assert_eq!(log(&record), [(1, SWORD.0, -1)]);
    let npc = record.counterpart.unwrap();
    assert_eq!((npc.kind, npc.id), (1, Some(i64::from(BANKER_NPC))));
    assert_eq!((record.gold, record.bank_gold), (None, None));

    // 15 of 40 into an empty slot, although no other stack is there.
    let (record, answer) = b.carried_out((DEPOSIT, 4, 1, 15)).await;
    assert_eq!(
        told(&answer),
        (DEPOSIT, 4, 1, (POTION.0, 15, 0), (POTION.0, 25, 0)),
        "a plain stack has no serial on the wire"
    );
    assert_eq!(log(&record), [(2, POTION.0, -15)]);
    assert_eq!(
        b.state(),
        [
            (BAG, 1, 2, POTION.0, 25),
            (VAULT, 4, 5_000, POTION.0, 15),
            (VAULT, 159, 1, SWORD.0, 1),
        ]
    );

    // The rest joins it: the stack left behind is gone.
    let (record, answer) = b.carried_out((DEPOSIT, 4, 1, 25)).await;
    assert_eq!(told(&answer), (DEPOSIT, 4, 1, (POTION.0, 40, 0), EMPTY));
    assert_eq!(log(&record), [(2, POTION.0, -25)]);
    assert_eq!(b.player().weight.carried, 0, "the bank weighs nothing");
}

/// The item rows of a record as (serial, item, pieces); every one is a bank transfer's.
fn log(record: &ItemTxnRecord) -> Vec<(i64, i32, i32)> {
    record
        .log
        .iter()
        .map(|entry| match entry {
            ro_db::EconomyLogEntry::Item {
                serial,
                item_id,
                amount,
                reason,
            } => {
                let deposit = u16::from(ServerEconomyReason::BankDeposit);
                assert_eq!(i32::from(reason.get()), i32::from(deposit));
                (*serial, *item_id, amount.get())
            }
            other @ (ro_db::EconomyLogEntry::Gold { .. }
            | ro_db::EconomyLogEntry::Currency { .. }) => panic!("no gold moved: {other:?}"),
        })
        .collect()
}

/// Where the pieces go when the wished slot does not take them (`0x145787140` and the single item's
/// search): each case is the bank, the item deposited out of inventory slot 0, the wish and the place.
#[tokio::test]
async fn a_deposit_finds_another_place_as_the_official_search_does() {
    let mut b = at_the_bank().await;
    let full = |serial| potions(serial, MAX_STACK);
    let page = |from: u16| (from..from + 32).map(|i| (bank(i), sword(100 + i64::from(i))));
    let case = |filled: Vec<(SlotRef, ItemInstance)>, item, wish: u16, place: u16| {
        (filled, item, wish, place)
    };
    let cases = [
        // A single item: the first empty slot from the wish on, then from the front.
        case(
            vec![(bank(5), sword(2)), (bank(6), sword(3))],
            sword(1),
            5,
            7,
        ),
        case(page(128).collect(), sword(1), 130, 0),
        case(page(0).collect(), sword(1), 0, 32),
        // A stack: the stack with room on the page of the wish, before an empty slot.
        case(
            vec![(bank(0), sword(2)), (bank(9), potions(3, 5))],
            potions(1, 4),
            0,
            9,
        ),
        // Not a stack on another page, while its page has an empty slot.
        case(
            vec![(bank(40), sword(2)), (bank(3), potions(3, 5))],
            potions(1, 4),
            40,
            32,
        ),
        // The page is full: the first stack with room anywhere, then the first empty slot.
        case(
            page(32).chain([(bank(90), potions(3, 5))]).collect(),
            potions(1, 4),
            40,
            90,
        ),
        case(page(32).collect(), potions(1, 4), 40, 0),
        // A full stack takes nothing: the next place.
        case(vec![(bank(0), full(2))], potions(1, 1), 0, 1),
        // Exactly the maximum is left to the search, which finds the first stack with room.
        case(
            vec![
                (bank(2), potions(2, MAX_STACK - 4)),
                (bank(1), potions(3, 8)),
            ],
            potions(1, 4),
            2,
            1,
        ),
        case(
            vec![(bank(2), potions(2, MAX_STACK - 4))],
            potions(1, 4),
            2,
            2,
        ),
        // Stacks that differ never merge.
        case(
            vec![(
                bank(0),
                flagged(potions(2, 5), ItemFlag::ItemFlagNotSelling),
            )],
            potions(1, 4),
            0,
            1,
        ),
    ];
    let mut checked = 0;
    for (filled, item, wish, place) in cases {
        let amount = i32::try_from(item.amount).unwrap();
        let mut items = filled;
        items.push((inv(0), item));
        b.set_items(&items);
        let (_, answer) = b.carried_out((DEPOSIT, i32::from(wish), 0, amount)).await;
        assert_eq!(
            answer.bank_slot_index.unwrap_or(0),
            i32::from(place),
            "{item:?} wished for {wish}"
        );
        assert_eq!(b.player().inventory.get(inv(0)), None);
        assert_eq!(
            b.player().inventory.get(bank(place)).unwrap().item,
            item.item
        );
        checked += 1;
    }
    assert_eq!(checked, 11, "vacuum guard");
}

/// A bank without a place: 160 swords. A flagged stack finds no empty slot beyond the page of its
/// wish, as officially.
#[tokio::test]
async fn a_full_bank_takes_nothing() {
    let mut b = at_the_bank().await;
    let swords = |range: std::ops::Range<u16>| {
        range
            .map(|i| (bank(i), sword(100 + i64::from(i))))
            .collect::<Vec<_>>()
    };
    let mut items = swords(0..160);
    items.extend([(inv(0), sword(1)), (inv(1), potions(2, 3))]);
    b.set_items(&items);
    b.refused((DEPOSIT, 0, 0, 1), Some("Your Bank is full"))
        .await;
    b.refused((DEPOSIT, 0, 1, 3), Some("Your Bank is full"))
        .await;

    let mut items = swords(0..32);
    items.push((inv(0), flagged(potions(1, 3), ItemFlag::ItemFlagNotSelling)));
    b.set_items(&items);
    b.refused((DEPOSIT, 0, 0, 3), Some("Your Bank is full"))
        .await;
    b.carried_out((DEPOSIT, 32, 0, 3)).await;
}

/// What the request itself gets wrong.
#[tokio::test]
async fn a_bad_deposit_is_refused_with_the_official_text() {
    let mut b = at_the_bank().await;
    b.set_items(&[(inv(0), potions(1, 40)), (bank(0), sword(2))]);
    for (ask, expected, violations) in [
        (
            (DEPOSIT, -1, 0, 1),
            Some("Your bank item's index is not correct"),
            1.0,
        ),
        (
            (DEPOSIT, 160, 0, 1),
            Some("Your bank item's index is not correct"),
            2.0,
        ),
        (
            (DEPOSIT, 0, -1, 1),
            Some("Your bank item's index is not correct"),
            3.0,
        ),
        (
            (DEPOSIT, 0, 32, 1),
            Some("Your bank item's index is not correct"),
            4.0,
        ),
        ((DEPOSIT, 0, 0, 0), None, 4.0),
        ((DEPOSIT, 0, 0, i32::MIN), None, 4.0),
        (
            (DEPOSIT, 0, 0, 41),
            Some("Your inventory item count is not correct"),
            4.0,
        ),
        (
            (DEPOSIT, 0, 0, i32::MAX),
            Some("Your inventory item count is not correct"),
            4.0,
        ),
        ((DEPOSIT, 0, 7, 1), Some("Item number not found!"), 4.0),
    ] {
        b.refused(ask, expected).await;
        assert!(
            (b.violations("malformed_packet") - violations).abs() < 0.5,
            "{ask:?}"
        );
    }
}

/// The flags and the time limits `ServerBankaIslem_Impl` refuses, and every other flag it lets pass,
/// the protected ones (100, 112, 113) among them.
#[tokio::test]
async fn the_bank_refuses_the_flags_and_time_limits_the_official_one_refuses() {
    let mut b = at_the_bank().await;
    let (mut refused, mut taken) = (Vec::new(), Vec::new());
    for code in 0..=122u8 {
        let Ok(flag) = ItemFlag::try_from(code) else {
            continue;
        };
        b.set_items(&[(inv(0), flagged(sword(1), flag))]);
        let texts = b.ask((DEPOSIT, 0, 0, 1)).await;
        if texts.is_empty() {
            b.answer(Ok(()));
            assert!(b.player().inventory.get(bank(0)).is_some(), "{flag:?}");
            taken.push(code);
        } else {
            assert_eq!(texts, ["Item Bad slot!"], "{flag:?}");
            b.no_job();
            refused.push(code);
        }
    }
    assert_eq!(refused, [1, 2, 11, 14, 17, 18, 21, 111, 114, 117, 121]);
    assert!(taken.len() > 25, "vacuum guard: {taken:?}");
    for protected in [100, 112, 113] {
        assert!(taken.contains(&protected));
    }

    // A time limit: refused, but for a costume, rented or expiring.
    let end = Some(b.now() + jiff::SignedDuration::from_hours(24));
    let timed = |item| ItemInstance {
        expires_at: end,
        ..item
    };
    b.set_items(&[
        (inv(0), timed(sword(1))),
        (inv(1), timed(cape(2))),
        (inv(2), flagged(cape(3), ItemFlag::ItemFlagRented)),
        (inv(3), flagged(cape(4), ItemFlag::ItemFlagNotBank)),
    ]);
    b.refused((DEPOSIT, 0, 0, 1), Some("Item Bad slot!")).await;
    b.refused((DEPOSIT, 0, 3, 1), Some("Item Bad slot!")).await;
    b.carried_out((DEPOSIT, 0, 1, 1)).await;
    b.carried_out((DEPOSIT, 1, 2, 1)).await;
    assert_eq!(
        b.player().inventory.get(bank(0)).unwrap().expires_at,
        end,
        "the time limit goes with it"
    );
}
