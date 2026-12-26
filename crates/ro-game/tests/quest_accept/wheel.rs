//! The quest wheel (Phase 5 Task 14): who may spin, what can come, that a spin is written before anything
//! shows it, and that no way leads to an early one. The stored part is in `ro-db::quest_repo`.

use std::collections::BTreeSet;

use ro_content::test_support::bring_quest;
use ro_db::{AccountPremium, OpenQuestRow, WheelSpin};
use ro_game::instance::InstanceInput;
use ro_game::item::ItemTxnFailure;
use ro_game::party::{PartyCause, PartyId, PartyInput, PartyMember, PartyUpdate, PartyView};
use ro_game::persist::QuestJobFailure;
use ro_game::premium::Premiums;
use ro_game::quest::wheel::{SpinRefusal, WheelSettings, candidates, may_spin};
use ro_protocol::enums::{EPremiumType, EQuestSystemType};
use ro_protocol::rpcs::mmo_player_controller_c as pc;

use super::bag::*;
use super::*;

/// The wheel's quests for one player and for a party.
const SOLO: [i32; 4] = [41, 42, 43, 44];
const PARTY: [i32; 2] = [51, 52];
/// On the wheel for the other nation, and for another premium.
const FOREIGN: QuestId = QuestId(45);
const CRAFTERS: QuestId = QuestId(46);
/// A quest of an NPC against players.
const DUEL: QuestId = QuestId(47);
const WHEEL: EQuestSystemType = EQuestSystemType::DynamicWheelQuest;

fn on_wheel(id: i32) -> Quest {
    let mut quest = bring_quest(id, &format!("Test/Quest{id}"), HIDE, 5);
    quest.system = WHEEL;
    quest.expiration_minutes = Some(MINUTES);
    quest.is_auto_complete = true;
    quest.is_party = PARTY.contains(&id);
    quest.is_only_solo = !quest.is_party;
    quest
}

fn wheel_content() -> Content {
    let mut duel = kill_quest(DUEL.0, "Test/Quest47", WOLF, 1);
    if let QuestTasks::Kill(tasks) = &mut duel.tasks {
        tasks[0].targets = vec![KillTarget::ProteanPlayer];
    }
    let mut quests = item_quests();
    quests.push(duel);
    let mut builder = item_world(quests);
    let mut foreign = on_wheel(FOREIGN.0);
    foreign.nation = ro_content::Nation::Elmorad;
    let mut crafters = on_wheel(CRAFTERS.0);
    crafters.conditions.premiums = vec![EPremiumType::CraftPremium];
    let mut wheel: Vec<Quest> = SOLO.into_iter().chain(PARTY).map(on_wheel).collect();
    wheel.extend([foreign, crafters]);
    for quest in wheel {
        let kind = if quest.is_party {
            RegistrationType::WheelParty
        } else {
            RegistrationType::WheelSolo
        };
        builder = builder
            .quest_registration(QuestRegistration {
                kind,
                npc: None,
                zone: ZoneBase(0),
                ..registration(quest.id)
            })
            .quest(quest);
    }
    builder.build().unwrap()
}

fn premiums(kind: EPremiumType, now: Timestamp) -> Premiums {
    let premium = AccountPremium {
        premium_type: i16::from(u8::from(kind)),
        active_server: 0,
        expires_at: now + SignedDuration::from_hours(240),
        is_active: true,
    };
    Premiums::from_stored(
        &[premium],
        now.as_second(),
        ro_game::server_number::ServerNumber::DEVELOPMENT,
    )
}

/// A player of level 84 with an experience premium.
async fn spinner() -> Stay {
    let mut s = carrier_with(wheel_content).await;
    let now = s.now();
    let player = s.player_mut();
    player.level = 84;
    player.premiums = premiums(EPremiumType::XpPremium, now);
    s
}

fn player(s: &Stay) -> &Player {
    &s.h.instance.player(s.h.viewer).unwrap().player
}

fn judge(s: &Stay) -> Result<(), SpinRefusal> {
    judge_at(s, s.now())
}

