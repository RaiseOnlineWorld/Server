//! The punishments in Postgres (plan Phase 6 Task 19, `game.character_punishment`): who reads which
//! row, the end of one, and the reported player that is gone. `RO_TEST_DB_URL` is mandatory (db
//! category, never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

mod social_support;

use ro_db::moderation::{
    PgModeration, PunishmentChange, PunishmentOrder, PunishmentOwner, PunishmentRefusal,
    PunishmentRow,
};
use ro_util::AccountId;
use social_support::*;

const BAN: i16 = 1;
const MUTE: i16 = 2;

/// A database whose account of `foreigner` belongs to a full GM.
async fn with_gm() -> (Pg, AccountId) {
    let world = pg().await;
    let gm = world.cast.foreigner.account;
    rank(&world, gm, 0).await;
    (world, gm)
}

async fn rank(world: &Pg, account: AccountId, authority: i32) {
    sqlx::query("UPDATE game.account SET authority = $2 WHERE account_id = $1")
        .bind(account.0)
        .bind(authority)
        .execute(world.db.pool())
        .await
        .unwrap();
}

async fn stored(world: &Pg) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM game.character_punishment")
        .fetch_one(world.db.pool())
        .await
        .unwrap()
}

fn give(owner: PunishmentOwner, kind: i16, from: i64, until: Option<i64>) -> PunishmentOrder {
    PunishmentOrder::Give {
        owner,
        kind,
        starts_at: at(from),
        ends_at: until.map(at),
    }
}

#[tokio::test]
async fn an_account_ban_is_read_for_every_character() {
    let (world, gm) = with_gm().await;
    let repo = PgModeration::new(world.db.pool().clone());
    let (a, b) = (world.cast.a.id, world.cast.b.id);
    let account = world.cast.a.account;
    let order = async |order, second| {
        let change = PunishmentChange {
            gm,
            order,
            at: at(second),
        };
        repo.change(&change).await.unwrap()
    };
    let ban = order(give(PunishmentOwner::Account(account), BAN, 10, None), 10).await;
    let ban = ban.unwrap();
    assert_eq!((ban.account, ban.character), (account, None));
    let mute = order(give(PunishmentOwner::Character(a), MUTE, 10, Some(20)), 10).await;
    let mute = mute.unwrap();
    assert_eq!((mute.account, mute.character), (account, Some(a)));
    let later = order(give(PunishmentOwner::Character(b), MUTE, 50, Some(60)), 10).await;
    let later = later.unwrap();
    let ids = |rows: Vec<PunishmentRow>| rows.into_iter().map(|r| r.id).collect::<Vec<_>>();
    // The login asks for the account alone, an entry for its character too.
    assert_eq!(
        ids(repo.punishments(account, None).await.unwrap()),
        [ban.id]
    );
    let of_a = repo.punishments(account, Some(a)).await.unwrap();
    assert_eq!(
        (of_a[1].kind, of_a[1].starts_at, of_a[1].ends_at),
        (MUTE, at(10), Some(at(20)))
    );
    assert_eq!(of_a[1].owner, PunishmentOwner::Character(a));
    assert_eq!(ids(of_a), [ban.id, mute.id]);
    // One that starts later is read already.
    let account_of_b = world.cast.b.account;
    let of_b = ids(repo.punishments(account_of_b, Some(b)).await.unwrap());
    assert_eq!(of_b.last(), Some(&later.id));
    // Lifted once; before its start it ends at its start.
    let lift = |id| PunishmentOrder::Lift { id };
    let not_open = Err(PunishmentRefusal::NotOpen);
    assert_eq!(order(lift(ban.id), 21).await, Ok(ban));
    assert_eq!(order(lift(ban.id), 22).await, not_open);
    assert_eq!(order(lift(mute.id), 22).await, not_open, "ended by itself");
    assert_eq!(order(lift(later.id), 22).await, Ok(later));
    assert_eq!(order(lift(later.id), 23).await, not_open);
    assert_eq!(order(lift(i64::MAX), 22).await, not_open);
    let of_b = repo.punishments(account_of_b, Some(b)).await.unwrap();
    assert_eq!(of_b.last().unwrap().ends_at, Some(at(50)));
}

/// K240 (5): the row of the caller's account decides, at every call.
#[tokio::test]
async fn only_a_full_gm_punishes_and_never_a_gm() {
    let (world, gm) = with_gm().await;
    let repo = PgModeration::new(world.db.pool().clone());
    let (account, a) = (world.cast.a.account, world.cast.a.id);
    let change = async |gm, order| {
        let change = PunishmentChange {
            gm,
            order,
            at: at(10),
        };
        repo.change(&change).await.unwrap()
    };
    let mute = give(PunishmentOwner::Character(a), MUTE, 10, None);
    let given = change(gm, mute).await.unwrap();
    let lift = PunishmentOrder::Lift { id: given.id };
    // A player, a limited GM and nobody at all: neither gives nor lifts one.
    for authority in [1, 250] {
        rank(&world, gm, authority).await;
        for order in [mute, lift] {
            let refused = change(gm, order).await;
            assert_eq!(refused, Err(PunishmentRefusal::NotAGm), "{authority}");
        }
    }
    let nobody = AccountId(i64::MAX);
    assert_eq!(change(nobody, mute).await, Err(PunishmentRefusal::NotAGm));
    rank(&world, gm, 0).await;
    // A GM is no target.
    for authority in [0, 250] {
        rank(&world, account, authority).await;
        let refused = change(gm, mute).await;
        assert_eq!(refused, Err(PunishmentRefusal::TargetIsAGm), "{authority}");
    }
    rank(&world, account, 1).await;
    for (order, refusal) in [
        (
            give(PunishmentOwner::Character(a), MUTE, 10, Some(9)),
            PunishmentRefusal::Times,
        ),
        (
            give(PunishmentOwner::Account(nobody), BAN, 10, None),
            PunishmentRefusal::NoTarget,
        ),
    ] {
        assert_eq!(change(gm, order).await, Err(refusal));
    }
    assert_eq!(stored(&world).await, 1, "only the first one");
}

#[tokio::test]
async fn a_reported_player_is_found_by_name_when_it_is_gone() {
    let world = pg().await;
    let repo = PgModeration::new(world.db.pool().clone());
    let (a, b) = (world.cast.a.id, world.cast.b.id);
    assert_eq!(repo.find_character("SocialA").await.unwrap(), Some(a));
    assert_eq!(repo.find_character("socialA").await.unwrap(), Some(a));
    assert_eq!(repo.find_character("Nobody").await.unwrap(), None);
    let deleted = |id: i64| {
        sqlx::query("UPDATE game.character SET deleted_at = now() WHERE character_id = $1").bind(id)
    };
    deleted(a.0).execute(world.db.pool()).await.unwrap();
    assert_eq!(repo.find_character("SocialA").await.unwrap(), Some(a));
    // The name is free again: the living character of that name is the reported one.
    sqlx::query("UPDATE game.character SET name = 'SocialA' WHERE character_id = $1")
        .bind(b.0)
        .execute(world.db.pool())
        .await
        .unwrap();
    assert_eq!(repo.find_character("SocialA").await.unwrap(), Some(b));
}
