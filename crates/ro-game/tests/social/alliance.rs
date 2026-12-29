//! The cape and the one ally of a clan, the lists of the windows, and what the clan sockets are told
//! (Phase 6 Tasks 11 and 13).

use super::clan::newcomer;
use super::*;
use ro_game::social::clan::{ClanQuery, NewsKind};

/// Costs 60 gold, for a clan of any grade of nation 1.
const CAPE: i16 = 101;
/// The same from grade 1 on.
const HIGH_CAPE: i16 = 102;
/// The client's row names no price.
const UNPRICED_CAPE: i16 = 103;
/// Costs 60 gold, for nation 2.
const OTHER_CAPE: i16 = 1;

pub(super) fn capes() -> [(i16, ClanCape); 4] {
    let gold = ClanCape {
        required_grade: 0,
        price: 60,
        pay_type: SpinBoardPriceType::PriceGold,
    };
    let high = ClanCape {
        required_grade: 1,
        ..gold
    };
    let unpriced = ClanCape {
        price: 0,
        pay_type: SpinBoardPriceType::PriceNone,
        ..gold
    };
    [
        (CAPE, gold),
        (HIGH_CAPE, high),
        (UNPRICED_CAPE, unpriced),
        (OTHER_CAPE, gold),
    ]
}

const WEEK: Duration = Duration::from_secs(7 * 24 * 3_600);

impl Fixture {
    async fn ally(&self, clan: ClanId) -> Option<ClanId> {
        let stored = self.clans.read(clan).await.unwrap().unwrap();
        let seen = self.handle.ask(self.leader, ClanCommand::Look(clan)).await;
        let parent = stored.clan.alliance_parent;
        let stored = ClanAnswer::Clan(Some(Arc::new(stored)));
        assert_eq!(seen, Ok(stored), "memory and repository");
        parent
    }

    /// The Wolves ask the Bears, whose leader is the scout, and those accept.
    async fn allied(&self) {
        self.done(self.leader, ClanCommand::AskAlly(self.scout))
            .await;
        self.done(self.scout, accept(self.clan)).await;
    }

    /// Whom the sockets were told something since the last look, and what.
    pub(super) fn told(&mut self) -> Vec<(CharacterId, &'static str)> {
        let mut told = Vec::new();
        while let Ok(news) = self.news.try_recv() {
            let kind = match news.kind {
                NewsKind::Kicked(_) => "kicked",
                NewsKind::RankChanged(_) => "rank",
                NewsKind::Joined(_) => "joined",
                NewsKind::Left(_) => "left",
                NewsKind::Described(_) => "described",
                NewsKind::Invited { .. } => "invited",
                NewsKind::AllyAsked { .. } => "ally asked",
                NewsKind::BankClosed => "bank closed",
            };
            told.push((news.to, kind));
        }
        told
    }

    async fn found(&self, by: CharacterId, query: ClanQuery) -> Vec<ClanId> {
        match self.handle.ask(by, ClanCommand::List(query)).await {
            Ok(ClanAnswer::Clans(clans)) => clans.iter().map(|state| state.clan.id).collect(),
            other => panic!("no list: {other:?}"),
        }
    }
}

fn accept(parent: ClanId) -> ClanCommand {
    ClanCommand::AnswerAlly {
        parent,
        accept: true,
    }
}

/// `cape_is_paid_once`: at the price of the content, out of the clan's balance, by the leader.
#[tokio::test(start_paused = true)]
async fn a_cape_is_paid_once() {
    let mut f = Fixture::new().await;
    let poor = f.refused(f.leader, ClanCommand::BuyCape(CAPE)).await;
    assert_eq!(poor, SocialRefusal::ClanTooPoor);
    let gift = f.donate(f.leader, 100);
    let (by, payment) = f.payment().await;
    f.pay(by, payment).await;
    assert_eq!(gift.await.unwrap(), Ok(ClanAnswer::Done));
    for (by, cape, reason) in [
        (f.member, CAPE, SocialRefusal::NotAllowed),
        (f.leader, HIGH_CAPE, SocialRefusal::GradeTooLow),
        (f.leader, UNPRICED_CAPE, SocialRefusal::NoSuchCape),
        (f.leader, OTHER_CAPE, SocialRefusal::NoSuchCape),
        (f.leader, 999, SocialRefusal::NoSuchCape),
    ] {
        assert_eq!(f.refused(by, ClanCommand::BuyCape(cape)).await, reason);
    }
    let _ = f.events();
    let first = f.ask(f.leader, ClanCommand::BuyCape(CAPE));
    let second = f.ask(f.leader, ClanCommand::BuyCape(CAPE));
    let answers = [first.await.unwrap(), second.await.unwrap()];
    let bought = answers.iter().filter(|a| a.is_ok()).count();
    assert_eq!(bought, 1, "{answers:?}");
    // P9-425: every member hears it once (text ours, `guessed`).
    let cape = ClanEvent::Word("Your clan has a new cape.");
    let heard = f.events().into_iter().filter(|(_, event)| *event == cape);
    assert_eq!(heard.count(), 3);
    let clan = f.clans.read(f.clan).await.unwrap().unwrap();
    assert_eq!(
        (clan.clan.cape_id, clan.clan.balances.gold),
        (Some(CAPE), 40)
    );
    assert_eq!(f.look().await.unwrap().as_ref(), &clan);
    let again = f.refused(f.leader, ClanCommand::BuyCape(CAPE)).await;
    assert_eq!(again, SocialRefusal::HasCape);
}

