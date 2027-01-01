//! The quests across entries (Phase 5 Task 8): a real instance, the writer, World and the repository. An
//! accepted quest and its counters come back, a finished quest stays finished whatever save comes late,
//! an abandon and a reset are written in the character's order, and what a turn-in still owes is given
//! once.

use super::*;
use jiff::Timestamp;
use ro_content::quest::TaskIndex;
use ro_content::test_support::bring_quest;
use ro_content::{ItemBase, Quest};
use ro_db::{OwedPoints, QuestRow, SkillUnlock, SkillUnlockSource};
use ro_game::persist::QuestJobFailure;
use ro_game::quest::log::QuestLog;
use ro_util::{QuestHash, QuestId};

pub(super) const POTION: ItemId = ItemId(389_010_000);
pub(super) const WOLVES: QuestId = QuestId(1);
pub(super) const BEARS: QuestId = QuestId(2);
const REMOVED: QuestId = QuestId(99);

pub(super) fn at(second: i64) -> Timestamp {
    Timestamp::from_second(START_MILLIS / 1000 + second).unwrap()
}

pub(super) fn quest(id: QuestId) -> Quest {
    bring_quest(id.0, &format!("Test/Quest{}", id.0), POTION, 1)
}

/// Two quests, whose hashes are their numbers.
fn content() -> Content {
    content_of([quest(WOLVES), quest(BEARS)])
}

/// The world with a potion and `quests`.
pub(super) fn content_of(quests: impl IntoIterator<Item = Quest>) -> Content {
    let world = quests.into_iter().fold(world(), ContentBuilder::quest);
    world.build().unwrap()
}

/// [`world`] with the two quests.
pub(super) fn builder() -> ContentBuilder {
    world().quest(quest(WOLVES)).quest(quest(BEARS))
}

/// The world with a potion.
fn world() -> ContentBuilder {
    let potion = Item {
        item_id: POTION,
        extension_number: 0,
        name: String::new(),
        kind: 97,
        slot: 0,
        race_code: 0,
        class_code: 0,
        required_level: 0,
        weight: 1,
        defense: 0,
        strength_bonus: 0,
        stamina_bonus: 0,
        dexterity_bonus: 0,
        intelligence_bonus: 0,
        charisma_bonus: 0,
        maximum_health_bonus: 0,
        maximum_mana_bonus: 0,
        duration: 1,
        countable: 1,
    };
    common::content_builder(common::dorion())
        .item_base(ItemBase {
            item_base_id: POTION,
            extension_number: 0,
        })
        .item(potion)
}

/// A row accepted an hour before the start; a finished one was finished half an hour before it.
pub(super) fn row(quest: QuestId, completed: bool, count: i32) -> QuestRow {
    QuestRow {
        quest,
        hash: QuestHash(quest.0),
        completed,
        tasks: [0; 5],
        accepted_at: at(-3600),
        completed_at: (count > 0).then(|| at(-1800)),
        count,
        repeatable_at: None,
        expires_at: None,
        owed: OwedPoints::default(),
    }
}

/// One character that enters and leaves one instance.
pub(super) struct Stay {
    pub(super) f: Fixture,
    pub(super) instance: Instance,
    pub(super) tx: mpsc::Sender<InstanceInput>,
    pub(super) account: AccountRow,
    pub(super) character: CharacterId,
    /// The present admission and player.
    now: Option<(AdmissionId, PlayerId)>,
    _writer: JoinHandle<()>,
}

/// The character with the stored `rows`, entered.
async fn stay(rows: &[QuestRow]) -> Stay {
    stay_in(content(), rows).await
}

/// [`stay`] in the world `content`.
pub(super) async fn stay_in(content: Content, rows: &[QuestRow]) -> Stay {
    let f = fixture(content);
    let (persist, writer) = f.writer();
    let (instance, tx) = f.instance(persist).await;
    let (account, character) = f.account("Ali").await;
    for row in rows {
        f.characters.inner.set_quest(character, row.clone());
    }
    let mut stay = Stay {
        f,
        instance,
        tx,
        account,
        character,
        now: None,
        _writer: writer,
    };
    stay.enter().await;
    stay
}

