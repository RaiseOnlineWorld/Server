//! Accepts that move items (Phase 5 Task 9b): a delivery hands its item over with the quest in one
//! transaction, once, and nothing happens without room.

use ro_db::{OpenQuestRow, QuestWrite};
use ro_game::character_service::NATION_SCROLL;
use ro_game::item::ItemTxnFailure;
use ro_game::quest::script::{QuestAction, ScriptAnswer};
use ro_protocol::enums::ItemFlag;
use ro_util::ItemId;

use super::bag::*;
use super::scripts::{PLAIN, Scripts};
use super::*;

const BOUND: ItemFlag = ItemFlag::ItemFlagNotTrademerchantbank;

fn full(but: u16) -> Vec<(ro_game::item::SlotRef, ro_game::item::ItemInstance)> {
    let size = ro_game::item::Inventory::new().free_slots(ro_game::item::Container::Inventory);
    let slots = u16::try_from(size).unwrap() - but;
    (0..slots)
        .map(|slot| (inv(slot), held(i64::from(slot) + 1, SWORD, 1)))
        .collect()
}

/// The texts of `InventoryFullError` since `mark`.
fn bag_full(s: &Stay, mark: usize) -> Vec<String> {
    s.calls::<pawn::InventoryFullErrorParams>(mark)
        .into_iter()
        .map(|p| p.why_full.unwrap().to_text().unwrap())
        .collect()
}

#[tokio::test]
async fn a_delivery_quest_gives_its_item_once() {
    let mut s = carrier().await;
    let mark = s.mark();
    s.accept(&[MAIL]);
    assert_eq!(
        (s.accepted(), s.bag()),
        (vec![], vec![]),
        "after the commit"
    );
    assert_eq!(s.told(mark), [] as [&str; 0]);
    let now = s.now();
    let record = s.answer(Ok(()));
    let row = OpenQuestRow {
        quest: MAIL,
        hash: QuestHash(MAIL.0),
        tasks: [0; 5],
        accepted_at: now,
        expires_at: None,
        count: 0,
    };
    assert_eq!(record.quest, Some(QuestWrite::Accept(row)));
    assert_eq!(s.accepted(), [MAIL]);
    assert_eq!(s.bag(), [(LETTER, 1, BOUND)]);
    // The item first and not as picked up, then the quest (official session of 2026-12-22, `Welcome`).
    let mut names = s.names(mark);
    names.retain(|name| name.contains("Quest") || name.contains("Loot"));
    assert_eq!(names, ["ClientReceiveLoot", "ClinetNewAcceptQuest"]);
    let given = s.calls::<pawn::ClientReceiveLootParams>(mark);
    assert_eq!(given[0].new_item.as_ref().unwrap().item_num, LETTER.0);
    assert!(!given[0].picket);
    // Its row is written: no save carries it again.
    assert!(s.log().save().rows.is_empty());
}

/// Accept, give up, accept: the item is there already, and there is one of it.
#[tokio::test]
async fn a_delivery_item_already_held_is_not_given() {
    let mut s = carrier().await;
    s.accept(&[MAIL]);
    s.answer(Ok(()));
    s.abandon(by_path(&path(MAIL)));
    assert_eq!(s.accepted(), []);
    s.accept(&[MAIL]);
    assert_eq!(s.accepted(), [MAIL], "nothing moves, so no commit");
    assert_eq!(s.exchanges().len(), 0);
    assert_eq!(s.bag(), [(LETTER, 1, BOUND)]);
    // Worn or in another container counts as well.
    s.abandon(by_path(&path(MAIL)));
    let at = ro_game::item::SlotRef::new(ro_game::item::Container::Bank, 0).unwrap();
    s.fill(&[(at, held(9, LETTER, 1))]);
    s.accept(&[MAIL]);
    assert_eq!(s.accepted(), [MAIL]);
    assert_eq!(s.exchanges().len(), 0);
}

#[tokio::test]
async fn a_full_bag_accepts_nothing() {
    let mut s = carrier().await;
    s.fill(&full(0));
    let before = s.bag();
    let mark = s.mark();
    s.accept(&[MAIL]);
    assert_eq!(s.accepted(), []);
    assert_eq!(s.exchanges().len(), 0);
    assert_eq!(s.bag(), before);
    assert_eq!(bag_full(&s, mark), ["Inventory  Full"]);
    s.fill(&full(1));
    s.accept(&[MAIL]);
    s.answer(Ok(()));
    assert_eq!(s.accepted(), [MAIL], "vacuum guard");
}

