//! The window by itself: what it asks, and what the client hears.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

use super::*;

const SWORD: ItemId = ItemId(120_010_041);
const SHIELD: ItemId = ItemId(170_010_041);

fn item(serial: i64, item: ItemId) -> ItemInstance {
    ItemInstance::plain(ItemSerial(serial), item, 1, 100)
}

fn row(slot: i32, serial: i64, id: ItemId) -> CharacterItem {
    let stored = item(serial, id).to_row().unwrap();
    CharacterItem {
        serial,
        item_id: stored.item_id,
        container: ro_db::CLAN_BANK_CONTAINER.0,
        slot_number: slot,
        amount: stored.amount,
        duration: stored.duration,
        remaining_rental_time: stored.remaining_rental_time,
        expires_at: stored.expires_at,
        item_flag: stored.item_flag,
        is_test_shop_item: stored.is_test_shop_item,
        runes: stored.runes,
    }
}

fn content(rows: &[CharacterItem], coins: i64) -> BankContent {
    BankContent {
        rows: rows.to_vec(),
        coins,
    }
}

/// A player with a bag of single items and 1,000 gold.
struct Player {
    inventory: Inventory,
    items: ItemTable,
    now: Instant,
}

impl Player {
    fn with(held: &[(u16, i64, ItemId)]) -> Self {
        let mut inventory = Inventory::new();
        for (slot, serial, id) in held {
            let at = SlotRef::new(Container::Inventory, *slot).unwrap();
            inventory.place(at, item(*serial, *id), false).unwrap();
        }
        Self {
            inventory,
            items: ItemTable::default(),
            now: Instant::now(),
        }
    }

    fn hands(&self) -> Hands<'_> {
        Hands {
            inventory: &self.inventory,
            gold: Gold(1_000),
            items: &self.items,
            zone: crate::server_zone::ServerZone::default(),
            blocked: false,
        }
    }

    fn asks(&self, desk: &mut BankDesk, request: BankRequest) -> Reply {
        desk.request(request, self.hands(), true, self.now)
    }

    /// A desk whose client sees `rows` and `coins`.
    fn desk(&self, rows: &[CharacterItem], coins: i64) -> BankDesk {
        let mut desk = BankDesk::default();
        desk.word(opened(content(rows, coins)), self.hands());
        desk
    }
}

fn opened(content: BankContent) -> BankWord {
    BankWord::Opened {
        content,
        can_withdraw: false,
        has_premium: true,
        remaining_s: 90,
    }
}

fn moves(operation: Operation, bank_slot: i32, target_slot: i32, amount: i32) -> BankRequest {
    BankRequest::Move {
        operation,
        bank_slot,
        target_slot,
        amount,
    }
}

const OUT: Operation = Operation::BankaToInventory;
const INSIDE: Operation = Operation::BankaToBanka;
const IN: Operation = Operation::InventoryToBanka;

/// The code of the one result among `calls`.
fn code(calls: &[ClanCall]) -> Code {
    let mut results = calls.iter().filter_map(|call| match call {
        ClanCall::BankResult(p) => Some((p.b_success, p.result.unwrap())),
        _ => None,
    });
    let (is_success, code) = results.next().unwrap();
    assert!(results.next().is_none(), "one result");
    assert_eq!(is_success, code == Code::Success);
    code
}

#[test]
fn the_list_shows_the_filled_slots() {
    let p = Player::with(&[]);
    let mut desk = BankDesk::default();
    assert_eq!(
        p.asks(&mut desk, BankRequest::Open).ask,
        Some(ClanCommand::BankOpen)
    );
    let bank = content(&[row(3, 7, SWORD), row(159, 8, SHIELD)], 55);
    let reply = desk.word(opened(bank), p.hands());
    let [ClanCall::BankList(list)] = &reply.calls[..] else {
        panic!("{reply:?}");
    };
    let seen: Vec<_> = list
        .new_clan_banka_array
        .as_ref()
        .unwrap()
        .iter()
        .map(|slot| (slot.slot_number, slot.item_num, slot.serial_num))
        .collect();
    assert_eq!(seen, [(3, SWORD.0, 7), (159, SHIELD.0, 8)]);
    assert_eq!(list.new_clan_banka_gold, Some(55));
    assert_eq!((list.b_can_withdraw, list.b_clan_premium), (false, true));
    assert_eq!(list.session_remaining_seconds, Some(90));
}

