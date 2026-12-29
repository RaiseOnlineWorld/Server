//! The whole way of a payment: a request that comes over a socket, the owner, the instance, the
//! persistence writer, the repository, and back.

use super::*;

/// The owner, the player's instance and the writer, driven together.
pub(super) struct Whole {
    pub f: Fixture,
    pub stage: Stage,
    /// Every clan event the owner sent, to whom, in order (P9-425).
    pub heard: Vec<(CharacterId, ClanEvent)>,
}

impl Whole {
    pub async fn new(who: impl Fn(&Fixture) -> CharacterId) -> Self {
        Self::with(|rules| rules, who, &[]).await
    }

    /// With the rules `change` makes of the usual ones, and `items` in the player's bag.
    pub async fn with(
        change: impl FnOnce(ClanRules) -> ClanRules,
        who: impl Fn(&Fixture) -> CharacterId,
        items: &[(u16, ItemInstance)],
    ) -> Self {
        let f = Fixture::with(change).await;
        let (persist, _writer) = spawn_writer_with(
            f.characters.clone(),
            f.characters.clone(),
            f.commits.clone(),
            PersistConfig::default(),
            f.clock.clone() as Arc<dyn Clock>,
        );
        let who = who(&f);
        let stage = Stage::new(persist, f.clock.clone(), who, items, Arc::new(NoTransfers));
        Self {
            f,
            stage,
            heard: Vec::new(),
        }
    }

    /// Lets everything happen that can.
    pub async fn run(&mut self) {
        for _ in 0..8 {
            tokio::time::sleep(SETTLED).await;
            while let Ok(sent) = self.f.wire.try_recv() {
                if let SocialInput::Event(SocialEvent::Clan(event)) = &sent.input {
                    self.heard.push((sent.to, event.clone()));
                }
                if sent.to == self.stage.who {
                    self.stage
                        .give(sent.admission.unwrap_or(ADMISSION), sent.input);
                } else {
                    sent.input.absent();
                }
            }
            self.stage.tick();
        }
    }
}

/// How a commit of the database ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    Commits,
    Refuses,
    /// Written, but the answer is lost.
    LosesTheAnswer,
    /// Not written, and the answer is lost.
    LosesTheRecord,
}

/// `unknown_clan_commit_rereads_balance_and_roster`, and the two known ends: the gold is with the player
/// or with the clan, never with both and never with neither, whatever the commit did.
#[tokio::test(start_paused = true)]
async fn a_donation_over_a_socket_moves_the_gold_once_however_it_ends() {
    for end in [
        End::Commits,
        End::Refuses,
        End::LosesTheAnswer,
        End::LosesTheRecord,
    ] {
        let mut w = Whole::new(|f| f.member).await;
        match end {
            End::Commits => {}
            End::Refuses => w.f.characters.inject_txn_fault(TxnFault::Refuse),
            End::LosesTheAnswer => w.f.characters.inject_txn_fault(TxnFault::LoseAnswer),
            End::LosesTheRecord => w.f.commits.loses.store(true, Ordering::SeqCst),
        }
        let asked = w.f.donate(w.f.member, 300);
        w.run().await;
        let answer = asked.await.unwrap();

        let moved = matches!(end, End::Commits | End::LosesTheAnswer);
        let (gold, clan) = if moved { (4_700, 300) } else { (5_000, 0) };
        assert_eq!(w.f.stored(w.f.member).await, (gold, clan), "{end:?}");
        // The owner knows what the database holds, the donated total included.
        let seen = w.f.look().await.unwrap();
        assert_eq!(seen.clan.balances.gold, clan, "{end:?}");
        let donor = seen.members.iter().find(|m| m.character == w.f.member);
        assert_eq!(donor.unwrap().donated.gold, clan, "{end:?}");
        match end {
            End::Commits => {
                assert_eq!(answer, Ok(ClanAnswer::Done));
                assert_eq!(w.stage.state().0, 4_700);
            }
            End::Refuses => {
                assert!(
                    matches!(answer, Err(SocialRefusal::Conflict(_))),
                    "{answer:?}"
                );
                assert_eq!(w.stage.state().0, 5_000);
                assert!(!w.stage.is_busy(), "the gold is free again");
            }
            End::LosesTheAnswer | End::LosesTheRecord => {
                assert_eq!(answer, Err(SocialRefusal::OutcomeUnknown), "{end:?}");
                // K145: the player leaves and loads the truth.
                assert_eq!(w.stage.instance.player_count(), 0, "{end:?}");
            }
        }
    }
}