impl Stay {
    pub(super) async fn enter(&mut self) {
        let key = self.f.session(&self.account).await;
        let admission = self.f.admit(&self.account, &key, self.character).await;
        let admitted = admission.admission;
        let id = self
            .f
            .join(&mut self.instance, &self.tx, admission, &key)
            .await
            .expect("the instance took the player");
        self.now = Some((admitted, id));
    }

    pub(super) async fn leave(&mut self) {
        let (admission, _) = self.now.take().expect("a player is in");
        self.tx
            .send(leave(self.character, admission, LeaveReason::Logout))
            .await
            .unwrap();
        self.tick();
        assert_eq!(self.instance.player_count(), 0);
    }

    pub(super) async fn relog(&mut self) {
        self.leave().await;
        self.enter().await;
    }

    pub(super) fn tick(&mut self) {
        self.instance.tick(self.f.clock.now());
    }

    pub(super) fn id(&self) -> PlayerId {
        self.now.expect("a player is in").1
    }

    pub(super) fn player(&mut self) -> &mut Player {
        let id = self.id();
        self.instance.player_mut(id).unwrap()
    }

    pub(super) fn log(&mut self) -> &mut QuestLog {
        &mut self.player().quests
    }

    pub(super) fn save(&mut self) {
        let id = self.id();
        assert!(self.instance.queue_save(id));
    }

    pub fn accept(&mut self, quest: QuestId, second: i64) {
        let quest = self.f.content.clone().quests.quest(quest).unwrap().clone();
        self.log().accept(&quest, at(second), None).unwrap();
    }

    pub(super) fn rows(&self) -> Vec<QuestRow> {
        self.f.characters.inner.quests(self.character)
    }

    /// (quest, finished, completions) of every stored row.
    pub(super) fn stored(&self) -> Vec<(QuestId, bool, i32)> {
        let rows = self.rows();
        rows.iter()
            .map(|r| (r.quest, r.completed, r.count))
            .collect()
    }

    /// Ticks until `done` holds.
    pub async fn until(&mut self, done: impl Fn(&Self) -> bool) {
        for _ in 0..1000 {
            self.tick();
            if done(self) {
                return;
            }
            tokio::task::yield_now().await;
        }
        panic!("the expected state never came");
    }
}

#[tokio::test(start_paused = true)]
async fn counters_survive_a_relog() {
    let mut s = stay(&[]).await;
    s.accept(WOLVES, 1);
    s.accept(BEARS, 2);
    s.log().raise(BEARS, TaskIndex(3), 4, 9);
    s.relog().await;
    let kept: Vec<_> = s
        .log()
        .accepted()
        .iter()
        .map(|q| (q.quest, q.tasks, q.accepted_at))
        .collect();
    assert_eq!(
        kept,
        [(WOLVES, [0; 5], at(1)), (BEARS, [0, 0, 0, 4, 0], at(2))]
    );
}

#[tokio::test(start_paused = true)]
async fn a_confirmed_save_is_not_written_again() {
    let mut s = stay(&[]).await;
    s.accept(WOLVES, 1);
    s.save();
    assert_eq!(s.log().save().rows.len(), 1, "not confirmed yet");
    let id = s.id();
    let open = |s: &Stay| {
        s.instance
            .player(id)
            .unwrap()
            .player
            .quests
            .save()
            .is_empty()
    };
    s.until(open).await;
    assert_eq!(s.stored(), [(WOLVES, false, 0)]);
}

/// The row was finished by a transaction (a turn-in) while saves of the open quest were on their way.
#[tokio::test(start_paused = true)]
async fn a_late_save_cannot_reopen_a_finished_quest() {
    let mut s = stay(&[]).await;
    s.accept(WOLVES, 1);
    s.f.characters.set_open(false);
    s.save();
    let finished = QuestRow {
        accepted_at: at(1),
        completed_at: Some(at(5)),
        ..row(WOLVES, true, 1)
    };
    s.f.characters
        .inner
        .set_quest(s.character, finished.clone());
    s.f.characters.set_open(true);
    // The late save, then the final one, which carries the open quest as well.
    s.relog().await;
    assert_eq!(s.rows(), [finished]);
    let wolves = quest(WOLVES);
    assert!(s.log().has_finished(&wolves) && !s.log().has_accepted(&wolves));
}