#[test]
fn a_member_hears_who_has_the_bank() {
    let p = Player::with(&[]);
    let mut desk = BankDesk::default();
    let reply = desk.word(BankWord::InUse("Bora".to_owned()), p.hands());
    let expected = pawn::ClientClanBankaInUseParams {
        lock_holder_name: Some(FString::new("Bora")),
    };
    assert_eq!(reply.calls, [ClanCall::BankInUse(expected)]);
}

/// Every reason the client has a number for, and nothing for a window that is closed already.
#[test]
fn the_client_hears_why_the_bank_closes() {
    let p = Player::with(&[]);
    for (refusal, reason) in [
        (SocialRefusal::NoClan, CloseReason::LeftClan),
        (SocialRefusal::BankClosed, CloseReason::PremiumExpired),
        (SocialRefusal::GradeTooLow, CloseReason::GradeTooLow),
        (SocialRefusal::Closing, CloseReason::Disabled),
    ] {
        let mut desk = BankDesk::default();
        let word = BankWord::Refused(BankTopic::Open, refusal);
        let reply = desk.word(word, p.hands());
        assert_eq!(reply.calls, [closed(reason)], "{refusal:?}");
        assert_eq!(reply.line, None);
    }
    let mut desk = BankDesk::default();
    let busy = BankWord::Refused(BankTopic::Open, SocialRefusal::Busy);
    let reply = desk.word(busy, p.hands());
    assert!(reply.calls.is_empty() && reply.line.is_some(), "{reply:?}");
    for reason in [
        CloseReason::LeftClan,
        CloseReason::PremiumExpired,
        CloseReason::SessionExpired,
    ] {
        let mut desk = p.desk(&[], 0);
        let reply = desk.word(BankWord::Closed(reason), p.hands());
        assert_eq!(reply.calls, [closed(reason)]);
        let again = desk.word(BankWord::Closed(reason), p.hands());
        assert_eq!(again, Reply::default(), "told once");
    }
    // An operation of a window whose session is over: here or at the owner.
    let mut desk = p.desk(&[row(0, 7, SWORD)], 0);
    p.asks(&mut desk, moves(OUT, 0, 0, 1));
    let lost = BankWord::Refused(BankTopic::Operation, SocialRefusal::BankNotOpen);
    let reply = desk.word(lost, p.hands());
    assert_eq!(code(&reply.calls), Code::NotLockHolder);
    assert_eq!(reply.calls[1], closed(CloseReason::LockLost));
    let reply = p.asks(&mut desk, moves(OUT, 0, 0, 1));
    assert_eq!(code(&reply.calls), Code::NotLockHolder);
    assert_eq!(reply.calls[1], closed(CloseReason::LockLost));
    assert_eq!(reply.ask, None);
}

/// The desk names what it showed: the serials, and the filled one of two slots that change places.
#[test]
fn an_operation_names_the_stack_the_client_saw() {
    let p = Player::with(&[(4, 9, SHIELD)]);
    let bank = [row(3, 7, SWORD)];
    let ask = |request| {
        let mut desk = p.desk(&bank, 0);
        p.asks(&mut desk, request).ask.unwrap()
    };
    assert_eq!(
        ask(moves(OUT, 3, 0, 1)),
        ClanCommand::BankWithdraw {
            slot: 3,
            serial: ItemSerial(7),
            count: 1,
            into: SlotRef::new(Container::Inventory, 0),
        }
    );
    // The bag slot the client names is only a wish: one outside the bag is none.
    for outside in [-1, 1_000_000] {
        let withdraw = ask(moves(OUT, 3, outside, 1));
        assert!(
            matches!(withdraw, ClanCommand::BankWithdraw { into: None, .. }),
            "{outside}: {withdraw:?}"
        );
    }
    let to_5 = ClanCommand::BankMove {
        slot: 3,
        serial: ItemSerial(7),
        to: 5,
    };
    assert_eq!(ask(moves(INSIDE, 3, 5, 1)), to_5);
    assert_eq!(ask(moves(INSIDE, 5, 3, 0)), to_5);
    let into = |slot| ClanCommand::BankDeposit {
        item: Box::new(item(9, SHIELD)),
        count: 1,
        slot,
    };
    assert_eq!(ask(moves(IN, 8, 4, 1)), into(Some(8)));
    // Something else lies there, or no slot is wished.
    assert_eq!(ask(moves(IN, 3, 4, 1)), into(None));
    assert_eq!(ask(moves(IN, -1, 4, 1)), into(None));
}