fn judge_at(s: &Stay, now: Timestamp) -> Result<(), SpinRefusal> {
    let catalog = &s.h.instance.content().quests;
    let (wheel, quests) = (WheelSettings::default(), QuestSettings::default());
    may_spin(player(s), catalog, &wheel, &quests, now)
}

impl Stay {
    fn controller_call(&mut self, call: ro_bitstream::BitWriter) {
        self.controller_batch(&[call]);
    }

    fn controller_batch(&mut self, calls: &[ro_bitstream::BitWriter]) {
        let channel = self.h.pc_channel();
        let bunch = self.h.client.actor_calls(channel, true, calls);
        self.h.send(&[bunch]);
    }

    fn spin(&mut self, is_party: bool) {
        self.controller_call(spin_call(is_party, WHEEL));
    }

    /// The answers of the wheel since `mark`: may it turn.
    fn may_turn(&self, mark: usize) -> Vec<bool> {
        self.wheel_calls::<pc::ClientCanSpinRandomDynamicQuestStatusParams>(mark)
            .into_iter()
            .map(|p| p.b_is_success)
            .collect()
    }

    fn wheel_calls<R: Rpc>(&self, mark: usize) -> Vec<R> {
        let channel = self.h.pc_channel();
        self.h.client.delivered[mark..]
            .iter()
            .filter(|d| d.channel == channel && !d.open)
            .flat_map(|d| ue_client::items(d, &udp::MMO_PLAYER_CONTROLLER_C))
            .filter_map(|item| match item {
                ue_client::Item::Rpc(name, params) if name == R::INFO.name => {
                    Some(ue_client::decode::<R>(&params))
                }
                _ => None,
            })
            .collect()
    }

    /// Asks whether the wheel opens.
    fn ask(&mut self, system: EQuestSystemType) -> bool {
        let mark = self.mark();
        let params = pc::ServerCanSpinRandomDynamicQuestParams {
            quest_system_type: Some(system),
        };
        self.controller_call(call(&params, &udp::MMO_PLAYER_CONTROLLER_C));
        let answers = self.may_turn(mark);
        assert_eq!(answers.len(), 1, "one answer");
        answers[0]
    }

    /// A spin that is written; its quest.
    fn spun(&mut self, is_party: bool) -> QuestId {
        self.spin(is_party);
        match self.answer_quest(Ok(())) {
            QuestChange::Spin(spin) => spin.row.quest,
            other => panic!("a spin, not {other:?}"),
        }
    }
}

fn spin_call(b_is_party: bool, system: EQuestSystemType) -> ro_bitstream::BitWriter {
    let params = pc::ServerGetRandomDynamicQuestParams {
        b_is_party,
        quest_system_type: Some(system),
    };
    call(&params, &udp::MMO_PLAYER_CONTROLLER_C)
}

// covers: rpc:MMOPlayerController_C.Server_GetRandomDynamicQuest rpc:MMOPlayerController_C.Client_GetRandomDynamicQuestRequest
#[tokio::test]
async fn a_spin_shows_its_quest_after_the_commit() {
    let mut s = spinner().await;
    let (now, mark) = (s.now(), s.mark());
    s.spin(false);
    assert_eq!(s.accepted(), []);
    assert_eq!(
        s.wheel_calls::<pc::ClientGetRandomDynamicQuestRequestParams>(mark),
        []
    );
    let change = s.answer_quest(Ok(()));
    let quest = s.accepted()[0];
    assert!(SOLO.contains(&quest.0));
    let end = now + SignedDuration::from_mins(i64::from(MINUTES));
    let next = end + SignedDuration::from_hours(48);
    let whole = |at: Timestamp| at.as_second() + i64::from(at.subsec_nanosecond() > 0);
    let QuestChange::Spin(spin) = change else {
        panic!("a spin, not {change:?}");
    };
    assert_eq!(spin.next_spin.as_second(), whole(next), "as if it failed");
    let row = OpenQuestRow {
        quest,
        hash: QuestHash(quest.0),
        tasks: [0; 5],
        accepted_at: now,
        expires_at: Some(end),
        count: 0,
    };
    let expected = WheelSpin {
        row,
        known_next: None,
        next_spin: spin.next_spin,
    };
    assert_eq!(spin, expected);
    assert_eq!(s.log().next_spin(), Some(spin.next_spin));
    let told = s.wheel_calls::<pc::ClientGetRandomDynamicQuestRequestParams>(mark);
    assert_eq!(told.len(), 1);
    assert!(!told[0].b_is_party);
    assert_eq!(told[0].quest_system_type, Some(WHEEL));
    assert!(told[0].quest_asset_ptr.is_some());
}