#[tokio::test(start_paused = true)]
async fn an_abandoned_quest_is_gone_after_a_relog() {
    let mut s = stay(&[]).await;
    s.accept(WOLVES, 1);
    // The save with the open quest is still waiting when the quest is abandoned.
    s.f.characters.set_open(false);
    s.save();
    let id = s.id();
    assert_eq!(s.instance.abandon_quest(id, WOLVES), Ok(0));
    s.save();
    s.f.characters.set_open(true);
    s.relog().await;
    assert_eq!(s.stored(), []);
    assert_eq!(s.log().accepted(), []);
}

#[tokio::test(start_paused = true)]
async fn an_abandoned_repeat_keeps_its_completion() {
    let before = row(WOLVES, true, 2);
    let mut s = stay(std::slice::from_ref(&before)).await;
    s.accept(WOLVES, 1);
    s.save();
    s.until(|s| s.stored() == [(WOLVES, false, 2)]).await;
    let id = s.id();
    s.instance.abandon_quest(id, WOLVES).unwrap();
    s.relog().await;
    let rows = s.rows();
    assert_eq!(s.stored(), [(WOLVES, true, 2)]);
    assert_eq!(rows[0].completed_at, before.completed_at);
    assert!(s.log().has_finished(&quest(WOLVES)));
}

#[tokio::test(start_paused = true)]
async fn a_removed_quest_is_closed_in_the_database_at_load() {
    let rows = [
        row(WOLVES, false, 0),
        QuestRow {
            tasks: [3, 0, 0, 0, 0],
            ..row(REMOVED, false, 1)
        },
        row(QuestId(100), false, 0),
    ];
    let mut s = stay(&rows).await;
    s.until(|s| s.stored() == [(WOLVES, false, 0), (REMOVED, true, 1)])
        .await;
    assert_eq!(s.rows()[1].tasks, [0; 5]);
    assert_eq!(s.instance.player_count(), 1, "nobody is disconnected");
}

#[tokio::test(start_paused = true)]
async fn a_failed_quest_load_refuses_the_entry() {
    let f = fixture(content());
    let (persist, _writer) = f.writer();
    let (_instance, _tx) = f.instance(persist).await;
    let (account, character) = f.account("Ali").await;
    // Finished, but never completed: a row nothing here writes.
    let broken = QuestRow {
        completed_at: None,
        ..row(WOLVES, true, 1)
    };
    f.characters.inner.set_quest(character, broken);
    let key = f.session(&account).await;
    let login = f.login_task(&account, &key, character).await;
    let refused = completes(login).await.unwrap();
    assert!(refused.is_err(), "no entry with an empty quest list");
}

#[tokio::test(start_paused = true)]
async fn owed_points_are_given_once_at_the_next_entry() {
    let owed = OwedPoints {
        experience: 500,
        battle_points: 7,
    };
    let owing = QuestRow {
        owed,
        ..row(WOLVES, true, 1)
    };
    let mut s = stay(&[owing]).await;
    fn has(p: &Player) -> (i64, i64, i64) {
        (p.exp.0, p.loyalty, p.loyalty_monthly)
    }
    assert_eq!(has(s.player()), (500, 7, 7));
    // Cleared by the first save, with the values it stored.
    s.until(|s| s.rows()[0].owed.is_empty()).await;
    let row = s.f.characters.load(s.character).await.unwrap().unwrap();
    assert_eq!(
        (row.experience, row.loyalty, row.loyalty_monthly),
        (500, 7, 7)
    );
    s.relog().await;
    assert_eq!(has(s.player()), (500, 7, 7), "not a second time");
    assert!(s.log().owed_points().is_empty());
}

/// The first save after the entry is lost: the points come again only because nothing of them was stored.
#[tokio::test(start_paused = true)]
async fn a_dropped_clearing_save_is_sent_again() {
    let f = fixture(content());
    let (persist, mut jobs) = PersistHandle::unattached(NonZeroUsize::new(16).unwrap());
    let (mut instance, tx) = f.instance(persist).await;
    let (account, character) = f.account("Ali").await;
    let owing = QuestRow {
        owed: OwedPoints {
            experience: 500,
            battle_points: 0,
        },
        ..row(WOLVES, true, 1)
    };
    f.characters.inner.set_quest(character, owing);
    let key = f.session(&account).await;
    let admission = f.admit(&account, &key, character).await;
    let id = f.join(&mut instance, &tx, admission, &key).await.unwrap();
    let carried = |job: PersistJob| match job {
        PersistJob::NoticedSnapshot { snapshot, .. } => (snapshot.quests.owed, snapshot.experience),
        other => panic!("a save with a word, not {other:?}"),
    };
    let first = carried(jobs.try_recv().expect("the entry queues it at once"));
    assert_eq!((first.0.len(), first.1), (1, 500));
    instance.tick(f.clock.now());
    assert!(instance.queue_save(id));
    assert_eq!(carried(jobs.try_recv().unwrap()), first, "its word closed");
}

