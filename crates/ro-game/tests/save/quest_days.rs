//! What time and a GM do to the stored quests (Phase 5 Tasks 13 and 17), over entries of a real instance with
//! the writer, World and the repository: a quest that ran out, the daily reset of a character and of an
//! account, a GM's reset. The clock starts at 08:46:40 Turkish time; the day changes at 22:00.

use super::quests::*;
use super::*;
use ro_content::Quest;
use ro_db::{OwedPoints, QuestResets, QuestRow};
use ro_game::gm::{CharacterChange, GmAction, GmOrder, GmRefusal, GmReply, QuestOrder};
use ro_game::item::TxnId;
use ro_game::quest::rules::expires_at;
use ro_util::{QuestHash, QuestId};
use tokio::sync::oneshot;

/// Ends ten minutes after its accept.
const HURRY: QuestId = QuestId(3);
/// A quest of the account.
const SHARED: QuestId = QuestId(4);
/// From the start of the clock to the first reset, and between two.
const TO_RESET: i64 = 47_600;
const DAY: i64 = 86_400;

fn hurry() -> Quest {
    Quest {
        expiration_minutes: Some(10),
        ..quest(HURRY)
    }
}

/// The daily reset clears [`WOLVES`] and [`SHARED`].
fn daily() -> Content {
    let shared = Quest {
        is_account_quest: true,
        ..quest(SHARED)
    };
    builder()
        .quest(hurry())
        .quest(shared)
        .quest_reset_hash(QuestHash(WOLVES.0))
        .quest_reset_hash(QuestHash(SHARED.0))
        .build()
        .unwrap()
}

/// `quest`, finished once at `second`.
fn finished(quest: QuestId, second: i64) -> QuestRow {
    QuestRow {
        accepted_at: at(second - 60),
        completed_at: Some(at(second)),
        ..row(quest, true, 1)
    }
}

/// Lets the writer and World do what they have to do.
async fn settled() {
    for _ in 0..20 {
        tokio::task::yield_now().await;
    }
}

impl Stay {
    fn wait(&mut self, seconds: i64) {
        let seconds = u64::try_from(seconds).unwrap();
        self.f.clock.advance(Duration::from_secs(seconds));
        self.tick();
    }

    /// Lets seconds pass until `done` holds; the writer works between them.
    async fn seconds_until(&mut self, done: impl Fn(&mut Self) -> bool) {
        for _ in 0..60 {
            if done(self) {
                return;
            }
            self.wait(1);
            settled().await;
        }
        panic!("the expected state never came");
    }

    /// Five seconds, in which nothing may happen.
    async fn some_seconds(&mut self) {
        for _ in 0..5 {
            self.wait(1);
            settled().await;
        }
    }

    fn put(&self, row: QuestRow) {
        self.f.characters.inner.set_quest(self.character, row);
    }

    fn quests(&self) -> Vec<QuestId> {
        self.rows().iter().map(|row| row.quest).collect()
    }

    fn resets(&self) -> QuestResets {
        let characters = &self.f.characters.inner;
        characters.quest_resets(self.character, self.account.id)
    }
}

#[tokio::test(start_paused = true)]
async fn an_expired_quest_is_removed_online_and_at_login() {
    let mut s = stay_in(daily(), &[]).await;
    let end = expires_at(&hurry(), at(0));
    s.log().accept(&hurry(), at(0), end).unwrap();
    s.save();
    s.wait(600);
    assert_eq!(s.log().accepted().len(), 1, "it can still be turned in");
    s.wait(1);
    assert_eq!(s.log().accepted(), []);
    s.seconds_until(|s| s.quests().is_empty()).await;

    // One was finished before, one never: both run out while the player is away.
    s.leave().await;
    let open = |quest, count| QuestRow {
        expires_at: Some(at(700)),
        ..row(quest, false, count)
    };
    s.put(open(HURRY, 0));
    s.put(open(BEARS, 2));
    s.f.clock.advance(Duration::from_secs(3_600));
    s.enter().await;
    assert_eq!(s.log().accepted(), [], "gone before the client asks");
    assert!(s.log().has_finished(&quest(BEARS)));
    s.seconds_until(|s| s.stored() == [(BEARS, true, 2)]).await;
    assert_eq!(s.instance.player_count(), 1);
}