#[test]
fn what_makes_no_sense_never_goes_to_the_owner() {
    let p = Player::with(&[(4, 9, SHIELD)]);
    for (request, expected) in [
        (moves(OUT, 0, 0, 1), Code::EmptySlot),
        (moves(OUT, 3, 0, 0), Code::NotEnoughItem),
        (moves(OUT, 3, 0, i32::MIN), Code::NotEnoughItem),
        (moves(INSIDE, 3, 3, 1), Code::InvalidSlot),
        (moves(INSIDE, 0, 1, 1), Code::EmptySlot),
        (moves(IN, 0, 5, 1), Code::EmptySlot),
        (moves(IN, 0, -1, 1), Code::InvalidSlot),
        (moves(IN, 0, i32::MAX, 1), Code::InvalidSlot),
        (moves(IN, 0, 4, 0), Code::NotEnoughItem),
    ] {
        let mut desk = p.desk(&[row(3, 7, SWORD)], 0);
        let reply = p.asks(&mut desk, request);
        assert_eq!(code(&reply.calls), expected, "{request:?}");
        assert_eq!(reply.ask, None, "{request:?}");
        assert!(!desk.is_asking());
    }
    for (kind, amount) in [
        (0, 5),
        (3, 5),
        (WITHDRAW, 0),
        (DEPOSIT, -5),
        (WITHDRAW, i64::MIN),
    ] {
        let mut desk = p.desk(&[], 40);
        let reply = p.asks(&mut desk, BankRequest::Coins { kind, amount });
        assert_eq!(
            reply.calls,
            [coins(REFUSED, 40, Gold(1_000))],
            "{kind} {amount}"
        );
        assert_eq!(reply.ask, None);
    }
}

/// One operation at a time, and none while the player cannot act; closing is always possible.
#[test]
fn a_second_operation_waits_for_the_first() {
    let p = Player::with(&[]);
    let mut desk = p.desk(&[row(3, 7, SWORD)], 0);
    assert!(p.asks(&mut desk, moves(OUT, 3, 0, 1)).ask.is_some());
    let second = p.asks(&mut desk, moves(OUT, 3, 0, 1));
    assert_eq!((code(&second.calls), second.ask), (Code::Rejected, None));
    let mut desk = p.desk(&[row(3, 7, SWORD)], 0);
    let busy = desk.request(moves(OUT, 3, 0, 1), p.hands(), false, p.now);
    assert_eq!((code(&busy.calls), busy.ask), (Code::Rejected, None));
    let close = desk.request(BankRequest::Close, p.hands(), false, p.now);
    assert_eq!(close.ask, Some(ClanCommand::BankClose));
}

