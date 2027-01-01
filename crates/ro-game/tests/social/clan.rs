//! Membership, ranks and the bank of a clan (Phase 6 Tasks 10 and 12), asked of the running owner. After
//! every step the owner's memory must be what the repository holds.

use super::whole::Whole;
use super::*;
use ro_db::clan::ClanAuthority;

use ro_protocol::enums::EPlayerStateMessageType as LineKind;

pub(super) fn newcomer(character: CharacterId, name: &str) -> Newcomer {
    Newcomer {
        character,
        name: format!("{name}_hero"),
        nation: 1,
        class: 101,
        level: 1,
        awake_level: 0,
        battle_points: START_POINTS,
        battle_points_monthly: 0,
    }
}

fn invite(to: Newcomer) -> ClanCommand {
    ClanCommand::Invite {
        to: Box::new(to),
        by_socket: false,
    }
}

fn id(character: CharacterId) -> MemberRef {
    MemberRef::Id(character)
}

impl Fixture {
    pub(super) async fn done(&self, by: CharacterId, command: ClanCommand) {
        let what = format!("{command:?}");
        let answer = self.ask(by, command).await.unwrap();
        assert_eq!(answer, Ok(ClanAnswer::Done), "{what}");
    }

    pub(super) async fn refused(&self, by: CharacterId, command: ClanCommand) -> SocialRefusal {
        let what = format!("{command:?}");
        match self.ask(by, command).await.unwrap() {
            Err(reason) => reason,
            Ok(answer) => panic!("{what} was carried out: {answer:?}"),
        }
    }

    /// The members with their ranks, once memory and repository were found to agree.
    async fn ranks(&self) -> Vec<(CharacterId, ClanAuthority)> {
        let stored = self.clans.read(self.clan).await.unwrap();
        let seen = self.look().await;
        assert_eq!(seen.as_deref(), stored.as_ref(), "memory and repository");
        let members = stored.into_iter().flat_map(|state| state.members);
        members.map(|m| (m.character, m.authority)).collect()
    }

    /// The clan events sent since the last look, in order; what else was sent arrives.
    pub(super) fn events(&mut self) -> Vec<(CharacterId, ClanEvent)> {
        let mut events = Vec::new();
        while let Ok(sent) = self.wire.try_recv() {
            match sent.input {
                SocialInput::Event(SocialEvent::Clan(event)) => events.push((sent.to, event)),
                other => other.absent(),
            }
        }
        events
    }

    /// The scout leaves and founds "Bears".
    pub(super) async fn second_clan(&mut self) -> ClanId {
        self.done(self.scout, ClanCommand::Leave).await;
        let founding = self.ask(
            self.scout,
            ClanCommand::Create(ClanDraft {
                name: "Bears".to_owned(),
                symbol: 1,
                recruitment: Recruitment::default(),
            }),
        );
        let (by, payment) = self.payment().await;
        self.pay(by, payment).await;
        let Ok(ClanAnswer::Founded(id)) = founding.await.unwrap() else {
            panic!("no second clan");
        };
        // Its row is read back after the commit.
        tokio::time::sleep(SETTLED).await;
        id
    }
}

fn line(kind: LineKind, name: &str) -> ClanEvent {
    ClanEvent::Line {
        kind,
        name: format!("{name}_hero"),
    }
}

/// `create_takes_the_gold_once` is `a_founder_pays_once_and_sees_the_clan`. K401 (2), P9-267: a founder needs
/// no level (the client, the official clan guide F 16730 and the guide copy name none), only the price: the
/// founding goes straight to the gold.
#[tokio::test(start_paused = true)]
async fn a_founder_needs_no_level() {
    let mut f = Fixture::new().await;
    let draft = ClanCommand::Create(ClanDraft {
        name: "Bears".to_owned(),
        symbol: 1,
        recruitment: Recruitment::default(),
    });
    let _asked = f.ask(f.stranger, draft);
    assert_eq!(f.payment().await.0, f.stranger, "the gold is asked for");
}

/// `two_creators_one_name`: both see a free name; the database gives it to the first record.
#[tokio::test(start_paused = true)]
async fn two_founders_of_one_name_make_one_clan() {
    let mut f = Fixture::new().await;
    f.done(f.scout, ClanCommand::Leave).await;
    let draft = |name: &str| {
        ClanCommand::Create(ClanDraft {
            name: name.to_owned(),
            symbol: 1,
            recruitment: Recruitment::default(),
        })
    };
    let first = f.ask(f.stranger, draft("Bears"));
    let second = f.ask(f.scout, draft("bEARS"));
    let (a, one) = f.payment().await;
    let (b, two) = f.payment().await;
    assert_ne!(a, b, "both are on their way");
    f.pay(a, one).await;
    f.pay(b, two).await;
    let mut answers = [first.await.unwrap(), second.await.unwrap()];
    if a == f.scout {
        answers.reverse();
    }
    assert!(
        matches!(answers[0], Ok(ClanAnswer::Founded(_))),
        "{answers:?}"
    );
    assert_eq!(answers[1], Err(SocialRefusal::NameTaken));
    assert_eq!(f.stored(a).await.0, START_GOLD - CLAN_COST);
    assert_eq!(f.stored(b).await.0, START_GOLD, "a refusal costs nothing");
}

