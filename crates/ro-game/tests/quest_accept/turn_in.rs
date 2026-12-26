//! Turn-ins (Phase 5 Task 11): what is taken and given in the one transaction, why nothing happens at all,
//! and that no order of requests, commits and saves pays twice. What a relog and a crash leave is in the
//! `save` binary (`save/turn_in.rs`), the stored row in `ro-db::quest_repo`.

use ro_content::Expiration;
use ro_content::quest::TaskIndex;
use ro_db::{AccountPremium, OwedPoints, QuestCompletion};
use ro_game::item::{Inventory, ItemInstance, ItemTxnFailure};
use ro_game::premium::Premiums;
use ro_game::quest::log::TurnInState;
use ro_game::quest::schedule::repeatable_at;
use ro_game::quest::script::{QuestAction, QuestHook, QuestScriptError, ScriptAnswer};
use ro_game::quest::turn_in::{Told, TurnInRefusal};
use ro_protocol::enums::{EPremiumType, EQuestTurnStatus, ItemFlag, PlayerResHpType};
use ro_protocol::rpcs::modular_player_character_c as rpc;
use ro_protocol::structs::LinearColor;
use ro_protocol::ue::SourceText;
use ro_util::{Exp, ItemId};

use super::bag::*;
use super::scripts::{PLAIN, Scripts};
use super::*;

const NONE: ItemFlag = ItemFlag::ItemFlagNone;
/// The official line for status 3, spelled as there.
const FAILED: &str =
    "An error has been occured during the quest complete process. Please try again.";
const NOT_MET: &str = "You have not met the requirements of this quest.";
/// The poor player of [`carrier`], and the rich one after [`HIDES`].
const BEFORE: (i64, i64, i64, i64) = (PURSE, 0, 0, 0);
const AFTER: (i64, i64, i64, i64) = (PURSE + GOLD, EXPERIENCE, POINTS_GIVEN, POINTS_GIVEN);

/// A player with `quest` accepted and seven hides.
async fn ready(quest: QuestId) -> Stay {
    let mut s = carrier().await;
    s.give_quest(quest);
    s.fill(&[(inv(3), held(1, HIDE, 7))]);
    s
}

/// Turns `quest` in at the giver.
fn hand_in(s: &mut Stay, quest: QuestId, reward: i32) {
    let giver = s.giver();
    s.turn_in(quest, reward, Some(giver));
}

/// Nothing was started or changed, and the client read `text`: in its combat log or as a system message.
fn assert_refused(s: &mut Stay, mark: usize, text: &[&str]) {
    assert_eq!(s.exchanges().len(), 0);
    assert_eq!([s.logged(mark), s.said(mark)].concat(), text);
    assert_eq!(s.told(mark), [] as [&str; 0]);
    assert_eq!(s.wealth(), BEFORE);
}

// covers: rpc:ModularPlayerCharacter_C.TurnInQuest
#[tokio::test]
async fn a_turn_in_takes_and_gives_in_one_transaction() {
    let mut s = carrier().await;
    let now = s.now();
    let accepted_at = now - SignedDuration::from_mins(20);
    s.give_quest_at(HIDES, accepted_at);
    s.fill(&[(inv(3), held(1, HIDE, 7))]);
    let mark = s.mark();
    hand_in(&mut s, HIDES, 0);
    assert_eq!((s.bag(), s.wealth()), (vec![(HIDE, 7, NONE)], BEFORE));
    assert_eq!(s.accepted(), [HIDES], "nothing before the commit");
    let record = s.answer(Ok(()));
    let done = QuestCompletion {
        quest: HIDES,
        hash: QuestHash(HIDES.0),
        accepted_at,
        count: 0,
        completed_at: now,
        repeatable_at: None,
        owed: OwedPoints {
            experience: EXPERIENCE,
            battle_points: POINTS_GIVEN,
        },
        next_spin: None,
    };
    assert_eq!(completion(&record), done);
    assert_eq!(record.gold.unwrap().delta.get(), GOLD);
    // The staff is for mages.
    let bag = [(SWORD, 1, NONE), (COIN, 3, NONE), (HIDE, 2, NONE)];
    assert_eq!((s.bag(), s.wealth()), (bag.to_vec(), AFTER));
    assert_eq!(s.accepted(), []);
    let finished: Vec<_> = s.log().completed().map(|q| (q.quest, q.count)).collect();
    assert_eq!(finished, [(HIDES, 1)]);
    assert_eq!(s.told(mark), ["ClinetCoplateAcceptQuest"], "no list");
    assert_eq!(s.said(mark), [] as [&str; 0]);
    let points = s.calls::<rpc::SendClinetLoyaltyChangeParams>(mark);
    assert_eq!(points.len(), 1);
}