/// The question is answered on the controller with the system it named: yes while a spin would give a
/// quest, no once a quest of the wheel is accepted. Asking spins nothing.
// covers: rpc:MMOPlayerController_C.Server_CanSpinRandomDynamicQuest rpc:MMOPlayerController_C.Client_CanSpinRandomDynamicQuestStatus
#[tokio::test]
async fn the_wheel_question_is_answered_with_its_system() {
    let mut s = spinner().await;
    let mark = s.mark();
    assert!(s.ask(WHEEL));
    let answers = s.wheel_calls::<pc::ClientCanSpinRandomDynamicQuestStatusParams>(mark);
    assert_eq!(answers[0].quest_system_type, Some(WHEEL));
    assert_eq!(s.jobs_of_quests().len(), 0, "a question spins nothing");
    assert_eq!(s.accepted(), []);
    s.spun(false);
    assert!(!s.ask(WHEEL), "a quest of the wheel is accepted");
}

/// The client adds the quest by itself.
#[tokio::test]
async fn no_second_accept_record_is_sent() {
    let mut s = spinner().await;
    let mark = s.mark();
    s.spun(false);
    assert_eq!(s.told(mark), [] as [&str; 0]);
    assert_eq!(s.accepted().len(), 1, "vacuum guard");
}

#[tokio::test]
async fn level_83_cannot_spin() {
    let mut s = spinner().await;
    assert!(s.ask(WHEEL), "vacuum guard");
    s.player_mut().level = 83;
    assert_eq!(judge(&s), Err(SpinRefusal::Level));
    assert!(!s.ask(WHEEL));
    let mark = s.mark();
    s.spin(false);
    assert_eq!(s.may_turn(mark), [false]);
    assert_eq!(s.jobs_of_quests().len(), 0);
}

/// The wheel's rules are part of the instance's quest settings (`[quest_wheel]`, P9-355).
#[tokio::test]
async fn the_wheel_follows_the_quest_settings() {
    let mut s = spinner().await;
    s.player_mut().level = 83;
    assert!(
        !s.ask(WHEEL),
        "vacuum guard: level 83 is refused by default"
    );
    let wheel = WheelSettings {
        minimum_level: 83,
        ..WheelSettings::default()
    };
    s.h.instance.set_quest_settings(QuestSettings {
        wheel,
        ..QuestSettings::default()
    });
    assert!(s.ask(WHEEL));
}

#[tokio::test]
async fn an_elite_premium_cannot_spin() {
    let mut s = spinner().await;
    let now = s.now();
    for kind in [
        EPremiumType::RoyalPremium,
        EPremiumType::FarmPremium,
        EPremiumType::XpPremium,
        EPremiumType::BattlePremium,
        EPremiumType::CraftPremium,
    ] {
        s.player_mut().premiums = premiums(kind, now);
        assert_eq!(judge(&s), Ok(()), "{kind:?}");
    }
    s.player_mut().premiums = premiums(EPremiumType::ElitePremium, now);
    assert_eq!(judge(&s), Err(SpinRefusal::Premium));
    s.player_mut().premiums = Premiums::default();
    assert_eq!(judge(&s), Err(SpinRefusal::Premium));
    assert!(!s.ask(WHEEL));
}

#[tokio::test]
async fn an_npc_quest_type_is_refused() {
    let mut s = spinner().await;
    for system in [
        EQuestSystemType::DefaultNpcQuest,
        EQuestSystemType::CollectionRaceQuest,
    ] {
        assert!(!s.ask(system), "{system:?}");
        s.controller_call(spin_call(false, system));
        assert_eq!(s.jobs_of_quests().len(), 0);
    }
}