/// An invitation: from the leader only, for one player, once, for 30 seconds.
#[tokio::test(start_paused = true)]
async fn an_invitation_is_for_one_player_once_and_not_for_long() {
    let mut f = Fixture::new().await;
    let (leader, member, stranger) = (f.leader, f.member, f.stranger);
    let on = ClanCommand::SetAssistant {
        who: id(member),
        on: true,
    };
    f.done(leader, on).await;
    let asked = invite(newcomer(stranger, "stranger"));
    // `an_assistant_cannot_invite`.
    let reason = f.refused(member, asked.clone()).await;
    assert_eq!(reason, SocialRefusal::NotAllowed);
    // `a_forged_accept_joins_nothing`: nobody invited, or somebody else did.
    let accept = |from| ClanCommand::AcceptInvite(from);
    assert_eq!(
        f.refused(stranger, accept(leader)).await,
        SocialRefusal::NoRequest
    );
    f.events();

    f.done(leader, asked.clone()).await;
    let popup = ClanEvent::Invited {
        by: leader,
        by_name: "leader_hero".to_owned(),
    };
    assert_eq!(f.events(), [(stranger, popup)]);
    assert_eq!(
        f.refused(leader, asked.clone()).await,
        SocialRefusal::AskedAlready
    );
    assert_eq!(
        f.refused(stranger, accept(member)).await,
        SocialRefusal::NoRequest
    );

    f.done(stranger, ClanCommand::DeclineInvite(leader)).await;
    let refused = ClanEvent::Answered {
        who: stranger,
        accepted: false,
    };
    assert_eq!(
        f.events(),
        [
            (leader, refused),
            (leader, line(LineKind::ClanDecline, "stranger")),
        ]
    );
    assert_eq!(
        f.refused(stranger, accept(leader)).await,
        SocialRefusal::NoRequest
    );

    f.done(leader, asked.clone()).await;
    f.clock.advance(Duration::from_secs(30));
    assert_eq!(
        f.refused(stranger, accept(leader)).await,
        SocialRefusal::NoRequest
    );
    assert_eq!(f.ranks().await.len(), 3);

    f.done(leader, asked).await;
    f.events();
    f.done(stranger, accept(leader)).await;
    assert!(f.ranks().await.contains(&(stranger, ClanAuthority::Member)));
    let events = f.events();
    let joined = ClanEvent::Answered {
        who: stranger,
        accepted: true,
    };
    assert_eq!(events[0], (leader, joined));
    assert_eq!(
        events.len(),
        4,
        "and a line for each old member: {events:?}"
    );
    assert_eq!(
        f.refused(stranger, accept(leader)).await,
        SocialRefusal::NoRequest
    );
}

/// The invitation ends with the rank of who gave it.
#[tokio::test(start_paused = true)]
async fn an_invitation_ends_with_the_leaders_rank() {
    let f = Fixture::new().await;
    f.done(f.leader, invite(newcomer(f.stranger, "stranger")))
        .await;
    f.done(f.leader, ClanCommand::SetLeader(id(f.member))).await;
    let accept = ClanCommand::AcceptInvite(f.leader);
    assert_eq!(
        f.refused(f.stranger, accept).await,
        SocialRefusal::NoRequest
    );
    assert_eq!(f.ranks().await.len(), 3);
}

/// `member_31_needs_the_main_hall`, with a limit the test can reach.
#[tokio::test(start_paused = true)]
async fn a_full_clan_takes_nobody() {
    let f = Fixture::with(|rules| ClanRules {
        member_limit: 4,
        ..rules
    })
    .await;
    let other = |nation| Newcomer {
        nation,
        ..newcomer(f.stranger, "stranger")
    };
    let foreign = f.refused(f.leader, invite(other(2))).await;
    assert_eq!(foreign, SocialRefusal::OtherNation);
    f.done(f.leader, invite(other(1))).await;
    f.done(f.stranger, ClanCommand::AcceptInvite(f.leader))
        .await;
    assert_eq!(f.ranks().await.len(), 4);
    let fifth = newcomer(CharacterId(99), "fifth");
    let reason = f.refused(f.leader, invite(fifth)).await;
    assert_eq!(reason, SocialRefusal::ClanFull);
}

/// Two requests about one member at once: the second is judged on what the first left.
#[tokio::test(start_paused = true)]
async fn a_kick_and_a_leave_at_once_end_one_membership() {
    for kick_first in [true, false] {
        let f = Fixture::new().await;
        let (kick, leave) = if kick_first {
            let kick = f.ask(f.leader, ClanCommand::Kick(id(f.member)));
            tokio::task::yield_now().await;
            (kick, f.ask(f.member, ClanCommand::Leave))
        } else {
            let leave = f.ask(f.member, ClanCommand::Leave);
            tokio::task::yield_now().await;
            (f.ask(f.leader, ClanCommand::Kick(id(f.member))), leave)
        };
        let answers = (kick.await.unwrap(), leave.await.unwrap());
        let expected = if kick_first {
            (Ok(ClanAnswer::Done), Err(SocialRefusal::NoClan))
        } else {
            (Err(SocialRefusal::NoMember), Ok(ClanAnswer::Done))
        };
        assert_eq!(answers, expected, "kick first: {kick_first}");
        assert_eq!(f.ranks().await.len(), 2);
    }
}

