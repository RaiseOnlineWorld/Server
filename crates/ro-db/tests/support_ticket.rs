//! Support tickets on Postgres (K301 (3), K308 (6); `ro_db::support_ticket`): a ticket's whole way, that an
//! account never reaches another's, the two limits, the GM's lines in the account's history, and what the
//! tables refuse by themselves. Rollback-mode databases (`TestDb::tx`), but for the race of two opens, which
//! needs real sessions (`TestDb::pooled`). `RO_TEST_DB_URL` is mandatory (db category, never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use jiff::Timestamp;
use ro_db::support_ticket::{
    MESSAGES_PER_HOUR, OPEN_TICKETS_PER_ACCOUNT, PgSupportTickets, TicketBody, TicketCategory,
    TicketError, TicketStatus, audit_detail,
};
use ro_db::test_support::TestDb;
use ro_db::{AccountRepo, PasswordHash, PgAccountRepo};
use ro_util::AccountId;
use sqlx::{AssertSqlSafe, PgPool};

/// SQLSTATEs (PostgreSQL appendix A).
const CHECK_VIOLATION: &str = "23514";
const FOREIGN_KEY_VIOLATION: &str = "23503";

/// `game.account_event.kind` `GmCommand` and `source` `Gm` (`ro_db::AccountEventKind`).
const GM_COMMAND: i16 = 10;
const FROM_GM: i16 = 2;

async fn account(pool: &PgPool, name: &str) -> AccountId {
    // A well-formed Argon2id string that hashes nothing (a fixture, not a credential).
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    PgAccountRepo::new(pool.clone())
        .create(name, &hash)
        .await
        .unwrap()
        .id
}

fn body(text: &str) -> TicketBody {
    TicketBody::new(text).unwrap()
}

fn at(seconds: i64) -> Timestamp {
    Timestamp::from_second(1_800_000_000 + seconds).unwrap()
}

