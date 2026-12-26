//! The rune socket through the instance (Phase 5 Task 3): the Exchange of an attempt, what the client is
//! told, and that nothing is spent twice or lost. The rules themselves are `rune_socket.rs`. Most requests are
//! handed to the instance between ticks; one test sends the client's frame.

use ro_content::test_support::ContentBuilder;
use ro_content::{Item, ItemBase, ItemDef, ItemGear, RuneBonusRow, RuneBonusTable};
use ro_game::item::{ItemInstance, ItemTxnFailure, SlotRef};
use ro_game::player::RuneSlot;
use ro_protocol::TcpMessage;
use ro_protocol::enums::{
    ERuinFlagType, ERuinLimitedSlotType, ERuinType, ItemFlag, PlayerResHpType, RuneErrorCode,
};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::tcp::{RuneSocketRequest, RuneSocketResultSuccess};
use ro_util::{Gold, ItemId};

use crate::{Services, flagged, held, inv, item, rows, services};

const BLADE: ItemId = ItemId(121_900_001);
const SHOULDER: ItemId = ItemId(172_900_001);
/// A ring of class 1, which has a fee (K324: jewellery takes no rune all the same).
const RING: ItemId = ItemId(93_900_001);
const COMMON_RUNE: ItemId = ItemId(508_150_101);
const DESTRUCTION: ItemId = ItemId(508_150_105);
const GENESIS: ItemId = ItemId(508_150_107);
const RENEWAL: ItemId = ItemId(508_163_000);
const HP: i32 = 30;
/// The fee of a common item, and what the player holds.
const FEE: i64 = 1_000_000;
const GOLD: Gold = Gold(100_000_000);

/// `EItemDeleteOperationType::DeleteOperationItemExchange`, `EGiveItemType::ChangeItemModule` and
/// `EGoldLossType::RuneCost`.
const REMOVED: i16 = 13;
const CHANGED: i16 = 25;
const RUNE_COST: i16 = 16;

const EMPTY: RuneSlot = RuneSlot {
    is_empty: true,
    is_open: true,
    kind: ERuinType::Unlock,
    value: 0,
    limited: ERuinLimitedSlotType::None,
    flag: ERuinFlagType::None,
    expiration_time: 0,
};
const WRITTEN: RuneSlot = RuneSlot {
    kind: ERuinType::Hpbonus,
    value: HP,
    ..EMPTY
};

/// The items and bonuses of these tests.
pub fn rune_rows(mut builder: ContentBuilder) -> ContentBuilder {
    let gear = |id, kind, slot, quality| ItemDef {
        gear: ItemGear {
            quality,
            ..ItemGear::default()
        },
        ..ItemDef::from_item(Item {
            slot,
            ..item(id, kind, 0, 0, 0)
        })
    };
    let stone = |id, countable| {
        ItemDef::from_item(Item {
            slot: 17,
            ..item(id, 97, countable, 0, 0)
        })
    };
    for row in [
        gear(BLADE, 21, 0, 1),
        gear(SHOULDER, 172, 125, 33),
        gear(RING, 93, 12, 1),
        stone(COMMON_RUNE, 1),
        stone(DESTRUCTION, 0),
        stone(GENESIS, 0),
        stone(RENEWAL, 0),
    ] {
        builder = builder.item_base(ItemBase {
            item_base_id: ItemId(row.item.item_id.0 / 1000 * 1000),
            extension_number: 0,
        });
        builder = builder.item_def(row);
    }
    let bonus = |value, flag| RuneBonusRow {
        kind: ERuinType::Hpbonus,
        minimum: value,
        maximum: value,
        weight: 800,
        flag,
        limited: ERuinLimitedSlotType::None,
        lifetime_minutes: 0,
    };
    builder = builder.rune_bonus(
        RuneBonusTable::OneHand,
        COMMON_RUNE.0,
        bonus(HP, ERuinFlagType::None),
    );
    for (value, table) in (1..).zip(RuneBonusTable::SHOULDER) {
        builder = builder.rune_bonus(table, RENEWAL.0, bonus(value, ERuinFlagType::Reforgable));
    }
    builder
}

fn blade(socket: RuneSlot) -> ItemInstance {
    let mut item = held(1, BLADE, 1);
    item.runes[0] = socket;
    item
}

fn request(inventory_slot: u8, rune_slot: u8, rune_stone_slot: u8) -> RuneSocketRequest {
    RuneSocketRequest {
        inventory_slot,
        rune_slot,
        rune_stone_slot,
    }
}

/// The client asks for the socket 1 of the item in slot 0 with the stone in slot 1.
fn ask(s: &mut Services) {
    ask_for(s, &request(0, 1, 1));
}

fn ask_for(s: &mut Services, request: &RuneSocketRequest) {
    let viewer = s.h.viewer;
    s.h.instance.rune_request(viewer, request);
}

