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
use ro_db::{AccountRepo, PasswordHash, PgAccountHardware, PgAccountRepo};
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
        machine: false,
    }
}

/// P9-140: a stored punishment is read with its `AffectIP` and `AffectHardware`, which `Client_UpdatePunishment` sends.
#[tokio::test]
async fn a_punishment_is_read_with_what_it_affects() {
    let (world, gm) = with_gm().await;
    let repo = PgModeration::new(world.db.pool().clone());
    let account = world.cast.a.account;
    let ban = PunishmentOrder::Give {
        owner: PunishmentOwner::Account(account),
        kind: BAN,
        starts_at: at(10),
        ends_at: None,
        machine: true,
    };
    let change = PunishmentChange {
        gm,
        order: ban,
        at: at(10),
    };
    let ban = repo.change(&change).await.unwrap().unwrap();
    let rows = repo.punishments(account, None).await.unwrap();
    assert_eq!(rows.len(), 1, "vacuum guard: the ban is read");
    assert_eq!(rows[0].id, ban.id);
    assert_eq!((rows[0].affect_ip, rows[0].affect_hardware), (false, true));
    sqlx::query("UPDATE game.character_punishment SET is_ip_address_affected = true WHERE character_punishment_id = $1")
        .bind(ban.id)
        .execute(world.db.pool())
        .await
        .unwrap();
    let rows = repo.punishments(account, None).await.unwrap();
    assert!(rows[0].affect_ip);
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

/// `machine`'s hash, noted for `account` (as `PgAccountHardware::note` writes it, at a fixed time).
async fn played_on(world: &Pg, account: AccountId, machine: u8) {
    sqlx::query(
        "INSERT INTO game.account_hardware
             (account_id, hardware_hash, first_seen_at, last_seen_at, sightings)
         VALUES ($1, decode(repeat(lpad(to_hex($2), 2, '0'), 32), 'hex'), now(), now(), 1)",
    )
    .bind(account.0)
    .bind(i32::from(machine))
    .execute(world.db.pool())
    .await
    .unwrap();
}

/// The ids of the rows that hold for `account` at a login (`fetch`), with their owner and times.
async fn at_login(
    repo: &PgModeration,
    account: AccountId,
) -> Vec<(i64, PunishmentOwner, i16, Option<jiff::Timestamp>)> {
    repo.punishments(account, None)
        .await
        .unwrap()
        .into_iter()
        .map(|r| (r.id, r.owner, r.kind, r.ends_at))
        .collect()
}

/// Q6, Phase 8 Task 20 (G-P8-61): a ban with `AffectHardware` refuses every other account that played on one of
/// the banned account's machines, as its own ban; another machine, a ban without the flag, a GM's account and a
/// machine of more than five accounts are not touched; once lifted it holds nowhere.
#[tokio::test]
async fn a_machine_ban_refuses_another_account_on_that_machine_until_it_is_lifted() {
    let (world, gm) = with_gm().await;
    let repo = PgModeration::new(world.db.pool().clone());
    let machines = PgAccountHardware::new(world.db.pool().clone());
    let (banned, other, elsewhere) = (
        world.cast.a.account,
        world.cast.b.account,
        world.cast.c.account,
    );
    played_on(&world, banned, 1).await;
    played_on(&world, other, 1).await;
    played_on(&world, elsewhere, 2).await;
    let order = async |order, second| {
        let change = PunishmentChange {
            gm,
            order,
            at: at(second),
        };
        repo.change(&change).await.unwrap().unwrap()
    };
    // Vacuum guard: before the ban nobody is refused.
    assert_eq!(at_login(&repo, other).await, []);
    let mut machine_ban = give(PunishmentOwner::Account(banned), BAN, 10, None);
    if let PunishmentOrder::Give { machine, .. } = &mut machine_ban {
        *machine = true;
    }
    let ban = order(machine_ban, 10).await;
    // A plain ban of the account on the other machine travels nowhere.
    order(give(PunishmentOwner::Account(elsewhere), BAN, 10, None), 10).await;
    let theirs = (ban.id, PunishmentOwner::Account(other), BAN, None);
    assert_eq!(at_login(&repo, other).await, [theirs]);
    assert_eq!(
        at_login(&repo, banned).await,
        [(ban.id, PunishmentOwner::Account(banned), BAN, None)]
    );
    assert_eq!(at_login(&repo, elsewhere).await.len(), 1, "its own only");
    played_on(&world, other, 2).await;
    assert_eq!(at_login(&repo, other).await, [theirs], "not the plain ban");
    assert!(machines.is_banned_elsewhere(other, at(11)).await.unwrap());
    assert!(!machines.is_banned_elsewhere(other, at(9)).await.unwrap());
    assert!(
        !machines
            .is_banned_elsewhere(elsewhere, at(11))
            .await
            .unwrap()
    );

    // No GM is locked out by a machine it shares.
    rank(&world, other, 250).await;
    assert_eq!(at_login(&repo, other).await, []);
    rank(&world, other, 1).await;

    // A sixth account on the machine makes it doubtful: it bans nobody.
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let accounts = PgAccountRepo::new(world.db.pool().clone());
    for name in ["Crowd1", "Crowd2", "Crowd3"] {
        let crowd = accounts.create(name, &hash).await.unwrap().id;
        played_on(&world, crowd, 1).await;
    }
    assert_eq!(at_login(&repo, other).await, [theirs], "five accounts");
    let sixth = accounts.create("Crowd4", &hash).await.unwrap().id;
    played_on(&world, sixth, 1).await;
    assert_eq!(at_login(&repo, other).await, [], "six accounts");
    sqlx::query("DELETE FROM game.account_hardware WHERE account_id = $1")
        .bind(sixth.0)
        .execute(world.db.pool())
        .await
        .unwrap();

    // Lifted, it ends for both.
    order(PunishmentOrder::Lift { id: ban.id }, 20).await;
    let lifted = (ban.id, PunishmentOwner::Account(other), BAN, Some(at(20)));
    assert_eq!(at_login(&repo, other).await, [lifted]);
    assert!(!machines.is_banned_elsewhere(other, at(21)).await.unwrap());
}

/// Phase 8 plan Task 21: a ban has one store. Lifting an account's ban also sets an old mark of a banned
/// account (authority 255) back to a player's; lifting anything else leaves the authority alone.
#[tokio::test]
async fn a_ban_has_one_store_and_lifting_it_clears_both() {
    let (world, gm) = with_gm().await;
    let repo = PgModeration::new(world.db.pool().clone());
    let (account, a) = (world.cast.a.account, world.cast.a.id);
    let authority = async || {
        sqlx::query_scalar::<_, i32>("SELECT authority FROM game.account WHERE account_id = $1")
            .bind(account.0)
            .fetch_one(world.db.pool())
            .await
            .unwrap()
    };
    let order = async |order| {
        let change = PunishmentChange {
            gm,
            order,
            at: at(10),
        };
        repo.change(&change).await.unwrap().unwrap()
    };
    rank(&world, account, 255).await;
    let mute = order(give(PunishmentOwner::Account(account), MUTE, 10, None)).await;
    let character_ban = order(give(PunishmentOwner::Character(a), BAN, 10, None)).await;
    order(PunishmentOrder::Lift { id: mute.id }).await;
    order(PunishmentOrder::Lift {
        id: character_ban.id,
    })
    .await;
    assert_eq!(
        authority().await,
        255,
        "neither a mute nor a character's ban"
    );
    let ban = order(give(PunishmentOwner::Account(account), BAN, 10, None)).await;
    order(PunishmentOrder::Lift { id: ban.id }).await;
    assert_eq!(authority().await, 1);
}

/// G-P8-56: a typed command names a living character; its account comes with it. `Un…` lifts the open ones of
/// exactly that owner and kind.
#[tokio::test]
async fn a_typed_command_finds_the_player_and_its_open_punishments() {
    let (world, gm) = with_gm().await;
    let repo = PgModeration::new(world.db.pool().clone());
    let (account, a) = (world.cast.a.account, world.cast.a.id);
    let found = repo.find_player("socialA").await.unwrap();
    assert_eq!(found.map(|p| (p.account, p.character)), Some((account, a)));
    // K377 (2): the name as stored, whatever case was typed.
    let typed = repo.find_player("SOCIALA").await.unwrap().unwrap();
    assert_eq!((typed.character, typed.name.as_str()), (a, "SocialA"));
    assert_eq!(repo.find_player("Nobody").await.unwrap(), None);
    let order = async |order| {
        let change = PunishmentChange {
            gm,
            order,
            at: at(10),
        };
        repo.change(&change).await.unwrap().unwrap()
    };
    let character = PunishmentOwner::Character(a);
    let open = order(give(character, MUTE, 10, None)).await;
    let later = order(give(character, MUTE, 30, Some(40))).await;
    order(give(character, MUTE, 0, Some(5))).await;
    order(give(PunishmentOwner::Account(account), MUTE, 10, None)).await;
    order(give(character, BAN, 10, None)).await;
    assert_eq!(
        repo.open_of(character, MUTE, at(10)).await.unwrap(),
        [open.id, later.id]
    );
    sqlx::query("UPDATE game.character SET deleted_at = now() WHERE character_id = $1")
        .bind(a.0)
        .execute(world.db.pool())
        .await
        .unwrap();
    assert_eq!(repo.find_player("SocialA").await.unwrap(), None);
}
