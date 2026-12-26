//! The writer while the database is gone, hangs, is slow, or comes back with an older state (Phase 8
//! Task 11, `docs/phase-8/crash-safety.md`): what [`PersistHandle::stalled_for`] says, what a kill
//! loses, and that nothing is written twice.

use super::*;

/// K234 (3): the stall counts from the work that waits, not from the first failure of an attempt, and
/// ends with the first answer of the database. A server where nothing waits never stalls.
#[tokio::test(start_paused = true)]
async fn the_stall_counts_while_work_waits_and_ends_with_a_commit() {
    let f = fixture(2, config(64, DRAIN_DEADLINE_S)).await;
    tokio::time::sleep(Duration::from_secs(600)).await;
    assert_eq!(f.handle.stalled_for(), Duration::ZERO, "nothing waits");

    f.repo.set_down(true);
    enqueue_snapshot(&f.handle, f.characters[0], 1);
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert_eq!(f.handle.stalled_for(), Duration::from_secs(60));
    // Newer work does not start it again.
    enqueue_snapshot(&f.handle, f.characters[1], 2);
    tokio::time::sleep(Duration::from_secs(240)).await;
    assert_eq!(f.handle.stalled_for(), Duration::from_secs(300));

    f.repo.set_down(false);
    tokio::time::sleep(Duration::from_millis(RETRY_MAX_MS * 2)).await;
    assert_eq!(f.handle.stalled_for(), Duration::ZERO, "all written");
    assert_eq!(stored_version(&f.repo, f.characters[0]).await, 1);
    assert_eq!(stored_version(&f.repo, f.characters[1]).await, 2);
}

/// A database that stopped answering is no failed attempt until the save limit, so `is_degraded` does
/// not see it before; the stall does from the start. At the limit the attempt ends without an answer,
/// the outage is known (G-P8-27) and the save is tried again, which hangs again: the stall goes on.
#[tokio::test(start_paused = true)]
async fn a_database_that_hangs_is_a_stall() {
    let f = fixture(1, config(64, DRAIN_DEADLINE_S)).await;
    let limit = Duration::from_secs(SAVE_LIMIT_S);
    f.repo.set_fault(f.characters[0], Some(Fault::Hang));
    enqueue_snapshot(&f.handle, f.characters[0], 1);
    tokio::time::sleep(limit - Duration::from_millis(1)).await;
    assert!(!f.handle.is_degraded(), "no attempt ended yet");
    assert_eq!(f.handle.stalled_for(), limit - Duration::from_millis(1));
    tokio::time::sleep(Duration::from_millis(2)).await;
    assert!(f.handle.is_degraded(), "no answer within the limit");
    tokio::time::sleep(Duration::from_secs(60) - limit - Duration::from_millis(1)).await;
    assert_eq!(f.handle.stalled_for(), Duration::from_secs(60));
    // Attempts at 0 s, 20.5 s (after the backoff of 500 ms) and 41.5 s (1 s); each one hangs.
    assert_eq!(f.repo.attempts_of(f.characters[0]), 3);
    assert!(f.repo.written().is_empty(), "nothing was written");
}