async fn with(items: &[(SlotRef, ItemInstance)]) -> Services {
    let mut s = services().await;
    s.set_items(items);
    s.player_mut().gold = GOLD;
    s
}

/// The answers since the last look: the changed sockets and the codes of the refusals.
async fn told(s: &mut Services) -> (Vec<RuneSocketResultSuccess>, Vec<RuneErrorCode>) {
    let (mut changed, mut refused) = (Vec::new(), Vec::new());
    for msg in s.h.tcp.drain().await {
        match msg {
            TcpMessage::RuneSocketResultSuccess(answer) => changed.push(answer),
            TcpMessage::RuneSocketResultFailure(answer) => refused.push(answer.error_code),
            _ => {}
        }
    }
    (changed, refused)
}

/// The gold, the stone and the socket change with one commit, and nothing is told before it. The runes
/// that take and those that do not are both seen.
// covers: tcp:0x40:rune_socket_request tcp:0x40:rune_socket_result_success
#[tokio::test]
async fn an_attempt_costs_its_fee_and_one_stone_whether_it_works_or_not() {
    let before = blade(EMPTY);
    let mut s = with(&[]).await;
    let (mut worked, mut failed) = (0, 0);
    for _ in 0..60 {
        s.set_items(&[(inv(0), before), (inv(1), held(2, COMMON_RUNE, 3))]);
        s.player_mut().gold = GOLD;
        s.rest();
        told(&mut s).await;
        let mark = s.mark();
        ask(&mut s);
        s.h.tick();
        assert_eq!(
            told(&mut s).await,
            (vec![], vec![]),
            "not before the commit"
        );
        assert_eq!(s.player().gold, GOLD);
        let record = s.answer(Ok(()));

        assert_eq!(s.player().gold, Gold(GOLD.0 - FEE));
        assert_eq!(s.item(inv(1)), Some(held(2, COMMON_RUNE, 2)), "one stone");
        let after = s.item(inv(0)).unwrap();
        let (changed, refused) = told(&mut s).await;
        assert_eq!((changed.len(), refused.len()), (1, 0));
        let answer = &changed[0];
        assert_eq!(
            (
                answer.target_inventory_slot,
                answer.rune_slot_number,
                answer.rune_stone_inventory_slot
            ),
            (0, 1, 1)
        );
        let (mut items, gold) = rows(&record);
        items.sort_unstable();
        assert_eq!(gold, [(-FEE, RUNE_COST)]);
        let stone = (COMMON_RUNE.0, -1, REMOVED);
        if answer.is_burn_material {
            failed += 1;
            assert_eq!(after, before, "the item is untouched");
            assert_eq!(items, [stone]);
            assert_eq!(
                (answer.rune_type, answer.rune_value),
                (ERuinType::Unlock, 0)
            );
        } else {
            worked += 1;
            assert_ne!(after.serial, before.serial, "a new object (K58)");
            let mut expected = ItemInstance {
                serial: after.serial,
                ..before
            };
            expected.runes[0] = WRITTEN;
            assert_eq!(after, expected);
            assert_eq!(
                items,
                [(BLADE.0, -1, REMOVED), (BLADE.0, 1, CHANGED), stone]
            );
            assert_eq!(
                (answer.rune_type, answer.rune_value),
                (ERuinType::Hpbonus, HP)
            );
        }
        s.h.ack();
        assert_eq!(
            s.pawn_calls::<pawn::ChangeGoldClinetSendParams>(mark).len(),
            1
        );
        // The client takes the stone itself: a list beside it could take a second piece off.
        assert_eq!(s.pawn_calls::<pawn::UpdateInventoryParams>(mark).len(), 0);
        if worked > 0 && failed > 0 {
            return;
        }
    }
    panic!("vacuum guard: {worked} worked, {failed} failed");
}

/// The TCP seam: a c2s 0x40 frame of the client reaches the rules and starts one Exchange; a frame that
/// names an empty slot is answered with a code and starts none.
// covers: tcp:0x40:rune_socket_request tcp:0x40:rune_socket_result_failure
#[tokio::test]
async fn a_frame_of_the_client_starts_the_attempt() {
    let items = [(inv(0), blade(WRITTEN)), (inv(1), held(2, DESTRUCTION, 1))];
    let mut s = with(&items).await;
    s.rest();
    s.h.send_tcp(TcpMessage::RuneSocketRequest(request(5, 1, 1)));
    s.no_job();
    let (changed, refused) = told(&mut s).await;
    assert_eq!((changed.len(), refused.len()), (0, 1));
    s.h.send_tcp(TcpMessage::RuneSocketRequest(request(0, 1, 1)));
    let job = s.next_job();
    s.no_job();
    job.done.send(Ok(())).unwrap();
    s.h.tick();
    let (changed, refused) = told(&mut s).await;
    assert_eq!((changed.len(), refused.len()), (1, 0));
    assert_eq!(s.item(inv(0)).unwrap().runes[0], EMPTY);
}

