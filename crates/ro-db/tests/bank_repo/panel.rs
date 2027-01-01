//! The account web panel on Postgres (Phase 8 Task 12): the reads show one account only, each change is
//! conditional on what was judged and writes its event with it, and the reset of the protection password
//! follows its waits.

use jiff::{SignedDuration, Timestamp};
use ro_db::seal_reset::{AFTER_PASSWORD_CHANGE, OPEN_FOR, WAIT};
use ro_db::{
    AccountEventKind, AccountEventSource, AccountRepo, CashPurchase, GiftRecipient, KickRow,
    NewAccountEvent, NewKick, PANEL_ORDERS_PER_PAGE, PanelError, PasswordHash, PgAccountEvents,
    PgAccountPanel, PgAccountRepo, PgCashShop, PgPool, SealReset, TwoFactor,
};
use ro_util::AccountId;

use super::cash_shop::{PRICE, PRODUCT, at, buy, line, purchase, set_cash};
use super::pg;

/// Three well-formed Argon2id strings that hash nothing (fixtures, not credentials).
fn hashes() -> [PasswordHash; 3] {
    [
        "$argon2id$v=19$m=19456,t=2,p=1$cGFuZWxwYW5lbA$Zmlyc3RmaXJzdGZpcnN0",
        "$argon2id$v=19$m=19456,t=2,p=1$cGFuZWxwYW5lbA$c2Vjb25kc2Vjb25kc2Vj",
        "$argon2id$v=19$m=19456,t=2,p=1$cGFuZWxwYW5lbA$dGhpcmR0aGlyZHRoaXJk",
    ]
    .map(|hash| PasswordHash::new(hash).unwrap())
}

fn after(wait: SignedDuration) -> Timestamp {
    at().checked_add(wait).unwrap()
}

async fn set_seal(pool: &PgPool, account: AccountId, hash: &PasswordHash) {
    sqlx::query("UPDATE game.account SET seal_password_hash = $2 WHERE account_id = $1")
        .bind(account.0)
        .bind(hash.as_str())
        .execute(pool)
        .await
        .unwrap();
}

async fn kinds(pool: &PgPool, account: AccountId) -> Vec<AccountEventKind> {
    let mut kinds: Vec<_> = PgAccountEvents::new(pool.clone())
        .for_owner(account, 100)
        .await
        .unwrap()
        .iter()
        .map(|event| event.kind)
        .collect();
    kinds.reverse();
    kinds
}

/// Phase 8 Task 19: a kick by a rule comes back as it was written, and its owner is not shown it.
#[tokio::test]
async fn a_kick_is_kept_with_its_reason() {
    let (db, _, _, c) = pg().await;
    let events = PgAccountEvents::new(db.pool().clone());
    let kick = NewKick {
        account: c.first.account,
        character: c.first.id,
        violation_kind: 1,
        count: 20,
        detail: "kick: speed_exceeded counted 20 times in 19 s; last: too far".to_owned(),
        at: at(),
    };
    events.record_kick(&kick).await.unwrap();
    let stored = KickRow {
        account: kick.account,
        violation_kind: 1,
        at: at(),
    };
    assert_eq!(events.kicks_since(at()).await.unwrap(), [stored]);
    assert_eq!(kinds(db.pool(), kick.account).await, []);
    let (character, count, detail): (i64, i32, String) =
        sqlx::query_as("SELECT character_id, count, detail FROM game.account_event")
            .fetch_one(db.pool())
            .await
            .unwrap();
    assert_eq!(
        (character, count, detail),
        (kick.character.0, 20, kick.detail)
    );
}

