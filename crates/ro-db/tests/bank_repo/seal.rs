//! The item protection in the item repository (Phase 4 Task 11c; K193 (2), K194): the flag of an item
//! and the account's password are written in one transaction, the password once. On Postgres and on the
//! memory repository, which must agree.

use super::*;

/// `ItemFlag` values: no flag, soulbound, and their protected forms.
const OPEN: i16 = 0;
const SOULBOUND: i16 = 12;
const PROTECTED: i16 = 100;
const PROTECTED_SOULBOUND: i16 = 112;

/// Two well-formed Argon2id strings that hash nothing (fixtures, not credentials).
fn hashes() -> [PasswordHash; 2] {
    [
        "$argon2id$v=19$m=19456,t=2,p=1$c2VhbHNlYWxzZWFs$Zmlyc3RmaXJzdGZpcnN0",
        "$argon2id$v=19$m=19456,t=2,p=1$c2VhbHNlYWxzZWFs$c2Vjb25kc2Vjb25kc2Vj",
    ]
    .map(|hash| PasswordHash::new(hash).unwrap())
}

fn flag(at: Place, serial: i64, from: i16, to: i16) -> ItemOpRecord {
    ItemOpRecord::SetFlag {
        at,
        serial,
        from,
        to,
    }
}

/// The items of `character` as (serial, flag), and the password of its account.
async fn sealed(
    repo: &impl CharacterRepo,
    character: CharacterId,
) -> (Vec<(i64, i16)>, Option<PasswordHash>) {
    let entry = repo.load_entry(character).await.unwrap().unwrap();
    (
        entry
            .items
            .iter()
            .map(|i| (i.serial, i.item_flag))
            .collect(),
        entry.seal_password,
    )
}

async fn steps(items: &impl ItemRepo, repo: &impl CharacterRepo, c: &Cast) {
    let (a, b, stranger) = (c.first.id, c.second.id, c.stranger.id);
    let [password, other] = hashes();
    let bound = NewItemRow {
        item_flag: SOULBOUND,
        ..item(22, SWORD, 1)
    };
    items
        .apply_txn(&txn(
            a,
            vec![
                ItemOpRecord::Create {
                    at: inventory(0),
                    item: item(21, SWORD, 1),
                },
                ItemOpRecord::Create {
                    at: inventory(1),
                    item: bound,
                },
            ],
        ))
        .await
        .unwrap();
    assert_eq!(
        sealed(repo, a).await,
        (vec![(21, OPEN), (22, SOULBOUND)], None)
    );

    // A protection that fails creates no password.
    for wrong in [
        flag(inventory(0), 21, SOULBOUND, PROTECTED),
        flag(inventory(5), 21, OPEN, PROTECTED),
        flag(inventory(0), 22, SOULBOUND, PROTECTED_SOULBOUND),
    ] {
        conflict(
            items
                .apply_txn(&ItemTxnRecord {
                    seal_password: Some(password.clone()),
                    awake: None,
                    ..txn(a, vec![wrong])
                })
                .await,
        );
    }
    assert_eq!(
        sealed(repo, a).await,
        (vec![(21, OPEN), (22, SOULBOUND)], None)
    );

    // The first protection: the flag and the password together.
    items
        .apply_txn(&ItemTxnRecord {
            seal_password: Some(password.clone()),
            awake: None,
            ..txn(a, vec![flag(inventory(0), 21, OPEN, PROTECTED)])
        })
        .await
        .unwrap();
    assert_eq!(
        sealed(repo, a).await,
        (
            vec![(21, PROTECTED), (22, SOULBOUND)],
            Some(password.clone())
        )
    );
    assert_eq!(
        sealed(repo, b).await.1,
        Some(password.clone()),
        "the password is the account's"
    );
    assert_eq!(sealed(repo, stranger).await.1, None);

    // It stays: a second creation is refused with everything beside it, from either character.
    for (character, ops) in [
        (
            a,
            vec![flag(inventory(1), 22, SOULBOUND, PROTECTED_SOULBOUND)],
        ),
        (b, Vec::new()),
    ] {
        conflict(
            items
                .apply_txn(&ItemTxnRecord {
                    seal_password: Some(other.clone()),
                    awake: None,
                    ..txn(character, ops)
                })
                .await,
        );
    }
    assert_eq!(
        sealed(repo, a).await,
        (
            vec![(21, PROTECTED), (22, SOULBOUND)],
            Some(password.clone())
        )
    );

    // The second item and the unlocking write the flag alone; the bank is reached as well.
    items
        .apply_txn(&txn(
            a,
            vec![
                flag(inventory(1), 22, SOULBOUND, PROTECTED_SOULBOUND),
                flag(inventory(0), 21, PROTECTED, OPEN),
                moved(21, inventory(0), bank(0)),
                flag(bank(0), 21, OPEN, PROTECTED),
            ],
        ))
        .await
        .unwrap();
    assert_eq!(
        sealed(repo, a).await,
        (
            vec![(22, PROTECTED_SOULBOUND), (21, PROTECTED)],
            Some(password)
        )
    );
}