/// The two slots as they are now, wherever the item went, then the result.
#[test]
fn a_carried_out_operation_shows_both_slots() {
    // Out: the sword lands in slot 6, not where the client pointed.
    let mut p = Player::with(&[(0, 5, SWORD)]);
    let mut desk = p.desk(&[row(3, 7, SWORD)], 0);
    p.asks(&mut desk, moves(OUT, 3, 1, 1));
    let slot = SlotRef::new(Container::Inventory, 6).unwrap();
    p.inventory.place(slot, item(7, SWORD), false).unwrap();
    let reply = desk.word(BankWord::Done(content(&[], 0)), p.hands());
    let ClanCall::BankMoved(moved) = &reply.calls[0] else {
        panic!("{reply:?}");
    };
    assert_eq!(moved.type_value, Some(OUT));
    assert_eq!(
        (moved.bank_slot_index, moved.target_slot),
        (Some(3), Some(6))
    );
    assert_eq!(moved.bank_item, Some(empty_slot_info()));
    let target = moved.target_item.as_ref().unwrap();
    assert_eq!((target.slot_number, target.serial_num), (6, 7));
    assert_eq!(code(&reply.calls), Code::Success);
    assert_eq!(reply.log, Some(LogOp::TakeItem));

    // In: the owner chose slot 2.
    let p = Player::with(&[]);
    let mut desk = Player::with(&[(4, 9, SHIELD)]).desk(&[row(3, 7, SWORD)], 0);
    Player::with(&[(4, 9, SHIELD)]).asks(&mut desk, moves(IN, 3, 4, 1));
    let after = content(&[row(2, 9, SHIELD), row(3, 7, SWORD)], 0);
    let reply = desk.word(BankWord::Done(after), p.hands());
    let ClanCall::BankMoved(moved) = &reply.calls[0] else {
        panic!("{reply:?}");
    };
    assert_eq!(
        (moved.bank_slot_index, moved.target_slot),
        (Some(2), Some(4))
    );
    assert_eq!(moved.bank_item.as_ref().unwrap().serial_num, 9);
    assert_eq!(moved.target_item, Some(empty_slot_info()));
    assert_eq!(reply.log, Some(LogOp::PutItem));

    // Inside: the next operation goes by the new places.
    p.asks(&mut desk, moves(INSIDE, 2, 3, 1));
    let after = content(&[row(2, 7, SWORD), row(3, 9, SHIELD)], 0);
    let reply = desk.word(BankWord::Done(after), p.hands());
    assert_eq!(code(&reply.calls), Code::Success);
    assert_eq!(reply.log, Some(LogOp::MoveItem));
    let next = p.asks(&mut desk, moves(OUT, 2, 0, 1)).ask;
    assert!(matches!(
        next,
        Some(ClanCommand::BankWithdraw {
            serial: ItemSerial(7),
            ..
        })
    ));
}

#[test]
fn coins_go_both_ways_with_both_balances() {
    let p = Player::with(&[]);
    for (kind, delta, log) in [
        (DEPOSIT, 30, LogOp::PutGold),
        (WITHDRAW, -30, LogOp::TakeGold),
    ] {
        let mut desk = p.desk(&[], 100);
        let reply = p.asks(&mut desk, BankRequest::Coins { kind, amount: 30 });
        assert_eq!(reply.ask, Some(ClanCommand::BankCoins(delta)));
        let reply = desk.word(BankWord::Done(content(&[], 100 + delta)), p.hands());
        assert_eq!(reply.calls, [coins(kind, 100 + delta, Gold(1_000))]);
        assert_eq!(reply.log, Some(log));
        p.asks(&mut desk, BankRequest::Coins { kind, amount: 30 });
        let word = BankWord::Refused(BankTopic::Operation, SocialRefusal::GoldCap);
        let reply = desk.word(word, p.hands());
        assert_eq!(reply.calls, [coins(REFUSED, 100 + delta, Gold(1_000))]);
        assert_eq!(reply.line, Some(SocialRefusal::GoldCap.text()));
    }
}

/// The client's code for every refusal it has one for, and the number of a denied try.
#[test]
fn a_refusal_has_the_clients_code() {
    let p = Player::with(&[]);
    for (reason, expected) in [
        (SocialRefusal::Invalid, Code::InvalidSlot),
        (SocialRefusal::NoBankItem, Code::ItemMismatch),
        (SocialRefusal::NotEnoughItems, Code::NotEnoughItem),
        (SocialRefusal::BankFull, Code::BankFull),
        (SocialRefusal::NoRoom, Code::InventoryFull),
        (SocialRefusal::Database, Code::DbError),
        (SocialRefusal::OutcomeUnknown, Code::Timeout),
        (SocialRefusal::Untradeable, Code::Rejected),
        (SocialRefusal::BankClosed, Code::Rejected),
    ] {
        let mut desk = p.desk(&[row(3, 7, SWORD)], 0);
        p.asks(&mut desk, moves(OUT, 3, 0, 1));
        let word = BankWord::Refused(BankTopic::Operation, reason);
        let reply = desk.word(word, p.hands());
        assert_eq!(code(&reply.calls), expected, "{reason:?}");
        assert_eq!(reply.calls.len(), 1, "{reason:?}: the bank stays open");
        assert_eq!(reply.line.is_some(), expected == Code::Rejected);
        assert!(!desk.is_asking());
    }
    for (request, log) in [
        (moves(OUT, 3, 0, 1), LogOp::TakeItemDenied),
        (moves(INSIDE, 3, 0, 1), LogOp::MoveItemDenied),
        (
            BankRequest::Coins {
                kind: WITHDRAW,
                amount: 1,
            },
            LogOp::TakeGoldDenied,
        ),
    ] {
        let mut desk = p.desk(&[row(3, 7, SWORD)], 1);
        p.asks(&mut desk, request);
        let word = BankWord::Refused(BankTopic::Operation, SocialRefusal::NotAllowed);
        assert_eq!(desk.word(word, p.hands()).log, Some(log));
    }
}