#[tokio::test]
async fn the_missing_slots_are_named() {
    fn content() -> Content {
        let mut quests = item_quests();
        let mail = quests.iter_mut().find(|quest| quest.id == MAIL).unwrap();
        if let QuestTasks::Bring(tasks) = &mut mail.tasks {
            let mut coins = tasks[0].clone();
            (coins.item, coins.amount) = (COIN, 2);
            tasks.push(coins);
        }
        item_world(quests).build().unwrap()
    }
    let mut s = carrier_with(content).await;
    s.fill(&full(1));
    let mark = s.mark();
    s.accept(&[MAIL]);
    assert_eq!(bag_full(&s, mark), ["Inventory Emty Slot Min 2"]);
    assert_eq!(s.accepted(), []);
}

/// The database refuses, or the queue does not answer: the quest is free again, or the player leaves.
#[tokio::test]
async fn a_refused_delivery_frees_the_quest() {
    let mut s = carrier().await;
    s.accept(&[MAIL]);
    assert_eq!(s.log().pending_accepts().len(), 1);
    let mark = s.mark();
    s.answer(Err(ItemTxnFailure::Conflict));
    assert_eq!((s.accepted(), s.bag()), (vec![], vec![]));
    assert_eq!(s.log().pending_accepts(), []);
    assert_eq!(s.said(mark), ["The quest could not be accepted."]);
    s.accept(&[MAIL]);
    s.answer(Err(ItemTxnFailure::OutcomeUnknown));
    assert_eq!(s.h.instance.player_count(), 0);
}

/// Turned in and asked for the next one at once: the accept waits for the commit instead of being lost, and
/// is dropped when no answer comes in time.
#[tokio::test]
async fn an_accept_right_after_a_turn_in_waits_for_its_commit() {
    async fn asked() -> Stay {
        let mut s = carrier().await;
        s.give_quest(HIDES);
        s.fill(&[(inv(0), held(1, HIDE, 5))]);
        let giver = s.giver();
        s.turn_in(HIDES, 0, Some(giver));
        s.accept(&[POINTS]);
        assert_eq!(s.accepted(), [HIDES], "not before the commit");
        s
    }
    let mut s = asked().await;
    s.answer(Ok(()));
    s.h.tick();
    assert_eq!(s.accepted(), [POINTS]);

    let mut s = asked().await;
    s.advance(SignedDuration::from_secs(3));
    s.answer(Ok(()));
    s.h.tick();
    assert_eq!(s.accepted(), []);
}

#[tokio::test]
async fn a_pending_accept_counts_for_the_limit() {
    let mut s = carrier().await;
    s.accept(&[MAIL]);
    let content = s.h.instance.content();
    let place = ro_game::quest::rules::AcceptPlace {
        npc: GIVER,
        zone: ZoneId(common::DORION),
    };
    let ask = |quest: QuestId, maximum_accepted| {
        let settings = QuestSettings {
            maximum_accepted,
            ..QuestSettings::default()
        };
        let player = &s.h.instance.player(s.h.viewer).unwrap().player;
        let quest = content.quests.quest(quest).unwrap();
        let catalog = &content.quests;
        ro_game::quest::rules::can_accept(player, quest, &place, catalog, &settings, s.now())
    };
    use ro_game::quest::rules::AcceptRefusal;
    assert_eq!(ask(HIDES, 1), Err(AcceptRefusal::ListFull));
    assert_eq!(ask(HIDES, 2), Ok(()), "vacuum guard");
    assert_eq!(ask(MAIL, 2), Err(AcceptRefusal::AlreadyAccepted));
}

fn asks(actions: &[QuestAction]) -> Scripts {
    let answer = Ok(ScriptAnswer::Standard(actions.to_vec()));
    Scripts::new(PLAIN, vec![answer.clone(), answer.clone(), answer])
}