/// The GM lines of the history of `account`: actor, detail.
async fn gm_lines(pool: &PgPool, account: AccountId) -> Vec<(Option<i64>, Option<String>)> {
    sqlx::query_as(
        "SELECT actor_account_id, detail FROM game.account_event
         WHERE account_id = $1 AND kind = $2 AND source = $3 ORDER BY account_event_id",
    )
    .bind(account.0)
    .bind(GM_COMMAND)
    .bind(FROM_GM)
    .fetch_all(pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn a_ticket_is_opened_answered_read_and_closed() {
    let db = TestDb::tx().await;
    let (player, gm) = (
        account(db.pool(), "TicketPlayer").await,
        account(db.pool(), "TicketGm").await,
    );
    let tickets = PgSupportTickets::new(db.pool().clone());
    let id = tickets
        .open(
            player,
            None,
            TicketCategory::Items,
            &body("My sword is gone."),
            at(0),
        )
        .await
        .unwrap();

    let own = tickets.own(player).await.unwrap();
    assert_eq!(own.len(), 1);
    let first = &own[0];
    assert_eq!(
        (
            first.id,
            first.account,
            first.account_name.as_str(),
            first.character.clone()
        ),
        (id, player, "TicketPlayer", None)
    );
    assert_eq!(
        (
            first.category,
            first.status,
            first.player_unread,
            first.gm_unread
        ),
        (TicketCategory::Items, TicketStatus::Open, false, true)
    );
    assert_eq!(
        (first.created_at, first.updated_at, first.closed_at),
        (at(0), at(0), None)
    );

    // The GM's list holds it, waiting; reading it marks it read for the GMs.
    let (listed, more) = tickets.gm_list(Some(TicketStatus::Open), 0).await.unwrap();
    assert!(
        listed.iter().any(|t| t.id == id && t.gm_unread),
        "{listed:?}"
    );
    assert!(!more);
    let seen = tickets.gm_read(id).await.unwrap();
    assert!(!seen.summary.gm_unread);
    assert_eq!(seen.messages.len(), 1);

    tickets
        .gm_answer(gm, id, &body("It is back in your bank."), at(60))
        .await
        .unwrap();
    assert_eq!(tickets.unread(player).await.unwrap(), 1);
    assert_eq!(
        gm_lines(db.pool(), player).await,
        [(Some(gm.0), Some(audit_detail(id, "answered")))]
    );

    let view = tickets.read_own(player, id).await.unwrap();
    assert_eq!(view.summary.status, TicketStatus::Answered);
    assert_eq!(view.summary.updated_at, at(60));
    let messages: Vec<(bool, &str, Timestamp)> = view
        .messages
        .iter()
        .map(|m| (m.from_gm, m.body.as_str(), m.written_at))
        .collect();
    assert_eq!(
        messages,
        [
            (false, "My sword is gone.", at(0)),
            (true, "It is back in your bank.", at(60))
        ]
    );
    assert_eq!(
        tickets.unread(player).await.unwrap(),
        0,
        "reading clears it"
    );

    tickets
        .reply(player, id, &body("Thank you!"), at(120))
        .await
        .unwrap();
    let again = &tickets.own(player).await.unwrap()[0];
    assert_eq!((again.status, again.gm_unread), (TicketStatus::Open, true));

    tickets.gm_close(gm, id, at(180)).await.unwrap();
    let closed = &tickets.own(player).await.unwrap()[0];
    assert_eq!(
        (closed.status, closed.closed_at, closed.player_unread),
        (TicketStatus::Closed, Some(at(180)), true)
    );
    assert!(matches!(
        tickets.reply(player, id, &body("one more"), at(200)).await,
        Err(TicketError::Closed)
    ));
    assert!(matches!(
        tickets.gm_answer(gm, id, &body("late"), at(200)).await,
        Err(TicketError::Closed)
    ));
    assert_eq!(
        gm_lines(db.pool(), player).await,
        [
            (Some(gm.0), Some(audit_detail(id, "answered"))),
            (Some(gm.0), Some(audit_detail(id, "closed")))
        ]
    );
    assert_eq!(
        tickets.read_own(player, id).await.unwrap().messages.len(),
        3
    );
}

#[tokio::test]
async fn another_account_never_reads_writes_or_closes_a_ticket() {
    let db = TestDb::tx().await;
    let (owner, stranger) = (
        account(db.pool(), "TicketOwner").await,
        account(db.pool(), "TicketStranger").await,
    );
    let tickets = PgSupportTickets::new(db.pool().clone());
    let id = tickets
        .open(
            owner,
            None,
            TicketCategory::Account,
            &body("private"),
            at(0),
        )
        .await
        .unwrap();
    assert!(matches!(
        tickets.read_own(stranger, id).await,
        Err(TicketError::NotFound)
    ));
    assert!(matches!(
        tickets.reply(stranger, id, &body("mine now"), at(1)).await,
        Err(TicketError::NotFound)
    ));
    assert!(matches!(
        tickets.close_own(stranger, id, at(1)).await,
        Err(TicketError::NotFound)
    ));
    assert!(tickets.own(stranger).await.unwrap().is_empty());
    // Nothing of it changed.
    let view = tickets.read_own(owner, id).await.unwrap();
    assert_eq!(
        (view.summary.status, view.messages.len()),
        (TicketStatus::Open, 1)
    );
    assert!(matches!(
        tickets.read_own(owner, i64::MAX).await,
        Err(TicketError::NotFound)
    ));
}

#[tokio::test]
async fn a_fourth_open_ticket_waits_until_one_is_closed() {
    let db = TestDb::tx().await;
    let player = account(db.pool(), "TicketFour").await;
    let tickets = PgSupportTickets::new(db.pool().clone());
    let mut opened = Vec::new();
    for n in 0..OPEN_TICKETS_PER_ACCOUNT {
        opened.push(
            tickets
                .open(player, None, TicketCategory::Bug, &body("bug"), at(n))
                .await
                .unwrap(),
        );
    }
    assert_eq!(opened.len(), 3, "vacuum guard");
    assert!(matches!(
        tickets
            .open(player, None, TicketCategory::Bug, &body("bug"), at(10))
            .await,
        Err(TicketError::TooManyOpen)
    ));
    assert_eq!(
        tickets.own(player).await.unwrap().len(),
        3,
        "nothing written"
    );
    tickets.close_own(player, opened[0], at(11)).await.unwrap();
    assert!(matches!(
        tickets.close_own(player, opened[0], at(12)).await,
        Err(TicketError::Closed)
    ));
    tickets
        .open(player, None, TicketCategory::Bug, &body("bug"), at(13))
        .await
        .unwrap();
}

#[tokio::test]
async fn the_eleventh_message_of_an_hour_waits_and_a_gms_do_not_count() {
    let db = TestDb::tx().await;
    let (player, gm) = (
        account(db.pool(), "TicketChatty").await,
        account(db.pool(), "TicketGmTwo").await,
    );
    let tickets = PgSupportTickets::new(db.pool().clone());
    let id = tickets
        .open(player, None, TicketCategory::Other, &body("1"), at(0))
        .await
        .unwrap();
    for n in 1..MESSAGES_PER_HOUR {
        tickets
            .reply(player, id, &body("more"), at(n))
            .await
            .unwrap();
        tickets
            .gm_answer(gm, id, &body("noted"), at(n))
            .await
            .unwrap();
    }
    assert!(matches!(
        tickets.reply(player, id, &body("eleven"), at(100)).await,
        Err(TicketError::TooManyMessages)
    ));
    // The first message is an hour old at 3600 s: the window holds nine.
    tickets
        .reply(player, id, &body("eleven"), at(3_600))
        .await
        .unwrap();
    let view = tickets.read_own(player, id).await.unwrap();
    assert_eq!(view.messages.len(), 20);
    assert_eq!(view.summary.updated_at, at(3_600));
}

/// Two opens at once of an account with two tickets: one of them is the third, the other is refused.
#[tokio::test]
async fn two_opens_at_once_cannot_both_pass_the_limit() {
    let db = TestDb::pooled().await;
    let player = account(db.pool(), "TicketRace").await;
    let tickets = PgSupportTickets::new(db.pool().clone());
    for n in 0..2 {
        tickets
            .open(player, None, TicketCategory::Bug, &body("bug"), at(n))
            .await
            .unwrap();
    }
    let (a, b) = (tickets.clone(), tickets.clone());
    let (first, second) = tokio::join!(
        tokio::spawn(async move {
            a.open(player, None, TicketCategory::Bug, &body("a"), at(5))
                .await
        }),
        tokio::spawn(async move {
            b.open(player, None, TicketCategory::Bug, &body("b"), at(5))
                .await
        }),
    );
    let outcomes = [first.unwrap(), second.unwrap()];
    assert_eq!(outcomes.iter().filter(|o| o.is_ok()).count(), 1);
    assert!(
        outcomes
            .iter()
            .any(|o| matches!(o, Err(TicketError::TooManyOpen)))
    );
    assert_eq!(tickets.own(player).await.unwrap().len(), 3);
}

async fn run(pool: &PgPool, sql: String) -> Result<(), sqlx::Error> {
    sqlx::raw_sql(AssertSqlSafe(sql))
        .execute(pool)
        .await
        .map(|_| ())
}

/// `statement` (given the account) is refused by `constraint`; it is the test's last statement.
async fn refused(name: &str, statement: impl Fn(i64) -> String, sqlstate: &str, constraint: &str) {
    let db = TestDb::tx().await;
    let player = account(db.pool(), name).await;
    run(
        db.pool(),
        format!(
            "INSERT INTO game.support_ticket (account_id, category, status, created_at, updated_at) \
             VALUES ({}, 1, 1, now(), now())",
            player.0
        ),
    )
    .await
    .unwrap();
    match run(db.pool(), statement(player.0)).await {
        Err(sqlx::Error::Database(e)) => assert_eq!(
            (e.code().as_deref(), e.constraint()),
            (Some(sqlstate), Some(constraint)),
            "{e}"
        ),
        other => panic!("{constraint}: {other:?}"),
    }
}

fn message(account: i64, body: &str) -> String {
    format!(
        "INSERT INTO game.support_ticket_message (support_ticket_id, written_at, author_account_id, \
         from_gm, body) SELECT support_ticket_id, now(), {account}, false, {body} \
         FROM game.support_ticket WHERE account_id = {account}"
    )
}

fn ticket(account: i64, columns: &str, values: &str) -> String {
    format!(
        "INSERT INTO game.support_ticket (account_id, created_at, updated_at, {columns}) \
         VALUES ({account}, now(), now(), {values})"
    )
}

#[tokio::test]
async fn a_message_holds_one_to_two_thousand_characters() {
    refused(
        "TicketRefused1",
        |a| message(a, "''"),
        CHECK_VIOLATION,
        "support_ticket_message_body_check",
    )
    .await;
    refused(
        "TicketRefused2",
        |a| message(a, "repeat('x', 2001)"),
        CHECK_VIOLATION,
        "support_ticket_message_body_check",
    )
    .await;
}

#[tokio::test]
async fn a_ticket_is_closed_exactly_with_its_time_and_closer() {
    refused(
        "TicketRefused3",
        |a| ticket(a, "category, status", "1, 3"),
        CHECK_VIOLATION,
        "support_ticket_closed_check",
    )
    .await;
    refused(
        "TicketRefused4",
        |a| ticket(a, "category, status, closed_at", "1, 1, now()"),
        CHECK_VIOLATION,
        "support_ticket_closed_check",
    )
    .await;
    refused(
        "TicketRefused5",
        |a| ticket(a, "category, status", "6, 1"),
        CHECK_VIOLATION,
        "support_ticket_category_check",
    )
    .await;
    refused(
        "TicketRefused6",
        |a| ticket(a, "category, status", "1, 4"),
        CHECK_VIOLATION,
        "support_ticket_status_check",
    )
    .await;
    refused(
        "TicketRefused7",
        |a| ticket(a, "category, status, character_id", "1, 1, 987654321"),
        FOREIGN_KEY_VIOLATION,
        "support_ticket_character_id_fkey",
    )
    .await;
}

#[test]
fn the_guessed_limits_are_the_documented_ones() {
    // docs/phase-8/guessed-values.md, "Support tickets".
    assert_eq!((OPEN_TICKETS_PER_ACCOUNT, MESSAGES_PER_HOUR), (3, 10));
}