/// A member that quits before it is made the leader leaves the clan with the leader it had.
#[tokio::test(start_paused = true)]
async fn a_promotion_of_a_member_that_quits_changes_nothing() {
    let f = Fixture::new().await;
    let leave = f.ask(f.member, ClanCommand::Leave);
    tokio::task::yield_now().await;
    let promote = f.ask(f.leader, ClanCommand::SetLeader(id(f.member)));
    assert_eq!(leave.await.unwrap(), Ok(ClanAnswer::Done));
    assert_eq!(promote.await.unwrap(), Err(SocialRefusal::NoMember));
    assert_eq!(f.look().await.unwrap().clan.leader, f.leader);
    // The other way round: the new leader cannot quit, the old one can.
    f.done(f.leader, ClanCommand::SetLeader(id(f.scout))).await;
    let quit = f.refused(f.scout, ClanCommand::Leave).await;
    assert_eq!(quit, SocialRefusal::LeaderStays);
    f.done(f.leader, ClanCommand::Leave).await;
    assert_eq!(f.ranks().await, [(f.scout, ClanAuthority::Leader)]);
}

/// `only_three_assistants` with a limit of one, the rights of the ranks, the leader's place.
#[tokio::test(start_paused = true)]
async fn ranks_have_their_limits() {
    let mut f = Fixture::with(|rules| ClanRules {
        assistant_limit: 1,
        ..rules
    })
    .await;
    let set = |who, on| ClanCommand::SetAssistant { who, on };
    let named = |name: &str| MemberRef::Name(name.to_owned());
    assert_eq!(
        f.refused(f.member, set(id(f.scout), true)).await,
        SocialRefusal::NotAllowed
    );
    f.events();
    // A name as the older request sends it, letters in any case.
    f.done(f.leader, set(named("MEMBER_hero"), true)).await;
    let told = f.events();
    assert_eq!(told.len(), 3);
    assert!(
        told.iter()
            .all(|(_, e)| *e == line(LineKind::ClanAssistAdd, "member"))
    );
    assert_eq!(
        f.refused(f.leader, set(id(f.scout), true)).await,
        SocialRefusal::AssistantsFull
    );
    assert_eq!(
        f.refused(f.leader, set(id(f.scout), false)).await,
        SocialRefusal::Invalid
    );
    assert_eq!(
        f.refused(f.leader, set(named("nobody"), true)).await,
        SocialRefusal::NoMember
    );
    for command in [
        ClanCommand::Kick(id(f.scout)),
        ClanCommand::SetLeader(id(f.scout)),
        ClanCommand::Notice("mine".to_owned()),
        ClanCommand::Disband,
    ] {
        assert_eq!(
            f.refused(f.member, command).await,
            SocialRefusal::NotAllowed
        );
    }
    let own = ClanCommand::Kick(id(f.leader));
    assert_eq!(f.refused(f.leader, own).await, SocialRefusal::LeaderStays);
    // Who leads takes the other's rank.
    f.done(f.leader, ClanCommand::SetLeader(id(f.member))).await;
    let ranks = f.ranks().await;
    assert!(
        ranks.contains(&(f.leader, ClanAuthority::Assistant)),
        "{ranks:?}"
    );
    assert!(
        ranks.contains(&(f.member, ClanAuthority::Leader)),
        "{ranks:?}"
    );
}

/// One application each to two clans; both accept at once.
#[tokio::test(start_paused = true)]
async fn an_applicant_two_clans_accept_joins_one() {
    let mut f = Fixture::new().await;
    let bears = f.second_clan().await;
    let ask = |clan| ClanCommand::Apply {
        clan,
        applicant: Box::new(newcomer(f.stranger, "stranger")),
    };
    f.done(f.stranger, ask(f.clan)).await;
    f.done(f.stranger, ask(bears)).await;
    assert_eq!(
        f.refused(f.stranger, ask(bears)).await,
        SocialRefusal::AppliedAlready
    );
    assert_eq!(f.look().await.unwrap().applications.len(), 1);
    let accept = ClanCommand::AnswerApplication {
        who: f.stranger,
        accept: true,
    };
    assert_eq!(
        f.refused(f.member, accept.clone()).await,
        SocialRefusal::NotAllowed
    );
    let wolves = f.ask(f.leader, accept.clone());
    let others = f.ask(f.scout, accept);
    let answers = [wolves.await.unwrap(), others.await.unwrap()];
    let joined = answers
        .iter()
        .filter(|a| **a == Ok(ClanAnswer::Done))
        .count();
    assert_eq!(joined, 1, "{answers:?}");
    let mut members = 0;
    for clan in [f.clan, bears] {
        let stored = f.clans.read(clan).await.unwrap().unwrap();
        assert!(
            stored.applications.is_empty(),
            "joining one ends the others"
        );
        members += stored
            .members
            .iter()
            .filter(|m| m.character == f.stranger)
            .count();
        let seen = f.handle.ask(f.leader, ClanCommand::Look(clan)).await;
        assert_eq!(seen, Ok(ClanAnswer::Clan(Some(Arc::new(stored)))));
    }
    assert_eq!(members, 1);
}