/// The answer of the official server (session of 2026-12-22, eleven quests): what is taken, each reward as
/// picked up, the finished quest by its place, the gold as type 2, the experience. The battle points were not
/// recorded.
// covers: rpc:ModularPlayerCharacter_C.ClinetCoplateAcceptQuest
#[tokio::test]
async fn the_answer_has_the_official_order() {
    const TOLD: [&str; 6] = [
        "UpdateInventoryNativeRobItemClinet",
        "ClientReceiveLoot",
        "ClinetCoplateAcceptQuest",
        "ChangeGoldClinetSend",
        "SendClinetLoyaltyChange",
        "ChangeExpClinet",
    ];
    let mut s = ready(HIDES).await;
    s.give_quest(CHOICE);
    s.give_quest(POINTS);
    let mark = s.mark();
    // The second of three.
    hand_in(&mut s, CHOICE, 0);
    s.answer(Ok(()));
    let places = |s: &Stay, mark| -> Vec<i32> {
        s.calls::<rpc::ClinetCoplateAcceptQuestParams>(mark)
            .iter()
            .map(|finished| finished.index.unwrap_or(0))
            .collect()
    };
    assert_eq!(places(&s, mark), [1]);
    assert_eq!(s.accepted(), [HIDES, POINTS]);

    let mut s = ready(HIDES).await;
    let mark = s.mark();
    hand_in(&mut s, HIDES, 0);
    s.answer(Ok(()));
    let mut names = s.names(mark);
    names.retain(|name| TOLD.contains(name) || name.contains("UpdateInventory"));
    names.dedup();
    assert_eq!(names, TOLD);
    assert_eq!(places(&s, mark), [0]);
    // Five of the seven hides are gone.
    let taken = s.calls::<rpc::UpdateInventoryNativeRobItemClinetParams>(mark);
    let [taken] = taken.as_slice() else {
        panic!("{taken:?}");
    };
    assert_eq!((taken.slot, taken.amount), (Some(3), Some(2)));
    assert!(!taken.is_remove);
    // A sword and the coins, in the order of the rewards.
    let given = s.calls::<rpc::ClientReceiveLootParams>(mark);
    let given: Vec<_> = given
        .iter()
        .map(|loot| {
            let item = loot.new_item.as_ref().unwrap();
            (item.item_num, item.amount, loot.picket)
        })
        .collect();
    assert_eq!(given, [(SWORD.0, 1, true), (COIN.0, 3, true)]);
    let gold = s.calls::<rpc::ChangeGoldClinetSendParams>(mark);
    assert_eq!(gold.len(), 1);
    assert_eq!(gold[0].type_value, Some(2));
    assert_eq!(gold[0].new_gold, Some(u64::try_from(GOLD).unwrap()));

    // Once more, though it is finished: no answer at all.
    let mark = s.mark();
    hand_in(&mut s, HIDES, 0);
    s.h.tick();
    assert_eq!(s.told(mark), [] as [&str; 0]);
    assert_eq!([s.logged(mark), s.said(mark)].concat(), [] as [&str; 0]);
}

/// The save that follows holds the points and names the completion whose owed values it clears.
#[tokio::test]
async fn the_points_are_saved_with_their_mark() {
    let mut s = ready(HIDES).await;
    hand_in(&mut s, HIDES, 0);
    s.answer(Ok(()));
    let saves: Vec<_> = std::iter::from_fn(|| s.jobs.try_recv().ok())
        .filter_map(|job| match job {
            PersistJob::NoticedSnapshot { snapshot, .. } => Some(snapshot),
            _ => None,
        })
        .collect();
    let last = saves.last().expect("a save right after the turn-in");
    assert_eq!((last.experience, last.quests.owed.len()), (EXPERIENCE, 1));
    assert_eq!(last.quests.owed[0].count, 1);
    for save in &saves {
        let has_points = save.experience == EXPERIENCE;
        assert_eq!(!save.quests.owed.is_empty(), has_points, "never apart");
    }
}

#[tokio::test]
async fn the_chosen_reward_only() {
    for (index, given) in [(0, (SWORD, 1, NONE)), (2, (COIN, 3, NONE))] {
        let mut s = ready(CHOICE).await;
        hand_in(&mut s, CHOICE, index);
        s.answer(Ok(()));
        assert_eq!(s.bag(), [given, (HIDE, 2, NONE)]);
    }
    // Another class's, beyond the list, below it.
    for index in [1, 3, -1, i32::MAX, i32::MIN] {
        let mut s = ready(CHOICE).await;
        let mark = s.mark();
        hand_in(&mut s, CHOICE, index);
        let text = ["Quest could not be completed. (Invalid reward selection)"];
        assert_refused(&mut s, mark, &text);
        assert_eq!(s.bag(), [(HIDE, 7, NONE)], "{index}");
    }
}

/// G-P5-04: without a reward for the class, or without any, the index says nothing.
#[tokio::test]
async fn a_class_without_a_reward_still_finishes() {
    for index in [0, 5, -1] {
        let mut s = ready(FOR_MAGES).await;
        hand_in(&mut s, FOR_MAGES, index);
        s.answer(Ok(()));
        assert_eq!(s.bag(), [(HIDE, 2, NONE)]);
        assert_eq!(s.accepted(), []);
    }
    let mut s = carrier().await;
    s.give_quest(POINTS);
    hand_in(&mut s, POINTS, 9);
    let record = s.answer(Ok(()));
    assert_eq!(
        (record.ops.len(), record.gold, record.log.len()),
        (0, None, 0)
    );
    let wealth = (PURSE, EXPERIENCE, POINTS_GIVEN, POINTS_GIVEN);
    assert_eq!(s.wealth(), wealth, "a quest that moves no item");
}

/// The player has turned its experience gain off: the items and the gold come, the experience does not, and
/// turning the gain on again does not bring it (K239 (5)).
#[tokio::test]
async fn a_turn_in_with_the_experience_off_gives_the_rest_for_good() {
    let switch = |n_value| {
        let params = rpc::ServerSetDisableXpGainParams { n_value };
        call(&params, &udp::MODULAR_PLAYER_CHARACTER_C)
    };
    let mut s = ready(HIDES).await;
    s.send(&[switch(true)]);
    hand_in(&mut s, HIDES, 0);
    let record = s.answer(Ok(()));
    let Some(ro_db::QuestWrite::Complete(done)) = record.quest else {
        panic!("no completion in the transaction");
    };
    let owed = OwedPoints {
        experience: 0,
        battle_points: POINTS_GIVEN,
    };
    assert_eq!(done.owed, owed);
    let rest = (PURSE + GOLD, 0, POINTS_GIVEN, POINTS_GIVEN);
    assert_eq!(s.wealth(), rest);
    assert_eq!(s.bag().len(), 3, "hides left, a sword and coins");
    s.send(&[switch(false)]);
    s.h.tick();
    assert_eq!(s.wealth(), rest);
}

#[tokio::test]
async fn an_unfinished_task_finishes_nothing() {
    // Too few hides.
    let mut s = ready(HIDES).await;
    s.fill(&[(inv(0), held(1, HIDE, 4))]);
    let mark = s.mark();
    hand_in(&mut s, HIDES, 0);
    assert_refused(&mut s, mark, &[NOT_MET]);
    // No kill yet.
    let mut s = carrier().await;
    s.accept(&[POINTS]);
    let mark = s.mark();
    hand_in(&mut s, POINTS, 0);
    assert_refused(&mut s, mark, &[NOT_MET]);
    s.player_mut().quests.raise(POINTS, TaskIndex(0), 1, 1);
    hand_in(&mut s, POINTS, 0);
    assert_eq!(s.exchanges().len(), 1, "vacuum guard");
}