#[tokio::test]
async fn an_order_of_another_account_is_never_shown() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let (shop, panel) = (
        PgCashShop::new(pool.clone()),
        PgAccountPanel::new(pool.clone()),
    );
    let (first, other) = (c.first.account, c.stranger.account);
    set_cash(&pool, first, 10 * PRICE).await;
    set_cash(&pool, other, 10 * PRICE).await;
    let own = buy(&shop, &purchase(first, c.first.id, false)).await;
    let theirs = buy(&shop, &purchase(other, c.stranger.id, false)).await;
    let given = buy(
        &shop,
        &CashPurchase {
            recipient: Some(GiftRecipient {
                account: other,
                character: c.stranger.id,
                message: Some("hi".to_owned()),
            }),
            ..purchase(first, c.first.id, false)
        },
    )
    .await;
    let listed = async |account| {
        let (orders, _) = panel.orders(account, 0).await.unwrap();
        orders
            .into_iter()
            .map(|o| (o.order, o.gift.map(|g| (g.sent, g.character))))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        listed(first).await,
        [(given, Some((true, "BankHeroC".to_owned()))), (own, None)]
    );
    assert_eq!(
        listed(other).await,
        [
            (given, Some((false, "BankHeroA".to_owned()))),
            (theirs, None)
        ]
    );
    // Only the recipient has it to take or to refuse.
    let waiting = async |account| panel.waiting_gifts(account).await.unwrap().0.len();
    assert_eq!((waiting(first).await, waiting(other).await), (0, 1));
}

#[tokio::test]
async fn orders_come_fifty_a_page() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let account = c.first.account;
    set_cash(&pool, account, 100 * PRICE).await;
    let many = CashPurchase {
        lines: vec![line(PRODUCT, PRICE, 51, false)],
        ..purchase(account, c.first.id, false)
    };
    PgCashShop::new(pool.clone())
        .buy_with_cash(&many)
        .await
        .unwrap();
    let panel = PgAccountPanel::new(pool);
    let (first, is_more) = panel.orders(account, 0).await.unwrap();
    assert_eq!(i64::try_from(first.len()).unwrap(), PANEL_ORDERS_PER_PAGE);
    assert!(is_more);
    let (second, is_more) = panel.orders(account, 1).await.unwrap();
    assert_eq!((second.len(), is_more), (1, false));
    assert!(second[0].order < first[49].order, "the oldest one");
    assert!(panel.orders(account, u16::MAX).await.unwrap().0.is_empty());
}

#[tokio::test]
async fn the_account_is_shown_with_its_living_characters() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let panel = PgAccountPanel::new(pool.clone());
    let account = c.first.account;
    set_cash(&pool, account, 77).await;
    let names = async || {
        let shown = panel.account(account).await.unwrap().unwrap();
        assert_eq!((shown.cash, shown.is_active), (77, true));
        let names: Vec<String> = shown.characters.into_iter().map(|c| c.name).collect();
        (names, shown.has_seal_password)
    };
    assert_eq!(
        names().await,
        (vec!["BankHeroA".to_owned(), "BankHeroB".to_owned()], false)
    );
    sqlx::query("UPDATE game.character SET deleted_at = now() WHERE character_id = $1")
        .bind(c.first.id.0)
        .execute(&pool)
        .await
        .unwrap();
    set_seal(&pool, account, &hashes()[0]).await;
    assert_eq!(names().await, (vec!["BankHeroB".to_owned()], true));
    assert_eq!(
        panel.account(AccountId(i64::from(i32::MAX))).await.unwrap(),
        None
    );
}

/// The password is replaced only while it is still the judged one, and never on a closed account.
#[tokio::test]
async fn a_password_changes_only_from_the_judged_one() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let (panel, accounts) = (
        PgAccountPanel::new(pool.clone()),
        PgAccountRepo::new(pool.clone()),
    );
    let account = c.first.account;
    let [new, other, _] = hashes();
    let stored = async || {
        accounts
            .find_by_login("BankOwner")
            .await
            .unwrap()
            .unwrap()
            .password_hash
    };
    let before = stored().await;
    panel
        .change_password(account, &before, &new, at())
        .await
        .unwrap();
    assert_eq!(stored().await, new);
    // A second change that judged the same old password comes too late.
    let late = panel.change_password(account, &before, &other, at()).await;
    assert!(matches!(late, Err(PanelError::Stale)), "{late:?}");
    sqlx::query("UPDATE game.account SET status = 'closed' WHERE account_id = $1")
        .bind(account.0)
        .execute(&pool)
        .await
        .unwrap();
    let closed = panel.change_password(account, &new, &other, at()).await;
    assert!(matches!(closed, Err(PanelError::Stale)), "{closed:?}");
    assert_eq!(stored().await, new);
    assert_eq!(
        kinds(&pool, account).await,
        [AccountEventKind::PasswordChanged]
    );
}