/// The turn-in began in time. It decides first; refused, the quest runs out after all.
#[tokio::test(start_paused = true)]
async fn an_expiry_during_a_turn_in_waits() {
    let mut s = stay_in(daily(), &[]).await;
    let end = expires_at(&hurry(), at(0));
    s.log().accept(&hurry(), at(0), end).unwrap();
    s.wait(600);
    s.log().begin_turn_in(HURRY, TxnId(9_000)).unwrap();
    s.some_seconds().await;
    assert_eq!(s.log().accepted().len(), 1);
    s.log().turn_in_refused(TxnId(9_000)).unwrap();
    s.wait(1);
    assert_eq!(s.log().accepted(), []);
    assert_eq!(s.instance.player_count(), 1);
}

#[tokio::test(start_paused = true)]
async fn the_reset_runs_once_per_day_after_a_restart() {
    let mut s = stay_in(daily(), &[finished(WOLVES, -1_800)]).await;
    s.wait(TO_RESET - 1);
    settled().await;
    assert_eq!(s.quests(), [WOLVES], "one second early");
    assert_eq!(s.resets(), QuestResets::default());
    s.wait(1);
    // The log follows the commit at the next tick, after the rows are gone.
    s.seconds_until(|s| s.quests().is_empty() && !s.log().has_finished(&quest(WOLVES)))
        .await;
    assert_eq!(s.resets().character, Some(at(TO_RESET)));

    // Finished again on the new day: neither a new entry nor the rest of the day clears it.
    s.leave().await;
    s.put(finished(WOLVES, TO_RESET + 30));
    s.enter().await;
    s.some_seconds().await;
    s.wait(3_600);
    s.some_seconds().await;
    assert_eq!(s.quests(), [WOLVES]);
    assert_eq!(s.resets().character, Some(at(TO_RESET)));
    s.wait(DAY);
    s.seconds_until(|s| s.quests().is_empty()).await;
    assert_eq!(s.instance.player_count(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_character_offline_for_three_days_resets_once() {
    let mut s = stay_in(daily(), &[finished(WOLVES, -1_800)]).await;
    s.leave().await;
    let days = TO_RESET + 3 * DAY - 3_600;
    let seconds = u64::try_from(days).unwrap();
    s.f.clock.advance(Duration::from_secs(seconds));
    s.enter().await;
    s.seconds_until(|s| s.quests().is_empty()).await;
    assert_eq!(s.resets().character, Some(at(days)));
    s.leave().await;
    s.put(finished(WOLVES, days + 60));
    s.enter().await;
    s.some_seconds().await;
    assert_eq!(s.quests(), [WOLVES], "the two days before give nothing");
}

/// K228 (1): what is not in the list of the reset stays finished, whatever day it is, and is not even
/// asked about in the database.
#[tokio::test(start_paused = true)]
async fn only_a_reset_deletes_a_finished_row() {
    let rows = [finished(BEARS, -1_800), finished(HURRY, -1_800)];
    let mut s = stay_in(daily(), &rows).await;
    s.wait(TO_RESET + 2 * DAY);
    s.some_seconds().await;
    s.relog().await;
    s.some_seconds().await;
    assert_eq!(s.quests(), [BEARS, HURRY]);
    assert_eq!(s.resets().character, None, "no write without a quest");
    let id = s.id();
    let given_up = s.instance.abandon_quest(id, BEARS);
    assert!(given_up.is_err(), "a finished quest cannot be given up");
}

/// The reset of the account clears its quests from the characters that are not playing as well. The quests of
/// a character are cleared at its own entry.
#[tokio::test(start_paused = true)]
async fn an_account_reset_covers_all_its_characters() {
    let rows = [finished(SHARED, -1_800), finished(WOLVES, -1_800)];
    let mut s = stay_in(daily(), &rows).await;
    let first = s.character;
    let account = s.account.clone();
    let grant = StartGrant::default();
    let second = s.f.character(&account, "Ali_two", grant.clone()).await;
    let third = s.f.character(&account, "Ali_three", grant).await;
    for row in &rows {
        s.f.characters.inner.set_quest(second, row.clone());
    }
    // Points the third one has not got yet come first.
    let owed = OwedPoints {
        experience: 5,
        battle_points: 0,
    };
    let owing = QuestRow {
        owed,
        ..finished(SHARED, -1_800)
    };
    s.f.characters.inner.set_quest(third, owing);
    let left = |s: &Stay, character| -> Vec<QuestId> {
        let rows = s.f.characters.inner.quests(character);
        rows.iter().map(|row| row.quest).collect()
    };
    s.wait(TO_RESET);
    s.seconds_until(|s| s.quests().is_empty()).await;
    assert_eq!(s.resets().account, Some(at(TO_RESET)));
    assert_eq!(left(&s, second), [WOLVES]);
    assert_eq!(left(&s, third), [SHARED]);

    // The second one enters on the same day with the shared quest done on that day.
    s.leave().await;
    s.character = second;
    s.put(finished(SHARED, TO_RESET + 5));
    s.enter().await;
    s.seconds_until(|s| s.quests() == [SHARED]).await;
    s.some_seconds().await;
    assert_eq!(s.quests(), [SHARED]);
    assert_eq!(left(&s, first), []);
}

/// At the login after the reset hour a turn-in of the day before still owes experience: it is saved first,
/// then the quest goes, and it was paid once.
#[tokio::test(start_paused = true)]
async fn a_reset_waits_for_the_clearing_save() {
    let mut s = stay_in(daily(), &[]).await;
    s.leave().await;
    let owed = OwedPoints {
        experience: 5,
        battle_points: 0,
    };
    s.put(QuestRow {
        owed,
        ..finished(WOLVES, 60)
    });
    s.f.clock
        .advance(Duration::from_secs(u64::try_from(DAY).unwrap()));
    // The last save of the stay before must be through, or the entry would wait for it.
    settled().await;
    s.f.characters.set_open(false);
    s.enter().await;
    s.some_seconds().await;
    assert_eq!(s.quests(), [WOLVES], "the save has not come through");
    assert!(s.log().has_finished(&quest(WOLVES)));
    s.f.characters.set_open(true);
    s.seconds_until(|s| s.quests().is_empty()).await;
    assert_eq!(s.instance.player_count(), 1, "nobody is disconnected");
    s.relog().await;
    assert_eq!(s.player().exp.0, 5);
}

/// Orders of a GM as World sends them.
async fn order(s: &mut Stay, order: QuestOrder) -> GmReply {
    let (reply, answer) = oneshot::channel();
    let action = GmAction::Change {
        character: s.character,
        change: CharacterChange::Quests(order),
    };
    let input = InstanceInput::Gm(Box::new(GmOrder { action, reply }));
    s.tx.send(input).await.unwrap();
    s.tick();
    answer.await.unwrap()
}

/// Accepted and finished quests go, and stay away.
#[tokio::test(start_paused = true)]
async fn a_gm_reset_survives_a_relog() {
    let rows = [finished(BEARS, -1_800), row(WOLVES, false, 0)];
    let mut s = stay_in(daily(), &rows).await;
    assert_eq!(order(&mut s, QuestOrder::Reset).await, GmReply::Done);
    s.seconds_until(|s| s.log().accepted().is_empty()).await;
    s.relog().await;
    assert_eq!(s.quests(), []);
    assert!(!s.log().has_finished(&quest(BEARS)));
    assert_eq!(s.log().accepted(), []);
}

/// The turn-in is committed, its experience is given, and the save of it is on its way.
#[tokio::test(start_paused = true)]
async fn a_gm_reset_right_after_a_turn_in_disconnects_nobody() {
    let owed = OwedPoints {
        experience: 5,
        battle_points: 0,
    };
    let owing = QuestRow {
        owed,
        ..finished(WOLVES, -1_800)
    };
    let mut s = stay_in(daily(), &[]).await;
    s.leave().await;
    s.put(owing);
    s.put(finished(BEARS, -1_800));
    // The last save of the stay before must be through, or the entry would wait for it.
    settled().await;
    s.f.characters.set_open(false);
    s.enter().await;
    assert_eq!(order(&mut s, QuestOrder::Reset).await, GmReply::Done);
    s.some_seconds().await;
    assert_eq!(s.quests(), [WOLVES, BEARS], "whole or not at all");
    s.f.characters.set_open(true);
    s.seconds_until(|s| s.quests().is_empty()).await;
    assert_eq!(s.instance.player_count(), 1);
    s.relog().await;
    assert_eq!(s.player().exp.0, 5);
}

#[tokio::test(start_paused = true)]
async fn a_gm_reset_during_a_turn_in_is_refused() {
    let rows = [row(WOLVES, false, 0), finished(BEARS, -1_800)];
    let mut s = stay_in(daily(), &rows).await;
    s.log().begin_turn_in(WOLVES, TxnId(9_000)).unwrap();
    let refused = GmReply::Refused(GmRefusal::Busy);
    assert_eq!(order(&mut s, QuestOrder::Reset).await, refused);
    s.log().turn_in_refused(TxnId(9_000)).unwrap();
    s.some_seconds().await;
    assert_eq!(s.quests(), [WOLVES, BEARS], "the order was not kept");
}