/// Protected, sealed, over, of the test shop, worn or banked: not taken and not counted. Bound and timed
/// pieces are used up like any other.
#[tokio::test]
async fn only_pieces_that_may_be_used_up_count() {
    let mut s = ready(HIDES).await;
    let now = s.now();
    let soon = now + SignedDuration::from_mins(1);
    let hide = |change: &dyn Fn(&mut ItemInstance)| {
        let mut item = held(1, HIDE, 5);
        change(&mut item);
        item
    };
    let locked = ItemFlag::ItemFlagLockall;
    let protected = ro_game::item::protection::protected_form(NONE).unwrap();
    for (what, item, counts) in [
        ("plain", hide(&|_| {}), true),
        ("bound", hide(&|i| i.flag = ItemFlag::ItemFlagBound), true),
        (
            "of an accept",
            hide(&|i| i.flag = ItemFlag::ItemFlagNotTrademerchantbank),
            true,
        ),
        ("timed", hide(&|i| i.expires_at = Some(soon)), true),
        ("over", hide(&|i| i.expires_at = Some(now)), false),
        ("protected", hide(&|i| i.flag = protected), false),
        ("locked", hide(&|i| i.flag = locked), false),
        ("test shop", hide(&|i| i.is_test_shop_item = true), false),
    ] {
        let player = &s.h.instance.player(s.h.viewer).unwrap().player;
        let mut player = player.clone();
        let mut bag = Inventory::new();
        bag.place(inv(0), item, true).unwrap();
        player.inventory = bag;
        let planned = plan(&s, &player, HIDES);
        assert_eq!(planned.is_ok(), counts, "{what}: {planned:?}");
    }
    let at = ro_game::item::SlotRef::new(ro_game::item::Container::Bank, 0).unwrap();
    s.fill(&[(at, held(1, HIDE, 5))]);
    let player = &s.h.instance.player(s.h.viewer).unwrap().player;
    assert_eq!(plan(&s, player, HIDES).err(), Some(TurnInRefusal::Tasks));
}

/// The plan of a turn-in without a script's wishes.
fn plan(
    s: &Stay,
    player: &Player,
    quest: QuestId,
) -> Result<ro_game::item::ItemTxn, TurnInRefusal> {
    use ro_game::quest::turn_in::{TurnInAnswer, TurnInTerms, plan_turn_in};
    let content = s.h.instance.content();
    let limits = s.h.instance.txn_limits(s.h.viewer).unwrap();
    let terms = TurnInTerms {
        reward: 0,
        gains_experience: true,
        next_spin: None,
        counterpart: ro_game::item::Counterpart::Npc(GIVER),
        limits: &limits,
        now: s.now(),
    };
    let quest = content.quests.quest(quest).unwrap();
    plan_turn_in(player, quest, &TurnInAnswer::default(), &terms, content)
}

/// Every slot is taken; the hides leave one behind or none.
fn full_bag(hides: u32) -> Vec<(ro_game::item::SlotRef, ItemInstance)> {
    let size = Inventory::new().free_slots(ro_game::item::Container::Inventory);
    let size = u16::try_from(size).unwrap();
    let mut items: Vec<_> = (0..size - 1)
        .map(|slot| (inv(slot), held(i64::from(slot) + 1, STAFF, 1)))
        .collect();
    items.push((inv(size - 1), held(999, HIDE, hides)));
    items
}

#[tokio::test]
async fn a_full_bag_takes_nothing() {
    let mut s = ready(HIDES).await;
    // A slot becomes free, and two are needed.
    s.fill(&full_bag(5));
    let before = s.bag();
    let mark = s.mark();
    hand_in(&mut s, HIDES, 0);
    assert_refused(
        &mut s,
        mark,
        &["Quest could not be completed. (Your inventory was full)"],
    );
    assert_eq!((s.bag(), s.accepted()), (before, vec![HIDES]));
}

/// The official record as a whole: the literal with its key, the red colour, on the pawn, once.
// covers: rpc:ModularPlayerCharacter_C.AddInfoLogWindow
#[tokio::test]
async fn a_full_bag_is_told_as_the_official_server_tells_it() {
    let mut s = ready(HIDES).await;
    s.fill(&full_bag(5));
    let mark = s.mark();
    hand_in(&mut s, HIDES, 0);
    let line = rpc::AddInfoLogWindowParams {
        log_string: Some(SourceText::literal(
            "F6F1EB9344437A16F277668DFFFD3040",
            "Quest could not be completed. (Your inventory was full)",
        )),
        log_color: Some(LinearColor {
            r: 1.0,
            g: 0.000_304,
            b: 0.000_304,
            a: 1.0,
        }),
    };
    assert_eq!(s.calls::<rpc::AddInfoLogWindowParams>(mark), [line]);
    assert_eq!(s.said(mark), [] as [&str; 0]);
}

#[tokio::test]
async fn freed_bring_slots_count_for_the_rewards() {
    let mut s = ready(CHOICE).await;
    s.fill(&full_bag(5));
    hand_in(&mut s, CHOICE, 0);
    s.answer(Ok(()));
    assert_eq!(s.bag().last(), Some(&(SWORD, 1, NONE)));
    // One hide more, and the slot stays taken.
    let mut s = ready(CHOICE).await;
    s.fill(&full_bag(6));
    let mark = s.mark();
    hand_in(&mut s, CHOICE, 0);
    assert_refused(
        &mut s,
        mark,
        &["Quest could not be completed. (Your inventory was full)"],
    );
}