#[tokio::test(start_paused = true)]
async fn an_applicant_meets_what_the_clan_asks() {
    let f = Fixture::new().await;
    let rule = Recruitment {
        description: "we".to_owned(),
        application_type: 1,
        minimum_level: 10,
        minimum_points: 100,
    };
    f.done(f.leader, ClanCommand::Recruit(rule)).await;
    let ask = |level, battle_points, nation| ClanCommand::Apply {
        clan: f.clan,
        applicant: Box::new(Newcomer {
            level,
            battle_points,
            nation,
            ..newcomer(f.stranger, "stranger")
        }),
    };
    for (command, reason) in [
        (ask(9, 100, 1), SocialRefusal::BelowRequirements),
        (ask(10, 99, 1), SocialRefusal::BelowRequirements),
        (ask(10, 100, 2), SocialRefusal::OtherNation),
    ] {
        assert_eq!(f.refused(f.stranger, command).await, reason);
    }
    f.done(f.stranger, ask(10, 100, 1)).await;
    let refuse = ClanCommand::AnswerApplication {
        who: f.stranger,
        accept: false,
    };
    f.done(f.leader, refuse.clone()).await;
    assert_eq!(f.refused(f.leader, refuse).await, SocialRefusal::NoRequest);
    // Nobody asks for somebody else.
    let forged = ClanCommand::Apply {
        clan: f.clan,
        applicant: Box::new(newcomer(f.leader, "leader")),
    };
    assert_eq!(f.refused(f.stranger, forged).await, SocialRefusal::Invalid);
    assert_eq!(f.ranks().await.len(), 3);
}

/// WP-2.4 (RE-2.2, official guide F 16730): the join rule is the index of the window's combo box. Request (the
/// default) queues an application, Join lets an applicant who meets the requirements in at once, Decline refuses
/// every application; a value the window never sends is refused.
#[tokio::test(start_paused = true)]
async fn the_join_rule_decides_an_application() {
    use ro_protocol::facts;
    assert_eq!(
        i64::from(Recruitment::default().application_type),
        facts::SOCKETIO_CLAN_APPLICATION_TYPE_REQUEST,
        "ro-db's default is the catalog's Request"
    );
    let rule = |application_type: i64| {
        ClanCommand::Recruit(Recruitment {
            description: "we".to_owned(),
            application_type: i16::try_from(application_type).unwrap(),
            minimum_level: 10,
            minimum_points: 0,
        })
    };
    let ask = |f: &Fixture, level| ClanCommand::Apply {
        clan: f.clan,
        applicant: Box::new(Newcomer {
            level,
            ..newcomer(f.stranger, "stranger")
        }),
    };

    let f = Fixture::new().await;
    f.done(
        f.leader,
        rule(facts::SOCKETIO_CLAN_APPLICATION_TYPE_DECLINE),
    )
    .await;
    assert_eq!(
        f.refused(f.stranger, ask(&f, 10)).await,
        SocialRefusal::ClanClosed
    );
    assert!(f.look().await.unwrap().applications.is_empty());
    assert_eq!(
        f.refused(f.leader, rule(3)).await,
        SocialRefusal::Invalid,
        "no window sends 3"
    );

    // The repository reads a member's level from the stored character (level 1), so the stranger joins at its
    // stored level and the requirement it must meet here is the battle points (the level is the Request case's).
    let f = Fixture::new().await;
    f.done(
        f.leader,
        ClanCommand::Recruit(Recruitment {
            description: "we".to_owned(),
            application_type: i16::try_from(facts::SOCKETIO_CLAN_APPLICATION_TYPE_JOIN).unwrap(),
            minimum_level: 1,
            minimum_points: START_POINTS,
        }),
    )
    .await;
    let with_points = |f: &Fixture, battle_points| ClanCommand::Apply {
        clan: f.clan,
        applicant: Box::new(Newcomer {
            battle_points,
            ..newcomer(f.stranger, "stranger")
        }),
    };
    assert_eq!(
        f.refused(f.stranger, with_points(&f, START_POINTS - 1))
            .await,
        SocialRefusal::BelowRequirements
    );
    f.done(f.stranger, with_points(&f, START_POINTS)).await;
    let ranks = f.ranks().await;
    assert_eq!(ranks.len(), 4, "joined without the leader");
    assert!(ranks.contains(&(f.stranger, ClanAuthority::Member)));
    assert!(f.look().await.unwrap().applications.is_empty());

    let f = Fixture::new().await;
    f.done(
        f.leader,
        rule(facts::SOCKETIO_CLAN_APPLICATION_TYPE_REQUEST),
    )
    .await;
    assert_eq!(
        f.refused(f.stranger, ask(&f, 9)).await,
        SocialRefusal::BelowRequirements
    );
    f.done(f.stranger, ask(&f, 10)).await;
    assert_eq!(f.ranks().await.len(), 3, "it waits for the leader");
    assert_eq!(f.look().await.unwrap().applications.len(), 1);
}

/// `disband_with_an_ally_is_refused`; the alliance is made behind the owner's back, so it reads the clan.
#[tokio::test(start_paused = true)]
async fn a_clan_with_an_ally_does_not_end() {
    let mut f = Fixture::new().await;
    let bears = f.second_clan().await;
    let alliance = ClanChange::FormAlliance {
        parent: f.clan,
        child: bears,
        left_before: at(),
    };
    f.clans
        .commit(&ClanRecord::of(alliance, at()))
        .await
        .unwrap();
    for by in [f.leader, f.scout] {
        f.done(by, ClanCommand::ReadAgain).await;
    }
    tokio::time::sleep(SETTLED).await;
    for by in [f.leader, f.scout] {
        assert_eq!(
            f.refused(by, ClanCommand::Disband).await,
            SocialRefusal::HasAlly
        );
    }
    f.done(f.stranger, ClanCommand::ReadAgain).await;
}