/// K423 (2): a password change also deletes a pending 2FA secret (set, not yet enabled), so a setup that
/// somebody started with the old password cannot be finished; a secret that is on stays on, and another
/// account's pending secret stays.
#[tokio::test]
async fn a_password_change_deletes_the_pending_2fa_secret_only() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let (panel, accounts) = (
        PgAccountPanel::new(pool.clone()),
        PgAccountRepo::new(pool.clone()),
    );
    let (account, stranger) = (c.first.account, c.stranger.account);
    let [new, other, _] = hashes();
    let (pending, enabled, foreign) = (vec![1_u8; 69], vec![2_u8; 69], vec![3_u8; 69]);
    let before = accounts
        .find_by_login("BankOwner")
        .await
        .unwrap()
        .unwrap()
        .password_hash;
    panel
        .start_two_factor(account, &pending, at())
        .await
        .unwrap();
    panel
        .start_two_factor(stranger, &foreign, at())
        .await
        .unwrap();
    // Vacuum guard: the setup stands before the change.
    assert_eq!(
        panel.two_factor(account).await.unwrap(),
        TwoFactor::Pending(pending.clone())
    );
    panel
        .change_password(account, &before, &new, at())
        .await
        .unwrap();
    assert_eq!(panel.two_factor(account).await.unwrap(), TwoFactor::Off);
    let late = panel.enable_two_factor(account, &pending, at()).await;
    assert!(
        matches!(late, Err(PanelError::TwoFactorChanged)),
        "{late:?}"
    );
    assert_eq!(
        panel.two_factor(stranger).await.unwrap(),
        TwoFactor::Pending(foreign),
        "another account"
    );

    // A secret that is on is no pending one: the change keeps it.
    panel
        .start_two_factor(account, &enabled, at())
        .await
        .unwrap();
    panel
        .enable_two_factor(account, &enabled, at())
        .await
        .unwrap();
    panel
        .change_password(account, &new, &other, at())
        .await
        .unwrap();
    assert_eq!(
        panel.two_factor(account).await.unwrap(),
        TwoFactor::Enabled(enabled)
    );
}

