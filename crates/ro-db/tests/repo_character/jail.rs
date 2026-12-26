//! `ro_db::jail` (K245 (2), Phase 8 Task 19): who may send whom, and how the time runs.

use super::*;
use jiff::Timestamp;
use ro_db::AccountAuthority;
use ro_db::jail::{JailChange, JailRefusal, PgJail, Sentence};
use ro_util::ZoneId;

const BEGIN: i64 = 1_797_000_000;

fn at(minute: i64) -> Timestamp {
    Timestamp::from_second(BEGIN + minute * 60).unwrap()
}

fn sentence(from: i64, to: i64) -> Option<Sentence> {
    Some(Sentence {
        starts_at: at(from),
        ends_at: at(to),
    })
}

struct Jail {
    db: TestDb,
    jail: PgJail,
    gm: AccountRow,
    ali: AccountRow,
    character: CharacterId,
}

async fn jail() -> Jail {
    let db = seeded_db().await;
    let (gm, ali) = (account(&db, "Boss").await, account(&db, "Ali").await);
    PgAccountRepo::new(db.pool().clone())
        .set_authority("Boss", 0)
        .await
        .unwrap();
    let character = PgCharacterRepo::new(db.pool().clone())
        .create(&new_character(ali.id, "Alihero", KARUS))
        .await
        .unwrap()
        .id;
    Jail {
        jail: PgJail::new(db.pool().clone()),
        db,
        gm,
        ali,
        character,
    }
}

impl Jail {
    async fn order(
        &self,
        gm: AccountId,
        minutes: Option<i64>,
        minute: i64,
    ) -> Result<(), JailRefusal> {
        let change = JailChange {
            gm,
            account: self.ali.id,
            character: self.character,
            minutes,
            at: at(minute),
        };
        self.jail.change(&change).await.unwrap()
    }

    async fn now(&self) -> Option<Sentence> {
        self.jail.sentence(self.character).await.unwrap()
    }

    async fn exec(&self, sql: &'static str) {
        sqlx::raw_sql(sql).execute(self.db.pool()).await.unwrap();
    }

    /// A teleport punishment without an end that is no sentence.
    async fn punish_with_teleports(&self) {
        self.exec(
            "INSERT INTO game.character_punishment (character_id, punishment_type, starts_at) \
             SELECT character_id, 9, now() FROM game.character",
        )
        .await;
    }

    /// Those that hold for ever.
    async fn teleport_punishments(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM game.character_punishment WHERE ends_at IS NULL")
            .fetch_one(self.db.pool())
            .await
            .unwrap()
    }

    async fn zone(&self) -> i32 {
        sqlx::query_scalar("SELECT zone_id FROM game.character")
            .fetch_one(self.db.pool())
            .await
            .unwrap()
    }

    /// The kinds of the player's history with the GM who did it.
    async fn history(&self) -> Vec<(i16, Option<i64>)> {
        sqlx::query_as(
            "SELECT kind, actor_account_id FROM game.account_event WHERE account_id = $1 \
             ORDER BY account_event_id",
        )
        .bind(self.ali.id.0)
        .fetch_all(self.db.pool())
        .await
        .unwrap()
    }
}

/// The rank is the database's at that moment, whatever the caller believes.
#[tokio::test]
async fn only_a_full_gm_sends_a_player_and_nobody_sends_a_gm() {
    let j = jail().await;
    let accounts = PgAccountRepo::new(j.db.pool().clone());
    assert_eq!(
        j.order(j.ali.id, Some(10), 0).await,
        Err(JailRefusal::NotAGm)
    );
    for rank in [1, 250, 255] {
        accounts.set_authority("Boss", rank).await.unwrap();
        assert_eq!(
            j.order(j.gm.id, Some(10), 0).await,
            Err(JailRefusal::NotAGm)
        );
        assert_eq!(j.order(j.gm.id, None, 0).await, Err(JailRefusal::NotAGm));
    }
    accounts.set_authority("Boss", 0).await.unwrap();
    for rank in [0, 250] {
        accounts.set_authority("Ali", rank).await.unwrap();
        assert_eq!(
            j.order(j.gm.id, Some(10), 0).await,
            Err(JailRefusal::TargetIsAGm)
        );
    }
    assert_eq!((j.now().await, j.history().await), (None, vec![]));

    accounts.set_authority("Ali", 1).await.unwrap();
    assert_eq!(j.order(j.gm.id, Some(10), 0).await, Ok(()));
    assert_eq!(j.now().await, sentence(0, 10));
    let boss = Some(j.gm.id.0);
    assert_eq!(j.history().await, [(2, boss)]);
    // Another sentence replaces it, and a GM ends it.
    assert_eq!(j.order(j.gm.id, Some(60), 5).await, Ok(()));
    assert_eq!(j.now().await, sentence(5, 65));
    assert_eq!(j.order(j.gm.id, None, 6).await, Ok(()));
    assert_eq!(j.now().await, None);
    assert_eq!(j.history().await, [(2, boss), (2, boss), (3, boss)]);
}

