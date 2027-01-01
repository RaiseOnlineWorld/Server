//! The owner's task: reservations, frozen objects, projections, the end of the server.

use super::*;

/// Whether `asked` has no answer although everything that can happen has happened.
async fn waits<T>(asked: &tokio::task::JoinHandle<T>) -> bool {
    tokio::time::sleep(SETTLED).await;
    !asked.is_finished()
}

/// `a_dropped_reply_does_not_lock_the_object`, `a_payment_of_a_player_in_transfer_is_refused_and_released`:
/// a payment that gets lost on its way, or finds nobody, ends the reservation at once.
#[tokio::test(start_paused = true)]
async fn a_payment_that_does_not_arrive_releases_the_clan() {
    let mut f = Fixture::new().await;
    let lost = f.donate(f.member, 100);
    drop(f.payment().await);
    assert_eq!(lost.await.unwrap(), Err(SocialRefusal::Busy));

    let nobody = f.donate(f.member, 100);
    let (_, payment) = f.payment().await;
    SocialInput::Pay(Box::new(payment)).absent();
    assert_eq!(nobody.await.unwrap(), Err(SocialRefusal::NotPlaying));

    let paid = f.donate(f.member, 100);
    let (by, payment) = f.payment().await;
    f.pay(by, payment).await;
    assert_eq!(paid.await.unwrap(), Ok(ClanAnswer::Done));
    assert_eq!(f.stored(f.member).await, (4_900, 100));
}

/// Two members at once: the second donation is judged on what the first one left.
#[tokio::test(start_paused = true)]
async fn changes_of_one_clan_run_one_after_the_other() {
    let mut f = Fixture::new().await;
    let first = f.donate(f.leader, 100);
    let (by, held) = f.payment().await;
    assert_eq!(by, f.leader);
    let second = f.donate(f.member, 50);
    assert!(waits(&second).await);
    assert!(
        f.wire.try_recv().is_err(),
        "the second payment is not asked for"
    );
    f.pay(by, held).await;
    assert_eq!(first.await.unwrap(), Ok(ClanAnswer::Done));
    let (by, payment) = f.payment().await;
    assert_eq!(by, f.member);
    f.pay(by, payment).await;
    assert_eq!(second.await.unwrap(), Ok(ClanAnswer::Done));
    assert_eq!(f.look().await.unwrap().clan.balances.gold, 150);
}

/// Two commands wait for one clan: both get their turn, in the order they came.
#[tokio::test(start_paused = true)]
async fn waiting_commands_for_one_clan_all_get_their_turn() {
    let mut f = Fixture::new().await;
    let first = f.donate(f.leader, 100);
    let (by, held) = f.payment().await;
    let leave = f.ask(f.member, ClanCommand::Leave);
    assert!(waits(&leave).await);
    let last = f.donate(f.scout, 10);
    assert!(waits(&last).await);
    f.pay(by, held).await;
    assert_eq!(first.await.unwrap(), Ok(ClanAnswer::Done));
    assert_eq!(leave.await.unwrap(), Ok(ClanAnswer::Done));
    let (by, payment) = f.payment().await;
    assert_eq!(by, f.scout);
    f.pay(by, payment).await;
    assert_eq!(last.await.unwrap(), Ok(ClanAnswer::Done));
    let seen = f.look().await.unwrap();
    assert_eq!((seen.members.len(), seen.clan.balances.gold), (2, 110));
    // Judged again when its turn comes: who left has no clan to give to.
    let gone = f.donate(f.member, 10);
    assert_eq!(gone.await.unwrap(), Err(SocialRefusal::NoClan));
}