/// G-P8-26: an item transaction whose answer never comes ends at the save limit as an unknown outcome,
/// the answer the instance settles with its K145 disconnect. It may have committed (here it did), so it
/// is never run again: its gold is applied once, never twice. The character's later jobs go on.
#[tokio::test(start_paused = true)]
async fn an_item_transaction_without_an_answer_ends_as_unknown_at_the_save_limit() {
    let (logs, _logs) = capture_logs();
    let (recorder, metrics) = recorder();
    let _metrics = metrics::set_default_local_recorder(&recorder);
    let f = fixture(1, config(64, DRAIN_DEADLINE_S)).await;
    let id = f.characters[0];
    f.repo.set_fault(id, Some(Fault::CommitHangs));
    let started = tokio::time::Instant::now();
    let (job, done) = item_job(id, 1, 5);
    f.handle.try_enqueue(job).unwrap();
    assert_eq!(
        done.await.unwrap(),
        Err(ro_game::item::ItemTxnFailure::OutcomeUnknown)
    );
    assert_eq!(started.elapsed(), Duration::from_secs(SAVE_LIMIT_S));
    assert_eq!(f.repo.written(), [(id, ITEM_TXN_MARK + 1)], "vacuum guard");
    assert!(
        f.handle.is_degraded(),
        "no answer: new exchanges are refused"
    );

    enqueue_snapshot(&f.handle, id, 2);
    tokio::time::sleep(Duration::from_millis(RETRY_MAX_MS * 4)).await;
    assert_eq!(stored_version(&f.repo, id).await, 2, "later jobs go on");
    assert!(!f.handle.is_degraded(), "the database answered again");
    assert_eq!(
        f.repo.attempts_of(id),
        2,
        "one attempt of the transaction, one of the snapshot"
    );
    assert_eq!(
        f.repo.load(id).await.unwrap().unwrap().gold,
        5,
        "the gain of 5 is applied once, never twice"
    );
    let text = logs.text();
    assert_eq!(
        lines(&text, "ERROR", "outcome is unknown").len(),
        1,
        "{text}"
    );
    let rendered = metrics.render();
    assert_eq!(
        sample(&rendered, "ro_persist_failures_total{kind=\"timed_out\"}"),
        Some(1.0),
        "{rendered}"
    );
}

/// G-P8-26 for a save (K173 (1)): a save whose answer never comes may have committed, so after the save
/// limit it is tried again without its item decrements; the pieces are taken once. Never dropped as
/// contended: it waits like a save in an outage.
#[tokio::test(start_paused = true)]
async fn a_save_without_an_answer_is_retried_without_its_decrements_after_the_save_limit() {
    let f = fixture(1, config(64, DRAIN_DEADLINE_S)).await;
    let a = f.characters[0];
    potion_stacks(&f.repo, a, 701).await;
    f.repo.set_fault(a, Some(Fault::CommitHangs));
    let mut s = snapshot(a, 7);
    s.item_decrements = vec![take(701, 0, 3)];
    let (done, committed) = oneshot::channel();
    let started = tokio::time::Instant::now();
    f.handle
        .try_enqueue(PersistJob::FinalSave { snapshot: s, done })
        .unwrap();
    tokio::time::sleep(
        Duration::from_secs(SAVE_LIMIT_S) + Duration::from_millis(RETRY_INITIAL_MS / 2),
    )
    .await;
    assert!(f.handle.is_degraded(), "the retry waits for its backoff");
    assert_eq!(committed.await.unwrap(), SaveCommitted::Saved);
    assert_eq!(
        started.elapsed(),
        Duration::from_secs(SAVE_LIMIT_S) + Duration::from_millis(RETRY_INITIAL_MS)
    );
    assert!(!f.handle.is_degraded());
    let saved = f.repo.saved_decrements.lock().unwrap().clone();
    assert_eq!(
        saved,
        [(a, vec![take(701, 0, 3)]), (a, Vec::new())],
        "the retry carries no decrement"
    );
    assert_eq!(stored_pieces(&f.repo, a), [(701, 17), (702, 5)]);
    assert_eq!(stored_version(&f.repo, a).await, 7);
}

/// A save that answers before the save limit is not touched by it: written once, at its own time.
#[tokio::test(start_paused = true)]
async fn a_save_that_answers_within_the_save_limit_is_unaffected() {
    let cfg = PersistConfig {
        save_limit_s: NonZeroU64::new(SLOW_SAVE.as_secs() + 1).unwrap(),
        ..config(64, DRAIN_DEADLINE_S)
    };
    let f = fixture(1, cfg).await;
    let id = f.characters[0];
    f.repo.set_fault(id, Some(Fault::Slow));
    let started = tokio::time::Instant::now();
    let done = enqueue_final(&f.handle, id, 3);
    assert_eq!(done.await.unwrap(), SaveCommitted::Saved);
    assert_eq!(
        started.elapsed(),
        SLOW_SAVE,
        "vacuum guard: the save was slow"
    );
    assert_eq!(f.repo.written(), [(id, 3)], "written once");
    assert!(!f.handle.is_degraded());
    assert_eq!(stored_version(&f.repo, id).await, 3);
}