/// Ten minutes, two of them served, then a night away: eight are left at the return.
#[tokio::test]
async fn the_time_away_does_not_count() {
    let j = jail().await;
    j.order(j.gm.id, Some(10), 0).await.unwrap();
    j.jail.resume(j.character, at(2), at(600)).await.unwrap();
    assert_eq!(j.now().await, sentence(598, 608));
    // Three more served, away again.
    j.jail.resume(j.character, at(603), at(700)).await.unwrap();
    assert_eq!(j.now().await, sentence(695, 705));
    // Served to the end: a later entry moves nothing.
    j.jail.resume(j.character, at(705), at(900)).await.unwrap();
    assert_eq!(j.now().await, sentence(695, 705));
}

/// After a crash the stored logout is older than the last entry: the sentence begins again at most, and never
/// becomes longer than it was given.
#[tokio::test]
async fn a_stale_logout_makes_no_sentence_longer() {
    let j = jail().await;
    j.order(j.gm.id, Some(10), 100).await.unwrap();
    // The character had left the game before it was sentenced.
    j.jail.resume(j.character, at(40), at(104)).await.unwrap();
    assert_eq!(j.now().await, sentence(104, 114));
}

/// On the way, or away for longer than the sentence is: it stays open until the player was let out, and begins with
/// the arrival. A plain teleport punishment is none of it.
#[tokio::test]
async fn a_sentence_is_open_until_the_player_was_let_out() {
    let j = jail().await;
    let absent = async || j.jail.absent(ZoneId(5500)).await.unwrap();
    j.punish_with_teleports().await;
    assert_eq!((absent().await, j.now().await), (vec![], None));
    // Not touched by a sentence's end either.
    j.order(j.gm.id, None, 0).await.unwrap();
    assert_eq!(j.teleport_punishments().await, 1);

    j.order(j.gm.id, Some(10), 0).await.unwrap();
    assert_eq!(absent().await, [(j.character, KARUS)]);
    // A day later the server puts it there while it is out of the game.
    j.jail
        .bring_in(j.character, ZoneId(5500), [1, 2, 3])
        .await
        .unwrap();
    assert_eq!(absent().await, []);
    let row = PgCharacterRepo::new(j.db.pool().clone())
        .load(j.character)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((row.zone_id, row.channel), (5500, None));
    assert_eq!(row.position, glam::IVec3::new(1, 2, 3));
    j.jail.begin(j.character, at(1_440)).await.unwrap();
    assert_eq!(j.now().await, sentence(1_440, 1_450));
    j.jail.release(j.character, at(1_460)).await.unwrap();
    assert_eq!((absent().await, j.now().await), (vec![], None));
    assert_eq!(j.teleport_punishments().await, 1);
    // Nobody without an open sentence is put there.
    j.exec("UPDATE game.character SET zone_id = 7000").await;
    j.jail
        .bring_in(j.character, ZoneId(5500), [1, 2, 3])
        .await
        .unwrap();
    assert_eq!(j.zone().await, 7000);
}

/// P9-292 (a): the character changed its account by the Export Character Scroll after the GM's desk read it. The
/// sentence is not written over the old account: refused, nothing written, and the GM orders again.
#[tokio::test]
async fn a_character_that_left_the_account_is_not_sentenced_over_the_old_one() {
    let j = jail().await;
    let kaan = account(&j.db, "Kaan").await;
    of_the_characters_nation(&j.db, kaan.id).await;
    j.exec("UPDATE game.character SET account_id = (SELECT account_id FROM game.account WHERE login_name = 'Kaan')")
        .await;
    assert_eq!(
        j.order(j.gm.id, Some(10), 0).await,
        Err(JailRefusal::NotOnTheAccount)
    );
    assert_eq!((j.now().await, j.history().await), (None, vec![]));
    // Ordered over the account it is on now, it is written.
    let change = JailChange {
        gm: j.gm.id,
        account: kaan.id,
        character: j.character,
        minutes: Some(10),
        at: at(0),
    };
    assert_eq!(j.jail.change(&change).await.unwrap(), Ok(()));
    assert_eq!(j.now().await, sentence(0, 10));
}

/// Gives `account` the nation of the jailed character, as a transfer finds it: a character's account holds its
/// nation (`character_account_id_nation_fkey`).
async fn of_the_characters_nation(db: &TestDb, account: AccountId) {
    sqlx::query("UPDATE game.account SET nation = $2 WHERE account_id = $1")
        .bind(account.0)
        .bind(KARUS)
        .execute(db.pool())
        .await
        .unwrap();
}