/// `kick_refunds_half_once`, `an_offline_member_finds_the_refund`: gold into the box, points onto the
/// character, the rest stays with the clan; the member hears of the points.
#[tokio::test(start_paused = true)]
async fn a_removed_member_gets_half_back_once() {
    let mut f = Fixture::new().await;
    let paid = f.donate(f.member, 101);
    let (by, payment) = f.payment().await;
    f.pay(by, payment).await;
    paid.await.unwrap().unwrap();
    f.events();
    let kick = ClanCommand::Kick(id(f.member));
    f.done(f.leader, kick.clone()).await;
    assert_eq!(f.refused(f.leader, kick).await, SocialRefusal::NoMember);
    assert_eq!(f.ranks().await.len(), 2);
    assert_eq!(f.look().await.unwrap().clan.balances.gold, 51);
    // Nothing on the character: the gold waits in its box.
    assert_eq!(f.stored(f.member).await, (START_GOLD - 101, 51));
    assert_eq!(
        *f.boxes.0.lock().unwrap(),
        [f.member],
        "the market hears of it once"
    );
    let told = f.events();
    assert_eq!(told.len(), 3, "a line for each, no points: {told:?}");
}

/// Battle points go the way of the gold, whatever the commit does; what the player earned a second ago
/// can be given, and the final save writes nothing twice.
#[tokio::test(start_paused = true)]
async fn a_donation_of_battle_points_moves_them_once_however_it_ends() {
    for end in ["commits", "refuses", "loses the answer", "loses the record"] {
        let mut w = Whole::new(|f| f.member).await;
        match end {
            "refuses" => w.f.characters.inject_txn_fault(TxnFault::Refuse),
            "loses the answer" => w.f.characters.inject_txn_fault(TxnFault::LoseAnswer),
            "loses the record" => w.f.commits.loses.store(true, Ordering::SeqCst),
            _ => {}
        }
        let hero = w.stage.hero;
        // 30 points no save has written yet: `a_donation_uses_points_earned_a_second_ago`.
        let player = w.stage.instance.player_mut(hero).unwrap();
        assert!(player.change_loyalty(30, false));
        let give = ClanCommand::Donate {
            currency: ClanCurrency::BattlePoints,
            amount: 520,
        };
        let asked = w.f.ask(w.f.member, give);
        w.run().await;
        let answer = asked.await.unwrap();
        let row = w.f.characters.load(w.f.member).await.unwrap().unwrap();
        let clan = w.f.look().await.unwrap().clan.balances.battle_points;
        match end {
            "commits" => {
                assert_eq!((row.loyalty, clan), (10, 520));
                assert_eq!(answer, Ok(ClanAnswer::Done));
                let player = &w.stage.instance.player(hero).unwrap().player;
                assert_eq!((player.loyalty, player.unsaved_points()), (10, (0, 0)));
            }
            "refuses" => {
                assert_eq!((row.loyalty, clan), (500, 0));
                assert!(answer.is_err());
                let player = &w.stage.instance.player(hero).unwrap().player;
                assert_eq!((player.loyalty, player.unsaved_points()), (530, (30, 0)));
            }
            "loses the answer" => {
                assert_eq!((row.loyalty, clan), (10, 520));
                assert_eq!(answer, Err(SocialRefusal::OutcomeUnknown));
                assert_eq!(w.stage.instance.player_count(), 0);
            }
            _ => {
                // At most what was earned since the last write is lost, never doubled.
                assert_eq!((row.loyalty, clan), (500, 0));
                assert_eq!(answer, Err(SocialRefusal::OutcomeUnknown));
                assert_eq!(w.stage.instance.player_count(), 0);
            }
        }
    }
}

#[tokio::test(start_paused = true)]
async fn points_the_player_does_not_have_are_not_given() {
    let mut w = Whole::new(|f| f.member).await;
    for (currency, amount, reason) in [
        (
            ClanCurrency::BattlePoints,
            501,
            SocialRefusal::NotEnoughPoints,
        ),
        (
            ClanCurrency::ActionPoints,
            41,
            SocialRefusal::NotEnoughPoints,
        ),
        (ClanCurrency::Cash, 1, SocialRefusal::NotEnoughCash),
        (ClanCurrency::BattlePoints, 0, SocialRefusal::Invalid),
        (ClanCurrency::BattlePoints, -5, SocialRefusal::Invalid),
        (
            ClanCurrency::ActionPoints,
            i64::MAX,
            SocialRefusal::NotEnoughPoints,
        ),
    ] {
        let asked =
            w.f.ask(w.f.member, ClanCommand::Donate { currency, amount });
        w.run().await;
        assert_eq!(asked.await.unwrap(), Err(reason), "{currency:?} {amount}");
    }
    let player = &w.stage.instance.player(w.stage.hero).unwrap().player;
    assert_eq!((player.loyalty, player.action_points), (500, 40));
    let all = ClanCommand::Donate {
        currency: ClanCurrency::ActionPoints,
        amount: 40,
    };
    let asked = w.f.ask(w.f.member, all);
    w.run().await;
    assert_eq!(asked.await.unwrap(), Ok(ClanAnswer::Done));
    let row = w.f.characters.load(w.f.member).await.unwrap().unwrap();
    let balances = w.f.look().await.unwrap().clan.balances;
    assert_eq!((row.action_points, balances.action_points), (0, 40));
}

