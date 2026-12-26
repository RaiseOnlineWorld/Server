//! The bingo cards of the accounts (`game.account_bingo_ticket`, `account_bingo_number`, `account_bingo_row`;
//! Phase 7 Task 29, K309 (1); `docs/data/tables/account_bingo_ticket.md`).
//!
//! One card per account and bingo event (RE B5). Like the daily sign-in, the only writer is the item transaction
//! that carries the step ([`BingoWrite`]): a number is marked with the chip it uses up (the first mark stores the
//! card), a row gives its reward with its items, a draw ticket is bought with its gold, each in one database
//! transaction.
//! Every statement asks for the state the server read, so a second step of the same kind, by another character
//! of the account or another session, changes nothing and refuses the whole transaction.

use jiff::Timestamp;

use super::timestamp;
use crate::DbError;

/// The conflict of a bingo step whose card is another by now, or whose character is gone.
pub(crate) const BINGO_REFUSED: &str = "the bingo card is not as the server read it";

/// A cell of a card with a number (`game.account_bingo_number`). Rows count 1 to 3, columns 1 to 9.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BingoCell {
    /// `row_number`.
    pub row: i16,
    /// `column_number`.
    pub column: i16,
    /// `number`, 1 to 90.
    pub number: i16,
    /// `registered_at`: when a chip marked it (RE B3); `None` = not marked.
    pub registered_at: Option<Timestamp>,
}

/// The card of an account in one bingo event, as the database holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredBingoCard {
    /// `bingo_event_id`.
    pub event: i32,
    /// `draw_tickets`: the draw tickets bought (RE B2).
    pub draw_tickets: i32,
    /// The cells with a number, by row and column.
    pub cells: Vec<BingoCell>,
    /// The rows whose reward was given, with the time (`account_bingo_row.rewarded_at`).
    pub rewarded: Vec<(i16, Timestamp)>,
}

impl StoredBingoCard {
    /// The rows whose reward was given.
    pub fn completed_rows(&self) -> i32 {
        i32::try_from(self.rewarded.len()).unwrap_or(i32::MAX)
    }
}

/// What an item transaction writes of the bingo card of its character's account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BingoWrite {
    /// A chip marks the cell (`row`, `column`); with `rewarded_row` the row's reward is given too, which needs
    /// every number of the row marked. Refused when the cell is marked, or the row's reward was given.
    Mark {
        /// `bingo_event_id`.
        event: i32,
        /// The card to store first, when the account has none of the event yet: its cells (every one unmarked),
        /// its rows without a reward, no draw ticket. Refused when the account has a card of the event.
        new_card: Option<NewBingoCard>,
        /// The cell's row.
        row: i16,
        /// The cell's column.
        column: i16,
        /// The row whose reward the transaction gives, if the mark completes it.
        rewarded_row: Option<i16>,
        /// The time of the mark (and of the reward): the server shows it to the player before the commit, so
        /// the step carries it rather than the transaction's own time.
        at: Timestamp,
    },
    /// A draw ticket is bought: one per completed row (`guessed`). Refused when as many were bought.
    BuyDrawTicket {
        /// `bingo_event_id`.
        event: i32,
    },
}

/// A card stored by its first mark.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewBingoCard {
    /// The cells with a number.
    pub cells: Vec<BingoCell>,
    /// How many rows the card has.
    pub rows: i16,
}

impl NewBingoCard {
    /// The card as it stands before its first mark.
    fn stored(&self, event: i32) -> StoredBingoCard {
        StoredBingoCard {
            event,
            draw_tickets: 0,
            cells: self
                .cells
                .iter()
                .map(|cell| BingoCell {
                    registered_at: None,
                    ..*cell
                })
                .collect(),
            rewarded: Vec::new(),
        }
    }
}