/// The reset waits for the save that clears the owed experience, and nothing is given twice.
#[tokio::test(start_paused = true)]
async fn a_login_with_an_owed_value_and_a_due_reset_pays_once() {
    let owing = QuestRow {
        owed: OwedPoints {
            experience: 500,
            battle_points: 0,
        },
        ..row(WOLVES, true, 1)
    };
    let mut s = stay(&[owing, row(BEARS, true, 1)]).await;
    let id = s.id();
    assert!(s.log().owes_experience());
    let plan = s.instance.reset_quests(id, |_, _| true);
    assert_eq!(
        (plan.quests.len(), plan.waiting),
        (1, 1),
        "the owed one waits"
    );
    s.until(|s| s.stored() == [(WOLVES, true, 1)]).await;
    // The word of that save.
    s.until(move |s| {
        !s.instance
            .player(id)
            .unwrap()
            .player
            .quests
            .owes_experience()
    })
    .await;
    assert!(s.rows()[0].owed.is_empty());
    let plan = s.instance.reset_quests(id, |_, _| true);
    assert_eq!((plan.quests.len(), plan.waiting), (1, 0));
    s.until(|s| s.stored().is_empty()).await;
    assert_eq!(s.instance.player_count(), 1, "nobody is disconnected");
    s.relog().await;
    assert_eq!(s.player().exp.0, 500);
    assert!(!s.log().has_finished(&quest(WOLVES)));
}

/// A reset must not come back with a save that was built while its job waited.
#[tokio::test(start_paused = true)]
async fn quest_jobs_keep_the_order_with_snapshots() {
    let mut s = stay(&[]).await;
    s.accept(WOLVES, 1);
    s.f.characters.set_open(false);
    s.save();
    let id = s.id();
    let plan = s.instance.reset_quest_hashes(id, &[QuestHash(WOLVES.0)]);
    assert_eq!(plan.quests.len(), 1);
    assert_eq!(s.log().accepted().len(), 1, "memory follows the commit");
    s.save();
    s.f.characters.set_open(true);
    let gone = move |s: &Stay| {
        let quests = &s.instance.player(id).unwrap().player.quests;
        quests.accepted().is_empty()
    };
    s.until(gone).await;
    s.relog().await;
    assert_eq!(s.stored(), []);
}

/// A player without a writer: the test answers the quest job of an abandon itself.
async fn answered(answer: Option<Result<(), QuestJobFailure>>) -> (usize, Vec<PersistJob>) {
    let f = fixture(content());
    let (persist, mut jobs) = PersistHandle::unattached(NonZeroUsize::new(16).unwrap());
    let (mut instance, tx) = f.instance(persist).await;
    let (account, character) = f.account("Ali").await;
    f.characters
        .inner
        .set_quest(character, row(WOLVES, false, 0));
    let key = f.session(&account).await;
    let admission = f.admit(&account, &key, character).await;
    let id = f.join(&mut instance, &tx, admission, &key).await.unwrap();
    instance.abandon_quest(id, WOLVES).unwrap();
    let Ok(PersistJob::Quest(job)) = jobs.try_recv() else {
        panic!("the abandon's job");
    };
    match answer {
        Some(answer) => job.done.send(answer).unwrap(),
        None => drop(job),
    }
    instance.tick(f.clock.now());
    let rest = std::iter::from_fn(|| jobs.try_recv().ok()).collect();
    (instance.player_count(), rest)
}

