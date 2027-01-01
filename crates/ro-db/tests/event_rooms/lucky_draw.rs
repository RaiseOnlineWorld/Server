//! The rounds of the lucky draw in the database (Phase 7 Task 30a): a ticket and its price are one transaction,
//! no ticket is sold after the end of the sale, and a round pays once, into the My Orders box (K409 (9)).

use std::collections::BTreeMap;

use ro_db::market::{ClaimContent, ClaimReason};
use ro_db::{
    BoxLine, FinishRound, ItemRepo, ItemRepoError, ItemRune, LuckyDrawRepo, LuckyResult,
    LuckyTicket, MARKET_CLAIM_CONTAINER, MarketRepo, NewItemRow, PendingReward, PendingRewardRepo,
    PgItemRepo, PgMarketRepo, PgPendingRewardRepo, RewardContent, RewardItem, RewardSource,
    RewardWrite, StoredRound, TicketRow,
};

use super::rewards::txn;
use super::*;

/// Not one of the migration's.
const DRAW: i32 = 904;
const TICKET: i64 = 500;
const LIMIT: i16 = 3;
const CHIP: ItemId = ItemId(508_210_007);
/// The item row `seed_item` makes (the Coin's number with zero values): a box item has to name a content row.
const SEEDED: i32 = 900_000_000;
/// The planned end of the round.
const END: i64 = 1_800;

struct Hall {
    w: World,
    draws: LuckyDrawRepo,
    run: EventRunId,
}

/// A round that sells tickets, in the shared rollback-mode database.
async fn hall() -> Hall {
    hall_in(world().await).await
}

/// A round that sells tickets, in a pooled database: the My Orders box is read in a snapshot transaction of its own
/// (`BEGIN ISOLATION LEVEL ...`, `PgMarketRepo::claims`), which a rollback-mode connection cannot open inside its
/// outer transaction (sqlx refuses a custom `BEGIN` there).
async fn box_hall() -> Hall {
    hall_in(world_in(TestDb::pooled().await).await).await
}