impl BingoWrite {
    /// The card after the step, if `held` (the account's cards) lets it happen: the rule of [`apply`], for the
    /// memory repository and for the server's own copy.
    pub fn applied_to(&self, held: &[StoredBingoCard]) -> Option<StoredBingoCard> {
        match self {
            Self::Mark {
                event,
                new_card,
                row,
                column,
                rewarded_row,
                at,
            } => {
                let held = held.iter().find(|card| card.event == *event);
                let mut card = match (new_card, held) {
                    (Some(new), None) => new.stored(*event),
                    (None, Some(card)) => card.clone(),
                    _ => return None,
                };
                let cell = card
                    .cells
                    .iter_mut()
                    .find(|cell| cell.row == *row && cell.column == *column)?;
                if cell.registered_at.is_some() {
                    return None;
                }
                cell.registered_at = Some(*at);
                if let Some(rewarded) = rewarded_row {
                    let is_full = card
                        .cells
                        .iter()
                        .filter(|cell| cell.row == *rewarded)
                        .all(|cell| cell.registered_at.is_some());
                    let is_given = card.rewarded.iter().any(|(row, _)| row == rewarded);
                    if !is_full || is_given {
                        return None;
                    }
                    card.rewarded.push((*rewarded, *at));
                }
                Some(card)
            }
            Self::BuyDrawTicket { event } => {
                let mut card = held.iter().find(|card| card.event == *event)?.clone();
                if card.draw_tickets >= card.completed_rows() {
                    return None;
                }
                card.draw_tickets = card.draw_tickets.checked_add(1)?;
                Some(card)
            }
        }
    }
}

/// The cards of `account`, by event.
pub(crate) async fn fetch(
    tx: &mut sqlx::PgConnection,
    account: i64,
) -> Result<Vec<StoredBingoCard>, DbError> {
    let tickets = sqlx::query!(
        "SELECT bingo_event_id, draw_tickets FROM game.account_bingo_ticket
         WHERE account_id = $1 ORDER BY bingo_event_id",
        account
    )
    .fetch_all(&mut *tx)
    .await?;
    let cells = sqlx::query!(
        r#"SELECT t.bingo_event_id, n.row_number, n.column_number, n.number,
                  (extract(epoch FROM n.registered_at) * 1000000)::bigint AS registered_us
           FROM game.account_bingo_ticket t
           JOIN game.account_bingo_number n USING (bingo_ticket_id)
           WHERE t.account_id = $1
           ORDER BY t.bingo_event_id, n.row_number, n.column_number"#,
        account
    )
    .fetch_all(&mut *tx)
    .await?;
    let rows = sqlx::query!(
        r#"SELECT t.bingo_event_id, r.row_number,
                  (extract(epoch FROM r.rewarded_at) * 1000000)::bigint AS "rewarded_us!"
           FROM game.account_bingo_ticket t
           JOIN game.account_bingo_row r USING (bingo_ticket_id)
           WHERE t.account_id = $1 AND r.rewarded_at IS NOT NULL
           ORDER BY t.bingo_event_id, r.row_number"#,
        account
    )
    .fetch_all(&mut *tx)
    .await?;
    let mut cards = Vec::with_capacity(tickets.len());
    for ticket in tickets {
        let event = ticket.bingo_event_id;
        let mut card_cells = Vec::new();
        for cell in cells.iter().filter(|cell| cell.bingo_event_id == event) {
            card_cells.push(BingoCell {
                row: cell.row_number,
                column: cell.column_number,
                number: cell.number,
                registered_at: cell
                    .registered_us
                    .map(|us| timestamp("registered_at", us))
                    .transpose()?,
            });
        }
        let mut rewarded = Vec::new();
        for row in rows.iter().filter(|row| row.bingo_event_id == event) {
            rewarded.push((row.row_number, timestamp("rewarded_at", row.rewarded_us)?));
        }
        cards.push(StoredBingoCard {
            event,
            draw_tickets: ticket.draw_tickets,
            cells: card_cells,
            rewarded,
        });
    }
    Ok(cards)
}