#[tokio::test]
async fn a_player_kill_quest_blocks_the_spin() {
    let mut s = spinner().await;
    s.give_quest(HIDES);
    assert_eq!(judge(&s), Ok(()), "vacuum guard");
    s.give_quest(DUEL);
    assert_eq!(judge(&s), Err(SpinRefusal::PlayerKillQuest));
    assert!(!s.ask(WHEEL));
}

#[tokio::test]
async fn no_spin_while_a_wheel_quest_is_accepted() {
    let mut s = spinner().await;
    s.spun(false);
    s.player_mut().quests.set_next_spin(None);
    assert_eq!(judge(&s), Err(SpinRefusal::Accepted));
    s.spin(true);
    assert_eq!(s.jobs_of_quests().len(), 0, "the kinds share it");
}

#[tokio::test]
async fn a_full_list_does_not_use_the_spin() {
    let mut s = spinner().await;
    for quest in [HIDES, CHOICE, POINTS, AFAR, MAIL] {
        s.give_quest(quest);
    }
    assert_eq!(judge(&s), Err(SpinRefusal::ListFull));
    s.spin(false);
    assert_eq!(s.jobs_of_quests().len(), 0);
    assert_eq!(s.log().next_spin(), None);
}

#[tokio::test]
async fn two_spin_requests_in_one_tick_roll_once() {
    let mut s = spinner().await;
    s.controller_batch(&[spin_call(false, WHEEL), spin_call(true, WHEEL)]);
    let jobs = s.jobs_of_quests();
    assert_eq!(jobs.len(), 1);
}

/// 24 hours from the turn-in; it is written with the turn-in.
#[tokio::test]
async fn the_wait_after_success_is_24_hours() {
    let mut s = spinner().await;
    let quest = s.spun(false);
    s.fill(&[(inv(0), held(1, HIDE, 5))]);
    let now = s.now();
    s.turn_in(quest, 0, None);
    let record = s.answer(Ok(()));
    let next = completion(&record).next_spin.unwrap();
    let wait = next.as_second() - now.as_second();
    assert!((24 * 3_600..=24 * 3_600 + 1).contains(&wait), "{wait}");
    assert_eq!(s.log().next_spin(), Some(next));
    assert_eq!(
        judge_at(&s, next - SignedDuration::from_nanos(1)),
        Err(SpinRefusal::Wait)
    );
    assert_eq!(judge_at(&s, next), Ok(()));
}

/// A refused turn-in leaves the long wait.
#[tokio::test]
async fn a_refused_turn_in_does_not_shorten_the_wait() {
    let mut s = spinner().await;
    let quest = s.spun(false);
    let before = s.log().next_spin();
    s.fill(&[(inv(0), held(1, HIDE, 5))]);
    s.turn_in(quest, 0, None);
    s.answer(Err(ItemTxnFailure::Conflict));
    assert_eq!(s.log().next_spin(), before);
}

#[tokio::test]
async fn an_abandon_counts_as_a_failure() {
    let mut s = spinner().await;
    let quest = s.spun(false);
    let now = s.now();
    s.abandon(by_path(&path(quest)));
    let QuestChange::AbandonWheel(known, next) = s.answer_quest(Ok(())) else {
        panic!("the abandon of a wheel quest");
    };
    assert_eq!((known.quest, known.count), (quest, 0));
    let wait = next.as_second() - now.as_second();
    assert!((48 * 3_600..=48 * 3_600 + 1).contains(&wait), "{wait}");
    assert_eq!(s.log().next_spin(), Some(next));
    assert_eq!(judge(&s), Err(SpinRefusal::Wait));
}

/// A quest that ran out while its player was away: the wait counts from its end.
#[test]
fn the_wait_of_an_expired_quest_counts_from_its_end() {
    let at = |second: i64| Timestamp::from_second(1_796_000_000 + second).unwrap();
    let rules = WheelSettings::default();
    let wait = 48 * 3_600;
    assert_eq!(rules.after_failure(at(500), Some(at(100))), at(100 + wait));
    assert_eq!(rules.after_failure(at(50), Some(at(100))), at(50 + wait));
    assert_eq!(rules.after_failure(at(50), None), at(50 + wait));
    // A part of a second belongs to the wait.
    let half = at(0) + SignedDuration::from_millis(500);
    assert_eq!(rules.after_success(half), at(24 * 3_600 + 1));
}