/// One character whose save fails again and again is not an outage while the others are written.
#[tokio::test(start_paused = true)]
async fn one_failing_character_is_no_stall_while_others_commit() {
    let f = fixture(2, config(64, DRAIN_DEADLINE_S)).await;
    let (bad, good) = (f.characters[0], f.characters[1]);
    f.repo.set_fault(bad, Some(Fault::Unreachable));
    enqueue_snapshot(&f.handle, bad, 1);
    let mut longest = Duration::ZERO;
    for version in 1..=60 {
        enqueue_snapshot(&f.handle, good, version);
        tokio::time::sleep(Duration::from_secs(5)).await;
        longest = longest.max(f.handle.stalled_for());
    }
    assert!(f.repo.attempts_of(bad) > 60, "vacuum guard: it was retried");
    assert_eq!(stored_version(&f.repo, good).await, 60);
    // Each good save commits within its 5 s, so the last answer is never older than that.
    assert!(longest <= Duration::from_secs(5), "{longest:?}");
}

/// The fence of a player its instance lost writes nothing. Its end must not look like an answer of the
/// database: an exchange would be accepted in the middle of the outage.
#[tokio::test(start_paused = true)]
async fn a_fence_does_not_end_an_outage() {
    let f = fixture(2, config(64, DRAIN_DEADLINE_S)).await;
    f.repo.set_down(true);
    enqueue_snapshot(&f.handle, f.characters[0], 1);
    settle().await;
    assert!(f.handle.is_degraded(), "vacuum guard: the outage is known");
    let (done, fence) = oneshot::channel();
    f.handle
        .try_enqueue(PersistJob::Barrier {
            character: f.characters[1],
            done,
        })
        .unwrap();
    fence.await.expect("the fence ends during the outage");
    assert!(f.handle.is_degraded(), "the fence ended the outage");
    assert!(f.handle.stalled_for() > Duration::ZERO);
}

