//! The rounds of the lucky draw in the database (Phase 7 Task 30a): a ticket and its price are one transaction,
//! no ticket is sold after the end of the sale, and a round pays once.

use std::collections::BTreeMap;

use ro_db::{
    FinishRound, ItemRepo, ItemRepoError, LuckyDrawRepo, LuckyResult, LuckyTicket, PendingReward,
    PendingRewardRepo, PgItemRepo, PgPendingRewardRepo, RewardContent, RewardLineRow, RewardSource,
    RewardWrite, StoredRound, TicketRow,
};

use super::rewards::txn;
use super::*;

/// Not one of the migration's.
const DRAW: i32 = 904;
const TICKET: i64 = 500;
const LIMIT: i16 = 3;
const CHIP: ItemId = ItemId(508_210_007);
/// The planned end of the round.
const END: i64 = 1_800;

struct Hall {
    w: World,
    draws: LuckyDrawRepo,
    run: EventRunId,
}

/// A round that sells tickets.
async fn hall() -> Hall {
    let w = world().await;
    // runtime: test support (K81)
    sqlx::query(
        "INSERT INTO content.lucky_draw (lucky_draw_id, title, ticket_cooldown_seconds, \
         minimum_participants, maximum_participants, maximum_tickets_per_player, duration_minutes, \
         row_status, row_basis) \
         VALUES ($1, 'Draw', 10, 1, 10, 3, 30, 'guessed', 'test draw')",
    )
    .bind(DRAW)
    .execute(w.db.pool())
    .await
    .unwrap();
    let run = w.occurrences.open(&scheduled(at(0))).await.unwrap();
    let draws = LuckyDrawRepo::new(w.db.pool().clone());
    draws.open_round(run, DRAW).await.unwrap();
    // A second call after a lost answer.
    draws.open_round(run, DRAW).await.unwrap();
    Hall { w, draws, run }
}

impl Hall {
    /// Pays `tickets` tickets; `false` = refused, nothing was taken.
    async fn buy(&self, character: CharacterId, tickets: i16) -> bool {
        let gold = TICKET * i64::from(tickets);
        let ticket = RewardWrite::LuckyTicket(LuckyTicket {
            run: self.run,
            tickets,
            limit: LIMIT,
            gold,
            items: BTreeMap::from([(CHIP, 50 * i64::from(tickets))]),
        });
        match PgItemRepo::new(self.w.db.pool().clone())
            .apply_txn(&txn(character, -gold, ticket))
            .await
        {
            Ok(()) => true,
            Err(ItemRepoError::Conflict(_)) => false,
            Err(other) => panic!("unexpected error: {other:?}"),
        }
    }

    async fn waiting(&self, character: CharacterId) -> Vec<PendingReward> {
        PgPendingRewardRepo::new(self.w.db.pool().clone())
            .waiting(character, 0, 100)
            .await
            .unwrap()
    }

    fn finish(&self, result: LuckyResult, gold: &[(CharacterId, i64)]) -> FinishRound {
        FinishRound {
            run: self.run,
            result,
            payouts: gold
                .iter()
                .map(|(character, gold)| {
                    let line = RewardLineRow {
                        number: 1,
                        content: RewardContent::Gold(*gold),
                    };
                    (*character, vec![line])
                })
                .collect(),
            at: at(END + 1),
        }
    }
}

#[tokio::test]
async fn ticket_and_price_move_together() {
    let h = hall().await;
    let hero = h.w.character("Hero", 2_000).await;
    assert!(h.buy(hero, 1).await);
    assert!(h.buy(hero, 2).await);
    assert_eq!(h.w.gold(hero).await, 500);
    let row = TicketRow {
        character: hero,
        tickets: 3,
        gold: 1_500,
        items: BTreeMap::from([(CHIP, 150)]),
    };
    assert_eq!(h.draws.tickets(h.run).await.unwrap(), [row]);
    // The limit, counted by the database: nothing is taken.
    assert!(!h.buy(hero, 1).await);
    assert_eq!(h.w.gold(hero).await, 500);
    assert_eq!(h.draws.tickets_of(h.run, hero).await.unwrap(), Some(3));
}

#[tokio::test]
async fn no_ticket_is_sold_after_the_end() {
    let h = hall().await;
    let hero = h.w.character("Hero", 2_000).await;
    assert!(h.buy(hero, 1).await);
    h.draws.close_sales(h.run, at(END)).await.unwrap();
    assert!(!h.buy(hero, 1).await);
    assert_eq!(h.w.gold(hero).await, 1_500);
    let ended = StoredRound {
        draw: DRAW,
        is_closed: true,
        is_stopped: false,
        is_finished: false,
    };
    assert_eq!(h.draws.round(h.run).await.unwrap(), Some(ended));
}