/// Phase 8 Task 22: a reload of the content reaches the owner of the clans before its next command. Before it
/// the cape costs 60 and the higher one wants grade 1; after it the higher one wants grade 0 and costs 25.
#[tokio::test(start_paused = true)]
async fn a_cape_after_a_reload_costs_what_the_new_content_says() {
    let mut f = Fixture::new().await;
    let gift = f.donate(f.leader, 100);
    let (by, payment) = f.payment().await;
    f.pay(by, payment).await;
    assert_eq!(gift.await.unwrap(), Ok(ClanAnswer::Done));
    // The rows of the start.
    f.done(f.leader, ClanCommand::BuyCape(CAPE)).await;
    let high = f.refused(f.leader, ClanCommand::BuyCape(HIGH_CAPE)).await;
    assert_eq!(high, SocialRefusal::GradeTooLow);
    let clan = f.clans.read(f.clan).await.unwrap().unwrap();
    assert_eq!(
        (clan.clan.cape_id, clan.clan.balances.gold),
        (Some(CAPE), 40)
    );
    let edited = capes().map(|(id, cape)| {
        if id == HIGH_CAPE {
            let cheap = ClanCape {
                required_grade: 0,
                price: 25,
                ..cape
            };
            (id, cheap)
        } else {
            (id, cape)
        }
    });
    f.content
        .replace(content_of(edited, super::building::buildings()))
        .unwrap();
    f.done(f.leader, ClanCommand::BuyCape(HIGH_CAPE)).await;
    let clan = f.clans.read(f.clan).await.unwrap().unwrap();
    assert_eq!(
        (clan.clan.cape_id, clan.clan.balances.gold),
        (Some(HIGH_CAPE), 15)
    );
    assert_eq!(f.look().await.unwrap().as_ref(), &clan);
}

/// Both leaders agree; a question is answered once and in its 30 seconds, only by who was asked.
#[tokio::test(start_paused = true)]
async fn an_alliance_needs_both_leaders() {
    let mut f = Fixture::new().await;
    let bears = f.second_clan().await;
    f.told();
    for (by, to, reason) in [
        (f.member, f.scout, SocialRefusal::NotAllowed),
        (f.leader, f.stranger, SocialRefusal::NotALeader),
        (f.leader, f.member, SocialRefusal::Invalid),
        (f.stranger, f.leader, SocialRefusal::NoClan),
    ] {
        assert_eq!(f.refused(by, ClanCommand::AskAlly(to)).await, reason);
    }
    let unasked = f.refused(f.scout, accept(f.clan)).await;
    assert_eq!(unasked, SocialRefusal::NoRequest);

    let ask = ClanCommand::AskAlly(f.scout);
    f.done(f.leader, ask.clone()).await;
    assert_eq!(f.told(), [(f.scout, "ally asked")]);
    let twice = f.refused(f.leader, ask.clone()).await;
    assert_eq!(twice, SocialRefusal::AskedAlready);
    // Who asked cannot answer for the other clan.
    let own = f.refused(f.leader, accept(f.clan)).await;
    assert_eq!(own, SocialRefusal::NoRequest);
    f.clock.advance(Duration::from_secs(30));
    let late = f.refused(f.scout, accept(f.clan)).await;
    assert_eq!(late, SocialRefusal::NoRequest);

    f.done(f.leader, ask.clone()).await;
    let no = ClanCommand::AnswerAlly {
        parent: f.clan,
        accept: false,
    };
    f.done(f.scout, no).await;
    let after = f.refused(f.scout, accept(f.clan)).await;
    assert_eq!(after, SocialRefusal::NoRequest);
    assert_eq!(f.ally(bears).await, None);

    f.done(f.leader, ask).await;
    f.done(f.scout, accept(f.clan)).await;
    assert_eq!(f.ally(bears).await, Some(f.clan));
    assert_eq!(f.ally(f.clan).await, None, "the one that leads");
    for (by, other) in [(f.leader, bears), (f.scout, f.clan)] {
        assert_eq!(f.found(by, ClanQuery::Ally).await, [other]);
    }
}