/// `a_refund_to_an_online_member_survives_the_next_save`, `a_refund_does_not_change_the_season`.
#[tokio::test(start_paused = true)]
async fn a_refund_to_a_player_in_the_game_survives_its_next_save() {
    let mut w = Whole::new(|f| f.member).await;
    let give = ClanCommand::Donate {
        currency: ClanCurrency::BattlePoints,
        amount: 200,
    };
    let asked = w.f.ask(w.f.member, give);
    w.run().await;
    asked.await.unwrap().unwrap();
    let hero = w.stage.hero;
    let inside = Asker {
        character: w.f.member,
        admission: ADMISSION,
    };
    assert!(w.f.handle.entered(inside));
    w.run().await;
    let player = w.stage.instance.player_mut(hero).unwrap();
    assert!(player.clan.is_some(), "vacuum guard");
    assert!(player.change_loyalty(7, true));
    let kick = w.f.ask(w.f.leader, ClanCommand::Kick(id(w.f.member)));
    w.run().await;
    assert_eq!(kick.await.unwrap(), Ok(ClanAnswer::Done));
    let player = &w.stage.instance.player(hero).unwrap().player;
    assert_eq!((player.loyalty, player.loyalty_monthly), (407, 7));
    assert_eq!(
        player.unsaved_points(),
        (7, 7),
        "the refund is stored already"
    );
    assert!(player.clan.is_none(), "the tag ends with the membership");
    assert!(w.stage.instance.queue_save(hero));
    w.run().await;
    let row = w.f.characters.load(w.f.member).await.unwrap().unwrap();
    assert_eq!((row.loyalty, row.loyalty_monthly), (407, 7));
}

/// K273 (4), U10: a clan whose treasury holds gold does not end, so no gold is lost with it; the leader spends
/// it first. Battle points alone do not keep it.
#[tokio::test(start_paused = true)]
async fn a_clan_with_gold_in_its_treasury_does_not_end() {
    let mut f = Fixture::new().await;
    let paid = f.donate(f.member, 100);
    let (by, payment) = f.payment().await;
    f.pay(by, payment).await;
    assert_eq!(paid.await.unwrap(), Ok(ClanAnswer::Done));
    assert_eq!(
        f.refused(f.leader, ClanCommand::Disband).await,
        SocialRefusal::TreasuryNotEmpty
    );
    let clan = f.look().await.expect("the clan stays");
    assert_eq!(clan.clan.balances.gold, 100);
    assert_eq!(
        SocialRefusal::TreasuryNotEmpty.text(),
        "Spend the gold of your clan first."
    );
}

/// `kicked_member_cannot_spend`, `a_donation_racing_a_disband_lands_on_one_side`: whichever holds the clan
/// first; the other one finds no member, or no clan, and the gold stays with the player. A donation that
/// lands first keeps the clan (K273 (4)).
#[tokio::test(start_paused = true)]
async fn a_donation_beside_a_kick_or_a_disband_lands_on_one_side() {
    for end in [ClanCommand::Kick(id(CharacterId(0))), ClanCommand::Disband] {
        for donation_first in [true, false] {
            let mut f = Fixture::new().await;
            let ending = match &end {
                ClanCommand::Kick(_) => ClanCommand::Kick(id(f.member)),
                other => other.clone(),
            };
            if donation_first {
                let given = f.donate(f.member, 100);
                let (by, payment) = f.payment().await;
                let ended = f.ask(f.leader, ending);
                tokio::time::sleep(SETTLED).await;
                assert!(!ended.is_finished(), "it waits for the payment");
                f.pay(by, payment).await;
                assert_eq!(given.await.unwrap(), Ok(ClanAnswer::Done));
                let ended = ended.await.unwrap();
                if matches!(end, ClanCommand::Disband) {
                    assert_eq!(ended, Err(SocialRefusal::TreasuryNotEmpty));
                    assert_eq!(f.look().await.unwrap().clan.balances.gold, 100);
                } else {
                    assert_eq!(ended, Ok(ClanAnswer::Done));
                }
                assert_eq!(f.stored(f.member).await.0, START_GOLD - 100);
            } else {
                let ended = f.ask(f.leader, ending);
                tokio::task::yield_now().await;
                let given = f.donate(f.member, 100);
                assert_eq!(ended.await.unwrap(), Ok(ClanAnswer::Done));
                assert_eq!(given.await.unwrap(), Err(SocialRefusal::NoClan));
                assert_eq!(f.stored(f.member).await.0, START_GOLD);
            }
        }
    }
}