#[tokio::test]
async fn too_much_weight_or_gold_takes_nothing() {
    let mut s = ready(HIDES).await;
    // 7 hides carried, 13 to come.
    s.player_mut().weight.maximum = 19;
    let mark = s.mark();
    hand_in(&mut s, HIDES, 0);
    assert_refused(
        &mut s,
        mark,
        &["Your inventory weight has maximum exceeded."],
    );
    s.player_mut().weight.maximum = 20;
    s.player_mut().gold = ro_util::Gold(2_100_000_000 - GOLD + 1);
    let mark = s.mark();
    hand_in(&mut s, HIDES, 0);
    assert_eq!(s.said(mark), ["You cannot carry that much Gold."]);
    assert_eq!(s.exchanges().len(), 0);
    s.player_mut().gold = ro_util::Gold(2_100_000_000 - GOLD);
    hand_in(&mut s, HIDES, 0);
    assert_eq!(s.exchanges().len(), 1, "vacuum guard");
}

#[tokio::test]
async fn a_disabled_quest_is_not_turned_in() {
    fn content() -> Content {
        item_world(item_quests())
            .quest_disabled_hash(QuestHash(HIDES.0))
            .build()
            .unwrap()
    }
    let mut s = carrier_with(content).await;
    s.give_quest(HIDES);
    s.fill(&[(inv(0), held(1, HIDE, 5))]);
    let mark = s.mark();
    hand_in(&mut s, HIDES, 0);
    let text = ["This quest is currently deactivated and cannot be completed."];
    assert_refused(&mut s, mark, &text);
}

/// The official numbers, all seven; the official line for each number that has one, a text of ours for
/// the rest.
#[test]
fn a_refusal_names_its_status_and_its_reason() {
    use ro_game::item::TxnError;
    let mut keys = std::collections::BTreeSet::new();
    for (refusal, status) in [
        (TurnInRefusal::BagFull, 1),
        (TurnInRefusal::TooHeavy, 2),
        (TurnInRefusal::NotNow, 3),
        (TurnInRefusal::GoldCap, 3),
        (TurnInRefusal::NotWritten, 3),
        (TurnInRefusal::Item(TxnError::ForbiddenFlag), 3),
        (TurnInRefusal::RewardSelect, 4),
        (TurnInRefusal::Disabled, 5),
        (TurnInRefusal::Level, 6),
        (TurnInRefusal::Tasks, 6),
        (TurnInRefusal::Time, 6),
    ] {
        assert_eq!(u8::from(refusal.status()), status, "{refusal:?}");
        let official = match refusal {
            TurnInRefusal::NotNow | TurnInRefusal::GoldCap => false,
            _ => status != 6,
        };
        match refusal.told().unwrap() {
            Told::Official(line) => {
                assert!(official, "{refusal:?}");
                assert_eq!(line.key.len(), 32);
                assert!(!line.text.is_empty());
                keys.insert((status, line.key));
            }
            Told::Ours(text) => assert!(!official && !text.is_empty(), "{refusal:?}"),
        }
    }
    for silent in [
        TurnInRefusal::NotAccepted,
        TurnInRefusal::UnderWay,
        TurnInRefusal::Owed,
    ] {
        assert_eq!(silent.told(), None);
    }
    let statuses: Vec<_> = keys.iter().map(|(status, _)| *status).collect();
    assert_eq!(statuses, [1, 2, 3, 4, 5], "one line per status");
    assert_eq!(u8::from(EQuestTurnStatus::QuestSucces), 0);
}

/// Official forum, thread 20483: above its range a quest is not turned in any more, one of a single level is.
#[test]
fn a_range_ends_at_its_highest_level() {
    use ro_content::quest::Limits;
    use ro_game::quest::turn_in::has_outgrown;
    let mut quest = hunt(WOLVES);
    for (lowest, highest, level, is_over) in [
        (74, 76, 74, false),
        (74, 76, 76, false),
        (74, 76, 77, true),
        // Below the range, no range, no highest level, one level.
        (74, 76, 73, false),
        (0, 0, 85, false),
        (74, 0, 85, false),
        (83, 83, 84, false),
        (0, 76, 77, true),
    ] {
        quest.conditions.level = Limits::from_stored(lowest, highest);
        let judged = has_outgrown(&quest, level);
        assert_eq!(judged, is_over, "{lowest} to {highest} at {level}");
    }
}

/// At the NPC and from afar. The player reads why, keeps items and quest, and can still give it up.
#[tokio::test]
async fn an_outgrown_quest_is_not_turned_in() {
    fn content() -> Content {
        let mut quests = item_quests();
        for quest in &mut quests {
            quest.conditions.level = ro_content::quest::Limits::from_stored(1, 2);
        }
        item_world(quests).build().unwrap()
    }
    let text = ["Your level is too high to complete this quest."];
    let mut s = carrier_with(content).await;
    s.give_quest(HIDES);
    s.give_quest(AFAR);
    s.fill(&[(inv(0), held(1, HIDE, 5))]);
    s.player_mut().level = 3;
    let mark = s.mark();
    hand_in(&mut s, HIDES, 0);
    assert_refused(&mut s, mark, &text);
    let mark = s.mark();
    s.turn_in(AFAR, 0, None);
    assert_refused(&mut s, mark, &text);
    assert_eq!(s.bag(), [(HIDE, 5, NONE)]);
    assert_eq!(s.accepted(), [HIDES, AFAR]);
    s.abandon(by_path(&path(AFAR)));
    assert_eq!(s.accepted(), [HIDES]);
    s.player_mut().level = 2;
    hand_in(&mut s, HIDES, 0);
    assert_eq!(s.exchanges().len(), 1, "vacuum guard");
}