#[tokio::test(start_paused = true)]
async fn a_dropped_abandon_disconnects_the_player() {
    for failure in [
        Some(Err(QuestJobFailure::Refused)),
        Some(Err(QuestJobFailure::Database)),
        Some(Err(QuestJobFailure::Lost)),
        None,
    ] {
        let (players, jobs) = answered(failure).await;
        assert_eq!(players, 0, "{failure:?}");
        let [PersistJob::FinalSave { snapshot, .. }] = &jobs[..] else {
            panic!("{failure:?}: a final save, not {jobs:?}");
        };
        assert!(snapshot.quests.is_empty(), "the database decides");
    }
    // Vacuum guard: a committed one keeps the player.
    let (players, jobs) = answered(Some(Ok(()))).await;
    assert_eq!((players, jobs.len()), (1, 0));
}

#[tokio::test(start_paused = true)]
async fn an_unlock_survives_a_relog() {
    let mut s = stay(&[]).await;
    let unlock = SkillUnlock {
        magic: 30_162_744,
        source: SkillUnlockSource::PrimaryCost,
    };
    let record = ro_db::ItemTxnRecord {
        character: s.character,
        carried: Vec::new(),
        ops: Vec::new(),
        gold: None,
        bank_gold: None,
        seal_password: None,
        awake: None,
        animal: None,
        helper: None,
        skill_unlock: Some(ro_db::SkillUnlockChange::Open(unlock)),
        quest: None,
        service: None,
        log: Vec::new(),
        counterpart: None,
        occurred_at: at(0),
        shop_order: None,
        recovery: None,
        broken_pool: None,
        sign_in: None,
        bingo: None,
        reward: None,
    };
    let repo = s.f.characters.clone();
    ro_db::ItemRepo::apply_txn(repo.as_ref(), &record)
        .await
        .unwrap();
    // Two more saves of a memory that never heard of it.
    s.save();
    s.relog().await;
    s.relog().await;
    let magic = ro_content::MagicId(unlock.magic);
    assert_eq!(
        s.player().skill_unlocks.source(magic),
        Some(SkillUnlockSource::PrimaryCost)
    );
}

/// Plan Task 16 (K184): the load-time repair of the points gives back points only; the unlocks stored
/// beside them come in with the entry, no save touches them, and the stored row stays.
#[tokio::test(start_paused = true)]
async fn a_load_repair_keeps_the_unlocks() {
    let f = fixture(content());
    let (persist, writer) = f.writer();
    let (instance, tx) = f.instance(persist).await;
    let account = f.accounts.create("Ali", &hash()).await.unwrap();
    // Level 80 without a single point: the load repairs both sides.
    let character = f
        .characters
        .create(&NewCharacter {
            account: account.id,
            name: "Ali_hero".to_owned(),
            nation: KARUS,
            race: RACE,
            class: CLASS,
            level: 80,
            experience: 0,
            health: 41,
            mana: 21,
            strength: 70,
            stamina: 70,
            dexterity: 60,
            intelligence: 50,
            charisma: 40,
            stat_points: 10,
            skill_points: [0; 11],
            zone_id: DORION.0,
            position: Vec3::new(100.0, -200.0, 300.0),
            rotation_yaw: 90.0,
            appearance: common::row(
                ro_content::Race::OrcWarriorMale,
                ro_content::PlayerClass::Warlord,
                [70, 70, 60, 50, 40],
                (41, 21),
            )
            .appearance,
            start: StartGrant::default(),
            guessed_fields: vec![],
        })
        .await
        .unwrap()
        .id;
    let unlock = SkillUnlock {
        magic: 30_162_744,
        source: SkillUnlockSource::PrimaryCost,
    };
    f.characters.inner.unlock_skill(character, unlock.magic);
    let mut s = Stay {
        f,
        instance,
        tx,
        account,
        character,
        now: None,
        _writer: writer,
    };
    s.enter().await;
    assert_eq!(
        s.player().skill_points,
        [142, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        "vacuum guard: the points are repaired"
    );
    let magic = ro_content::MagicId(unlock.magic);
    assert_eq!(
        s.player().skill_unlocks.source(magic),
        Some(SkillUnlockSource::PrimaryCost)
    );
    // The final save of the repaired character, and the next entry.
    s.relog().await;
    assert_eq!(
        s.player().skill_unlocks.source(magic),
        Some(SkillUnlockSource::PrimaryCost),
        "after the saves of the repair"
    );
    assert_eq!(s.f.characters.inner.unlocked_skills(character), [unlock]);
}
