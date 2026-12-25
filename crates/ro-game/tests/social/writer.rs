//! A payment in the persistence writer: its place in the character's queue and its two answers.

use super::*;
use tokio::sync::oneshot;

fn writer(f: &Fixture) -> PersistHandle {
    spawn_writer_with(
        f.characters.clone(),
        f.characters.clone(),
        f.commits.clone(),
        PersistConfig::default(),
        f.clock.clone() as Arc<dyn Clock>,
    )
    .0
}

type Done = oneshot::Receiver<Result<(), ItemTxnFailure>>;

/// The member gives nothing and the clan gets a new notice: enough to see which job ran when.
fn notice(f: &Fixture, text: &str) -> (PersistJob, Done, mpsc::UnboundedReceiver<PaymentEnd>) {
    let (done, instance) = oneshot::channel();
    let (ticket, service) = Ticket::alone();
    let change = SocialChange::Clan(ClanChange::Notice {
        clan: f.clan,
        notice: text.to_owned(),
    });
    let job = PersistJob::Social(SocialJob {
        character: f.member,
        record: change.alone(at()),
        done,
        ticket,
    });
    (job, instance, service)
}

async fn stored_notice(f: &Fixture) -> String {
    f.clans.read(f.clan).await.unwrap().unwrap().clan.notice
}

#[tokio::test(start_paused = true)]
async fn the_writer_tells_the_instance_and_the_service() {
    for (fault, instance, service, text) in [
        (
            None,
            Ok(()),
            PaymentOutcome::Committed(SocialCommitted::Clan(ro_db::clan::ClanCommitted::default())),
            "new",
        ),
        (
            Some(TxnFault::LoseAnswer),
            Err(ItemTxnFailure::OutcomeUnknown),
            PaymentOutcome::Unknown,
            "new",
        ),
    ] {
        let f = Fixture::new().await;
        if let Some(fault) = fault {
            f.characters.inject_txn_fault(fault);
        }
        let (job, done, mut end) = notice(&f, "new");
        writer(&f).try_enqueue(job).unwrap();
        assert_eq!(done.await.unwrap(), instance);
        assert_eq!(ended(&mut end), service);
        assert_eq!(stored_notice(&f).await, text);
    }
    let f = Fixture::new().await;
    f.characters.inject_txn_fault(TxnFault::Refuse);
    let (job, done, mut end) = notice(&f, "new");
    writer(&f).try_enqueue(job).unwrap();
    assert_eq!(done.await.unwrap(), Err(ItemTxnFailure::Conflict));
    let outcome = ended(&mut end);
    assert!(
        matches!(outcome, PaymentOutcome::Refused(SocialRefusal::Conflict(_))),
        "{outcome:?}"
    );
    assert_eq!(stored_notice(&f).await, "");
}

/// `the_clan_job_waits_behind_the_characters_jobs`: the injected refusal is taken by the first job of the
/// character, so the payment behind it commits.
#[tokio::test(start_paused = true)]
async fn a_payment_keeps_its_place_in_the_characters_queue() {
    let f = Fixture::new().await;
    f.characters.inject_txn_fault(TxnFault::Refuse);
    let persist = writer(&f);
    let (done, items) = oneshot::channel();
    let earlier = PersistJob::ItemTxn(ItemTxnJob {
        record: side(f.member),
        done,
    });
    let (job, paid, _end) = notice(&f, "new");
    persist.try_enqueue(earlier).unwrap();
    persist.try_enqueue(job).unwrap();
    assert_eq!(items.await.unwrap(), Err(ItemTxnFailure::Conflict));
    assert_eq!(paid.await.unwrap(), Ok(()));
}

/// A job the writer never took was never written; one it holds when it goes away may be.
#[tokio::test(start_paused = true)]
async fn a_writer_that_goes_away_still_answers() {
    let f = Fixture::new().await;
    let (persist, jobs) = PersistHandle::unattached(number(4));
    let (job, _done, mut end) = notice(&f, "new");
    persist.try_enqueue(job).unwrap();
    drop(jobs);
    assert_eq!(
        ended(&mut end),
        PaymentOutcome::Refused(SocialRefusal::Busy)
    );

    f.writes.forget_permits(Semaphore::MAX_PERMITS);
    let config = PersistConfig {
        drain_deadline_s: std::num::NonZeroU64::new(1).unwrap(),
        ..PersistConfig::default()
    };
    let (persist, _task) = spawn_writer_with(
        f.characters.clone(),
        f.characters.clone(),
        f.commits.clone(),
        config,
        f.clock.clone() as Arc<dyn Clock>,
    );
    let (job, done, mut end) = notice(&f, "new");
    persist.try_enqueue(job).unwrap();
    assert_eq!(persist.drain().await, Ok(1), "the deadline passed");
    assert_eq!(done.await.unwrap(), Err(ItemTxnFailure::Lost));
    assert_eq!(ended(&mut end), PaymentOutcome::Unknown);
}