#[tokio::test]
async fn the_wrong_npc_is_refused() {
    let mut s = ready(HIDES).await;
    let (giver, other) = (s.giver(), s.other());
    let mark = s.mark();
    s.turn_in(HIDES, 0, Some(other.clone()));
    s.turn_in(HIDES, 0, Some(ObjectRef::new(0)));
    let at = s.player_mut().unit.position;
    s.player_mut().unit.position = at + Vec3::X * 5_000.0;
    s.turn_in(HIDES, 0, Some(giver.clone()));
    s.player_mut().unit.position = at;
    let names = s.names(mark);
    let far = names
        .iter()
        .filter(|name| **name == "NpcMesafeError")
        .count();
    assert_eq!(
        far, 1,
        "only the far player hears the client's own line (P9-344)"
    );
    assert_refused(&mut s, mark, &[]);
    // A delivery ends at the other one, and only there.
    s.give_quest(MAIL);
    s.fill(&[(inv(0), held(1, LETTER, 1))]);
    s.turn_in(MAIL, 0, Some(giver));
    assert_refused(&mut s, mark, &[]);
    s.turn_in(MAIL, 0, Some(other));
    s.answer(Ok(()));
    assert_eq!(s.bag(), []);
    assert_eq!(s.wealth().0, PURSE + GOLD);
}

#[tokio::test]
async fn remote_needs_auto_complete() {
    let mut s = ready(HIDES).await;
    let mark = s.mark();
    s.turn_in(HIDES, 0, None);
    assert_refused(&mut s, mark, &[]);
    s.give_quest(AFAR);
    // The place does not matter.
    s.player_mut().unit.position += Vec3::X * 5_000.0;
    s.turn_in(AFAR, 0, None);
    s.answer(Ok(()));
    assert_eq!(s.accepted(), [HIDES]);
    assert_eq!(s.wealth().1, AFAR_EXPERIENCE);
}

#[tokio::test]
async fn a_dead_player_turns_in_nothing_remotely() {
    let mut s = carrier().await;
    s.give_quest(AFAR);
    let posture = s.player_mut().activity.posture;
    s.player_mut().activity.posture = PlayerResHpType::PlayerUserDead;
    assert!(s.player_mut().is_dead());
    let mark = s.mark();
    s.turn_in(AFAR, 0, None);
    assert_refused(&mut s, mark, &["You are busy right now!"]);
    s.player_mut().activity.posture = posture;
    s.turn_in(AFAR, 0, None);
    assert_eq!(s.exchanges().len(), 1, "vacuum guard");
}

#[tokio::test]
async fn a_quest_whose_time_is_over_is_not_turned_in() {
    fn content() -> Content {
        let mut quests = item_quests();
        for quest in &mut quests {
            quest.expiration_minutes = (quest.id == HIDES).then_some(MINUTES);
        }
        item_world(quests).build().unwrap()
    }
    let mut s = carrier_with(content).await;
    let limit = SignedDuration::from_mins(i64::from(MINUTES));
    let accepted_at = s.now() - limit;
    s.give_quest_at(HIDES, accepted_at);
    s.fill(&[(inv(0), held(1, HIDE, 5))]);
    let player = s.h.instance.player(s.h.viewer).unwrap().player.clone();
    assert!(plan(&s, &player, HIDES).is_ok(), "the last moment");
    s.advance(SignedDuration::from_millis(1));
    let mark = s.mark();
    hand_in(&mut s, HIDES, 0);
    assert_refused(&mut s, mark, &[NOT_MET]);
}

/// The wait counts from the turn-in, not from the accept.
#[tokio::test]
async fn a_repeat_waits_from_the_turn_in() {
    let mut s = carrier().await;
    let accepted_at = s.now() - SignedDuration::from_hours(3);
    s.give_quest_at(NIGHTLY, accepted_at);
    s.fill(&[(inv(3), held(1, HIDE, 7))]);
    let end = s.now() + SignedDuration::from_hours(i64::from(HOURS));
    hand_in(&mut s, NIGHTLY, 0);
    // The commit comes later than the turn-in; its time is the turn-in's.
    s.h.clock.advance(std::time::Duration::from_secs(5));
    let record = s.answer(Ok(()));
    assert_eq!(completion(&record).repeatable_at, Some(end));
    let finished = *s.log().completed().next().unwrap();
    assert_eq!(finished.repeatable_at, Some(end));
    assert_eq!(repeatable_at(&s.quest(HIDES), end), None);
    let mut long = s.quest(NIGHTLY);
    long.repeat_hours = Some(u32::MAX);
    assert_eq!(repeatable_at(&long, end), Some(Timestamp::MAX));
}

#[tokio::test]
async fn premium_experience_replaces_the_normal_one() {
    let mut s = ready(HIDES).await;
    let now = s.now();
    let premium = AccountPremium {
        premium_type: i16::from(u8::from(EPremiumType::XpPremium)),
        active_server: 0,
        expires_at: now + SignedDuration::from_hours(24),
        is_active: true,
    };
    s.player_mut().premiums = Premiums::from_stored(
        &[premium],
        now.as_second(),
        ro_game::server_number::ServerNumber::DEVELOPMENT,
    );
    hand_in(&mut s, HIDES, 0);
    let record = s.answer(Ok(()));
    let owed = completion(&record).owed.experience;
    assert_eq!(
        (owed, s.wealth().1),
        (PREMIUM_EXPERIENCE, PREMIUM_EXPERIENCE)
    );
}

/// 800 of the 1,000 of level 1, and 500 more.
#[tokio::test]
async fn experience_can_raise_the_level() {
    let mut s = ready(HIDES).await;
    s.player_mut().exp = Exp(800);
    let mark = s.mark();
    hand_in(&mut s, HIDES, 0);
    s.answer(Ok(()));
    let player = s.player_mut();
    assert_eq!((player.level, player.exp), (2, Exp(300)));
    let change = s.calls::<rpc::ChangePlayerLvlClinetParams>(mark);
    assert_eq!(change.len(), 1);
    // The save of the level carries the mark as well: the points are not given again.
    let owed: Vec<usize> = std::iter::from_fn(|| s.jobs.try_recv().ok())
        .filter_map(|job| match job {
            PersistJob::NoticedSnapshot { snapshot, .. } if snapshot.level == 2 => {
                Some(snapshot.quests.owed.len())
            }
            _ => None,
        })
        .collect();
    assert!(!owed.is_empty() && owed.iter().all(|marks| *marks == 1));
}