/// Waits until a statement of another connection of this test's database waits for a lock: so many looks at most,
/// then the test fails.
pub(super) async fn wait_for_a_waiter(pool: &sqlx::PgPool) {
    for _ in 0..500 {
        let waiting: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity \
             WHERE datname = current_database() AND wait_event_type = 'Lock'",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if waiting > 0 {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("nobody waited for the lock");
}

/// P9-292 (a), the same instant: the transfer holds the account's row (as `character_export::take` does) and
/// moves the character while the order waits for that row. The order then sees the move.
#[tokio::test]
async fn an_order_that_waited_for_a_transfer_sees_the_move() {
    let j = jail().await;
    let kaan = account(&j.db, "Kaan").await;
    of_the_characters_nation(&j.db, kaan.id).await;
    let mut transfer = j.db.pool().begin().await.unwrap();
    sqlx::query("SELECT 1 FROM game.account WHERE account_id IN ($1, $2) ORDER BY account_id FOR NO KEY UPDATE")
        .bind(j.ali.id.0)
        .bind(kaan.id.0)
        .execute(&mut *transfer)
        .await
        .unwrap();
    let (jail, change) = (
        j.jail.clone(),
        JailChange {
            gm: j.gm.id,
            account: j.ali.id,
            character: j.character,
            minutes: Some(10),
            at: at(0),
        },
    );
    let order = tokio::spawn(async move { jail.change(&change).await.unwrap() });
    wait_for_a_waiter(j.db.pool()).await;
    sqlx::query("UPDATE game.character SET account_id = $2 WHERE character_id = $1")
        .bind(j.character.0)
        .bind(kaan.id.0)
        .execute(&mut *transfer)
        .await
        .unwrap();
    transfer.commit().await.unwrap();
    assert_eq!(order.await.unwrap(), Err(JailRefusal::NotOnTheAccount));
    assert_eq!((j.now().await, j.history().await), (None, vec![]));
}

/// P9-292 (b): who cannot log in while no channel of the island is open: whoever is stored there, and whoever has an
/// open sentence and is on the way. A plain teleport punishment, a sentence that is over and a deleted character
/// are not counted.
#[tokio::test]
async fn the_held_are_those_on_the_island_and_those_sent_there() {
    let j = jail().await;
    let island = ZoneId(5500);
    let held = async || j.jail.held(island).await.unwrap();
    j.punish_with_teleports().await;
    assert_eq!(held().await, 0);
    j.order(j.gm.id, Some(10), 0).await.unwrap();
    assert_eq!(held().await, 1, "sent, stored elsewhere");
    j.jail
        .bring_in(j.character, island, [1, 2, 3])
        .await
        .unwrap();
    assert_eq!(held().await, 1, "on the island, counted once");
    j.jail.release(j.character, at(20)).await.unwrap();
    assert_eq!(held().await, 1, "let out, still stored there");
    j.exec("UPDATE game.character SET zone_id = 2000").await;
    assert_eq!(held().await, 0);
    // Anybody stored there, a GM too, cannot enter while it is closed.
    j.exec("UPDATE game.character SET zone_id = 5500").await;
    assert_eq!(held().await, 1);
    j.exec("UPDATE game.character SET deleted_at = now()").await;
    assert_eq!(held().await, 0);
}

/// G-P8-70: a sentence is a row of Phase 6's one store, written by its entry point: the GM's rank **and** status are
/// read there, the row is the character's, kind 9, without the machine flag, with the mark of an open sentence, and
/// the store's own reader sees it.
#[tokio::test]
async fn a_sentence_is_written_by_the_one_entry_point_of_punishments() {
    let j = jail().await;
    j.exec("UPDATE game.account SET status = 'closed' WHERE login_name = 'Boss'")
        .await;
    assert_eq!(
        j.order(j.gm.id, Some(30), 0).await,
        Err(JailRefusal::NotAGm),
        "a closed GM account"
    );
    assert_eq!(j.now().await, None);
    j.exec("UPDATE game.account SET status = 'active' WHERE login_name = 'Boss'")
        .await;
    assert_eq!(j.order(j.gm.id, Some(30), 0).await, Ok(()));
    let rows = ro_db::moderation::PgModeration::new(j.db.pool().clone())
        .punishments(j.ali.id, Some(j.character))
        .await
        .unwrap();
    let row = rows
        .iter()
        .map(|r| (r.owner, r.kind, r.starts_at, r.ends_at))
        .collect::<Vec<_>>();
    let owner = ro_db::moderation::PunishmentOwner::Character(j.character);
    assert_eq!(row, [(owner, 9, at(0), Some(at(30)))]);
    let (machine, parameters): (bool, String) =
        sqlx::query_as("SELECT is_hardware_affected, parameters FROM game.character_punishment")
            .fetch_one(j.db.pool())
            .await
            .unwrap();
    assert_eq!((machine, parameters.as_str()), (false, "exile_island"));
}