/// An outage of five minutes with every write a player causes: the saves and item transactions of the
/// outage are written once, in order, when the database is back.
#[tokio::test(start_paused = true)]
async fn the_saves_of_an_outage_are_written_when_the_database_returns() {
    let f = fixture(3, config(64, DRAIN_DEADLINE_S)).await;
    f.repo.set_down(true);
    let mut answers = Vec::new();
    for minute in 0..5 {
        for &id in &f.characters {
            enqueue_snapshot(&f.handle, id, 10 * minute + 1);
            let (job, done) = item_job(id, 10 * minute + 2, 5);
            f.handle.try_enqueue(job).unwrap();
            answers.push(done);
        }
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
    let finals: Vec<_> = f
        .characters
        .iter()
        .map(|&id| enqueue_final(&f.handle, id, 100))
        .collect();
    assert!(
        f.repo.written().is_empty(),
        "vacuum guard: nothing reached it"
    );

    f.repo.set_down(false);
    tokio::time::sleep(Duration::from_secs(60)).await;
    for done in finals {
        assert_eq!(done.await.unwrap(), SaveCommitted::Saved);
    }
    for done in answers {
        assert_eq!(done.await.unwrap(), Ok(()));
    }
    for &id in &f.characters {
        assert_eq!(stored_version(&f.repo, id).await, 100);
        // Five transactions of 5 gold, each once.
        assert_eq!(f.repo.load(id).await.unwrap().unwrap().gold, 25);
    }
}

/// The bound of a kill: with a save every interval, the database holds a state no older than one
/// interval plus the time the last save waited in the queue. Here each save waits behind another
/// character's slow ones.
#[tokio::test(start_paused = true)]
async fn a_killed_server_loses_at_most_one_save_interval_and_its_queue_wait() {
    const INTERVAL_S: i32 = 60;
    let f = fixture(2, config(64, DRAIN_DEADLINE_S)).await;
    let (id, slow) = (f.characters[0], f.characters[1]);
    f.repo.set_fault(slow, Some(Fault::Slow));
    let wait_s = i32::try_from(SLOW_SAVE.as_secs()).unwrap();
    let mut kills = 0;
    // One version a second is the state of the player at that second.
    for second in 1..=600 {
        if second % INTERVAL_S == 0 {
            enqueue_snapshot(&f.handle, slow, second);
            settle().await;
            enqueue_snapshot(&f.handle, id, second);
        }
        tokio::time::sleep(Duration::from_millis(999)).await;
        // A kill now would leave what is stored.
        if second > INTERVAL_S + wait_s {
            let lost = second - stored_version(&f.repo, id).await;
            assert!(
                (0..=INTERVAL_S + wait_s).contains(&lost),
                "second {second}: {lost} s lost"
            );
            kills += 1;
        }
    }
    assert_eq!(kills, 536, "vacuum guard");
    // The kill itself: the writer goes without a drain, and nothing is written after it.
    tokio::time::sleep(SLOW_SAVE * 2).await;
    f.repo.set_down(true);
    enqueue_snapshot(&f.handle, id, 601);
    settle().await;
    f.task.abort();
    assert!(f.task.await.unwrap_err().is_cancelled());
    f.repo.set_down(false);
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert_eq!(stored_version(&f.repo, id).await, 600);
}

/// A shutdown that takes too long: the saves committed by the deadline are stored, every other one is
/// reported as failed and counted, and none is both.
#[tokio::test(start_paused = true)]
async fn a_drain_that_is_too_slow_stores_what_it_reports() {
    // Four seconds a save and ten seconds: two are written, the third is cut off.
    let f = fixture(5, config(64, 10)).await;
    for &id in &f.characters {
        f.repo.set_fault(id, Some(Fault::Slow));
    }
    let finals: Vec<_> = f
        .characters
        .iter()
        .map(|&id| (id, enqueue_final(&f.handle, id, 7)))
        .collect();
    assert_eq!(f.handle.clone().drain().await, Ok(3));
    let mut saved = 0;
    for (id, done) in finals {
        let stored = stored_version(&f.repo, id).await == 7;
        let expected = if stored {
            SaveCommitted::Saved
        } else {
            SaveCommitted::Failed
        };
        assert_eq!(done.await.unwrap(), expected, "{id:?}");
        saved += i32::from(stored);
    }
    assert_eq!(saved, 2);
}

/// G-P8-28: the drain's report names the characters whose final save the writer committed once the
/// drain was asked for, also one queued after the request (the late stop of an instance the shutdown
/// gave up), and the characters it left unsaved. A final save committed before the request (an earlier
/// leave) and a snapshot committed during the drain are not in it: the shutdown compares the players of
/// the instances that did not stop with this report, never with what the instance holds.
#[tokio::test(start_paused = true)]
async fn the_drain_reports_the_final_saves_it_wrote_and_the_characters_it_did_not() {
    let deadline_s = 10;
    let f = fixture(4, config(64, deadline_s)).await;
    let (a, b, c, d) = (
        f.characters[0],
        f.characters[1],
        f.characters[2],
        f.characters[3],
    );
    // An earlier leave of A: written before the shutdown.
    let earlier = enqueue_final(&f.handle, a, 1);
    settle().await;
    assert_eq!(earlier.await.unwrap(), SaveCommitted::Saved);
    assert_eq!(stored_version(&f.repo, a).await, 1);

    // B's final save is in flight when the drain is asked for; D's never reaches the database.
    f.repo.set_fault(b, Some(Fault::Slow));
    f.repo.set_fault(d, Some(Fault::Unreachable));
    let done_b = enqueue_final(&f.handle, b, 7);
    let done_d = enqueue_final(&f.handle, d, 7);
    let started = tokio::time::Instant::now();
    let drain = tokio::spawn(f.handle.clone().drain_report());
    // One second into the drain: C's instance stops late and queues its final save; A's periodic save
    // comes too. The queue is not empty, so the writer still takes them.
    tokio::time::sleep(Duration::from_secs(1)).await;
    let done_c = enqueue_final(&f.handle, c, 7);
    enqueue_snapshot(&f.handle, a, 8);

    let report = drain.await.unwrap().unwrap();
    assert_eq!(started.elapsed(), Duration::from_secs(deadline_s));
    assert_eq!(
        report.final_saves.iter().copied().collect::<Vec<_>>(),
        vec![b, c]
    );
    assert_eq!(report.unsaved, vec![d]);
    // Vacuum guard: what the report says is what the database holds and what the instances heard.
    assert_eq!(done_b.await.unwrap(), SaveCommitted::Saved);
    assert_eq!(done_c.await.unwrap(), SaveCommitted::Saved);
    assert_eq!(done_d.await.unwrap(), SaveCommitted::Failed);
    assert_eq!(stored_version(&f.repo, b).await, 7);
    assert_eq!(stored_version(&f.repo, c).await, 7);
    assert_ne!(stored_version(&f.repo, d).await, 7);
    assert_eq!(
        stored_version(&f.repo, a).await,
        8,
        "A's snapshot was written"
    );
    // `drain` keeps answering with the count alone, the same report.
    assert_eq!(f.handle.clone().drain().await, Ok(1));
}

/// G-P8-28: a drain that writes no final save reports none, whatever else it writes.
#[tokio::test(start_paused = true)]
async fn a_drain_without_a_final_save_reports_none() {
    let f = fixture(2, config(64, DRAIN_DEADLINE_S)).await;
    let (a, b) = (f.characters[0], f.characters[1]);
    enqueue_snapshot(&f.handle, a, 3);
    enqueue_snapshot(&f.handle, b, 3);
    let report = f.handle.clone().drain_report().await.unwrap();
    assert!(report.final_saves.is_empty(), "{report:?}");
    assert!(report.unsaved.is_empty(), "{report:?}");
    // Vacuum guard: the drain wrote both snapshots.
    assert_eq!(stored_version(&f.repo, a).await, 3);
    assert_eq!(stored_version(&f.repo, b).await, 3);
}

/// The database comes back with an older state (a restore, or a standby that was behind). What memory
/// still wants to write on items is relative or conditional, so nothing the older state lacks is made
/// again: a use takes nothing from a stack that is not there, and a sale of an item it does not hold
/// is refused with its gold. The save itself is absolute: level and experience stay those of memory
/// (`docs/phase-8/crash-safety.md`, gap 5).
#[tokio::test(start_paused = true)]
async fn a_database_back_with_an_older_state_refuses_what_it_does_not_hold() {
    let f = fixture(1, config(64, DRAIN_DEADLINE_S)).await;
    let id = f.characters[0];
    // The older state holds the stacks 1 and 2; memory went on with stack 9, bought since.
    potion_stacks(&f.repo, id, 1).await;
    let mut save = snapshot(id, 5);
    save.item_decrements = vec![take(1, 0, 3), take(9, 4, 2)];
    f.handle.try_enqueue(PersistJob::Snapshot(save)).unwrap();
    let (job, sold) = item_job(id, 6, 500);
    let PersistJob::ItemTxn(mut sale) = job else {
        panic!("an item transaction");
    };
    sale.record.ops = vec![ro_db::ItemOpRecord::Delete {
        at: ro_db::Place {
            container: 2,
            slot_number: 4,
        },
        serial: 9,
        amount: 10,
    }];
    f.handle.try_enqueue(PersistJob::ItemTxn(sale)).unwrap();
    assert_eq!(
        sold.await.unwrap(),
        Err(ro_game::item::ItemTxnFailure::Conflict)
    );
    assert_eq!(stored_pieces(&f.repo, id), [(1, 17), (2, 5)]);
    let row = f.repo.load(id).await.unwrap().unwrap();
    assert_eq!(row.gold, 0, "no gold for an item that is not there");
    assert_eq!(row.experience, SECRET_EXPERIENCE);
}