/// Anti-dupe: the second request of a tick finds the item and the stone held; one for another item and
/// another stone comes too soon. Neither takes anything.
#[tokio::test]
async fn two_requests_in_one_tick_take_one_stone() {
    let other = ItemInstance {
        serial: ro_util::ItemSerial(3),
        ..blade(WRITTEN)
    };
    let items = [
        (inv(0), blade(WRITTEN)),
        (inv(1), held(2, DESTRUCTION, 1)),
        (inv(2), other),
        (inv(3), held(4, DESTRUCTION, 1)),
    ];
    for second in [request(0, 1, 1), request(2, 1, 3)] {
        let mut s = with(&items).await;
        ask(&mut s);
        ask_for(&mut s, &second);
        let job = s.next_job();
        s.no_job();
        s.h.tick();
        let (changed, refused) = told(&mut s).await;
        assert_eq!((changed.len(), refused), (0, vec![RuneErrorCode::TryAgain]));
        // Rested, but the commit still waits: the slots are held.
        s.rest();
        ask(&mut s);
        s.no_job();
        job.done.send(Ok(())).unwrap();
        s.h.tick();
        let (changed, refused) = told(&mut s).await;
        assert_eq!((changed.len(), refused), (1, vec![RuneErrorCode::TryAgain]));
        assert_eq!(s.item(inv(0)).unwrap().runes[0], EMPTY);
        assert_eq!(s.item(inv(1)), None);
        assert_eq!(s.items()[1..], items[2..], "the other pair is untouched");
        assert_eq!(s.player().gold, Gold(GOLD.0 - FEE));
    }
}

/// A commit the database refuses changes nothing; the window reads "Please try again." and the same
/// request works afterwards.
// covers: tcp:0x40:rune_socket_result_failure
#[tokio::test]
async fn a_refused_commit_gives_everything_back() {
    let before = [(inv(0), blade(WRITTEN)), (inv(1), held(2, DESTRUCTION, 1))];
    let mut s = with(&before).await;
    ask(&mut s);
    s.answer(Err(ItemTxnFailure::Conflict));
    assert_eq!(s.items(), before);
    assert_eq!(s.player().gold, GOLD);
    let (changed, refused) = told(&mut s).await;
    assert_eq!((changed.len(), refused), (0, vec![RuneErrorCode::TryAgain]));
    s.rest();
    ask(&mut s);
    s.answer(Ok(()));
    assert_eq!(s.item(inv(0)).unwrap().runes[0], EMPTY);
}

/// A lost answer: memory can follow neither way, so the player is sent away with the database's state to
/// load, and the attempt is never made again.
#[tokio::test]
async fn an_unknown_outcome_sends_the_player_away_and_is_not_tried_again() {
    for failure in [ItemTxnFailure::OutcomeUnknown, ItemTxnFailure::Lost] {
        let mut s = with(&[(inv(0), blade(WRITTEN)), (inv(1), held(2, DESTRUCTION, 1))]).await;
        ask(&mut s);
        let job = s.next_job();
        job.done.send(Err(failure)).unwrap();
        s.h.tick();
        assert!(s.h.instance.player(s.h.viewer).is_none(), "{failure:?}");
        s.no_item_job();
    }
}

/// Four sockets change at once: the record of one is followed by the slot of the item.
#[tokio::test]
async fn a_renewal_tells_all_four_sockets() {
    let old = RuneSlot {
        flag: ERuinFlagType::Reforgable,
        value: 99,
        ..WRITTEN
    };
    let shoulder = ItemInstance {
        runes: [old; 4],
        ..held(1, SHOULDER, 1)
    };
    let mut s = with(&[(inv(0), shoulder), (inv(1), held(2, RENEWAL, 1))]).await;
    let mark = s.mark();
    ask(&mut s);
    s.answer(Ok(()));
    let after = s.item(inv(0)).unwrap();
    assert_eq!(after.runes.map(|rune| rune.value), [1, 2, 3, 4]);
    let (changed, _) = told(&mut s).await;
    assert_eq!((changed.len(), changed[0].rune_value), (1, 1));
    s.h.ack();
    let slots = s.pawn_calls::<pawn::ClientReceiveLootParams>(mark);
    let slots: Vec<(i32, i32)> = slots
        .iter()
        .map(|call| {
            let slot = call.new_item.as_ref().unwrap();
            (slot.slot_number, slot.item_num)
        })
        .collect();
    assert_eq!(slots, [(0, SHOULDER.0)]);
}

