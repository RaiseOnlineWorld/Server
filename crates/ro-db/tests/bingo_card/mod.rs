//! The bingo card (Phase 7 Task 29, K309 (1), `game.account_bingo_*`): the same steps on Postgres
//! (`item_repo.rs`) and on the memory repository (`repo_memory.rs`).

use jiff::{SignedDuration, Timestamp};
use ro_db::{
    BingoCell, BingoWrite, CharacterRepo, ItemRepo, ItemRepoError, ItemTxnRecord, NewBingoCard,
    StoredBingoCard,
};

/// The bingo event the content migration seeds.
pub const EVENT: i32 = 1;

fn cell(row: i16, column: i16, number: i16) -> BingoCell {
    BingoCell {
        row,
        column,
        number,
        registered_at: None,
    }
}

/// A card of two numbers in row 1 and two in row 2.
fn new_card() -> NewBingoCard {
    NewBingoCard {
        cells: vec![
            cell(1, 1, 3),
            cell(1, 5, 47),
            cell(2, 2, 15),
            cell(2, 9, 88),
        ],
        rows: 3,
    }
}

fn mark(
    txn: &ItemTxnRecord,
    new_card: Option<NewBingoCard>,
    (row, column): (i16, i16),
    rewarded_row: Option<i16>,
    at: Timestamp,
) -> ItemTxnRecord {
    ItemTxnRecord {
        bingo: Some(BingoWrite::Mark {
            event: EVENT,
            new_card,
            row,
            column,
            rewarded_row,
            at,
        }),
        ..txn.clone()
    }
}

fn buy(txn: &ItemTxnRecord) -> ItemTxnRecord {
    ItemTxnRecord {
        bingo: Some(BingoWrite::BuyDrawTicket { event: EVENT }),
        ..txn.clone()
    }
}

/// The cards of the account of the transaction's character.
pub async fn stored(characters: &impl CharacterRepo, txn: &ItemTxnRecord) -> Vec<StoredBingoCard> {
    characters
        .load_entry(txn.character)
        .await
        .unwrap()
        .unwrap()
        .bingo
}

async fn refused(items: &impl ItemRepo, txn: &ItemTxnRecord, step: &str) {
    let result = items.apply_txn(txn).await;
    assert!(
        matches!(result, Err(ItemRepoError::Conflict(_))),
        "{step}: {result:?}"
    );
}

/// `first` and `second` are transactions without changes of two characters of one account. The first mark
/// stores the card; a cell is marked once; a row's reward needs the row full and comes once; a draw ticket
/// needs a completed row; the card is the account's.
pub async fn steps(
    characters: &impl CharacterRepo,
    items: &impl ItemRepo,
    first: ItemTxnRecord,
    second: ItemTxnRecord,
) {
    assert!(stored(characters, &first).await.is_empty(), "vacuum guard");
    // Whole seconds: the database keeps microseconds.
    let at = |seconds: i64| {
        first
            .occurred_at
            .checked_add(SignedDuration::from_secs(seconds))
            .unwrap()
    };
    refused(items, &mark(&first, None, (1, 1), None, at(1)), "no card").await;
    refused(items, &buy(&first), "a ticket without a card").await;
    items
        .apply_txn(&mark(&first, Some(new_card()), (1, 1), None, at(1)))
        .await
        .unwrap();
    let card = stored(characters, &first).await;
    assert_eq!(card.len(), 1);
    assert_eq!(
        card[0].cells,
        [
            BingoCell {
                registered_at: Some(at(1)),
                ..cell(1, 1, 3)
            },
            cell(1, 5, 47),
            cell(2, 2, 15),
            cell(2, 9, 88)
        ]
    );
    assert_eq!((card[0].draw_tickets, card[0].completed_rows()), (0, 0));
    // The other character of the account sees the card, and cannot store a second one.
    assert_eq!(stored(characters, &second).await, card);
    refused(
        items,
        &mark(&second, Some(new_card()), (1, 5), None, at(2)),
        "a second card",
    )
    .await;
    refused(items, &mark(&second, None, (1, 1), None, at(2)), "marked").await;
    refused(
        items,
        &mark(&second, None, (2, 9), Some(2), at(2)),
        "row 2 is not full",
    )
    .await;
    refused(items, &buy(&second), "no completed row").await;
    items
        .apply_txn(&mark(&second, None, (1, 5), Some(1), at(3)))
        .await
        .unwrap();
    let card = stored(characters, &first).await;
    assert_eq!(card[0].rewarded, [(1, at(3))]);
    items.apply_txn(&buy(&first)).await.unwrap();
    refused(items, &buy(&second), "one ticket per completed row").await;
    let card = stored(characters, &first).await;
    assert_eq!((card[0].draw_tickets, card[0].completed_rows()), (1, 1));
}
