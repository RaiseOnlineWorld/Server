#![allow(clippy::unwrap_used, reason = "test code")]

use std::collections::BTreeSet;

use jiff::Timestamp;
use ro_util::AccountId;

use super::*;

const EVENT: i32 = 1;

/// The official layout (2026-12-22): three rows, five numbers each in five columns, every number in the column of
/// its ten, none twice.
#[test]
fn a_card_has_the_official_layout() {
    for account in 1..200 {
        let card = BingoCard::of(AccountId(account), EVENT);
        let mut seen = BTreeSet::new();
        for row in &card.rows {
            assert_eq!(row.iter().filter(|n| **n != 0).count(), NUMBERS_PER_ROW);
            for (column, number) in row.iter().enumerate() {
                if *number == 0 {
                    continue;
                }
                assert_eq!(usize::from(number - 1) / 10, column, "{account}: {number}");
                assert!(seen.insert(*number), "{account}: {number} twice");
            }
        }
        assert_eq!(card.new_card().cells.len(), ROWS * NUMBERS_PER_ROW);
    }
}

/// One card per account and bingo event (B5): the same every time; another account or event has another.
#[test]
fn the_card_of_an_account_stays_for_the_event() {
    let card = BingoCard::of(AccountId(5), 9);
    assert_eq!(card, BingoCard::of(AccountId(5), 9));
    assert_ne!(card, BingoCard::of(AccountId(6), 9));
    assert_ne!(card, BingoCard::of(AccountId(5), 10));
}

/// A chip marks the first open number, row by row, column by column (`guessed`).
#[test]
fn the_next_cell_is_the_first_open_one() {
    let mut card = BingoCard::of(AccountId(5), EVENT).stored(EVENT);
    let first = next_cell(&card).unwrap();
    assert_eq!(first.row, 1);
    assert!(
        card.cells
            .iter()
            .all(|cell| (cell.row, cell.column) >= (first.row, first.column))
    );
    for cell in &mut card.cells {
        if cell.row == 1 {
            cell.registered_at = Some(Timestamp::UNIX_EPOCH);
        }
    }
    assert_eq!(next_cell(&card).unwrap().row, 2);
    for cell in &mut card.cells {
        cell.registered_at = Some(Timestamp::UNIX_EPOCH);
    }
    assert_eq!(next_cell(&card), None);
}

/// A committed mark of the copy keeps the card; a step the copy does not allow changes nothing.
#[test]
fn the_copy_takes_a_committed_step() {
    let account = AccountId(5);
    let mut cards = BingoCards::default();
    let first = next_cell(&card_of(&cards, account, EVENT)).unwrap();
    let mark = |new_card| BingoWrite::Mark {
        event: EVENT,
        new_card,
        row: first.row,
        column: first.column,
        rewarded_row: None,
        at: Timestamp::UNIX_EPOCH,
    };
    cards.take(&mark(None));
    assert_eq!(cards, BingoCards::default(), "no card to mark");
    cards.take(&mark(Some(BingoCard::of(account, EVENT).new_card())));
    let card = cards.of(EVENT).unwrap();
    assert_eq!(
        card.cells
            .iter()
            .filter(|c| c.registered_at.is_some())
            .count(),
        1
    );
    assert_eq!(*card, {
        let mut expected = BingoCard::of(account, EVENT).stored(EVENT);
        for cell in &mut expected.cells {
            if (cell.row, cell.column) == (first.row, first.column) {
                cell.registered_at = Some(Timestamp::UNIX_EPOCH);
            }
        }
        expected
    });
}

/// B6: with no bingo running, the default code 100 and `Status` false, nothing else.
#[test]
fn no_bingo_gives_the_default_answer() {
    let answer = closed_answer().bingo_result_info.unwrap();
    assert!(!answer.status);
    assert_eq!(answer.ret_code, 100);
    assert!(answer.row1.numbers.is_empty() && answer.rewards.is_empty());
}

/// A refused commit answers the failure of its kind.
#[test]
fn a_refused_step_answers_its_failure() {
    assert_eq!(
        failure_of(Code::RetSuccessAndGiveRewardRow2),
        Code::RetBingonumSetFailed
    );
    assert_eq!(
        failure_of(Code::RetBingonumSetSuccess),
        Code::RetBingonumSetFailed
    );
    assert_eq!(
        failure_of(Code::RetBuyDrawTicketStatusSuccess),
        Code::RetBuyDrawTicketStatusFailed
    );
}

/// P9-128 (RE, docs/phase-9/re-c2-p9-128-bingo-coupon.md): `Status` is the answer's overall success flag beside
/// `RetCode`; a refusal (4, 5 to 8, 10, the draw-ticket errors 14, 15, 17, 18) carries it false (`guessed`), a
/// fetch, a mark, a row reward and a bought draw ticket true.
#[test]
fn the_status_follows_the_code() {
    for code in [
        Code::RetFetchDataSuccess,
        Code::RetBingonumSetSuccess,
        Code::RetSuccessAndGiveRewardRow1,
        Code::RetSuccessAndGiveRewardRow2,
        Code::RetSuccessAndGiveRewardRow3,
        Code::RetBuyDrawTicketStatusSuccess,
    ] {
        assert!(status_of(code), "{code:?}");
    }
    for code in [
        Code::RetInvalidFetchData,
        Code::RetFetchDataError,
        Code::RetBingonumSetFailed,
        Code::RetRegnumRegisterErrored,
        Code::RetRegnumFetchFailed,
        Code::RetInvalidAccountId,
        Code::RetRegnumReginsertErrored,
        Code::RetInsertFailed,
        Code::RetBuyDrawTicketStatusErrored,
        Code::RetBuyDrawTicketStatusFailed,
        Code::RetBuyDrawTicketNotCompletedRow,
        Code::RetBuyDrawTicketAlreadyBuyed,
        Code::RetDefaultStructValue,
    ] {
        assert!(!status_of(code), "{code:?}");
    }
}