/// K308 (8): an account of the registration page keeps its e-mail address; a name taken in any case is told.
#[tokio::test]
async fn a_registration_keeps_the_e_mail_address() {
    let db = ro_db::test_support::TestDb::pooled().await;
    let pool = db.pool().clone();
    let (panel, accounts) = (
        PgAccountPanel::new(pool.clone()),
        PgAccountRepo::new(pool.clone()),
    );
    let [hash, _, _] = hashes();
    let id = panel
        .register("Kaan", &hash, "kaan@example.org")
        .await
        .unwrap();
    let stored = accounts.find_by_login("kaan").await.unwrap().unwrap();
    assert_eq!(stored.id, id);
    assert_eq!(stored.login_name, "Kaan");
    assert_eq!(stored.password_hash, hash);
    assert_eq!(stored.email.as_deref(), Some("kaan@example.org"));
    assert_eq!(stored.status, "active");
    let taken = panel.register("KAAN", &hash, "other@example.org").await;
    assert!(
        matches!(taken, Err(ro_db::account_email::RegisterError::NameTaken)),
        "{taken:?}"
    );
    let bad = panel.register("no", &hash, "kaan@example.org").await;
    assert!(
        matches!(bad, Err(ro_db::account_email::RegisterError::InvalidLogin)),
        "{bad:?}"
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM game.account")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1, "nothing else was made");
}

#[tokio::test]
async fn the_protection_password_changes_only_from_the_judged_one() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let panel = PgAccountPanel::new(pool.clone());
    let account = c.first.account;
    let [old, new, other] = hashes();
    let none = panel.change_seal_password(account, &old, &new, at()).await;
    assert!(
        matches!(none, Err(PanelError::Stale)),
        "no password: {none:?}"
    );
    set_seal(&pool, account, &old).await;
    panel
        .change_seal_password(account, &old, &new, at())
        .await
        .unwrap();
    // K374 (3): a change that judged the replaced password lost a race; the account is as it was.
    let late = panel
        .change_seal_password(account, &old, &other, at())
        .await;
    assert!(
        matches!(late, Err(PanelError::SealChangedMeanwhile)),
        "{late:?}"
    );
    assert_eq!(
        panel.seal_password(account).await.unwrap(),
        Some(new.clone())
    );
    assert_eq!(panel.seal_password(c.stranger.account).await.unwrap(), None);
    // A closed account is no race: it stays `Stale`, which ends the panel's session.
    sqlx::query("UPDATE game.account SET status = 'closed' WHERE account_id = $1")
        .bind(account.0)
        .execute(&pool)
        .await
        .unwrap();
    let closed = panel
        .change_seal_password(account, &new, &other, at())
        .await;
    assert!(matches!(closed, Err(PanelError::Stale)), "{closed:?}");
}

/// K233 (3): 72 hours, then seven days to set the new one.
#[tokio::test]
async fn a_forgotten_protection_password_is_reset_after_72_hours() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let panel = PgAccountPanel::new(pool.clone());
    let account = c.first.account;
    let [old, new, other] = hashes();
    let without = panel.request_seal_reset(account, at()).await;
    assert!(
        matches!(without, Err(PanelError::NoSealPassword)),
        "{without:?}"
    );
    set_seal(&pool, account, &old).await;
    panel.request_seal_reset(account, at()).await.unwrap();
    let twice = panel
        .request_seal_reset(account, after(SignedDuration::from_hours(1)))
        .await;
    assert!(
        matches!(twice, Err(PanelError::Reset(SealReset::Waits(_)))),
        "a second request moves nothing: {twice:?}"
    );
    let opens = after(WAIT);
    let early = opens - SignedDuration::from_secs(1);
    let too_early = panel.finish_seal_reset(account, &new, early).await;
    assert!(
        matches!(too_early, Err(PanelError::Reset(SealReset::Waits(at))) if at == opens),
        "{too_early:?}"
    );
    // The player's character finds it as well.
    let of_character = async |id| panel.seal_reset_of_character(id, early).await.unwrap();
    assert_eq!(of_character(c.second.id).await, SealReset::Waits(opens));
    assert_eq!(of_character(c.stranger.id).await, SealReset::None);

    panel.finish_seal_reset(account, &new, opens).await.unwrap();
    assert_eq!(panel.seal_password(account).await.unwrap(), Some(new));
    let again = panel.finish_seal_reset(account, &other, opens).await;
    assert!(
        matches!(again, Err(PanelError::Reset(SealReset::None))),
        "{again:?}"
    );
    assert_eq!(
        kinds(&pool, account).await,
        [
            AccountEventKind::SealResetRequested,
            AccountEventKind::SealResetDone
        ]
    );
}