/// Everything the player is eligible for can come, and nothing else.
#[tokio::test]
async fn every_eligible_quest_of_the_nation_can_come() {
    let mut s = spinner().await;
    let mut seen = BTreeSet::new();
    // Four quests: all of them come within a few dozen spins (more than 100 has a chance below 1e-11).
    for _ in 0..100 {
        let quest = s.spun(false);
        seen.insert(quest.0);
        s.abandon(by_path(&path(quest)));
        s.answer_quest(Ok(()));
        s.player_mut().quests.set_next_spin(None);
        if seen.len() == SOLO.len() {
            break;
        }
    }
    assert_eq!(seen, BTreeSet::from(SOLO));
    let all: Vec<QuestId> = SOLO
        .map(QuestId)
        .into_iter()
        .chain([CRAFTERS, FOREIGN])
        .collect();
    let catalog = &s.h.instance.content().quests;
    assert_eq!(candidates(player(&s), &all, catalog), SOLO.map(QuestId));
}

/// A client that used up its calls ([`ro_game::pace::CALLS`]) can still give a quest up: the abandon gives
/// something up, which the pace never skips (`pace.rs`). In p5-fix3 to p5-fix5 the abandon of round 119 of
/// 200 spins in one frozen second was skipped: 240 calls of the burst were used.
#[tokio::test]
async fn an_abandon_passes_a_client_over_its_budget() {
    let mut s = spinner().await;
    let quest = s.spun(false);
    let burst = usize::try_from(ro_game::pace::CALLS.burst.get()).unwrap();
    let block = call(
        &pawn::SendServerTradeBLockParams {
            is_trade_block: false,
        },
        &udp::MODULAR_PLAYER_CHARACTER_C,
    );
    for calls in vec![block; burst].chunks(40) {
        s.send(calls);
    }
    s.abandon(by_path(&path(quest)));
    assert_eq!(s.accepted(), []);
    assert!(matches!(
        s.answer_quest(Ok(())),
        QuestChange::AbandonWheel(..)
    ));
}

/// A long session of spins and abandons, one a second: every abandon is answered.
#[tokio::test]
async fn two_hundred_spins_and_abandons_are_all_answered() {
    let mut s = spinner().await;
    for round in 0..200 {
        let quest = s.spun(false);
        s.abandon(by_path(&path(quest)));
        assert!(!s.accepted().contains(&quest), "round {round}: {quest:?}");
        s.answer_quest(Ok(()));
        s.player_mut().quests.set_next_spin(None);
        s.advance(SignedDuration::from_secs(1));
    }
}

#[tokio::test]
async fn a_party_spin_gives_a_party_quest() {
    let mut s = spinner().await;
    let mark = s.mark();
    let quest = s.spun(true);
    assert!(PARTY.contains(&quest.0), "{quest:?}");
    let told = s.wheel_calls::<pc::ClientGetRandomDynamicQuestRequestParams>(mark);
    assert!(told[0].b_is_party);
}

/// Only the player who spins gets the quest. Its mate, beside it in one party, gets no quest, no wait and no
/// record, and its own wheel still turns.
#[tokio::test]
async fn a_mate_gets_nothing_from_another_players_spin() {
    let mut s = spinner().await;
    let (mate, _) = s.h.subject(VIEWER + Vec3::Y * 200.0);
    let now = s.now();
    let ready = s.h.instance.player_mut(mate).unwrap();
    ready.level = 84;
    ready.premiums = premiums(EPremiumType::XpPremium, now);
    let members: Vec<PartyMember> = [s.h.viewer, mate]
        .into_iter()
        .map(|id| PartyMember::of(&s.h.instance.player(id).unwrap().player).unwrap())
        .collect();
    let view = PartyView {
        id: PartyId(77),
        leader: members[0].character,
        members: members.clone(),
        version: 1,
    };
    let joined = PartyUpdate::Changed {
        view,
        cause: PartyCause::Joined,
        who: members[1].character,
    };
    s.h.input(InstanceInput::Party(PartyInput::Update(joined)));
    let mark = s.mark();
    let quest = s.spun(true);
    assert_eq!(s.accepted(), [quest], "vacuum guard: the spinner has it");
    let told = s.wheel_calls::<pc::ClientGetRandomDynamicQuestRequestParams>(mark);
    assert_eq!(told.len(), 1, "one record, to the spinner's own controller");
    assert!(player(&s).quests.next_spin().is_some(), "the spinner waits");
    let mate_log = &s.h.instance.player(mate).unwrap().player.quests;
    assert!(mate_log.accepted().is_empty());
    assert!(mate_log.pending_accepts().is_empty());
    assert_eq!(mate_log.next_spin(), None);
    assert_eq!(s.jobs_of_quests().len(), 0, "no job for the mate");
    let mate_player = &s.h.instance.player(mate).unwrap().player;
    let catalog = &s.h.instance.content().quests;
    let rules = (WheelSettings::default(), QuestSettings::default());
    assert_eq!(
        may_spin(mate_player, catalog, &rules.0, &rules.1, s.now()),
        Ok(())
    );
}