/// The flag and the end of the binding of every item of `character`.
async fn bindings(repo: &impl CharacterRepo, character: CharacterId) -> Vec<(i64, i16, i32)> {
    let entry = repo.load_entry(character).await.unwrap().unwrap();
    entry
        .items
        .iter()
        .map(|i| (i.serial, i.item_flag, i.remaining_rental_time))
        .collect()
}

/// K249: a binding that ended is freed in memory only, so a protection comes from the open flag while the
/// row still says bound with its end. It is written, and the row loses the end. A row bound for good is
/// another item than memory holds.
async fn ended_binding(items: &impl ItemRepo, repo: &impl CharacterRepo, c: &Cast) {
    const BOUND: i16 = 5;
    const PROTECTED_BOUND: i16 = 105;
    const END: i32 = 1_700_000_000;
    let a = c.first.id;
    let row = |serial, item_flag, remaining_rental_time| NewItemRow {
        item_flag,
        remaining_rental_time,
        ..item(serial, SWORD, 1)
    };
    let create = |slot, item| ItemOpRecord::Create {
        at: inventory(slot),
        item,
    };
    let start = vec![
        create(0, row(21, BOUND, END)),
        create(1, row(22, BOUND, 0)),
        create(2, row(23, PROTECTED_BOUND, END)),
        create(3, row(24, BOUND, END)),
        // K252 (1): closed for trade and stall (10) until its end, then for a trade only (6).
        create(4, row(25, 10, END)),
        create(5, row(26, 110, END)),
        create(6, row(27, 10, 0)),
    ];
    items.apply_txn(&txn(a, start)).await.unwrap();
    conflict(
        items
            .apply_txn(&txn(a, vec![flag(inventory(1), 22, OPEN, PROTECTED)]))
            .await,
    );
    conflict(
        items
            .apply_txn(&txn(a, vec![flag(inventory(6), 27, 6, 106)]))
            .await,
    );
    let ops = vec![
        flag(inventory(0), 21, OPEN, PROTECTED),
        flag(inventory(2), 23, PROTECTED, OPEN),
        // Protected while it is bound: the end stays.
        flag(inventory(3), 24, BOUND, PROTECTED_BOUND),
        flag(inventory(4), 25, 6, 106),
        flag(inventory(5), 26, 106, 6),
    ];
    items.apply_txn(&txn(a, ops)).await.unwrap();
    assert_eq!(
        bindings(repo, a).await,
        [
            (21, PROTECTED, 0),
            (22, BOUND, 0),
            (23, OPEN, 0),
            (24, PROTECTED_BOUND, END),
            (25, 106, 0),
            (26, 6, 0),
            (27, 10, 0)
        ]
    );
}

#[tokio::test]
async fn an_ended_binding_is_protected_from_its_open_flag() {
    let (_db, items, characters, cast) = pg().await;
    ended_binding(&items, &characters, &cast).await;
    let (repo, cast) = memory().await;
    ended_binding(&repo, &repo, &cast).await;
}

#[tokio::test]
async fn the_password_is_created_once_with_the_first_protected_item() {
    let (db, items, characters, cast) = pg().await;
    steps(&items, &characters, &cast).await;

    // The column refuses a readable password whoever writes it.
    let readable = sqlx::query("UPDATE game.account SET seal_password_hash = '1234'")
        .execute(db.pool())
        .await
        .unwrap_err();
    assert_eq!(
        readable.as_database_error().and_then(|e| e.constraint()),
        Some("account_seal_password_hash_check")
    );
}

#[tokio::test]
async fn the_memory_repository_creates_the_password_the_same_way() {
    let (repo, cast) = memory().await;
    steps(&repo, &repo, &cast).await;
}