/// Another name costs an item, which is asked for with the change; nobody can do it without one. The usual item
/// is the Clan Name Change Scroll (P9-041, K384 (5)).
#[tokio::test(start_paused = true)]
async fn another_name_is_paid_with_its_item() {
    assert_eq!(
        ClanRules::default().rename_item,
        Some(ro_game::social::clan::CLAN_NAME_SCROLL)
    );
    let f = Fixture::with(|rules| ClanRules {
        rename_item: None,
        ..rules
    })
    .await;
    let rename = |name: &str| ClanCommand::RenameWithItem(name.to_owned());
    assert_eq!(
        f.refused(f.leader, rename("Foxes")).await,
        SocialRefusal::NotYet
    );
    let mut f = Fixture::with(|rules| ClanRules {
        rename_item: Some(POTION),
        ..rules
    })
    .await;
    assert_eq!(
        f.refused(f.member, rename("Foxes")).await,
        SocialRefusal::NotAllowed
    );
    assert_eq!(
        f.refused(f.leader, rename("Fo")).await,
        SocialRefusal::BadName
    );
    let bears = f.second_clan().await;
    assert_ne!(bears, f.clan);
    assert_eq!(
        f.refused(f.leader, rename("bears")).await,
        SocialRefusal::NameTaken
    );
    let asked = f.ask(f.leader, rename("Foxes"));
    let (by, payment) = f.payment().await;
    assert_eq!(by, f.leader);
    let used = Handing::UsedUp {
        item: POTION,
        count: 1,
    };
    assert_eq!((payment.side.give, payment.side.gold_delta), (used, 0));
    payment.ticket.refuse(SocialRefusal::NotEnoughItems);
    assert_eq!(asked.await.unwrap(), Err(SocialRefusal::NotEnoughItems));
    assert_eq!(f.look().await.unwrap().clan.name, "Wolves");
}

/// The window of the members shows a member as it is now, not as it was when the server started. The save of
/// the character writes it, so nothing is written here.
#[tokio::test(start_paused = true)]
async fn the_clan_sees_how_its_members_look_and_when_they_left() {
    let f = Fixture::new().await;
    let seen = ClanCommand::Seen {
        class: 105,
        level: 61,
        awake_level: 2,
    };
    f.done(f.member, seen.clone()).await;
    // Nobody's clan has a stranger.
    f.done(f.stranger, seen).await;
    f.clock.advance(Duration::from_secs(5));
    f.done(f.member, ClanCommand::Gone).await;
    let clan = f.look().await.unwrap();
    let of = |who| {
        let row = clan.members.iter().find(|m| m.character == who).unwrap();
        (row.class, row.level, row.awake_level, row.logged_out_at)
    };
    let left = at() + jiff::SignedDuration::from_secs(5);
    assert_eq!(of(f.member), (105, 61, 2, Some(left)));
    assert_eq!(of(f.leader), (101, 1, 0, None));
    assert_eq!(clan.members.len(), 3);
}

/// A leave that was written while its answer was lost: the clan is read again and the socket hears of it.
#[tokio::test(start_paused = true)]
async fn a_leave_without_an_answer_is_told_all_the_same() {
    let mut f = Fixture::new().await;
    let leave = ClanChange::Leave {
        clan: f.clan,
        member: f.member,
    };
    f.clans.commit(&ClanRecord::of(leave, at())).await.unwrap();
    f.done(f.leader, ClanCommand::ReadAgain).await;
    tokio::time::sleep(SETTLED).await;
    assert_eq!(f.told(), [(f.member, "left")]);
}

/// The clan window asks for the members (`ServerGetGuildMemberInfo`): the window of who asks hears the clan with
/// the members that play, from their instance's `Seen` until its `Gone`; one without a clan is refused (P6-R6).
#[tokio::test(start_paused = true)]
async fn the_clan_window_hears_its_members_and_who_plays() {
    let mut f = Fixture::new().await;
    let seen = ClanCommand::Seen {
        class: 105,
        level: 61,
        awake_level: 2,
    };
    f.done(f.member, seen).await;
    f.events();
    let members = |f: &mut Fixture| {
        let by = Asker {
            character: f.leader,
            admission: ADMISSION,
        };
        assert!(Port::send(&f.handle, by, ClanCommand::Members));
    };
    members(&mut f);
    tokio::time::sleep(SETTLED).await;
    let events = f.events();
    let [(to, ClanEvent::Members { state, playing })] = &events[..] else {
        panic!("{events:?}");
    };
    assert_eq!(*to, f.leader);
    assert_eq!(state.clan.id, f.clan);
    assert_eq!(state.members.len(), 3);
    assert_eq!(playing, &[f.member]);

    f.done(f.member, ClanCommand::Gone).await;
    members(&mut f);
    tokio::time::sleep(SETTLED).await;
    let events = f.events();
    let [(_, ClanEvent::Members { playing, .. })] = &events[..] else {
        panic!("{events:?}");
    };
    assert!(playing.is_empty(), "{playing:?}");

    let refused = f.refused(f.stranger, ClanCommand::Members).await;
    assert_eq!(refused, SocialRefusal::NoClan);
}