/// `a_second_ally_is_refused`, `an_alliance_never_forms_a_cycle`, `disband_with_an_ally_is_refused`.
#[tokio::test(start_paused = true)]
async fn a_clan_has_one_ally_and_never_itself() {
    let mut f = Fixture::new().await;
    let bears = f.second_clan().await;
    // Both ask each other; the first yes ends the other question.
    f.done(f.leader, ClanCommand::AskAlly(f.scout)).await;
    f.done(f.scout, ClanCommand::AskAlly(f.leader)).await;
    f.done(f.scout, accept(f.clan)).await;
    let other_way = f.refused(f.leader, accept(bears)).await;
    assert_eq!(other_way, SocialRefusal::NoRequest);
    for (by, to) in [(f.leader, f.scout), (f.scout, f.leader)] {
        let more = f.refused(by, ClanCommand::AskAlly(to)).await;
        assert_eq!(more, SocialRefusal::HasAlly);
        let end = f.refused(by, ClanCommand::Disband).await;
        assert_eq!(end, SocialRefusal::HasAlly);
    }
    assert_eq!(f.ally(bears).await, Some(f.clan));
}

/// `a_week_without_a_new_ally`, for both clans, whichever ended it.
#[tokio::test(start_paused = true)]
async fn after_an_alliance_both_clans_wait_a_week() {
    let mut f = Fixture::new().await;
    let bears = f.second_clan().await;
    f.allied().await;
    let by_member = f.refused(f.member, ClanCommand::EndAlly(None)).await;
    assert_eq!(by_member, SocialRefusal::NotAllowed);
    // The Wolves lead and have themselves as the clan they name.
    let wrong = f
        .refused(f.leader, ClanCommand::EndAlly(Some(f.clan)))
        .await;
    assert_eq!(wrong, SocialRefusal::NoAlly);
    f.done(f.leader, ClanCommand::EndAlly(Some(bears))).await;
    assert_eq!(f.ally(bears).await, None);
    assert_eq!(f.ally(f.clan).await, None);
    let none = f.refused(f.scout, ClanCommand::EndAlly(None)).await;
    assert_eq!(none, SocialRefusal::NoAlly);
    f.clock.advance(WEEK - Duration::from_secs(1));
    for (by, to) in [(f.leader, f.scout), (f.scout, f.leader)] {
        let early = f.refused(by, ClanCommand::AskAlly(to)).await;
        assert_eq!(early, SocialRefusal::AllyWaits);
    }
    f.clock.advance(Duration::from_secs(1));
    f.allied().await;
    f.done(f.scout, ClanCommand::EndAlly(None)).await;
    assert_eq!(f.ally(bears).await, None);
}

/// Phase 6 T13, carried as B-2 (P9-415) to Phase 7 Task 23a: while a castle war runs no alliance is formed,
/// accepted or ended; the director tells the clans' owner when the war begins and ends.
#[tokio::test(start_paused = true)]
async fn alliances_do_not_change_while_a_castle_war_runs() {
    let mut f = Fixture::new().await;
    let bears = f.second_clan().await;
    let war = |running| ClanCommand::CastleWar { running };
    f.done(f.leader, ClanCommand::AskAlly(f.scout)).await;
    f.done(f.leader, war(true)).await;
    let accepted = f.refused(f.scout, accept(f.clan)).await;
    assert_eq!(accepted, SocialRefusal::CastleWarRuns);
    let asked = f.refused(f.scout, ClanCommand::AskAlly(f.leader)).await;
    assert_eq!(asked, SocialRefusal::CastleWarRuns);
    f.done(f.leader, war(false)).await;
    f.done(f.scout, accept(f.clan)).await;
    assert_eq!(
        f.ally(bears).await,
        Some(f.clan),
        "vacuum guard: allied after the war"
    );
    f.done(f.leader, war(true)).await;
    let ended = f.refused(f.leader, ClanCommand::EndAlly(None)).await;
    assert_eq!(ended, SocialRefusal::CastleWarRuns);
    f.done(f.leader, war(false)).await;
    f.done(f.leader, ClanCommand::EndAlly(None)).await;
    assert_eq!(f.ally(bears).await, None);
}