#[tokio::test]
async fn a_reset_ends_by_the_owners_click_by_either_password_and_by_time() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let panel = PgAccountPanel::new(pool.clone());
    let account = c.first.account;
    let [seal, new_seal, new_password] = hashes();
    set_seal(&pool, account, &seal).await;

    let nothing = panel.stop_seal_reset(account, at()).await;
    assert!(
        matches!(nothing, Err(PanelError::Reset(SealReset::None))),
        "{nothing:?}"
    );
    panel.request_seal_reset(account, at()).await.unwrap();
    panel.stop_seal_reset(account, at()).await.unwrap();
    let state = async |now| panel.seal_reset(account, now).await.unwrap();
    assert_eq!(state(after(WAIT)).await, SealReset::None, "stopped");

    panel.request_seal_reset(account, at()).await.unwrap();
    panel
        .change_seal_password(account, &seal, &new_seal, at())
        .await
        .unwrap();
    assert_eq!(state(after(WAIT)).await, SealReset::None, "remembered");

    panel.request_seal_reset(account, at()).await.unwrap();
    assert!(state(after(WAIT)).await.is_running(), "vacuum guard");
    let lapsed = after(WAIT).checked_add(OPEN_FOR).unwrap();
    assert_eq!(state(lapsed).await, SealReset::None, "nobody finished it");

    let password = PgAccountRepo::new(pool.clone())
        .find_by_login("BankOwner")
        .await
        .unwrap()
        .unwrap()
        .password_hash;
    panel
        .change_password(account, &password, &new_password, at())
        .await
        .unwrap();
    // Whoever took the account over by a new password cannot even ask for a week.
    let until = after(AFTER_PASSWORD_CHANGE);
    assert_eq!(state(after(WAIT)).await, SealReset::Barred(until));
    let barred = panel.request_seal_reset(account, at()).await;
    assert!(
        matches!(barred, Err(PanelError::Reset(SealReset::Barred(_)))),
        "{barred:?}"
    );
    panel.request_seal_reset(account, until).await.unwrap();
}

/// Two requests, or a stop and an end, at once: the account's row lets one of them through.
#[tokio::test]
async fn a_stop_and_an_end_at_once_have_one_winner() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let account = c.first.account;
    let [old, new, _] = hashes();
    let rounds = 8;
    for _ in 0..rounds {
        set_seal(&pool, account, &old).await;
        let (a, b) = (
            PgAccountPanel::new(pool.clone()),
            PgAccountPanel::new(pool.clone()),
        );
        let (x, y) = tokio::join!(
            a.request_seal_reset(account, at()),
            b.request_seal_reset(account, at())
        );
        assert_eq!(
            usize::from(x.is_ok()) + usize::from(y.is_ok()),
            1,
            "{x:?} {y:?}"
        );
        let opens = after(WAIT);
        let (stopped, ended) = tokio::join!(
            a.stop_seal_reset(account, opens),
            b.finish_seal_reset(account, &new, opens)
        );
        let stored = a.seal_password(account).await.unwrap().unwrap();
        match (stopped, ended) {
            (Ok(()), Err(PanelError::Reset(_))) => assert_eq!(stored, old),
            (Err(PanelError::Reset(_)), Ok(())) => assert_eq!(stored, new),
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(kinds(&pool, account).await.len(), 2 * rounds);
}

#[tokio::test]
async fn the_owner_reads_its_own_events_newest_first() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let events = PgAccountEvents::new(pool.clone());
    let note = async |account, kind, hours| {
        let event = NewAccountEvent {
            account,
            kind,
            source: AccountEventSource::Game,
            at: after(SignedDuration::from_hours(hours)),
        };
        events.record(&event).await.unwrap();
    };
    note(c.first.account, AccountEventKind::GameLogin, 0).await;
    note(c.first.account, AccountEventKind::PlayerReport, 1).await;
    note(c.first.account, AccountEventKind::PanelLogin, 2).await;
    note(c.stranger.account, AccountEventKind::GameLogin, 3).await;
    let read = events.for_owner(c.first.account, 10).await.unwrap();
    let read: Vec<_> = read.iter().map(|e| (e.kind, e.at)).collect();
    assert_eq!(
        read,
        [
            (
                AccountEventKind::PanelLogin,
                after(SignedDuration::from_hours(2))
            ),
            (AccountEventKind::GameLogin, at())
        ],
        "a report by another player is not shown"
    );
    assert_eq!(events.for_owner(c.first.account, 1).await.unwrap().len(), 1);
}