/// Writes `write` for the account of `character`, inside the item transaction's own transaction; `at` is the
/// transaction's time, the card's creation.
/// `Ok(false)`: the card is not as [`BingoWrite::applied_to`] asks, or the character is gone; nothing changed.
pub(crate) async fn apply(
    tx: &mut sqlx::PgConnection,
    character: i64,
    write: &BingoWrite,
    at: Timestamp,
) -> Result<bool, sqlx::Error> {
    let at = at.as_microsecond();
    match write {
        BingoWrite::Mark {
            event,
            new_card,
            row,
            column,
            rewarded_row,
            at: marked_at,
        } => {
            if let Some(new) = new_card
                && !store(tx, character, *event, new, at).await?
            {
                return Ok(false);
            }
            let marked_at = marked_at.as_microsecond();
            let marked = sqlx::query!(
                "UPDATE game.account_bingo_number AS n
                 SET registered_at = TIMESTAMPTZ 'epoch' + $5::int8 * INTERVAL '1 microsecond'
                 FROM game.account_bingo_ticket AS t, game.character AS c
                 WHERE c.character_id = $1 AND c.deleted_at IS NULL AND t.account_id = c.account_id
                   AND t.bingo_event_id = $2 AND n.bingo_ticket_id = t.bingo_ticket_id
                   AND n.row_number = $3 AND n.column_number = $4 AND n.registered_at IS NULL",
                character,
                event,
                row,
                column,
                marked_at,
            )
            .execute(&mut *tx)
            .await?;
            if marked.rows_affected() != 1 {
                return Ok(false);
            }
            let Some(rewarded) = rewarded_row else {
                return Ok(true);
            };
            let given = sqlx::query!(
                "UPDATE game.account_bingo_row AS r
                 SET rewarded_at = TIMESTAMPTZ 'epoch' + $4::int8 * INTERVAL '1 microsecond'
                 FROM game.account_bingo_ticket AS t, game.character AS c
                 WHERE c.character_id = $1 AND c.deleted_at IS NULL AND t.account_id = c.account_id
                   AND t.bingo_event_id = $2 AND r.bingo_ticket_id = t.bingo_ticket_id
                   AND r.row_number = $3 AND r.rewarded_at IS NULL
                   AND NOT EXISTS (SELECT 1 FROM game.account_bingo_number AS n
                                   WHERE n.bingo_ticket_id = t.bingo_ticket_id AND n.row_number = $3
                                     AND n.registered_at IS NULL)",
                character,
                event,
                rewarded,
                marked_at,
            )
            .execute(&mut *tx)
            .await?;
            Ok(given.rows_affected() == 1)
        }
        BingoWrite::BuyDrawTicket { event } => {
            let bought = sqlx::query!(
                "UPDATE game.account_bingo_ticket AS t SET draw_tickets = t.draw_tickets + 1
                 FROM game.character AS c
                 WHERE c.character_id = $1 AND c.deleted_at IS NULL AND t.account_id = c.account_id
                   AND t.bingo_event_id = $2
                   AND t.draw_tickets < (SELECT count(*) FROM game.account_bingo_row AS r
                                         WHERE r.bingo_ticket_id = t.bingo_ticket_id
                                           AND r.rewarded_at IS NOT NULL)",
                character,
                event,
            )
            .execute(&mut *tx)
            .await?;
            Ok(bought.rows_affected() == 1)
        }
    }
}