#[tokio::test(start_paused = true)]
async fn a_slow_commit_does_not_block_a_read() {
    let f = Fixture::new().await;
    f.writes.forget_permits(Semaphore::MAX_PERMITS);
    let leaving = f.ask(f.member, ClanCommand::Leave);
    assert!(waits(&leaving).await);
    let seen = tokio::time::timeout(SETTLED, f.look()).await.unwrap();
    assert_eq!(
        seen.unwrap().members.len(),
        3,
        "memory does not run ahead of the database"
    );
    f.writes.add_permits(1);
    assert_eq!(leaving.await.unwrap(), Ok(ClanAnswer::Done));
    assert_eq!(f.look().await.unwrap().members.len(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_frozen_clan_refuses_and_recovers() {
    let mut f = Fixture::new().await;
    f.reads.forget_permits(Semaphore::MAX_PERMITS);
    let asked = f.donate(f.member, 100);
    let (_, payment) = f.payment().await;
    let waiting = f.donate(f.leader, 5);
    assert!(waits(&waiting).await);
    payment.ticket.end(PaymentOutcome::Unknown);
    assert_eq!(asked.await.unwrap(), Err(SocialRefusal::OutcomeUnknown));
    // Who waited is told, and so is who comes now; a question is answered.
    assert_eq!(waiting.await.unwrap(), Err(SocialRefusal::BeingChecked));
    let refused = f.donate(f.leader, 5);
    assert_eq!(refused.await.unwrap(), Err(SocialRefusal::BeingChecked));
    assert!(f.look().await.is_some());

    f.reads.add_permits(1);
    tokio::time::sleep(SETTLED).await;
    let paid = f.donate(f.leader, 5);
    let (by, payment) = f.payment().await;
    f.pay(by, payment).await;
    assert_eq!(paid.await.unwrap(), Ok(ClanAnswer::Done));
}

/// A disband whose answer is lost: the owner finds out that the clan is gone, and its members hear it.
#[tokio::test(start_paused = true)]
async fn an_unknown_disband_is_read_back() {
    let mut f = Fixture::new().await;
    f.characters.inject_txn_fault(TxnFault::LoseAnswer);
    let asked = f.ask(f.leader, ClanCommand::Disband);
    assert_eq!(asked.await.unwrap(), Err(SocialRefusal::OutcomeUnknown));
    tokio::time::sleep(SETTLED).await;
    assert!(f.look().await.is_none());
    let mut told = Vec::new();
    while let Ok(sent) = f.wire.try_recv() {
        if let SocialInput::Update(projection) = sent.input {
            assert_eq!(projection.take().1, SocialUpdate::Clan(None));
            told.push(sent.to);
        }
    }
    told.sort();
    assert_eq!(told, [f.leader, f.member, f.scout]);
    // K425 (b): the clan read back as gone is told to the event service, as a committed disband is.
    assert_eq!(f.disbands.try_recv(), Ok(f.clan));
    assert!(f.disbands.try_recv().is_err(), "told once");
}

/// K425 (b): a committed disband is told to the event service once, so that a running castle war frees the castle of
/// a disbanded owner. Vacuum guard: a refused disband tells nothing.
#[tokio::test(start_paused = true)]
async fn a_disband_is_told_to_the_event_service() {
    let mut f = Fixture::new().await;
    let refused = f.ask(f.member, ClanCommand::Disband);
    assert_eq!(refused.await.unwrap(), Err(SocialRefusal::NotAllowed));
    tokio::time::sleep(SETTLED).await;
    assert!(
        f.disbands.try_recv().is_err(),
        "vacuum guard: not disbanded"
    );
    let asked = f.ask(f.leader, ClanCommand::Disband);
    assert_eq!(asked.await.unwrap(), Ok(ClanAnswer::Done));
    tokio::time::sleep(SETTLED).await;
    assert!(f.look().await.is_none(), "the clan is gone");
    assert_eq!(f.disbands.try_recv(), Ok(f.clan));
    assert!(f.disbands.try_recv().is_err(), "told once");
}

#[tokio::test(start_paused = true)]
async fn only_the_leader_ends_the_clan_and_only_others_leave_it() {
    let f = Fixture::new().await;
    for (by, command, reason) in [
        (f.member, ClanCommand::Disband, SocialRefusal::NotAllowed),
        (f.leader, ClanCommand::Leave, SocialRefusal::LeaderStays),
    ] {
        let asked = f.ask(by, command);
        assert_eq!(asked.await.unwrap(), Err(reason));
    }
    let asked = f.ask(f.stranger, ClanCommand::Leave);
    assert_eq!(asked.await.unwrap(), Err(SocialRefusal::NoClan));
    let nothing = f.donate(f.member, 0);
    assert_eq!(nothing.await.unwrap(), Err(SocialRefusal::Invalid));
    assert_eq!(f.look().await.unwrap().members.len(), 3);
}

/// The next projection on the way to `who`.
async fn update(f: &mut Fixture, who: CharacterId) -> Projection {
    loop {
        let sent = f.wire.recv().await.unwrap();
        match sent.input {
            SocialInput::Update(projection) if sent.to == who => return projection,
            other => other.absent(),
        }
    }
}

/// The version and the clan of a projection of the clans.
fn clan_tag(projection: Projection) -> (u64, Option<Arc<ClanTag>>) {
    match projection.take() {
        (version, SocialUpdate::Clan(tag)) => (version, tag),
        other => panic!("not of the clans: {other:?}"),
    }
}

fn asker(character: CharacterId, admission: u64) -> Asker {
    Asker {
        character,
        admission: AdmissionId::new(admission),
    }
}

/// `kick_during_transfer_reaches_the_new_instance`, `a_kick_between_projection_and_admission_is_not_lost`:
/// a membership that ends while the player is between two instances. Nobody is there to hear it; the new
/// instance asks once the player is in, and the answer holds it.
#[tokio::test(start_paused = true)]
async fn a_change_between_two_instances_reaches_the_new_one() {
    let mut f = Fixture::new().await;
    let member = f.member;
    assert!(f.handle.entered(asker(member, 1)));
    let (first, tag) = clan_tag(update(&mut f, member).await);
    assert_eq!(tag.map(|tag| tag.id), Some(f.clan));

    let left = f.ask(f.member, ClanCommand::Leave);
    let missed = update(&mut f, member).await;
    SocialInput::Update(missed).absent();
    assert_eq!(left.await.unwrap(), Ok(ClanAnswer::Done));
    // Absent is no loss: it is not sent again and again to a player that does not play. What follows the
    // projection is the clan's line about the leave, once to every member of the clan as it was before (the
    // owner computes what it tells before memory follows the leave, and sends it after the projection).
    tokio::time::sleep(REPAIRED).await;
    let left = ClanEvent::Line {
        kind: ro_protocol::enums::EPlayerStateMessageType::ClanLeft,
        name: "member_hero".to_owned(),
    };
    let mut told: Vec<(CharacterId, ClanEvent)> = std::iter::from_fn(|| f.wire.try_recv().ok())
        .map(|sent| match sent.input {
            SocialInput::Event(SocialEvent::Clan(event)) => (sent.to, event),
            other => panic!(
                "only the line of the leave, got {other:?} for {:?}",
                sent.to
            ),
        })
        .collect();
    told.sort_by_key(|(to, _)| *to);
    let mut expected = vec![
        (f.leader, left.clone()),
        (member, left.clone()),
        (f.scout, left),
    ];
    expected.sort_by_key(|(to, _)| *to);
    assert_eq!(told, expected);

    assert!(f.handle.entered(asker(f.member, 2)));
    let (second, tag) = clan_tag(update(&mut f, member).await);
    assert_eq!(tag, None);
    assert!(second > first, "newer than what the old instance knew");
}

/// K306 (4): a GM's nation change ended the membership in its own transaction (`ro_db` identity, as a leave
/// ends it); the server tells the owner, which tells it as a leave: the clan's line to every member as it was
/// before, the member's socket that it left, its instance that it has no clan, and memory is what the repository
/// holds. A second word, or one about a character that is no member, only reads the clan again.
#[tokio::test(start_paused = true)]
async fn a_member_moved_to_the_other_nation_is_told_as_a_leave() {
    let mut f = Fixture::new().await;
    let member = f.member;
    assert!(f.handle.entered(asker(member, 1)));
    let (_, tag) = clan_tag(update(&mut f, member).await);
    assert_eq!(
        tag.map(|tag| tag.id),
        Some(f.clan),
        "vacuum guard: the member is in the clan"
    );
    assert_eq!(f.look().await.unwrap().members.len(), 3);
    assert!(f.told().is_empty());

    // What the identity transaction wrote.
    let leave = ClanChange::Leave {
        clan: f.clan,
        member,
    };
    f.clans.commit(&ClanRecord::of(leave, at())).await.unwrap();
    f.done(member, ClanCommand::LeftWithNation(f.clan)).await;
    tokio::time::sleep(SETTLED).await;
    let mut lines = Vec::new();
    let mut tags = Vec::new();
    while let Ok(sent) = f.wire.try_recv() {
        match sent.input {
            SocialInput::Event(SocialEvent::Clan(event)) => lines.push((sent.to, event)),
            SocialInput::Update(projection) => tags.push((sent.to, clan_tag(projection).1)),
            other => panic!("{other:?} for {:?}", sent.to),
        }
    }
    let left = ClanEvent::Line {
        kind: ro_protocol::enums::EPlayerStateMessageType::ClanLeft,
        name: "member_hero".to_owned(),
    };
    let mut expected = vec![
        (f.leader, left.clone()),
        (member, left.clone()),
        (f.scout, left),
    ];
    expected.sort_by_key(|(to, _)| *to);
    lines.sort_by_key(|(to, _)| *to);
    assert_eq!(lines, expected);
    assert_eq!(tags, [(member, None)]);
    assert_eq!(f.told(), [(member, "left")]);
    let stored = f.clans.read(f.clan).await.unwrap();
    let seen = f.look().await;
    assert_eq!(seen.as_deref(), stored.as_ref(), "memory and repository");
    let members: Vec<CharacterId> = seen
        .iter()
        .flat_map(|s| &s.members)
        .map(|m| m.character)
        .collect();
    assert_eq!(members.len(), 2);
    assert!(!members.contains(&member));

    // Told twice, or about a stranger: the clan is read again (projections of the same clan), nobody hears a
    // line or a socket word.
    for by in [member, f.stranger] {
        f.done(by, ClanCommand::LeftWithNation(f.clan)).await;
        tokio::time::sleep(SETTLED).await;
    }
    let mut again = Vec::new();
    while let Ok(sent) = f.wire.try_recv() {
        match sent.input {
            SocialInput::Update(projection) => {
                again.push((sent.to, clan_tag(projection).1.map(|tag| tag.id)));
            }
            other => panic!("only projections, got {other:?} for {:?}", sent.to),
        }
    }
    assert!(
        again
            .iter()
            .all(|(to, clan)| *to != member && *clan == Some(f.clan)),
        "{again:?}"
    );
    assert!(f.told().is_empty());
    let stored = f.clans.read(f.clan).await.unwrap();
    assert_eq!(f.look().await.as_deref(), stored.as_ref());
}

/// `a_lagged_projection_resyncs`: an update that a full queue dropped is sent again until it arrives.
#[tokio::test(start_paused = true)]
async fn a_lost_projection_is_sent_again_until_it_arrives() {
    let mut f = Fixture::new().await;
    let member = f.member;
    assert!(f.handle.entered(asker(member, 1)));
    for _ in 0..3 {
        drop(update(&mut f, member).await);
    }
    let (_, tag) = clan_tag(update(&mut f, member).await);
    assert_eq!(tag.map(|tag| tag.id), Some(f.clan));
    tokio::time::sleep(REPAIRED).await;
    assert!(f.wire.try_recv().is_err(), "it arrived: nothing more");
}

/// A client's request that is refused is answered to the admission that sent it.
#[tokio::test(start_paused = true)]
async fn a_refusal_goes_back_to_the_asking_admission() {
    let mut f = Fixture::new().await;
    assert!(Port::send(
        &f.handle,
        asker(f.stranger, 7),
        ClanCommand::Leave
    ));
    let sent = f.wire.recv().await.unwrap();
    assert_eq!(
        (sent.to, sent.admission),
        (f.stranger, Some(AdmissionId::new(7)))
    );
    assert!(matches!(
        sent.input,
        SocialInput::Refused(SocialRefusal::NoClan)
    ));
}

/// K94: the owners end before the instances and the writer.
#[tokio::test(start_paused = true)]
async fn shutdown_waits_for_a_running_clan_commit() {
    let f = Fixture::new().await;
    f.writes.forget_permits(Semaphore::MAX_PERMITS);
    let leaving = f.ask(f.member, ClanCommand::Leave);
    assert!(waits(&leaving).await);
    let handle = f.handle.clone();
    let stopped = tokio::spawn(async move { handle.stop().await });
    assert!(waits(&stopped).await, "a commit runs");
    let late = f.donate(f.leader, 5);
    assert_eq!(late.await.unwrap(), Err(SocialRefusal::Closing));
    f.writes.add_permits(1);
    stopped.await.unwrap();
    assert_eq!(leaving.await.unwrap(), Ok(ClanAnswer::Done));
    let stored = f.clans.read(f.clan).await.unwrap().unwrap();
    assert_eq!(stored.members.len(), 2);
}