/// The client forgets or takes over its clan only when it is told.
#[tokio::test(start_paused = true)]
async fn the_sockets_hear_who_is_in_a_clan_and_who_is_not() {
    let mut f = Fixture::new().await;
    f.second_clan().await;
    assert_eq!(f.told(), [(f.scout, "left"), (f.scout, "joined")]);
    let invite = ClanCommand::Invite {
        to: Box::new(newcomer(f.stranger, "stranger")),
        by_socket: true,
    };
    f.events();
    f.done(f.leader, invite).await;
    assert_eq!(f.told(), [(f.stranger, "invited")]);
    assert!(f.events().is_empty(), "not in the zone as well");
    f.done(f.stranger, ClanCommand::AcceptInvite(f.leader))
        .await;
    assert_eq!(f.told(), [(f.stranger, "joined")]);
    let terms = Recruitment {
        description: "we".to_owned(),
        ..Recruitment::default()
    };
    f.done(f.leader, ClanCommand::Recruit(terms)).await;
    let mut told = f.told();
    told.sort_unstable();
    let mut everybody = [f.leader, f.member, f.stranger].map(|to| (to, "described"));
    everybody.sort_unstable();
    assert_eq!(told, everybody);
    f.done(f.member, ClanCommand::Leave).await;
    assert_eq!(f.told(), [(f.member, "left")]);
}

#[tokio::test(start_paused = true)]
async fn the_windows_list_clans_and_applications() {
    let mut f = Fixture::new().await;
    let bears = f.second_clan().await;
    let terms = Recruitment {
        minimum_level: 10,
        ..Recruitment::default()
    };
    f.done(f.scout, ClanCommand::Recruit(terms)).await;
    let named = |text: &str| ClanQuery::Named(text.to_owned());
    assert_eq!(f.found(f.stranger, named("WOL")).await, [f.clan]);
    assert_eq!(f.found(f.stranger, named("")).await, [f.clan, bears]);
    assert!(f.found(f.stranger, named("fox")).await.is_empty());
    // P9-422: a search text longer than the longest name (21 letters, C2) is not folded against every
    // clan; it finds nothing.
    assert_eq!(f.found(f.stranger, named(&"w".repeat(21))).await, []);
    assert!(
        f.found(f.stranger, named(&"wolves".repeat(4)))
            .await
            .is_empty()
    );
    let open = |level| ClanQuery::Open {
        grade: 0,
        level,
        points: 0,
    };
    assert_eq!(f.found(f.stranger, open(9)).await, [f.clan]);
    assert_eq!(f.found(f.stranger, open(10)).await, [f.clan, bears]);
    assert_eq!(f.found(f.stranger, open(0)).await, [f.clan, bears]);
    // Nobody gave points: the older clan first.
    assert_eq!(
        f.found(f.stranger, ClanQuery::Ranking).await,
        [f.clan, bears]
    );
    assert!(f.found(f.stranger, ClanQuery::Ally).await.is_empty());

    let ask = ClanCommand::Apply {
        clan: f.clan,
        applicant: Box::new(newcomer(f.stranger, "stranger")),
    };
    f.done(f.stranger, ask).await;
    let asked = f.handle.ask(f.stranger, ClanCommand::Asked).await;
    assert_eq!(
        asked,
        Ok(ClanAnswer::Asked(vec![(f.clan, "Wolves".to_owned())]))
    );
    let waiting = |by| f.handle.ask(by, ClanCommand::Applications);
    let Ok(ClanAnswer::Applications(open)) = waiting(f.leader).await else {
        panic!("no applications");
    };
    let who: Vec<_> = open.iter().map(|entry| entry.character).collect();
    assert_eq!(who, [f.stranger]);
    assert_eq!(waiting(f.member).await, Err(SocialRefusal::NotAllowed));
    let cancel = ClanCommand::CancelApplication(f.clan);
    f.done(f.stranger, cancel.clone()).await;
    assert_eq!(
        waiting(f.leader).await,
        Ok(ClanAnswer::Applications(vec![]))
    );
    let again = f.refused(f.stranger, cancel).await;
    assert_eq!(again, SocialRefusal::NoRequest);
}

/// `cape_reaches_a_late_joiner`: the cape and the alliance are part of what every player holds of its clan,
/// from which the record for a new observer is made.
#[tokio::test(start_paused = true)]
async fn a_player_holds_the_cape_and_the_alliance_of_its_clan() {
    let mut w = super::whole::Whole::new(|f| f.member).await;
    w.f.second_clan().await;
    let inside = Asker {
        character: w.f.member,
        admission: ADMISSION,
    };
    assert!(w.f.handle.entered(inside));
    let gift = w.f.donate(w.f.member, 60);
    w.run().await;
    assert_eq!(gift.await.unwrap(), Ok(ClanAnswer::Done));
    w.f.done(w.f.leader, ClanCommand::BuyCape(CAPE)).await;
    w.f.allied().await;
    w.run().await;
    let hero = w.stage.hero;
    let clan = w.stage.instance.player(hero).unwrap().player.clan.clone();
    let clan = clan.unwrap();
    assert_eq!((clan.cape, clan.alliance), (Some(CAPE), Some(w.f.clan)));
}