/// Stores the card `new` of `event` for the account of `character`; `false` when the account has one.
async fn store(
    tx: &mut sqlx::PgConnection,
    character: i64,
    event: i32,
    new: &NewBingoCard,
    at: i64,
) -> Result<bool, sqlx::Error> {
    let (row_numbers, (columns, numbers)): (Vec<i16>, (Vec<i16>, Vec<i16>)) = new
        .cells
        .iter()
        .map(|cell| (cell.row, (cell.column, cell.number)))
        .unzip();
    let done = sqlx::query!(
        "WITH ticket AS (
             INSERT INTO game.account_bingo_ticket
                 (account_id, bingo_event_id, status, draw_tickets, created_at)
             SELECT c.account_id, $2, 1, 0, TIMESTAMPTZ 'epoch' + $3::int8 * INTERVAL '1 microsecond'
             FROM game.character c
             WHERE c.character_id = $1 AND c.deleted_at IS NULL
             ON CONFLICT (account_id, bingo_event_id) DO NOTHING
             RETURNING bingo_ticket_id),
         card_rows AS (
             INSERT INTO game.account_bingo_row (bingo_ticket_id, row_number, rewarded_at)
             SELECT ticket.bingo_ticket_id, numbered.row_number::int2, NULL
             FROM ticket, generate_series(1, $7::int4) AS numbered(row_number))
         INSERT INTO game.account_bingo_number
             (bingo_ticket_id, row_number, column_number, number, registered_at)
         SELECT ticket.bingo_ticket_id, cell.row_number, cell.column_number, cell.number, NULL
         FROM ticket, UNNEST($4::int2[], $5::int2[], $6::int2[])
             AS cell(row_number, column_number, number)",
        character,
        event,
        at,
        &row_numbers[..],
        &columns[..],
        &numbers[..],
        i32::from(new.rows),
    )
    .execute(&mut *tx)
    .await?;
    Ok(!new.cells.is_empty()
        && done.rows_affected() == u64::try_from(new.cells.len()).unwrap_or(u64::MAX))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;

    const AT: Timestamp = Timestamp::UNIX_EPOCH;
    const EVENT: i32 = 1;

    fn cell(row: i16, column: i16, number: i16) -> BingoCell {
        BingoCell {
            row,
            column,
            number,
            registered_at: None,
        }
    }

    fn new_card() -> NewBingoCard {
        NewBingoCard {
            cells: (1..=2).map(|column| cell(1, column, column * 10)).collect(),
            rows: 3,
        }
    }

    fn mark(column: i16, new_card: Option<NewBingoCard>, rewarded_row: Option<i16>) -> BingoWrite {
        BingoWrite::Mark {
            event: EVENT,
            new_card,
            row: 1,
            column,
            rewarded_row,
            at: AT,
        }
    }

    fn drawn() -> StoredBingoCard {
        new_card().stored(EVENT)
    }

    /// The first mark stores the card; a second card of the event, or a mark without one, is refused.
    #[test]
    fn the_first_mark_stores_the_card_once() {
        assert_eq!(mark(1, None, None).applied_to(&[]), None, "no card");
        let card = mark(1, Some(new_card()), None).applied_to(&[]).unwrap();
        assert_eq!(card.cells.len(), 2);
        assert_eq!(card.cells[0].registered_at, Some(AT));
        assert_eq!(
            mark(2, Some(new_card()), None).applied_to(&[card]),
            None,
            "twice"
        );
    }

    /// A cell is marked once; the row's reward needs every number of it marked, and comes once.
    #[test]
    fn a_row_gives_its_reward_when_full_and_once() {
        let card = drawn();
        assert_eq!(
            mark(1, None, Some(1)).applied_to(std::slice::from_ref(&card)),
            None,
            "not full"
        );
        let one = mark(1, None, None).applied_to(&[card]).unwrap();
        assert_eq!(one.cells[0].registered_at, Some(AT));
        assert_eq!(
            mark(1, None, None).applied_to(std::slice::from_ref(&one)),
            None,
            "marked"
        );
        let full = mark(2, None, Some(1)).applied_to(&[one]).unwrap();
        assert_eq!(full.rewarded, [(1, AT)]);
        assert_eq!(full.completed_rows(), 1);
    }

    /// One draw ticket per completed row (`guessed`).
    #[test]
    fn a_draw_ticket_needs_a_completed_row() {
        let buy = BingoWrite::BuyDrawTicket { event: EVENT };
        let mut card = drawn();
        assert_eq!(buy.applied_to(std::slice::from_ref(&card)), None);
        card.rewarded.push((1, AT));
        let bought = buy.applied_to(&[card]).unwrap();
        assert_eq!(bought.draw_tickets, 1);
        assert_eq!(buy.applied_to(&[bought]), None);
    }
}