/// The checks of the two new tables and columns.
#[tokio::test]
async fn the_new_constraints_refuse_what_the_documents_exclude() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    set_cash(&pool, c.first.account, PRICE).await;
    let order = buy(
        &PgCashShop::new(pool.clone()),
        &purchase(c.first.account, c.first.id, false),
    )
    .await;
    let account = c.first.account.0;
    let event = |columns: &str, values: &str| {
        format!(
            "INSERT INTO game.account_event (occurred_at, account_id, {columns}) VALUES (now(), {account}, {values})"
        )
    };
    let item = |values: &str| {
        format!("INSERT INTO game.cash_shop_order_item VALUES ({order}, 90, {values})")
    };
    // K374 (2), game/0560: a line with its rules (bound hours, traded, sold, banked).
    let ruled = |line: i16, values: &str, rules: &str| {
        format!("INSERT INTO game.cash_shop_order_item VALUES ({order}, {line}, {values}, {rules})")
    };
    let cases = [
        (event("kind, source", "1, 1"), None),
        (
            event("kind, source", "0, 1"),
            Some("account_event_kind_check"),
        ),
        (
            event("kind, source", "1, 0"),
            Some("account_event_source_check"),
        ),
        (
            event("kind, source, count", "1, 1, 0"),
            Some("account_event_count_check"),
        ),
        (
            event("kind, source, detail", "1, 1, ''"),
            Some("account_event_detail_check"),
        ),
        (item("7, NULL, 1, NULL, NULL"), None),
        (
            item("7, NULL, 1, NULL, NULL"),
            Some("cash_shop_order_item_pkey"),
        ),
        (
            item("7, 4, 1, NULL, NULL"),
            Some("cash_shop_order_item_kind_check"),
        ),
        (
            item("7, NULL, NULL, NULL, NULL"),
            Some("cash_shop_order_item_kind_check"),
        ),
        (
            item("NULL, NULL, 1, NULL, NULL"),
            Some("cash_shop_order_item_kind_check"),
        ),
        (
            item("NULL, 4, NULL, NULL, NULL"),
            Some("cash_shop_order_item_kind_check"),
        ),
        (
            ruled(91, "7, NULL, 1, NULL, NULL", "168, false, true, true"),
            None,
        ),
        (
            ruled(92, "7, NULL, 1, NULL, NULL", "0, false, false, false"),
            None,
        ),
        (
            ruled(93, "NULL, 4, NULL, NULL, 24", "0, true, true, true"),
            None,
        ),
        (
            ruled(94, "7, NULL, 1, NULL, NULL", "-1, true, true, true"),
            Some("cash_shop_order_item_bound_hours_check"),
        ),
        (
            ruled(94, "7, NULL, 1, NULL, NULL", "168, false, false, true"),
            Some("cash_shop_order_item_limits_check"),
        ),
        (
            ruled(94, "7, NULL, 1, NULL, NULL", "0, true, false, true"),
            Some("cash_shop_order_item_limits_check"),
        ),
        (
            ruled(94, "7, NULL, 1, NULL, NULL", "0, true, true, false"),
            Some("cash_shop_order_item_limits_check"),
        ),
        (
            ruled(94, "NULL, 4, NULL, NULL, 24", "48, true, true, true"),
            Some("cash_shop_order_item_premium_rules_check"),
        ),
        (
            ruled(94, "NULL, 4, NULL, NULL, 24", "0, false, true, true"),
            Some("cash_shop_order_item_premium_rules_check"),
        ),
        // No gift: nobody can refuse it.
        (
            format!(
                "UPDATE game.cash_shop_order SET refused_at = now() WHERE cash_shop_order_id = {order}"
            ),
            Some("cash_shop_order_refused_check"),
        ),
    ];
    for (sql, expected) in cases {
        let written = sqlx::raw_sql(sqlx::AssertSqlSafe(sql.clone()))
            .execute(&pool)
            .await;
        let refused = written.err().and_then(|e| {
            e.as_database_error()
                .and_then(|e| e.constraint().map(str::to_owned))
        });
        assert_eq!(refused.as_deref(), expected, "{sql}");
    }
}