async fn hall_in(w: World) -> Hall {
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

    /// The entries of the player's My Orders box: reason, gold, and the item with its pieces and container.
    async fn boxed(
        &self,
        character: CharacterId,
    ) -> Vec<(ClaimReason, i64, Option<(i32, i32, i16)>)> {
        PgMarketRepo::new(self.w.db.pool().clone())
            .claims(character)
            .await
            .unwrap()
            .into_iter()
            .map(|entry| match entry.content {
                ClaimContent::Gold { gold, .. } => (entry.reason, gold, None),
                ClaimContent::Item(item) => (
                    entry.reason,
                    0,
                    Some((item.item_id, item.amount, item.container)),
                ),
            })
            .collect()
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
                .map(|(character, gold)| (*character, vec![BoxLine::Gold(*gold)]))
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
    let h = box_hall().await;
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
    assert_eq!(h.boxed(won).await, [(ClaimReason::LuckyDraw, 9_000, None)]);
    assert_eq!(h.boxed(lost).await, []);
    assert_eq!(h.waiting(won).await, [], "nothing waits for the bag");
    assert!(h.draws.round(h.run).await.unwrap().unwrap().is_finished);
}

/// Official (`/events/lucky-draw`, 10 Nov 2022): a player with several tickets may win several prizes. The row holds
/// all of them (game 0975), the winners list names them in order, and both prizes wait in the box (K409 (9)).
#[tokio::test]
async fn one_player_may_win_several_prizes() {
    let h = box_hall().await;
    let (lucky, other) = (
        h.w.character("Lucky", 2_000).await,
        h.w.character("Other", 1_000).await,
    );
    assert!(h.buy(lucky, 2).await && h.buy(other, 1).await);
    h.draws.close_sales(h.run, at(END)).await.unwrap();
    let drawn = LuckyResult::Drawn {
        method: 2,
        seed: [7; 32],
        winners: vec![(lucky, 1), (other, 2), (lucky, 3)],
    };
    let lines = vec![BoxLine::Gold(9_000), BoxLine::Gold(4_000)];
    let mut finish = h.finish(drawn, &[(other, 4_000)]);
    finish.payouts.insert(0, (lucky, lines));
    assert!(h.draws.finish(&finish).await.unwrap());
    let named = h.draws.named_tickets(h.run, true, 10).await.unwrap();
    let won: Vec<(CharacterId, Vec<i16>)> = named
        .into_iter()
        .map(|ticket| (ticket.character, ticket.winning_groups))
        .collect();
    assert_eq!(won, [(lucky, vec![1, 3]), (other, vec![2])]);
    assert_eq!(
        h.boxed(lucky).await,
        [
            (ClaimReason::LuckyDraw, 9_000, None),
            (ClaimReason::LuckyDraw, 4_000, None)
        ]
    );
    // A third prize for a player of one ticket would be more prizes than tickets: refused by the table.
    // runtime: test support (K81)
    let refused = sqlx::query(
        "UPDATE game.lucky_draw_ticket SET winning_groups = '[1, 2]' \
         WHERE event_run_id = $1 AND character_id = $2",
    )
    .bind(h.run.0)
    .bind(other.0)
    .execute(h.w.db.pool())
    .await;
    assert!(refused.is_err(), "two prizes on one ticket were stored");
}

#[tokio::test]
async fn cancelled_round_refunds_once() {
    let h = box_hall().await;
    let hero = h.w.character("Hero", 1_000).await;
    assert!(h.buy(hero, 2).await);
    h.draws.close_sales(h.run, at(END - 60)).await.unwrap();
    let refund = h.finish(LuckyResult::Stopped, &[(hero, 1_000)]);
    assert!(h.draws.finish(&refund).await.unwrap());
    assert!(!h.draws.finish(&refund).await.unwrap());
    assert_eq!(
        h.boxed(hero).await,
        [(ClaimReason::LuckyDrawRefund, 1_000, None)]
    );
}

/// K409 (9): a prize item is a new item in the winner's box (container 101) with an entry of its own, under the serial
/// the caller drew; a refund of items comes the same way.
#[tokio::test]
async fn a_prize_item_waits_in_the_box_under_its_serial() {
    let h = box_hall().await;
    // The item row the box item names: the Coin row of the content with zero values (`seed_item`).
    seed_item(&h.w).await;
    let won = h.w.character("Won", 1_000).await;
    assert!(h.buy(won, 1).await);
    h.draws.close_sales(h.run, at(END)).await.unwrap();
    let chest = NewItemRow {
        serial: 7_700_001,
        item_id: SEEDED,
        amount: 3,
        duration: 1,
        remaining_rental_time: 0,
        expires_at: None,
        item_flag: 0,
        is_test_shop_item: false,
        runes: [ItemRune::default(); 4],
    };
    let drawn = LuckyResult::Drawn {
        method: 2,
        seed: [7; 32],
        winners: vec![(won, 1)],
    };
    let mut finish = h.finish(drawn, &[]);
    finish.payouts = vec![(won, vec![BoxLine::Item(Box::new(chest)), BoxLine::Gold(5)])];
    assert!(h.draws.finish(&finish).await.unwrap());
    assert_eq!(
        h.boxed(won).await,
        [
            (
                ClaimReason::LuckyDraw,
                0,
                Some((SEEDED, 3, MARKET_CLAIM_CONTAINER.0))
            ),
            (ClaimReason::LuckyDraw, 5, None)
        ]
    );
    // runtime: test support (K81)
    let serials: Vec<i64> = sqlx::query_scalar(
        "SELECT item_serial FROM game.market_claim WHERE character_id = $1 AND item_serial IS NOT NULL",
    )
    .bind(won.0)
    .fetch_all(h.w.db.pool())
    .await
    .unwrap();
    assert_eq!(serials, [7_700_001]);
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

/// Fills the My Orders box (container 101) of `character` with `items` filler items in slots 0 up, serials from `first`.
async fn fill_box(w: &World, character: CharacterId, first: i64, items: i32) {
    let (container, _) = MARKET_CLAIM_CONTAINER;
    let last = first + i64::from(items) - 1;
    // runtime: test support (K81). The item's key to its slot is checked at the commit.
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "BEGIN; \
         INSERT INTO game.item_instance (item_serial, item_id, amount) \
         SELECT s, {SEEDED}, 1 FROM generate_series({first}::int8, {last}::int8) AS s; \
         INSERT INTO game.inventory_slot (item_serial, container, character_id, slot_number) \
         SELECT s, {container}, {character}, (s - {first})::int4 \
         FROM generate_series({first}::int8, {last}::int8) AS s; \
         COMMIT;",
        character = character.0,
    )))
    .execute(w.db.pool())
    .await
    .unwrap();
}