/// The client's switch: no experience, nothing owed, and the player is told. What was owed when it was on is
/// given although it is off by the commit.
#[tokio::test]
async fn experience_turned_off_is_neither_given_nor_owed() {
    let switch = |s: &mut Stay, n_value: bool| {
        let params = rpc::ServerSetDisableXpGainParams { n_value };
        s.send(&[call(&params, &udp::MODULAR_PLAYER_CHARACTER_C)]);
    };
    let mut s = ready(HIDES).await;
    switch(&mut s, true);
    let mark = s.mark();
    hand_in(&mut s, HIDES, 0);
    let record = s.answer(Ok(()));
    let owed = completion(&record).owed;
    assert_eq!((owed.experience, owed.battle_points), (0, POINTS_GIVEN));
    assert_eq!(s.wealth(), (PURSE + GOLD, 0, POINTS_GIVEN, POINTS_GIVEN));
    assert_eq!(s.said(mark).len(), 1);

    let mut s = ready(HIDES).await;
    hand_in(&mut s, HIDES, 0);
    switch(&mut s, true);
    s.answer(Ok(()));
    assert_eq!(s.wealth(), AFTER);
}

/// Minutes count from the turn-in; the flag and the duration of the data are the item's.
#[tokio::test]
async fn a_reward_with_minutes_gets_its_end_time() {
    fn content() -> Content {
        let mut quests = item_quests();
        let hides = quests.iter_mut().find(|quest| quest.id == HIDES).unwrap();
        let sword = &mut hides.rewards.items[0];
        sword.expiration = Expiration::Minutes(30);
        sword.flag = ItemFlag::ItemFlagNotTrademerchant;
        sword.duration = Some(12);
        item_world(quests).build().unwrap()
    }
    let mut s = carrier_with(content).await;
    s.give_quest(HIDES);
    s.fill(&[(inv(3), held(1, HIDE, 7))]);
    let end = s.now() + SignedDuration::from_mins(30);
    hand_in(&mut s, HIDES, 0);
    s.answer(Ok(()));
    let bag = &s.player_mut().inventory;
    let sword = bag.get(inv(0)).unwrap();
    assert_eq!((sword.item, sword.expires_at), (SWORD, Some(end)));
    let flag = ItemFlag::ItemFlagNotTrademerchant;
    assert_eq!((sword.flag, sword.duration), (flag, 12));
    let coins = bag.get(inv(1)).unwrap();
    assert_eq!((coins.expires_at, coins.duration), (None, 600));
}

/// The same request twice, and the same quest at the NPC and from afar, in one tick and after it.
#[tokio::test]
async fn two_turn_ins_in_one_tick_pay_once() {
    let mut s = ready(HIDES).await;
    let giver = s.giver();
    let ask = || turn_in_call(HIDES, 0, Some(giver.clone()));
    s.send(&[ask(), ask(), turn_in_call(HIDES, 0, None)]);
    s.send(&[ask()]);
    let state = s.log().get(HIDES).unwrap().turn_in;
    assert!(matches!(state, TurnInState::Pending(_)), "{state:?}");
    s.answer(Ok(()));
    for _ in 0..3 {
        s.send(&[ask()]);
        s.h.tick();
    }
    assert_eq!(s.exchanges().len(), 0);
    assert_eq!(s.wealth(), AFTER);
    assert_eq!(s.bag().last(), Some(&(HIDE, 2, NONE)));
}

/// K228 (1): at the NPC, from afar, and after another accept is asked for.
#[tokio::test]
async fn a_finished_quest_cannot_be_turned_in_again() {
    let mut s = ready(HIDES).await;
    hand_in(&mut s, HIDES, 0);
    s.answer(Ok(()));
    s.fill(&[(inv(0), held(1, HIDE, 50))]);
    let gold = s.wealth();
    let mark = s.mark();
    hand_in(&mut s, HIDES, 0);
    s.turn_in(HIDES, 0, None);
    s.accept(&[HIDES]);
    hand_in(&mut s, HIDES, 0);
    assert_eq!((s.accepted(), s.exchanges().len()), (vec![], 0));
    assert_eq!((s.bag(), s.wealth()), (vec![(HIDE, 50, NONE)], gold));
    assert_eq!(s.told(mark), [] as [&str; 0]);
}

/// Another quest in the same tick waits for the first commit instead of being lost.
#[tokio::test]
async fn a_second_quest_waits_for_the_commit_of_the_first() {
    let mut s = ready(HIDES).await;
    s.give_quest(POINTS);
    let giver = s.giver();
    s.send(&[
        turn_in_call(HIDES, 0, Some(giver.clone())),
        turn_in_call(POINTS, 0, Some(giver)),
    ]);
    assert_eq!(completion(&s.answer(Ok(()))).quest, HIDES);
    s.h.tick();
    assert_eq!(completion(&s.answer(Ok(()))).quest, POINTS);
    assert_eq!(s.accepted(), []);
    assert_eq!(s.wealth().2, 2 * POINTS_GIVEN);

    // No answer for two seconds: it is dropped, and the player is told.
    let mut s = ready(HIDES).await;
    s.give_quest(POINTS);
    hand_in(&mut s, HIDES, 0);
    hand_in(&mut s, POINTS, 0);
    let mark = s.mark();
    s.advance(SignedDuration::from_millis(1_900));
    assert_eq!(s.said(mark), [] as [&str; 0]);
    s.advance(SignedDuration::from_millis(100));
    s.h.tick();
    assert_eq!(s.said(mark), ["You are busy right now!"]);
    s.answer(Ok(()));
    s.h.tick();
    assert_eq!((s.accepted(), s.exchanges().len()), (vec![POINTS], 0));
}

#[tokio::test]
async fn a_refused_commit_opens_the_quest_again() {
    let mut s = ready(HIDES).await;
    for failure in [ItemTxnFailure::Conflict, ItemTxnFailure::Database] {
        let mark = s.mark();
        hand_in(&mut s, HIDES, 0);
        s.answer(Err(failure));
        assert_eq!(s.log().get(HIDES).unwrap().turn_in, TurnInState::Open);
        assert_refused(&mut s, mark, &[FAILED]);
        assert_eq!(s.bag(), [(HIDE, 7, NONE)]);
    }
    hand_in(&mut s, HIDES, 0);
    s.answer(Ok(()));
    assert_eq!(s.wealth(), AFTER);
}