#[tokio::test]
async fn a_sale_that_ends_early_was_stopped() {
    let h = hall().await;
    h.draws.close_sales(h.run, at(END - 60)).await.unwrap();
    // The first end stands.
    h.draws.close_sales(h.run, at(END)).await.unwrap();
    let round = h.draws.round(h.run).await.unwrap().unwrap();
    assert!(round.is_closed && round.is_stopped);
}

#[tokio::test]
async fn a_round_is_drawn_and_paid_once() {
    let h = hall().await;
    let (won, lost) = (
        h.w.character("Won", 1_000).await,
        h.w.character("Lost", 1_000).await,
    );
    assert!(h.buy(won, 1).await && h.buy(lost, 1).await);
    let drawn = |winner| LuckyResult::Drawn {
        method: 1,
        seed: [7; 32],
        winners: vec![(winner, 1)],
    };
    let first = h.finish(drawn(won), &[(won, 9_000)]);
    assert!(
        !h.draws.finish(&first).await.unwrap(),
        "tickets are still sold"
    );
    h.draws.close_sales(h.run, at(END)).await.unwrap();
    assert!(h.draws.finish(&first).await.unwrap());
    // Another result comes too late.
    let second = h.finish(drawn(lost), &[(lost, 9_000)]);
    assert!(!h.draws.finish(&second).await.unwrap());
    let waiting = h.waiting(won).await;
    let [line] = &waiting[..] else {
        panic!("{waiting:?}")
    };
    assert_eq!(
        (line.source, line.content),
        (RewardSource::LuckyDraw, RewardContent::Gold(9_000))
    );
    assert_eq!(h.waiting(lost).await, []);
    assert!(h.draws.round(h.run).await.unwrap().unwrap().is_finished);
}

#[tokio::test]
async fn cancelled_round_refunds_once() {
    let h = hall().await;
    let hero = h.w.character("Hero", 1_000).await;
    assert!(h.buy(hero, 2).await);
    h.draws.close_sales(h.run, at(END - 60)).await.unwrap();
    let refund = h.finish(LuckyResult::Stopped, &[(hero, 1_000)]);
    assert!(h.draws.finish(&refund).await.unwrap());
    assert!(!h.draws.finish(&refund).await.unwrap());
    let waiting = h.waiting(hero).await;
    let [line] = &waiting[..] else {
        panic!("{waiting:?}")
    };
    assert_eq!(
        (line.source, line.content),
        (RewardSource::LuckyDrawRefund, RewardContent::Gold(1_000))
    );
}

/// P9-490: every seeded row of the three lucky draw tables names its status and basis, and only the recorded
/// 21:00 draw's price and prizes count as observed; a row without them is refused.
#[tokio::test]
async fn seeded_lucky_draw_rows_name_their_status() {
    let w = world().await;
    let pool = w.db.pool();
    // Per table: every row, the rows with a status and a basis, the observed ones, those of the 21:00 draw.
    let tables: [(&str, &'static str); 3] = [
        (
            "content.lucky_draw",
            "SELECT count(*), count(*) FILTER (WHERE row_status IN ('verified', 'observed', 'guessed') \
             AND row_basis <> ''), count(*) FILTER (WHERE row_status = 'observed'), \
             count(*) FILTER (WHERE lucky_draw_id = 3) FROM content.lucky_draw",
        ),
        (
            "content.lucky_draw_cost",
            "SELECT count(*), count(*) FILTER (WHERE row_status IN ('verified', 'observed', 'guessed') \
             AND row_basis <> ''), count(*) FILTER (WHERE row_status = 'observed'), \
             count(*) FILTER (WHERE lucky_draw_id = 3) FROM content.lucky_draw_cost",
        ),
        (
            "content.lucky_draw_reward",
            "SELECT count(*), count(*) FILTER (WHERE row_status IN ('verified', 'observed', 'guessed') \
             AND row_basis <> ''), count(*) FILTER (WHERE row_status = 'observed'), \
             count(*) FILTER (WHERE lucky_draw_id = 3) FROM content.lucky_draw_reward",
        ),
    ];
    for (table, query) in tables {
        // runtime: test support (K81)
        let (all, rows, observed, recorded): (i64, i64, i64, i64) =
            sqlx::query_as(query).fetch_one(pool).await.unwrap();
        assert!(all > 0, "{table}: no seeded row compared");
        assert_eq!(rows, all, "{table}: a row without status or basis");
        let expected_observed = if table == "content.lucky_draw" {
            0
        } else {
            recorded
        };
        assert_eq!(observed, expected_observed, "{table}");
    }
    // runtime: test support (K81)
    let refused = sqlx::query(
        "INSERT INTO content.lucky_draw (lucky_draw_id, title, ticket_cooldown_seconds, \
         minimum_participants, maximum_participants, maximum_tickets_per_player, duration_minutes) \
         VALUES (905, 'Draw', 10, 1, 10, 3, 30)",
    )
    .execute(pool)
    .await;
    assert!(refused.is_err(), "a draw without a status was stored");
}