/// K197 (2): a bound stone binds the item, and the client is told the item's new flag.
#[tokio::test]
async fn a_bound_stone_binds_the_item() {
    for (stone, calls) in [(ItemFlag::ItemFlagNone, 0), (ItemFlag::ItemFlagBound, 1)] {
        let laid = flagged(held(2, GENESIS, 1), stone);
        let mut s = with(&[(inv(0), held(1, BLADE, 1)), (inv(1), laid)]).await;
        let mark = s.mark();
        ask(&mut s);
        s.answer(Ok(()));
        let after = s.item(inv(0)).unwrap();
        assert_eq!((after.flag, after.runes[0]), (stone, EMPTY));
        s.h.ack();
        let told = s.pawn_calls::<pawn::ClientReceiveLootParams>(mark);
        assert_eq!(told.len(), calls, "{stone:?}");
    }
}

/// A refusal takes nothing and is always answered; a protected item says why in the chat, and a slot
/// that does not exist is recorded.
#[tokio::test]
async fn a_refusal_is_answered_and_takes_nothing() {
    let sealed = |held| flagged(held, ItemFlag::ItemFlagSealedNone);
    let (item, stone) = (blade(WRITTEN), held(2, DESTRUCTION, 1));
    for (first, second, asked, code, lines, violations) in [
        (
            sealed(item),
            stone,
            request(0, 1, 1),
            RuneErrorCode::ItemNotSuitable,
            1,
            0.0,
        ),
        (
            item,
            sealed(stone),
            request(0, 1, 1),
            RuneErrorCode::ItemNotSuitable,
            1,
            0.0,
        ),
        (
            blade(EMPTY),
            stone,
            request(0, 1, 1),
            RuneErrorCode::NotSuitableForOperation,
            0,
            0.0,
        ),
        (
            item,
            stone,
            request(0, 1, 0),
            RuneErrorCode::MissingStone,
            0,
            0.0,
        ),
        (
            item,
            stone,
            request(200, 1, 1),
            RuneErrorCode::WrongItem,
            0,
            1.0,
        ),
        (
            item,
            stone,
            request(0, 9, 1),
            RuneErrorCode::InvalidSocket,
            0,
            1.0,
        ),
    ] {
        let before = [(inv(0), first), (inv(1), second)];
        let mut s = with(&before).await;
        ask_for(&mut s, &asked);
        s.no_job();
        s.h.tick();
        assert_eq!(s.items(), before);
        assert_eq!(s.player().gold, GOLD);
        assert_eq!(s.violations("malformed_packet"), violations, "{asked:?}");
        let msgs = s.h.tcp.drain().await;
        let codes: Vec<RuneErrorCode> = msgs
            .iter()
            .filter_map(|msg| match msg {
                TcpMessage::RuneSocketResultFailure(answer) => Some(answer.error_code),
                _ => None,
            })
            .collect();
        assert_eq!(codes, [code], "{asked:?}");
        let texts = msgs
            .iter()
            .filter(|msg| matches!(msg, TcpMessage::WriteLogFromServer(_)));
        assert_eq!(texts.count(), lines, "{asked:?}");
    }
}

/// A dead player opens no socket: the request is answered, nothing is taken.
#[tokio::test]
async fn a_busy_player_is_refused() {
    let before = [(inv(0), held(1, BLADE, 1)), (inv(1), held(2, GENESIS, 1))];
    let mut s = with(&before).await;
    s.player_mut().activity.posture = PlayerResHpType::PlayerUserDead;
    assert!(s.player().is_dead(), "vacuum guard");
    ask(&mut s);
    s.no_job();
    s.h.tick();
    assert_eq!(told(&mut s).await.1, [RuneErrorCode::TryAgain]);
    assert_eq!(s.items(), before);
}

/// K324: a rune stone on jewellery is answered with "item not suitable" and changes nothing: no Exchange
/// starts, the ring, the stone and the gold stay. Every kind of stone of these tests is tried.
// covers: tcp:0x40:rune_socket_result_failure
#[tokio::test]
async fn k324_a_rune_on_jewellery_is_refused_and_changes_nothing() {
    let mut refused = 0;
    for stone in [COMMON_RUNE, DESTRUCTION, GENESIS, RENEWAL] {
        let before = [(inv(0), held(1, RING, 1)), (inv(1), held(2, stone, 1))];
        let mut s = with(&before).await;
        ask(&mut s);
        s.no_job();
        s.h.tick();
        assert_eq!(s.items(), before, "{stone:?}");
        assert_eq!(s.player().gold, GOLD, "{stone:?}");
        let (changed, codes) = told(&mut s).await;
        assert_eq!(
            (changed.len(), codes),
            (0, vec![RuneErrorCode::ItemNotSuitable]),
            "{stone:?}"
        );
        refused += 1;
    }
    assert_eq!(refused, 4, "vacuum guard");
}