/// A window older than the bank looks again and hears what differs, only that.
#[test]
fn an_old_window_hears_what_changed() {
    let p = Player::with(&[]);
    let mut desk = p.desk(&[row(3, 7, SWORD), row(4, 8, SHIELD)], 5);
    p.asks(&mut desk, moves(OUT, 3, 0, 1));
    let word = BankWord::Refused(BankTopic::Operation, SocialRefusal::NoBankItem);
    assert_eq!(desk.word(word, p.hands()).ask, Some(ClanCommand::BankLook));
    let now = content(&[row(1, 7, SWORD), row(4, 8, SHIELD)], 5);
    let reply = desk.word(BankWord::Looked(now.clone()), p.hands());
    let [ClanCall::BankChanged(changed)] = &reply.calls[..] else {
        panic!("{reply:?}");
    };
    assert_eq!(changed.slot_indexes, Some(vec![1, 3]));
    let slots = changed.slots.as_ref().unwrap();
    assert_eq!((slots.len(), slots[0].serial_num), (2, 7));
    assert_eq!(slots[1], empty_slot_info());
    assert_eq!(changed.new_clan_banka_gold, Some(5));
    let same = desk.word(BankWord::Looked(now), p.hands());
    assert_eq!(same, Reply::default());
}

/// An answer that never comes does not close the bank for ever; one that comes late still shows.
#[test]
fn a_lost_answer_ends_the_operation() {
    let p = Player::with(&[]);
    let mut desk = p.desk(&[row(3, 7, SWORD)], 0);
    p.asks(&mut desk, moves(INSIDE, 3, 0, 1));
    let nearly = p.now + ANSWER_MAX.saturating_sub(Duration::from_millis(1));
    assert_eq!(desk.give_up(p.hands(), nearly), None);
    let reply = desk.give_up(p.hands(), p.now + ANSWER_MAX).unwrap();
    assert_eq!(code(&reply.calls), Code::Timeout);
    assert_eq!(reply.ask, Some(ClanCommand::BankLook));
    let late = content(&[row(0, 7, SWORD)], 0);
    let reply = desk.word(BankWord::Done(late), p.hands());
    assert!(matches!(reply.calls[..], [ClanCall::BankChanged(_)]));
}

/// Phase 6 Task 19: `PunishmentWarehouseBlock` (30) closes the Clan Bank as it closes the account's: no
/// request reaches the owner, an operation is rejected, the coins stay as they are, and the client hears of
/// the punishment (`Reply::punished`); closing stays open. Without the block the same calls go on.
#[test]
fn a_warehouse_block_closes_the_clan_bank() {
    let p = Player::with(&[(4, 9, SHIELD)]);
    let bank = [row(3, 7, SWORD)];
    let mut desk = p.desk(&bank, 50);
    let blocked = Hands {
        blocked: true,
        ..p.hands()
    };
    for request in [
        BankRequest::Open,
        moves(OUT, 3, 0, 1),
        BankRequest::Coins {
            kind: 2,
            amount: 10,
        },
    ] {
        let reply = desk.request(request, blocked, true, p.now);
        assert_eq!(reply.ask, None, "{request:?}");
        assert!(reply.punished, "{request:?}");
    }
    let moved = desk.request(moves(OUT, 3, 0, 1), blocked, true, p.now);
    assert_eq!(code(&moved.calls), Code::Rejected);
    let close = desk.request(BankRequest::Close, blocked, true, p.now);
    assert_eq!(close.ask, Some(ClanCommand::BankClose));
    assert!(!close.punished);
    // Vacuum guard: the same operation without the block asks the owner.
    let mut desk = p.desk(&bank, 50);
    assert!(matches!(
        p.asks(&mut desk, moves(OUT, 3, 0, 1)).ask,
        Some(ClanCommand::BankWithdraw { .. })
    ));
}