/// The player leaves, and its final save says nothing of the quest: the database decides.
#[tokio::test]
async fn an_unknown_commit_is_in_no_save() {
    for answer in [
        Some(ItemTxnFailure::OutcomeUnknown),
        Some(ItemTxnFailure::Lost),
        None,
    ] {
        let mut s = ready(HIDES).await;
        hand_in(&mut s, HIDES, 0);
        let job = s.exchanges().pop().unwrap();
        match answer {
            Some(failure) => job.done.send(Err(failure)).unwrap(),
            None => drop(job),
        }
        s.h.tick();
        assert_eq!(s.h.instance.player_count(), 0, "{answer:?}");
        let snapshot = match std::iter::from_fn(|| s.jobs.try_recv().ok()).last() {
            Some(PersistJob::FinalSave { snapshot, .. }) => snapshot,
            other => panic!("{answer:?}: a final save, not {other:?}"),
        };
        assert!(snapshot.quests.is_empty());
        assert_eq!(snapshot.experience, 0);
    }
}

/// While the points of the last completion are not saved, the next turn-in of the same quest waits. When the
/// save that would clear them is lost, another one is queued.
#[tokio::test]
async fn a_second_turn_in_waits_for_the_clearing_save() {
    let mut s = carrier().await;
    s.give_quest(AFAR);
    s.turn_in(AFAR, 0, None);
    s.answer(Ok(()));
    s.give_quest(AFAR);
    // The save is lost: its word closes without one.
    while s.jobs.try_recv().is_ok() {}
    s.turn_in(AFAR, 0, None);
    assert_eq!(s.exchanges().len(), 0);
    s.held.clear();
    while s.jobs.try_recv().is_ok() {}
    s.h.tick();
    s.h.tick();
    s.advance(SignedDuration::from_secs(4));
    let mut saves = Vec::new();
    while let Ok(job) = s.jobs.try_recv() {
        match job {
            PersistJob::NoticedSnapshot {
                snapshot,
                committed,
            } => saves.push((snapshot, committed)),
            PersistJob::ItemTxn(_) => panic!("it has to wait, however long"),
            _ => {}
        }
    }
    let (snapshot, committed) = saves.pop().expect("a new save");
    let mark = snapshot.quests.owed[0];
    let report = ro_db::SaveReport {
        quests: Vec::new(),
        owed: vec![ro_db::OwedCleared {
            mark,
            experience: true,
            battle_points: true,
        }],
    };
    committed.send(report).unwrap();
    s.h.tick();
    s.h.tick();
    let record = s.answer(Ok(()));
    assert_eq!(completion(&record).count, 1);
    assert_eq!(s.wealth().1, 2 * AFAR_EXPERIENCE);
}

/// A mark that no save can clear (its completion's row is gone: every save confirms and clears nothing) does
/// not make a waiting turn-in queue saves for ever (P9-358): after
/// `MOST_CLEARING_SAVES` saves of its own it is dropped with the status-3 line, and the saves stop.
#[tokio::test]
async fn a_turn_in_whose_mark_never_clears_stops_queueing_saves() {
    use ro_game::quest::turn_in::MOST_CLEARING_SAVES;

    let mut s = carrier().await;
    s.give_quest(AFAR);
    s.turn_in(AFAR, 0, None);
    s.answer(Ok(()));
    s.give_quest(AFAR);
    let mark = s.mark();
    s.turn_in(AFAR, 0, None);
    // Answers every save with a report that clears nothing; how many it answered.
    let confirm = |s: &mut Stay| {
        let mut answered = 0;
        while let Ok(job) = s.jobs.try_recv() {
            match job {
                PersistJob::NoticedSnapshot { committed, .. } => {
                    committed.send(ro_db::SaveReport::default()).unwrap();
                    answered += 1;
                }
                PersistJob::ItemTxn(_) => panic!("the quest is never paid twice"),
                _ => {}
            }
        }
        answered
    };
    let mut answered = 0;
    for _ in 0..40 {
        answered += confirm(&mut s);
        s.h.tick();
    }
    assert!(
        answered > usize::from(MOST_CLEARING_SAVES),
        "vacuum guard: the turn-in asked for its saves ({answered})"
    );
    assert_eq!(s.exchanges().len(), 0);
    assert_eq!([s.logged(mark), s.said(mark)].concat(), [FAILED]);
    let mut later = 0;
    for _ in 0..40 {
        later += confirm(&mut s);
        s.h.tick();
    }
    assert_eq!(later, 0, "no save is asked for any more");
}

#[tokio::test]
async fn a_held_turn_in_ends_with_the_quest() {
    let mut s = carrier().await;
    s.give_quest(AFAR);
    s.turn_in(AFAR, 0, None);
    s.answer(Ok(()));
    s.give_quest(AFAR);
    s.turn_in(AFAR, 0, None);
    s.abandon(by_path(&path(AFAR)));
    s.h.tick();
    s.give_quest(AFAR);
    s.h.tick();
    assert_eq!(s.exchanges().len(), 0, "asked for before the abandon");
    assert_eq!(s.accepted(), [AFAR]);
}

/// The bring item leaves in the same tick by another way: the slot is locked, so one of the two gets it.
#[tokio::test]
async fn a_bring_item_is_used_once_in_one_tick() {
    let mut s = ready(HIDES).await;
    s.give_quest(CHOICE);
    s.fill(&[(inv(0), held(1, HIDE, 5))]);
    let giver = s.giver();
    s.send(&[
        turn_in_call(HIDES, 0, Some(giver.clone())),
        turn_in_call(CHOICE, 0, Some(giver)),
    ]);
    let mark = s.mark();
    s.answer(Ok(()));
    s.h.tick();
    assert_eq!(s.exchanges().len(), 0);
    assert_eq!(s.accepted(), [CHOICE]);
    assert_eq!(s.said(mark), [NOT_MET]);
}

const WITH_A_SAY: &[QuestHook] = &[
    QuestHook::Accepted,
    QuestHook::CanTurnIn,
    QuestHook::TurnedIn,
];