/// An item given and one taken by the script go with the quest; its text comes after the commit.
#[tokio::test]
async fn a_script_item_joins_the_transaction() {
    let mut s = carrier().await;
    let actions = [
        QuestAction::GiveItem {
            item: COIN,
            count: 3,
        },
        QuestAction::TakeItem {
            item: HIDE,
            count: 2,
        },
        QuestAction::Say("Good luck.".to_owned()),
    ];
    s.script(&asks(&actions));
    let mark = s.mark();
    // Nothing to take: nothing at all happens.
    s.accept(&[HIDES]);
    assert_eq!((s.accepted(), s.exchanges().len()), (vec![], 0));
    assert_eq!(s.said(mark), ["The quest could not be accepted."]);
    s.fill(&[(inv(4), held(1, HIDE, 5))]);
    let mark = s.mark();
    s.accept(&[HIDES]);
    assert_eq!(s.said(mark), [] as [&str; 0]);
    s.answer(Ok(()));
    assert_eq!(s.accepted(), [HIDES]);
    let none = ItemFlag::ItemFlagNone;
    assert_eq!(s.bag(), [(COIN, 3, BOUND), (HIDE, 3, none)]);
    assert_eq!(s.said(mark), ["Good luck."]);
}

#[tokio::test]
async fn a_script_item_is_given_once_over_repeated_accepts() {
    let mut s = carrier().await;
    let give = |item: ItemId| QuestAction::GiveItem { item, count: 3 };
    s.script(&asks(&[give(COIN), give(COIN)]));
    for round in 0..3 {
        s.accept(&[HIDES]);
        if round == 0 {
            s.answer(Ok(()));
        }
        assert_eq!(s.accepted(), [HIDES], "round {round}");
        assert_eq!(s.exchanges().len(), 0);
        assert_eq!(s.bag(), [(COIN, 3, BOUND)]);
        s.abandon(by_path(&path(HIDES)));
    }
}

/// K228 (1): whatever a script asks for, a finished quest is not opened by it.
#[tokio::test]
async fn a_script_cannot_reopen_a_quest() {
    let mut s = carrier().await;
    s.give_quest(HIDES);
    s.finish(HIDES, None);
    let scripts = asks(&[QuestAction::GiveItem {
        item: COIN,
        count: 1,
    }]);
    s.script(&scripts);
    s.accept(&[HIDES]);
    assert_eq!((s.accepted(), s.exchanges().len()), (vec![], 0));
    assert_eq!(scripts.asked(), [], "it is not even asked");
}

/// G-P4-152: every quest has to be given up before the nation changes, one that waits too.
#[tokio::test]
async fn a_nation_change_with_a_quest_is_refused() {
    use ro_game::character_service::codes::NationCode;
    let mut s = carrier().await;
    let change = |s: &Stay| {
        let player = &s.h.instance.player(s.h.viewer).unwrap().player;
        let content = s.h.instance.content();
        ro_game::character_service::plan::nation(player, content, ro_content::Nation::Elmorad)
            .err()
            .unwrap()
    };
    let scroll = (inv(0), held(1, NATION_SCROLL, 1));
    s.fill(&[scroll]);
    let without = change(&s);
    assert_ne!(without, NationCode::Quests, "vacuum guard");
    s.accept(&[MAIL]);
    assert_eq!(change(&s), NationCode::Quests, "it waits for its commit");
    s.answer(Ok(()));
    assert_eq!(change(&s), NationCode::Quests);
    s.abandon(by_path(&path(MAIL)));
    assert_eq!(change(&s), without);
}

/// An item of the script for which there is no slot, or no strength: the accept does not happen, the script's
/// text is not shown, and the player hears that the bag is the reason.
#[tokio::test]
async fn a_script_item_that_does_not_fit_accepts_nothing() {
    let coins = QuestAction::GiveItem {
        item: COIN,
        count: 3,
    };
    let say = QuestAction::Say("Good luck.".to_owned());
    for is_heavy in [false, true] {
        let mut s = carrier().await;
        s.script(&asks(&[coins.clone(), say.clone()]));
        if is_heavy {
            s.player_mut().weight.maximum = 2;
        } else {
            s.fill(&full(0));
        }
        let before = s.bag();
        let mark = s.mark();
        s.accept(&[HIDES]);
        assert_eq!((s.accepted(), s.exchanges().len()), (vec![], 0));
        assert_eq!(s.log().pending_accepts(), []);
        assert_eq!(s.bag(), before);
        assert_eq!(bag_full(&s, mark).len(), 1, "heavy: {is_heavy}");
        assert_eq!(s.said(mark), [] as [&str; 0]);
        assert_eq!(s.told(mark), [] as [&str; 0]);
        // One slot, or strength for all three, is enough.
        s.fill(&full(1));
        s.accept(&[HIDES]);
        s.answer(Ok(()));
        assert_eq!(s.accepted(), [HIDES], "vacuum guard");
        assert_eq!(s.bag().last(), Some(&(COIN, 3, BOUND)));
    }
}