/// After a refused donation the clan is free: the next one goes through.
#[tokio::test(start_paused = true)]
async fn a_refused_donation_can_be_made_again() {
    let mut w = Whole::new(|f| f.member).await;
    w.f.characters.inject_txn_fault(TxnFault::Refuse);
    let first = w.f.donate(w.f.member, 300);
    w.run().await;
    assert!(first.await.unwrap().is_err());
    let second = w.f.donate(w.f.member, 200);
    w.run().await;
    assert_eq!(second.await.unwrap(), Ok(ClanAnswer::Done));
    assert_eq!(w.f.stored(w.f.member).await, (4_800, 200));
}

/// More than the player holds never leaves the instance: nothing is written.
#[tokio::test(start_paused = true)]
async fn a_donation_above_the_gold_is_refused_and_released() {
    let mut w = Whole::new(|f| f.member).await;
    let too_much = w.f.donate(w.f.member, 5_001);
    w.run().await;
    assert_eq!(too_much.await.unwrap(), Err(SocialRefusal::NotEnoughGold));
    let all = w.f.donate(w.f.member, 5_000);
    w.run().await;
    assert_eq!(all.await.unwrap(), Ok(ClanAnswer::Done));
    assert_eq!(w.f.stored(w.f.member).await, (0, 5_000));
}

fn draft(name: &str) -> ClanCommand {
    ClanCommand::Create(ClanDraft {
        name: name.to_owned(),
        symbol: 1,
        recruitment: Recruitment::default(),
    })
}

/// A new clan: the gold and the clan come together or not at all. Its number is known only to the
/// database, so the owner reads it back; after a lost answer it finds the clan through its founder.
#[tokio::test(start_paused = true)]
async fn a_founder_pays_once_and_sees_the_clan() {
    for lost in [false, true] {
        let mut w = Whole::new(|f| f.stranger).await;
        if lost {
            w.f.characters.inject_txn_fault(TxnFault::LoseAnswer);
        }
        let asked = w.f.ask(w.f.stranger, draft("Bears"));
        w.run().await;
        let answer = asked.await.unwrap();
        let stored = w.f.clans.clan_of(w.f.stranger).await.unwrap().unwrap();
        let id = stored.clan.id;
        assert_eq!(w.f.stored(w.f.stranger).await.0, START_GOLD - CLAN_COST);
        let seen = w.f.handle.ask(w.f.leader, ClanCommand::Look(id)).await;
        assert_eq!(seen, Ok(ClanAnswer::Clan(Some(Arc::new(stored)))));
        if lost {
            assert_eq!(answer, Err(SocialRefusal::OutcomeUnknown));
            assert_eq!(w.stage.instance.player_count(), 0);
        } else {
            assert_eq!(answer, Ok(ClanAnswer::Founded(id)));
            let tag = w.stage.instance.clan_of(w.f.stranger);
            assert_eq!(tag.map(|tag| tag.name.as_str()), Some("Bears"));
        }
        let again = w.f.ask(w.f.stranger, draft("Foxes"));
        w.run().await;
        assert_eq!(again.await.unwrap(), Err(SocialRefusal::HasClan));
    }
}

#[tokio::test(start_paused = true)]
async fn a_clan_name_has_its_letters_and_one_owner() {
    let f = Fixture::new().await;
    for (name, reason) in [
        ("Be", SocialRefusal::BadName),
        ("Bearsbearsbearsbearsbe", SocialRefusal::BadName),
        (" Bears", SocialRefusal::BadName),
        ("WOLVES", SocialRefusal::NameTaken),
    ] {
        let asked = f.ask(f.stranger, draft(name));
        assert_eq!(asked.await.unwrap(), Err(reason), "{name}");
    }
    assert_eq!(f.clans.load_all().await.unwrap().len(), 1);
}