#[tokio::test]
async fn a_wheel_quest_cannot_be_taken_from_an_npc() {
    let mut s = spinner().await;
    s.accept(&[QuestId(SOLO[0])]);
    assert_eq!(s.accepted(), []);
}

/// K228 (1) has this one exception: the wheel itself.
#[tokio::test]
async fn a_finished_wheel_quest_can_come_again() {
    let mut s = spinner().await;
    for quest in SOLO.map(QuestId) {
        s.give_quest(quest);
        s.finish(quest, None);
    }
    let quest = s.spun(false);
    let again = s.log().get(quest).unwrap();
    assert_eq!((again.count(), again.tasks), (1, [0; 5]));
}

/// Refused or failed: the place is free, the wait does not run, and the next spin works.
#[tokio::test]
async fn a_refused_spin_is_not_used_up() {
    let mut s = spinner().await;
    for failure in [QuestJobFailure::Refused, QuestJobFailure::Database] {
        let mark = s.mark();
        s.spin(false);
        assert_eq!(s.log().pending_accepts().len(), 1);
        s.answer_quest(Err(failure));
        assert_eq!(s.h.instance.player_count(), 1, "nobody is disconnected");
        assert_eq!(s.log().pending_accepts(), []);
        assert_eq!(s.log().next_spin(), None);
        assert_eq!(s.may_turn(mark), [false]);
    }
    s.spun(false);
}

#[tokio::test]
async fn an_unknown_spin_gives_no_second_one() {
    let mut s = spinner().await;
    s.spin(false);
    let job = s.jobs_of_quests().pop().unwrap();
    job.done.send(Err(QuestJobFailure::Lost)).unwrap();
    s.h.tick();
    assert_eq!(s.h.instance.player_count(), 0, "the next entry reads it");
    let last = std::iter::from_fn(|| s.jobs.try_recv().ok()).last();
    match last {
        Some(PersistJob::FinalSave { snapshot, .. }) => assert!(snapshot.quests.is_empty()),
        other => panic!("a final save, not {other:?}"),
    }
}

/// The quest runs out while its player is here (Task 13): given up like any other, with the wait the spin
/// wrote already.
#[tokio::test]
async fn a_wheel_quest_that_runs_out_starts_no_longer_wait() {
    let mut s = spinner().await;
    let quest = s.spun(false);
    let next = s.log().next_spin();
    s.advance(SignedDuration::from_mins(i64::from(MINUTES)));
    s.advance(SignedDuration::from_secs(1));
    assert_eq!(s.accepted(), []);
    let QuestChange::AbandonWheel(known, written) = s.answer_quest(Ok(())) else {
        panic!("the end of a wheel quest");
    };
    assert_eq!((known.quest, Some(written)), (quest, next));
    assert_eq!(s.log().next_spin(), next);
}

#[tokio::test]
async fn the_quest_expires_after_240_minutes() {
    let mut s = spinner().await;
    let now = s.now();
    let quest = s.spun(false);
    let end = now + SignedDuration::from_mins(240);
    assert_eq!(s.log().get(quest).unwrap().expires_at, Some(end));
    assert!(s.log().save().rows.is_empty(), "its row is written");
}