fn standard(actions: &[QuestAction]) -> scripts::Answer {
    Ok(ScriptAnswer::Standard(actions.to_vec()))
}

#[tokio::test]
async fn every_turn_in_asks_the_script_once() {
    let mut s = ready(HIDES).await;
    let scripts = Scripts::new(PLAIN, Vec::new());
    s.script(&scripts);
    hand_in(&mut s, HIDES, 0);
    hand_in(&mut s, HIDES, 0);
    assert_eq!(scripts.asked(), [(QuestHook::TurnedIn, HIDES)]);
    s.answer(Ok(()));
    // What the rules refuse never reaches the last hook; the first one may waive a task.
    let mut s = ready(HIDES).await;
    s.fill(&[]);
    let scripts = Scripts::new(WITH_A_SAY, Vec::new());
    s.script(&scripts);
    hand_in(&mut s, HIDES, 0);
    assert_eq!(scripts.asked(), [(QuestHook::CanTurnIn, HIDES)]);
}

#[tokio::test]
async fn a_waived_task_takes_nothing() {
    let mut s = ready(HIDES).await;
    s.fill(&[(inv(5), held(1, HIDE, 4))]);
    let waive = QuestAction::WaiveTask { task: TaskIndex(0) };
    s.script(&Scripts::new(WITH_A_SAY, vec![standard(&[waive])]));
    hand_in(&mut s, HIDES, 0);
    s.answer(Ok(()));
    let bag = [(SWORD, 1, NONE), (COIN, 3, NONE), (HIDE, 4, NONE)];
    assert_eq!((s.bag(), s.wealth()), (bag.to_vec(), AFTER));
}

/// What the script gives and takes is part of the transaction; its text comes after the commit.
#[tokio::test]
async fn script_items_join_the_turn_in() {
    let give = |count| QuestAction::GiveItem { item: COIN, count };
    let take = |count| QuestAction::TakeItem { item: HIDE, count };
    let say = QuestAction::Say("Well done.".to_owned());
    let mut s = ready(HIDES).await;
    // 5 for the task and 3 more are too many.
    let answers = vec![
        standard(&[give(4), take(3), say.clone()]),
        standard(&[give(4), take(2), say]),
    ];
    s.script(&Scripts::new(PLAIN, answers));
    let mark = s.mark();
    hand_in(&mut s, HIDES, 0);
    assert_refused(&mut s, mark, &[NOT_MET]);
    let mark = s.mark();
    hand_in(&mut s, HIDES, 0);
    assert_eq!(s.said(mark), [] as [&str; 0]);
    let record = s.answer(Ok(()));
    assert!(record.quest.is_some());
    assert_eq!(s.bag(), [(SWORD, 1, NONE), (COIN, 7, NONE)]);
    assert_eq!(s.said(mark), ["Well done."]);
}

#[tokio::test]
async fn a_script_without_an_answer_takes_and_gives_nothing() {
    let task = TaskIndex(0);
    let progress = QuestAction::AddProgress { task, amount: 1 };
    let item: ItemId = COIN;
    let failed = FAILED;
    for (answers, text) in [
        (vec![Err(QuestScriptError::Missing)], failed),
        (
            vec![scripts::NOTHING, Err(QuestScriptError::Failed)],
            failed,
        ),
        (
            vec![Ok(ScriptAnswer::Refuse("Not yet.".to_owned()))],
            "Not yet.",
        ),
        // Each hook has its own requests.
        (
            vec![standard(&[QuestAction::GiveItem { item, count: 1 }])],
            failed,
        ),
        (vec![scripts::NOTHING, standard(&[progress])], failed),
    ] {
        let mut s = ready(HIDES).await;
        s.script(&Scripts::new(WITH_A_SAY, answers));
        let mark = s.mark();
        hand_in(&mut s, HIDES, 0);
        assert_refused(&mut s, mark, &[text]);
        assert_eq!(s.bag(), [(HIDE, 7, NONE)]);
        hand_in(&mut s, HIDES, 0);
        assert_eq!(s.exchanges().len(), 1, "vacuum guard");
    }
}

/// A turn-in asks each of its hooks once (P9-363): while the tick has no room for both, neither is asked,
/// so `CanTurnIn` never runs again because `TurnedIn` found no script time.
#[tokio::test]
async fn a_turn_in_that_waits_for_script_time_asks_each_hook_once() {
    let mut s = ready(HIDES).await;
    let scripts = Scripts::new(WITH_A_SAY, Vec::new());
    scripts.set_room(Some(1));
    s.script(&scripts);
    hand_in(&mut s, HIDES, 0);
    s.h.tick();
    assert_eq!(s.exchanges().len(), 0);
    assert_eq!(scripts.asked(), [], "no hook before both fit");
    scripts.set_room(None);
    s.h.tick();
    s.answer(Ok(()));
    assert_eq!(
        s.wealth(),
        AFTER,
        "vacuum guard: it waited, it was not dropped"
    );
    assert_eq!(
        scripts.asked(),
        [(QuestHook::CanTurnIn, HIDES), (QuestHook::TurnedIn, HIDES)]
    );
}

#[tokio::test]
async fn a_turn_in_over_the_budget_runs_in_the_next_tick() {
    let busy = || Err(QuestScriptError::OverBudget);
    let mut s = ready(HIDES).await;
    s.script(&Scripts::new(PLAIN, vec![busy(), busy()]));
    hand_in(&mut s, HIDES, 0);
    s.h.tick();
    assert_eq!(s.exchanges().len(), 0);
    s.h.tick();
    s.answer(Ok(()));
    assert_eq!(s.wealth(), AFTER);
    // It never has time: dropped after two seconds.
    let mut s = ready(HIDES).await;
    s.script(&Scripts::new(PLAIN, (0..100).map(|_| busy()).collect()));
    hand_in(&mut s, HIDES, 0);
    let mark = s.mark();
    s.advance(SignedDuration::from_secs(2));
    s.h.tick();
    assert_refused(&mut s, mark, &["You are busy right now!"]);
}