/// K357 (7), P9-426: a full list of applications drops its oldest one for the newest applicant; the clan is
/// not reported full while it has places. The memory and the repository agree.
#[tokio::test(start_paused = true)]
async fn a_full_application_list_drops_its_oldest() {
    let f = Fixture::with(|rules| ClanRules {
        application_limit: 1,
        ..rules
    })
    .await;
    let late = character(&f.accounts, &f.characters, "late").await;
    let apply = |who: CharacterId, name: &str| ClanCommand::Apply {
        clan: f.clan,
        applicant: Box::new(newcomer(who, name)),
    };
    let first = apply(f.stranger, "stranger");
    f.done(f.stranger, first).await;
    f.clock.advance(Duration::from_secs(1));
    let second = apply(late, "late");
    f.done(late, second).await;
    let Ok(ClanAnswer::Applications(open)) =
        f.handle.ask(f.leader, ClanCommand::Applications).await
    else {
        panic!("no applications");
    };
    let who: Vec<_> = open.iter().map(|entry| entry.character).collect();
    assert_eq!(who, [late]);
    let stored = f.clans.read(f.clan).await.unwrap().unwrap();
    let stored: Vec<_> = stored.applications.iter().map(|a| a.character).collect();
    assert_eq!(stored, [late]);
}

/// P9-417: the members hear once, on the owner's clock, that Clan Premium has ended.
#[tokio::test(start_paused = true)]
async fn the_members_hear_once_that_clan_premium_ended() {
    let mut f = Fixture::with(|rules| ClanRules {
        premium: ro_game::social::clan::PremiumRules {
            cash: 0,
            ..rules.premium
        },
        ..rules
    })
    .await;
    f.done(f.leader, ClanCommand::BuyPremium).await;
    let _ = f.events();
    let server = CharacterId(0);
    f.done(server, ClanCommand::EndPremiums).await;
    assert!(f.events().is_empty(), "it runs");
    f.clock.advance(Duration::from_secs(30 * 86_400));
    f.done(server, ClanCommand::EndPremiums).await;
    let ended = ClanEvent::Word("The Clan Premium of your clan has ended.");
    let mut told: Vec<_> = f
        .events()
        .into_iter()
        .filter(|(_, event)| *event == ended)
        .map(|(to, _)| to)
        .collect();
    told.sort();
    let mut members = vec![f.leader, f.member, f.scout];
    members.sort();
    assert_eq!(told, members);
    f.done(server, ClanCommand::EndPremiums).await;
    assert!(f.events().is_empty(), "once");
}

/// Matrix-86 #71 (`docs/phase-9/re-matrix86-g-ssc-leftovers.md` Q4): a notice the player's client sent is refused
/// with the code the client's `OnUpdateClanNoticeError` logs: 2 for a member who may not change it, 3 for the
/// notice in force, 1 for a text with a control character. The leader's notice is carried out first.
#[tokio::test(start_paused = true)]
async fn a_refused_notice_is_told_with_the_clients_code() {
    let mut f = Fixture::new().await;
    f.done(f.leader, ClanCommand::Notice("hello".to_owned()))
        .await;
    let cases = [
        (f.member, "mine", 2),
        (f.leader, "hello", 3),
        (f.leader, "bad\u{7}", 1),
    ];
    for (by, text, code) in cases {
        let asker = Asker {
            character: by,
            admission: AdmissionId::new(1),
        };
        assert!(f.handle.send(asker, ClanCommand::Notice(text.to_owned())));
        let got = loop {
            let sent = f.wire.recv().await.unwrap();
            match sent.input {
                SocialInput::Event(SocialEvent::Clan(ClanEvent::NoticeRefused(got)))
                    if sent.to == by =>
                {
                    break got;
                }
                SocialInput::Refused(reason) if sent.to == by => {
                    panic!("{text}: refused with a line: {reason:?}")
                }
                other => other.absent(),
            }
        };
        assert_eq!(got, code, "{text}");
    }
    // Nothing changed: the notice in force is the leader's.
    assert_eq!(f.look().await.unwrap().clan.notice, "hello");
}

/// Matrix-86 #65 (`docs/phase-9/re-matrix86-g-ssc-leftovers.md` Q4): a rename with the rename item that the
/// player's client sent is refused with the code of the client's `OnClanNameChangeResult` switch: 1 for a name
/// of a wrong length, 2 for a player without a clan, 3 for a taken name, 4 for any other refusal (the binding of
/// 1 to 4 is read from the jump order, `guessed`). Nothing changes.
#[tokio::test(start_paused = true)]
async fn a_refused_rename_is_told_with_the_clients_code() {
    let mut f = Fixture::with(|rules| ClanRules {
        rename_item: Some(POTION),
        ..rules
    })
    .await;
    let bears = f.second_clan().await;
    assert_ne!(bears, f.clan);
    let cases = [
        (f.leader, "Fo", 1),
        (f.stranger, "Foxes", 2),
        (f.leader, "bears", 3),
        (f.member, "Foxes", 4),
    ];
    for (by, name, code) in cases {
        let asker = Asker {
            character: by,
            admission: AdmissionId::new(1),
        };
        let rename = ClanCommand::RenameWithItem(name.to_owned());
        assert!(f.handle.send(asker, rename));
        let got = loop {
            let sent = f.wire.recv().await.unwrap();
            match sent.input {
                SocialInput::Event(SocialEvent::Clan(ClanEvent::RenameRefused(got)))
                    if sent.to == by =>
                {
                    break got;
                }
                SocialInput::Refused(reason) if sent.to == by => {
                    panic!("{name}: refused with a line: {reason:?}")
                }
                other => other.absent(),
            }
        };
        assert_eq!(got, code, "{name}");
    }
    assert_eq!(f.look().await.unwrap().clan.name, "Wolves");
}