/// The entries of the player's My Orders box as stored: gold and the item serial, by entry.
async fn entries(w: &World, character: CharacterId) -> Vec<(i64, Option<i64>)> {
    // runtime: test support (K81)
    sqlx::query_as(
        "SELECT gold, item_serial FROM game.market_claim WHERE character_id = $1 ORDER BY market_claim_id",
    )
    .bind(character.0)
    .fetch_all(w.db.pool())
    .await
    .unwrap()
}

/// Review lens-tests-1 (`guessed`, lucky_box.rs): a winner whose My Orders box has no free slot gets the prize item in
/// the pending reward store (it comes to the bag), with its item, pieces, duration and end; the gold of the same prize
/// is an entry of the box all the same, and no item is made in the box. Vacuum guard: the same prize for a winner with
/// one free slot lands in the box.
#[tokio::test]
async fn a_prize_item_for_a_full_box_waits_in_the_pending_store() {
    let h = box_hall().await;
    seed_item(&h.w).await;
    let (full, roomy) = (
        h.w.character("Full", 1_000).await,
        h.w.character("Roomy", 1_000).await,
    );
    assert!(h.buy(full, 1).await && h.buy(roomy, 1).await);
    let (_, slots) = MARKET_CLAIM_CONTAINER;
    fill_box(&h.w, full, 8_800_000, slots).await;
    fill_box(&h.w, roomy, 8_900_000, slots - 1).await;
    h.draws.close_sales(h.run, at(END)).await.unwrap();
    let ends = at(90_000);
    let prize = |serial| {
        BoxLine::Item(Box::new(NewItemRow {
            serial,
            item_id: SEEDED,
            amount: 3,
            duration: 7,
            remaining_rental_time: 0,
            expires_at: Some(ends),
            item_flag: 2,
            is_test_shop_item: false,
            runes: [ItemRune::default(); 4],
        }))
    };
    let drawn = LuckyResult::Drawn {
        method: 2,
        seed: [7; 32],
        winners: vec![(full, 1), (roomy, 2)],
    };
    let mut finish = h.finish(drawn, &[]);
    finish.payouts = vec![
        (full, vec![prize(7_700_001), BoxLine::Gold(5)]),
        (roomy, vec![prize(7_700_002), BoxLine::Gold(6)]),
    ];
    assert!(h.draws.finish(&finish).await.unwrap());

    // The full box: the gold is an entry, the item waits for the bag as it was drawn.
    assert_eq!(entries(&h.w, full).await, [(5, None)]);
    let waiting: Vec<(RewardSource, RewardContent)> = h
        .waiting(full)
        .await
        .into_iter()
        .map(|reward| (reward.source, reward.content))
        .collect();
    let expected = RewardContent::Item(RewardItem {
        item: ItemId(SEEDED),
        count: 3,
        duration: 7,
        remaining_rental_time: 0,
        expiration_time: i32::try_from(ends.as_second()).unwrap(),
        flag: 2,
    });
    assert_eq!(waiting, [(RewardSource::LuckyDraw, expected)]);
    // runtime: test support (K81)
    let made: i64 =
        sqlx::query_scalar("SELECT count(*) FROM game.item_instance WHERE item_serial = $1")
            .bind(7_700_001_i64)
            .fetch_one(h.w.db.pool())
            .await
            .unwrap();
    assert_eq!(made, 0, "no item is made in a full box");

    // One free slot: the item lands in the box under its serial, nothing waits.
    assert_eq!(
        entries(&h.w, roomy).await,
        [(0, Some(7_700_002)), (6, None)],
        "vacuum guard"
    );
    assert_eq!(h.waiting(roomy).await, []);
}
